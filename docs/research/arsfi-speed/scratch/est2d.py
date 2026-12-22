# SPDX-License-Identifier: MIT OR Apache-2.0
"""The dense frame's channel estimate, LMMSE in time and then in frequency, and the frame's mode
read from its one full pilot symbol. Compares designs on the same frames:
python est2d.py BITS RATE CHANNEL SNR FRAMES"""

import sys
from fractions import Fraction

import numpy as np

import proto
from aether_model.channel import make_channel

P, NC, PRE, NS, SEQ = proto.P, proto.NC, proto.PRE, proto.DATA_SYMBOLS, proto.SEQ
L = proto.LAYOUTS["stag8"]
TS = P.symbol_period_s
DF = P.subcarrier_spacing_hz
D4 = np.array([1.0, -4.0, 6.0, -4.0, 1.0])
CAR = np.arange(NC)
GRID = np.arange(0, NC, 4)
TAUS = (0.0008, 0.0016, 0.003, 0.005)


def time_corr(d, spread):
    return np.exp(-2 * (np.pi * spread / 2 * d * TS) ** 2)


def receive(x, start, cfo, spread, tau_s):
    per = P.symbol_samples
    seg = x[start : start + (PRE + NS + 1) * per]
    t = np.arange(len(seg)) / P.fs_baseband

    def demod(f):
        s = seg * np.exp(-2j * np.pi * f * t)
        return np.stack([proto.DEM.carriers(s, (PRE + i) * per) for i in range(NS)])

    held = np.zeros((NS, NC), bool)
    for i in range(NS):
        held[i, CAR if i in L.pilot_symbols else L.pilots(i)] = True
    raw = demod(cfo)
    both = held[2:] & held[:-2]
    prod = (raw[2:] * np.conj(raw[:-2]))[both]
    cfo += float(np.angle(prod.sum()) / (2 * np.pi * 2 * TS))
    raw = demod(cfo)
    ls = raw / SEQ
    full = ls[0]
    slope = np.sum(full[1:] * np.conj(full[:-1]))
    rot = np.exp(1j * np.angle(slope) * CAR)
    g = ls * np.conj(rot)
    # noise: fourth differences in time, two symbols apart, on each grid carrier
    d4, own = [], np.full((NS, len(GRID)), np.nan)
    for gi, k in enumerate(GRID):
        idx = np.flatnonzero(held[:, k])
        idx = idx[(idx % 2) == (idx[-1] % 2)] if 0 < k < NC - 1 else idx
        v = g[idx, k]
        d4.append(np.convolve(v, D4, "valid"))
        r = v[1:-1] - (v[:-2] + v[2:]) / 2
        own[idx[1:-1], gi] = np.abs(r) ** 2
    s2 = float(np.mean(np.abs(np.concatenate(d4)) ** 2)) / 70
    pw = float(np.mean(np.abs(g[held]) ** 2)) - s2
    eps = max(s2 / max(pw, 1e-9), 1e-5)
    grid = np.empty((NS, len(GRID)), complex)
    left = np.empty((NS, len(GRID)))
    for gi, k in enumerate(GRID):
        idx = np.flatnonzero(held[:, k])
        a = time_corr(idx[:, None] - idx[None, :], spread) + eps * np.eye(len(idx))
        w = np.linalg.solve(a, time_corr(idx[:, None] - np.arange(NS)[None, :], spread)).T
        grid[:, gi] = w @ g[idx, k]
        left[:, gi] = np.sum(w**2, axis=1) * eps
    e = float(np.mean(left))
    if tau_s == 0:
        # the delay window the grid values are likeliest under, a Gaussian process on 8 symbols
        best = None
        rows = grid[2::4] / np.sqrt(pw)
        for ta in TAUS:
            k = np.sinc((GRID[:, None] - GRID[None, :]) * ta * DF) + e * np.eye(len(GRID))
            c = np.linalg.cholesky(k)
            z = np.linalg.solve(c, rows.T)
            cost = float(np.sum(np.abs(z) ** 2)) + len(rows) * 2 * float(np.sum(np.log(np.diag(c))))
            if best is None or cost < best[0]:
                best = (cost, ta)
        tau_s = best[1]
    wf = proto.wiener(GRID, CAR, tau_s * DF, e)
    h = (grid @ wf.T) * rot
    est = float(np.mean(left)) * float(np.mean(np.sum(wf**2, axis=1)))
    sym = np.array([np.mean(o[~np.isnan(o)]) if (~np.isnan(o)).any() else np.nan for o in own])
    m = np.nanmean(own)
    sym = np.where(np.isnan(sym), m, sym) / m
    sigma = s2 * np.maximum(0.5 + 0.5 * sym, 0.25)
    ys, nv = [], []
    for i in range(1, NS):
        d = L.data(i)
        a2 = np.maximum(np.abs(h[i, d]) ** 2, 1e-9)
        ys.append(raw[i, d] / h[i, d])
        nv.append((sigma[i] + est * pw) / a2)
    return np.concatenate(ys), np.concatenate(nv), 10 * np.log10(pw / s2 * P.occupied_bandwidth_hz / 3000)


if __name__ == "__main__":
    m, rate, ch, snr, n = int(sys.argv[1]), Fraction(sys.argv[2]), sys.argv[3], float(sys.argv[4]), int(sys.argv[5])
    q, c = proto.Qam(m), proto.Coder(L, m, rate)
    designs = [("old", 0, 0)] + [(f"{s}Hz {t}ms", s, t / 1000) for s in (1.0, 1.5) for t in (0, 5)]
    ok = np.zeros(len(designs), int)
    rep = np.zeros(len(designs))
    mer = np.zeros(len(designs))
    proto.INTERP["kind"] = "wiener"
    for f in range(n):
        rng = np.random.default_rng(9000 + f)
        infos, bits = c.encode(rng)
        pts = q.map(bits)
        x = np.concatenate((np.zeros(int(rng.integers(800, 2400))), proto.transmit(L, pts, 9.0), np.zeros(1600)))
        y = make_channel(ch, snr_db=snr, fs=P.fs_baseband, seed=9000 + f, signal_power=1.0,
                         cfo_hz=float(rng.uniform(-100, 100)), sro_ppm=float(rng.uniform(-50, 50))).process(x)
        y = proto.DET.condition(y)
        s = proto.DET.detect(y, max_frames=1)
        if not s:
            continue
        for j, (name, sp, ta) in enumerate(designs):
            r = proto.receive(y, s[0].start, s[0].cfo_hz, L) if name == "old" else receive(y, s[0].start, s[0].cfo_hz, sp, ta)
            ok[j] += c.decode(q.llr(r[0], r[1]), infos) == c.c
            rep[j] += r[2]
            w = 1 / r[1]
            mer[j] += -10 * np.log10(np.sum(w * np.abs(r[0] - pts) ** 2) / np.sum(w))
    print(ch, snr, m, rate, " ".join(f"| {d[0]} {o} r{a/n:.1f} m{b/n:.1f}" for d, o, a, b in zip(designs, ok, rep, mer)), flush=True)
