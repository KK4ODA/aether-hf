# SPDX-License-Identifier: MIT OR Apache-2.0
"""A path's power delay profile from frames whose content is known (the start review, Gate 0).

    python -I delay_profile.py synth PATH SNR N      # tone-36 frames through the model's channel
    python -I delay_profile.py field WAV SIDECAR     # the decoded tone frames of a recording

Each decoded frame is made again from its payload, and the received baseband is fitted to it
in 0.2 s windows by least squares over delays of -10 to +16 ms (a ridge of a tenth of the mean
power); |h|^2 is averaged over the windows and printed in 1 ms cells, in dB under the strongest,
with the strongest ray more than 3 ms from the main one. The taps within 1.5 ms of the window's
edges take what the fit cannot place and are left out of the summary.
"""

from __future__ import annotations

import json
import sys
import wave
from pathlib import Path

import numpy as np

REPO = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO / "tools"))
sys.path.insert(0, str(REPO / "model"))

import bench_echo as B  # noqa: E402
from aether_model.channel import make_channel  # noqa: E402
from aether_model.phy import tone as T  # noqa: E402
from aether_model.phy.passband import AudioToBaseband  # noqa: E402

AIR = B.AIRS[2300]
FS = AIR.params.fs_baseband
LO, HI = -0.010, 0.016  # delays, s
TAPS = np.arange(round(LO * FS), round(HI * FS) + 1)


def pdp(y: np.ndarray, x: np.ndarray, win_s: float = 0.2, ridge: float = 0.1) -> np.ndarray:
    """|h(tau)|^2 averaged over windows, y ~ sum_k h_k x[n - k]."""
    w = int(win_s * FS)
    acc = np.zeros(len(TAPS))
    n_win = 0
    nz = np.flatnonzero(np.abs(x) > 0)
    first, last = int(nz[0]) + int(TAPS.max()), int(nz[-1]) + int(TAPS.min())
    for a in range(first, last - w, w):
        idx = np.arange(a, a + w)
        X = np.stack([x[idx - k] for k in TAPS], axis=1)
        R = X.conj().T @ X
        R += ridge * np.trace(R).real / len(TAPS) * np.eye(len(TAPS))
        h = np.linalg.solve(R, X.conj().T @ y[idx])
        acc += np.abs(h) ** 2
        n_win += 1
    return acc / max(n_win, 1)


def align(y: np.ndarray, x: np.ndarray, guess: int, span: int) -> int:
    best, at = -1.0, guess
    for s in range(guess - span, guess + span + 1):
        if s < 0 or s + len(x) > len(y):
            continue
        c = abs(np.vdot(x, y[s : s + len(x)]))
        if c > best:
            best, at = c, s
    return at


def summary(p: np.ndarray) -> str:
    ms = TAPS / FS * 1e3
    keep = (ms > -8.5) & (ms < 14.5)  # the edge taps take what the fit cannot place
    p, ms = p[keep], ms[keep]
    p = p / p.max()
    main = int(np.argmax(p))
    far = np.abs(ms - ms[main]) > 3.0
    j = int(np.argmax(np.where(far, p, 0)))
    share = float(p[far].sum() / p.sum())
    return (
        f"main {ms[main]:+.1f} ms; strongest ray >3 ms away at {ms[j] - ms[main]:+.1f} ms, "
        f"{10 * np.log10(p[j]):+.1f} dB; energy >3 ms away {share:.0%}"
    )


def profile_line(p: np.ndarray) -> str:
    p = p / p.max()
    ms = TAPS / FS * 1e3
    cells = []
    for lo in range(-10, 16, 1):
        sel = (ms >= lo) & (ms < lo + 1)
        cells.append(f"{10 * np.log10(max(p[sel].max(), 1e-4)):+4.0f}")
    return " ".join(cells)


def synth(path: str, snr: float, n: int) -> None:
    kind = AIR.ladder[1].tone
    rng = np.random.default_rng(7)
    tot = np.zeros(len(TAPS))
    for _ in range(n):
        payload = rng.integers(0, 256, AIR.ladder[1].payload_bytes, dtype=np.uint8).tobytes()
        x = T.burst(kind, payload, 0)
        buf = np.concatenate((np.zeros(2000, complex), x, np.zeros(2000, complex)))
        ch = make_channel(
            B.profile(path),
            snr_db=snr,
            fs=FS,
            seed=int(rng.integers(0, 2**31)),
            signal_power=1.0,
            cfo_hz=0.0,
        )
        y = ch.process(buf)
        s = align(y, x, 2000, 200)
        p = pdp(y[s - 400 : s + len(x) + 400], np.concatenate((np.zeros(400), x, np.zeros(400))))
        tot += p / p.max()
    print(path, snr, summary(tot))
    print("   ", profile_line(tot))


def field(wav: str, sidecar: str) -> None:
    with wave.open(wav) as w:
        audio = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16) / 32768.0
    conv = AudioToBaseband(AIR.params)
    y = conv.process(audio)
    delay = conv.rx_delay_samples / (AIR.params.audio_rate / FS)
    doc = json.loads(Path(sidecar).read_text())
    det = T.ToneDetector((AIR.tone_control, *AIR.tone_data))
    tot = np.zeros(len(TAPS))
    for f in doc.get("frames", []):
        if not f.get("decoded") or f.get("start_s") is None:
            continue
        a = int((float(f["start_s"]) - 0.6) * FS + delay)
        b = int((float(f["end_s"]) + 0.6) * FS + delay)
        seg = y[max(a, 0) : b]
        found = det.detect(seg, max_frames=3)
        done = False
        for s in found:
            fr = T.demodulate(seg, s.kind, s.rv, s.start, s.cfo_hz, middle=s.middle)
            got, _ = fr.decode()
            if got is None:
                continue
            x = T.burst(s.kind, got, s.rv, s.middle)
            t = np.arange(len(seg)) / FS
            yc = seg * np.exp(-2j * np.pi * s.cfo_hz * t)
            st = align(yc, x, s.start, 40)
            lo, hi = st - 400, st + len(x) + 400
            if lo < 0 or hi > len(yc):
                continue
            p = pdp(yc[lo:hi], np.concatenate((np.zeros(400), x, np.zeros(400))))
            tot += p / p.max()
            print(
                f"{f['start_s']:7.2f} {f.get('kind'):7s} rung {f.get('mode')} {s.kind.name}",
                f"snr {f.get('snr_3k_db'):6.1f} echo {f.get('echo')}",
            )
            print("    ", summary(p))
            print("    ", profile_line(p))
            done = True
            break
        if not done:
            print(f"{f['start_s']:7.2f} {f.get('kind')} rung {f.get('mode')}: not found again")
    print("all:", summary(tot))
    print("    ", profile_line(tot))


if __name__ == "__main__":
    if sys.argv[1] == "synth":
        synth(sys.argv[2], float(sys.argv[3]), int(sys.argv[4]))
    else:
        field(sys.argv[2], sys.argv[3])
