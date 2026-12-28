# SPDX-License-Identifier: MIT OR Apache-2.0
"""Research prototype: denser OFDM data frames for ARSFI's speed path.

Not the modem. A frame here is the wide air's two Schmidl-Cox symbols (DATA type, so the
existing detector finds it) followed by 32 data symbols on the 2 300 Hz numerology, laid out
by a :class:`Layout`:

* ``comb4``   the frame as fielded: comb pilots every 4th carrier, a full pilot symbol every 8th.
* ``comb4x1`` the same combs, one full pilot symbol (the first).
* ``stag8``   pilots every 8th carrier on each symbol, the comb moved by 4 carriers from one
              symbol to the next, both band edges always pilots, one full pilot symbol. Over two
              symbols the pilots sample every 4th carrier, as ``comb4`` does on one.

The receiver is the fielded one's method: CFO from the detector plus the pilots' phase
progression, least-squares pilot values smoothed in time, the phase slope across frequency taken
out (ADR-0131), a straight line between pilots, the slope put back. On ``stag8`` a symbol's grid
of every 4th carrier takes each carrier from the nearest symbols whose comb holds it.

The mode is known to the receiver (no chips are read). A frame's coded bits are cut into as many
NR LDPC code blocks as K <= 8448 needs, interleaved together over the whole frame; the frame
counts as decoded when every block's CRC passes.

    python proto.py LAYOUT MOD RATE CHANNEL SNR FRAMES [--clip DB] [--seed N]
"""

from __future__ import annotations

import argparse
import math
import sys
from dataclasses import dataclass
from fractions import Fraction
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "model"))

from aether_model.channel import make_channel  # noqa: E402
from aether_model.fec.crc import CRC24A  # noqa: E402
from aether_model.fec.nr_ldpc import RateMatcher, nr_ldpc_code, select_lifting_size  # noqa: E402
from aether_model.frame.codec import coprime_stride  # noqa: E402
from aether_model.frame.modes import select_base_graph  # noqa: E402
from aether_model.phy.ofdm import OfdmDemodulator, OfdmModulator  # noqa: E402
from aether_model.phy.papr import ClipAndFilter  # noqa: E402
from aether_model.phy.preamble import FrameHeader, FrameType, preamble  # noqa: E402
from aether_model.phy.sync import FrameDetector  # noqa: E402
from aether_model.waveform import WIDE_2300  # noqa: E402

P = WIDE_2300
NC = P.n_carriers  # 57
DATA_SYMBOLS = 32
PRE = 2
MAX_K = 8448


# ── constellations ────────────────────────────────────────────────────


def _bits(idx: np.ndarray, m: int) -> np.ndarray:
    return ((idx[:, None] >> np.arange(m - 1, -1, -1)[None, :]) & 1).astype(np.uint8)


def qam_points(m: int) -> np.ndarray:
    """Square Gray QAM in TS 38.211 §5.1's recursion (m = 2, 4, 6, 8)."""
    b = _bits(np.arange(2**m), m).astype(float)
    s = 1.0 - 2.0 * b
    half = m // 2

    def axis(cols: list[int]) -> np.ndarray:
        # 38.211: a = s0 * (2^(h-1) - s1 * (2^(h-2) - ... - s(h-1)))
        if half == 1:
            return s[:, cols[0]]
        v = 2.0 - s[:, cols[half - 1]]
        for j in range(half - 2, 0, -1):
            v = 2.0 ** (half - j) - s[:, cols[j]] * v
        return s[:, cols[0]] * v

    i = axis(list(range(0, m, 2)))
    q = axis(list(range(1, m, 2)))
    pts = i + 1j * q
    return pts / np.sqrt(np.mean(np.abs(pts) ** 2))


class _SquareQam:
    def __init__(self, m: int) -> None:
        self.m = m
        self.points = qam_points(m)
        lab = _bits(np.arange(2**m), m)
        self.zero = [np.flatnonzero(lab[:, i] == 0) for i in range(m)]
        self.one = [np.flatnonzero(lab[:, i] == 1) for i in range(m)]

    def map(self, bits: np.ndarray) -> np.ndarray:
        b = bits.reshape(-1, self.m).astype(np.int64)
        return self.points[(b << np.arange(self.m - 1, -1, -1)[None, :]).sum(axis=1)]

    def llr(self, y: np.ndarray, nv: np.ndarray) -> np.ndarray:
        out = np.empty((len(y), self.m))
        # one axis at a time: square QAM's bits split into I bits and Q bits
        d2 = np.abs(y[:, None] - self.points[None, :]) ** 2
        for i in range(self.m):
            out[:, i] = d2[:, self.one[i]].min(axis=1) - d2[:, self.zero[i]].min(axis=1)
        return (out / nv[:, None]).reshape(-1)


