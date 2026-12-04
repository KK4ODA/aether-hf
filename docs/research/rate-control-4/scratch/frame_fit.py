# SPDX-License-Identifier: MIT OR Apache-2.0
"""For each decoded frame of a recording: the main ray's delay in 0.5 s windows (its slope is
the clock's drift), the frequency response across the frame's span, and the fit's residual
power over the fitted signal's (the start review, Gate 0).

    python -I frame_fit.py WAV SIDECAR
"""

import json
import sys
import wave
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
import delay_profile as P

from aether_model.phy import tone as T
from aether_model.phy.passband import AudioToBaseband

FS = P.FS
TAPS = np.arange(-24, 49)  # -3..+6 ms


def fit(y, x, a, w):
    idx = np.arange(a, a + w)
    X = np.stack([x[idx - k] for k in TAPS], axis=1)
    R = X.conj().T @ X
    R += 0.05 * np.trace(R).real / len(TAPS) * np.eye(len(TAPS))
    h = np.linalg.solve(R, X.conj().T @ y[idx])
    res = y[idx] - X @ h
    return h, float(np.sum(np.abs(res) ** 2) / np.sum(np.abs(X @ h) ** 2))


def main(wav, side):
    with wave.open(wav) as w:
        audio = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16) / 32768.0
    conv = AudioToBaseband(P.AIR.params)
    y = conv.process(audio)
    delay = conv.rx_delay_samples / (P.AIR.params.audio_rate / FS)
    det = T.ToneDetector((P.AIR.tone_control, *P.AIR.tone_data))
    for f in json.loads(Path(side).read_text())["frames"]:
        if not f.get("decoded"):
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
            xx = np.zeros(len(yc), complex)
            xx[st : st + len(x)] = x[: len(yc) - st]
            w = int(0.5 * FS)
            rows = []
            for a0 in range(st + 60, st + len(x) - w - 60, w):
                h, r = fit(yc, xx, a0, w)
                p = np.abs(h) ** 2
                cen = float(np.sum(TAPS * p) / np.sum(p)) / FS * 1e3
                rows.append((cen, r))
            cen = np.array([c for c, _ in rows])
            res = np.array([r for _, r in rows])
            tt = np.arange(len(cen)) * 0.5
            slope = np.polyfit(tt, cen, 1)[0] if len(cen) > 2 else float("nan")
            # frequency response over the whole frame, 100 Hz bins of the frame's span
            h, _ = fit(yc, xx, st + 60, len(x) - 180)
            H = np.fft.fftshift(np.fft.fft(h, 80))
            fr = (np.arange(80) - 40) * FS / 80
            sel = np.abs(fr) <= (
                800 if s.kind.data_num and s.kind.data_num.symbol_samples == 80 else 250
            )
            resp = 20 * np.log10(np.abs(H[sel]) / np.abs(H[sel]).max())
            print(
                f"{f['start_s']:7.2f} {s.kind.name:12s} snr {f['snr_3k_db']:6.1f}",
                f" centroid ms {np.round(cen, 2).tolist()}  slope {slope * 1e3:+.0f} us/s",
                f" residual median {np.median(res):.2f}",
            )
            print(
                "        response (Hz from centre: dB) "
                + " ".join(
                    f"{int(a)}:{b:+.0f}" for a, b in zip(fr[sel][::2], resp[::2], strict=True)
                )
            )
            break


main(sys.argv[1], sys.argv[2])
