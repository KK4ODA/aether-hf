# SPDX-License-Identifier: MIT OR Apache-2.0
"""How fast a path changes: each decoded frame fitted in 0.25 s windows (taps -3..+6 ms), and
the mean correlation of the fitted channel between windows 0.25, 0.5, 1 and 2 s apart.

    python -I fade_rate.py synth PATH SNR N
    python -I fade_rate.py field WAV SIDECAR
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
sys.path.insert(0, str(Path(__file__).resolve().parent))

import delay_profile as P  # noqa: E402

import bench_echo as B  # noqa: E402
from aether_model.channel import make_channel  # noqa: E402
from aether_model.phy import tone as T  # noqa: E402
from aether_model.phy.passband import AudioToBaseband  # noqa: E402

AIR = B.AIRS[2300]
FS = AIR.params.fs_baseband
TAPS = np.arange(-24, 49)
WIN = int(0.25 * FS)
LAGS = (1, 2, 4, 8)


def fits(y, x, st):
    out = []
    for a in range(st + 60, st + len(x) - WIN - 60, WIN):
        idx = np.arange(a, a + WIN)
        xx = np.zeros(len(y), complex)
        xx[st : st + len(x)] = x[: len(y) - st]
        X = np.stack([xx[idx - k] for k in TAPS], axis=1)
        R = X.conj().T @ X
        R += 0.1 * np.trace(R).real / len(TAPS) * np.eye(len(TAPS))
        out.append(np.linalg.solve(R, X.conj().T @ y[idx]))
    return out


def corr(hs):
    res = {}
    for lag in LAGS:
        v = [
            abs(np.vdot(hs[i], hs[i + lag])) / (np.linalg.norm(hs[i]) * np.linalg.norm(hs[i + lag]))
            for i in range(len(hs) - lag)
        ]
        res[lag] = float(np.mean(v)) if v else float("nan")
    return res


def line(tag, c):
    print(tag, "  ".join(f"{lag * 0.25:.2f}s {c[lag]:.2f}" for lag in LAGS))


def synth(path, snr, n):
    rng = np.random.default_rng(5)
    kind = AIR.ladder[1].tone
    acc = {lag: [] for lag in LAGS}
    for _ in range(n):
        payload = rng.integers(0, 256, AIR.ladder[1].payload_bytes, dtype=np.uint8).tobytes()
        x = T.burst(kind, payload, 0)
        buf = np.concatenate((np.zeros(2000, complex), x, np.zeros(2500, complex)))
        ch = make_channel(
            B.profile(path),
            snr_db=snr,
            fs=FS,
            seed=int(rng.integers(0, 2**31)),
            signal_power=1.0,
            cfo_hz=0.0,
        )
        y = ch.process(buf)
        st = P.align(y, x, 2000, 200)
        c = corr(fits(y, x, st))
        for lag in LAGS:
            acc[lag].append(c[lag])
    line(f"{path:9s} {snr:+.0f} dB", {lag: float(np.nanmean(v)) for lag, v in acc.items()})


def field(wav, side):
    with wave.open(wav) as w:
        audio = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16) / 32768.0
    conv = AudioToBaseband(AIR.params)
    y = conv.process(audio)
    delay = conv.rx_delay_samples / (AIR.params.audio_rate / FS)
    det = T.ToneDetector((AIR.tone_control, *AIR.tone_data))
    acc = {lag: [] for lag in LAGS}
    for f in json.loads(Path(side).read_text()).get("frames", []):
        if not f.get("decoded") or f.get("start_s") is None:
            continue
        a = int((float(f["start_s"]) - 0.6) * FS + delay)
        b = int((float(f["end_s"]) + 0.6) * FS + delay)
        seg = y[max(a, 0) : b]
        for s in det.detect(seg, max_frames=3):
            got, _ = T.demodulate(seg, s.kind, s.rv, s.start, s.cfo_hz, middle=s.middle).decode()
            if got is None:
                continue
            x = T.burst(s.kind, got, s.rv, s.middle)
            t = np.arange(len(seg)) / FS
            yc = seg * np.exp(-2j * np.pi * s.cfo_hz * t)
            st = P.align(yc, x, s.start, 40)
            c = corr(fits(yc, x, st))
            line(f"  {f['start_s']:7.2f} {s.kind.name:12s} snr {f.get('snr_3k_db'):6.1f}", c)
            for lag in LAGS:
                acc[lag].append(c[lag])
            break
    line("  mean", {lag: float(np.nanmean(v)) if v else float("nan") for lag, v in acc.items()})


if __name__ == "__main__":
    if sys.argv[1] == "synth":
        synth(sys.argv[2], float(sys.argv[3]), int(sys.argv[4]))
    else:
        field(sys.argv[2], sys.argv[3])