from aether_model.phy.constellation import constellation  # noqa: E402
from aether_model.waveform import Modulation  # noqa: E402

_BY_BITS = {1: Modulation.BPSK, 2: Modulation.QPSK, 3: Modulation.PSK8, 4: Modulation.QAM16,
            6: Modulation.QAM64, 8: Modulation.QAM256}


class Qam:
    """The modem's own constellation for ``m`` bits a symbol (BPSK, QPSK, 8-PSK, QAM)."""

    def __init__(self, m: int) -> None:
        self.m = m
        self.c = constellation(_BY_BITS[m])
        self.points = self.c.points

    def map(self, bits: np.ndarray) -> np.ndarray:
        return self.c.map(bits)

    def llr(self, y: np.ndarray, nv: np.ndarray) -> np.ndarray:
        return self.c.llr(y, nv)


# ── layouts ───────────────────────────────────────────────────────────


@dataclass(frozen=True)
class Layout:
    name: str
    pilot_symbols: tuple[int, ...]
    stagger: bool
    spacing: int
    step: int = 0
    """How far the comb moves from one symbol to the next; 0 means half the spacing."""

    def pilots(self, i: int) -> np.ndarray:
        """Pilot carriers of data symbol ``i`` (not a full pilot symbol)."""
        st = self.step or self.spacing // 2
        off = (st * i) % self.spacing if self.stagger else 0
        k = set(range(off, NC, self.spacing)) | {0, NC - 1}
        return np.array(sorted(k))

    def data(self, i: int) -> np.ndarray:
        mask = np.ones(NC, bool)
        mask[self.pilots(i)] = False
        return np.flatnonzero(mask)

    @property
    def res(self) -> int:
        return sum(len(self.data(i)) for i in range(DATA_SYMBOLS) if i not in self.pilot_symbols)


LAYOUTS = {
    "comb4": Layout("comb4", (0, 8, 16, 24), False, 4),
    "comb4x1": Layout("comb4x1", (0,), False, 4),
    "stag8": Layout("stag8", (0,), True, 8),
    "stag8x2": Layout("stag8x2", (0, 16), True, 8),
    "stag12": Layout("stag12", (0,), True, 12, 4),
    "stag12x2": Layout("stag12x2", (0, 16), True, 12, 4),
}


# ── coding ────────────────────────────────────────────────────────────


class Coder:
    def __init__(self, layout: Layout, m: int, rate: Fraction) -> None:
        self.e_total = layout.res * m
        raw = int(self.e_total * rate)
        self.c = max(1, math.ceil(raw / MAX_K))
        self.e = [self.e_total // self.c + (1 if j < self.e_total % self.c else 0) for j in range(self.c)]
        self.blocks = []
        payload = 0
        for e in self.e:
            k = (int(e * rate) - 24) // 8 * 8 + 24
            bg = select_base_graph(k - 24, rate)
            z = select_lifting_size(bg, k)
            code = nr_ldpc_code(bg, z)
            self.blocks.append((k, e, code))
            payload += (k - 24) // 8
        self.payload_bytes = payload
        stride = coprime_stride(self.e_total)
        n = np.arange(self.e_total)
        self.perm = (n * stride) % self.e_total

    def encode(self, rng: np.random.Generator) -> tuple[list[np.ndarray], np.ndarray]:
        infos, coded = [], []
        for k, e, code in self.blocks:
            bits = rng.integers(0, 2, k - 24, dtype=np.uint8)
            info = np.zeros(code.k, np.uint8)
            info[:k] = CRC24A.attach(bits)
            infos.append(info[:k])
            coded.append(RateMatcher(code, k, e, 0).match(code.encode(info)))
        cat = np.concatenate(coded)
        out = np.empty_like(cat)
        out[self.perm] = cat
        return infos, out

    def decode(self, llr: np.ndarray, infos: list[np.ndarray]) -> int:
        """Blocks decoded."""
        cat = llr[self.perm]
        ok, pos = 0, 0
        for (k, e, code), info in zip(self.blocks, infos, strict=True):
            full = RateMatcher(code, k, e, 0).recover(cat[pos : pos + e])
            pos += e
            hard, _, _ = code.decode(full, max_iter=25)
            ok += int(CRC24A.check(hard[:k]) and np.array_equal(hard[:k], info))
        return ok


# ── transmitter ───────────────────────────────────────────────────────

MOD = OfdmModulator(P)
DEM = OfdmDemodulator(P)
PRE_SEQ = preamble(P)
SEQ = MOD.cmap.pilot_sequence
HEADER = FrameHeader(FrameType.DATA, 13)


def transmit(layout: Layout, qam: np.ndarray, clip_db: float | None) -> np.ndarray:
    syms = PRE_SEQ.symbols(HEADER)
    pos = 0
    for i in range(DATA_SYMBOLS):
        x = SEQ.copy()
        if i not in layout.pilot_symbols:
            d = layout.data(i)
            x[d] = qam[pos : pos + len(d)]
            pos += len(d)
        syms.append(x)
    assert pos == len(qam)
    y = MOD.modulate(syms)
    if clip_db is not None:
        y = ClipAndFilter(P, target_papr_db=clip_db).process(y)
    return y


# ── receiver ──────────────────────────────────────────────────────────


def wiener(src: np.ndarray, dst: np.ndarray, tau_carriers: float, eps: float) -> np.ndarray:
    """Interpolation matrix from carriers `src` to `dst` for a channel whose delays, once the
    mean slope is taken out, lie uniformly within +-tau/2: correlation sinc(dk * tau), with
    `eps` the noise-to-signal ratio of the pilot values."""
    r_pp = np.sinc((src[:, None] - src[None, :]) * tau_carriers)
    r_dp = np.sinc((dst[:, None] - src[None, :]) * tau_carriers)
    return r_dp @ np.linalg.inv(r_pp + eps * np.eye(len(src)))


INTERP = {"kind": "linear", "tau_s": 0.005}


def receive(x: np.ndarray, start: int, cfo: float, layout: Layout, smooth: int = 1):
    per = P.symbol_samples
    n_sym = PRE + DATA_SYMBOLS
    seg = x[start : start + n_sym * per + per]
    t = np.arange(len(seg)) / P.fs_baseband
    carriers = np.arange(NC)

    def demod(f: float) -> np.ndarray:
        s = seg * np.exp(-2j * np.pi * f * t)
        return np.stack([DEM.carriers(s, (PRE + i) * per) for i in range(DATA_SYMBOLS)])

    raw = demod(cfo)
    # residual CFO from the edge pilots and the full pilot symbol's neighbours: every symbol
    # holds carriers 0 and NC-1 as pilots
    edge = [0, NC - 1]
    prod = raw[1:, edge] * np.conj(raw[:-1, edge])
    cfo += float(np.angle(prod.sum()) / (2 * np.pi * P.symbol_period_s))
    raw = demod(cfo)

    full = np.zeros(DATA_SYMBOLS, bool)
    full[list(layout.pilot_symbols)] = True
    # least-squares values wherever a pilot is known: (symbol, carrier) -> value
    ls = np.full((DATA_SYMBOLS, NC), np.nan + 0j)
    for i in range(DATA_SYMBOLS):
        k = carriers if full[i] else layout.pilots(i)
        ls[i, k] = raw[i, k] / SEQ[k]

    # phase slope across frequency from the full pilot symbols (ADR-0131)
    fp = ls[full]
    slope = complex(np.sum(fp[:, 1:] * np.conj(fp[:, :-1])))
    rot = np.exp(1j * np.angle(slope) * carriers)

    grid = np.array(sorted(set(range(0, NC, (layout.step or layout.spacing // 2) if layout.stagger else layout.spacing)) | {NC - 1}))
    h = np.zeros((DATA_SYMBOLS, NC), complex)
    if INTERP["kind"] == "wiener":
        tau = INTERP["tau_s"] * P.subcarrier_spacing_hz
        # a first noise figure from the full pilot symbols against their smoothed selves
        sm = np.convolve(fp[0], [0.25, 0.5, 0.25], mode="same")[1:-1]
        eps = max(float(np.mean(np.abs(fp[0][1:-1] - sm) ** 2) / np.mean(np.abs(fp[0]) ** 2)) / 0.375, 1e-4)
        w_full = wiener(carriers, carriers, tau, eps)
        w_grid = wiener(grid, carriers, tau, eps / max(1, smooth))
    noise_res: list[complex] = []
    for i in range(DATA_SYMBOLS):
        if full[i]:
            d = ls[i]
            if INTERP["kind"] == "wiener":
                h[i] = rot * (w_full @ (d * np.conj(rot)))
            else:
                h[i] = np.convolve(d, [0.25, 0.5, 0.25], mode="same")
                h[i, 0], h[i, -1] = d[0], d[-1]
            continue
        g = np.empty(len(grid), complex)
        for gi, k in enumerate(grid):
            # nearest symbols holding carrier k, within `smooth` symbols of the nearest
            near = [j for j in range(DATA_SYMBOLS) if not np.isnan(ls[j, k].real)]
            near.sort(key=lambda j: abs(j - i))
            d0 = abs(near[0] - i)
            use = [j for j in near if abs(j - i) <= d0 + smooth - 1] if smooth > 1 else [j for j in near if abs(j - i) == d0]
            g[gi] = np.mean(ls[use, k])
            if d0 == 0:
                others = [j for j in near if 0 < abs(j - i) <= 2]
                if others:
                    noise_res.append(ls[i, k] - np.mean(ls[others, k]))
        gr = g * np.conj(rot[grid])
        if INTERP["kind"] == "wiener":
            h[i] = rot * (w_grid @ gr)
        else:
            h[i] = rot * (np.interp(carriers, grid, gr.real) + 1j * np.interp(carriers, grid, gr.imag))
    nr = np.abs(np.array(noise_res)) ** 2
    sigma2 = float(np.mean(nr)) / 1.5  # residual against the mean of ~2 others
    ys, nvs = [], []
    for i in range(DATA_SYMBOLS):
        if full[i]:
            continue
        d = layout.data(i)
        ys.append(raw[i, d] / h[i, d])
        nvs.append(sigma2 * 1.5 / np.maximum(np.abs(h[i, d]) ** 2, 1e-9))
    sig = float(np.mean(np.abs(h[~full]) ** 2))
    return np.concatenate(ys), np.concatenate(nvs), 10 * np.log10(sig / sigma2 * P.occupied_bandwidth_hz / 3000)


# ── a point ───────────────────────────────────────────────────────────

DET = FrameDetector(P)


def run(layout: Layout, m: int, rate: Fraction, channel: str, snr: float, frames: int,
        clip_db: float | None, seed: int, smooth: int = 1) -> dict:
    q = Qam(m)
    coder = Coder(layout, m, rate)
    dec = blk = 0
    snrs = []
    per_frame = []
    for f in range(frames):
        rng = np.random.default_rng(seed + f)
        infos, bits = coder.encode(rng)
        tx = transmit(layout, q.map(bits), clip_db)
        lead = int(rng.integers(800, 2400))
        burst = np.concatenate((np.zeros(lead), tx, np.zeros(1600)))
        ch = make_channel(channel, snr_db=snr, fs=P.fs_baseband, seed=seed + f, signal_power=1.0,
                          cfo_hz=float(rng.uniform(-100, 100)), sro_ppm=float(rng.uniform(-50, 50)))
        y = ch.process(burst)
        y = DET.condition(y)
        syncs = DET.detect(y, max_frames=1)
        if not syncs:
            per_frame.append(0)
            continue
        s = syncs[0]
        try:
            sym, nv, rep = receive(y, s.start, s.cfo_hz, layout, smooth)
        except (ValueError, IndexError):
            per_frame.append(0)
            continue
        snrs.append(rep)
        ok = coder.decode(q.llr(sym, nv), infos)
        blk += ok
        dec += int(ok == coder.c)
        per_frame.append(int(ok == coder.c))
    dur = (PRE + DATA_SYMBOLS) * P.symbol_period_s
    return {
        "layout": layout.name, "bits": m, "rate": str(rate), "channel": channel, "snr": snr,
        "frames": frames, "decoded": dec, "blocks": coder.c, "payload_bytes": coder.payload_bytes,
        "raw_bps": round(8 * coder.payload_bytes / dur),
        "tput_bps": round(8 * coder.payload_bytes / dur * dec / frames),
        "reported": round(float(np.mean(snrs)), 2) if snrs else "",
        "per_frame": "".join(map(str, per_frame)),
    }


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("layout")
    ap.add_argument("bits", type=int)
    ap.add_argument("rate")
    ap.add_argument("channel")
    ap.add_argument("snr", type=float)
    ap.add_argument("frames", type=int)
    ap.add_argument("--clip", type=float, default=None)
    ap.add_argument("--seed", type=int, default=7000)
    ap.add_argument("--smooth", type=int, default=1)
    ap.add_argument("--interp", default="linear")
    a = ap.parse_args()
    INTERP["kind"] = a.interp
    print(run(LAYOUTS[a.layout], a.bits, Fraction(a.rate), a.channel, a.snr, a.frames, a.clip, a.seed, a.smooth))


if __name__ == "__main__":
    main()
