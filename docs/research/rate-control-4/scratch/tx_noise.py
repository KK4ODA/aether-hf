# SPDX-License-Identifier: MIT OR Apache-2.0
"""Band power by 100 Hz bin inside one session: in the gaps (nobody's frame, the station not
transmitting) and during the other station's control frames (a 400 Hz signal at the centre),
whose bins away from the centre show what else the other station's transmission carries.

    python -I tx_noise.py WAV SIDECAR
"""

import json
import sys
import wave
from pathlib import Path

import numpy as np

wav, side = sys.argv[1], sys.argv[2]
with wave.open(wav) as w:
    fs = w.getframerate()
    a = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16) / 32768.0
doc = json.loads(Path(side).read_text())
frames = [f for f in doc["frames"] if f.get("start_s") is not None]
sent = [f for f in doc.get("sent", []) if f.get("start_s") is not None]
t0 = min(f["start_s"] for f in frames) - 5
t1 = max(f["end_s"] for f in frames) + 1
busy = [(f["start_s"] - 0.3, f["end_s"] + 0.3) for f in frames] + [
    (f["start_s"] - 0.3, f["end_s"] + 1.0) for f in sent
]
n = 4800
win = np.hanning(n)
f = np.fft.rfftfreq(n, 1 / fs)


def psd(spans):
    acc, k = np.zeros(n // 2 + 1), 0
    for s0, s1 in spans:
        for i in range(max(int(s0 * fs), 0), min(int(s1 * fs), len(a)) - n, n // 2):
            seg = a[i : i + n]
            if np.max(np.abs(seg)) == 0:
                continue
            acc += np.abs(np.fft.rfft(seg * win)) ** 2
            k += 1
    return acc / max(k, 1), k


gaps, t = [], t0
for s0, s1 in sorted(busy):
    if s0 > t + 0.4 and s0 < t1:
        gaps.append((t, min(s0, t1)))
    t = max(t, s1)
ctl = [(fr["start_s"] + 0.2, fr["end_s"] - 0.2) for fr in frames if fr.get("kind") == "control"]
fast = [
    (fr["start_s"] + 0.2, fr["end_s"] - 0.2)
    for fr in frames
    if fr.get("kind") == "data" and (fr.get("mode") or 0) >= 4 and not fr.get("decoded")
]
edges = list(range(300, 2800, 200))


def bands(p):
    return [10 * np.log10(p[(f >= lo) & (f < lo + 200)].mean() + 1e-20) for lo in edges[:-1]]


rows = {}
for name, spans in (("gaps", gaps), ("control frames", ctl), ("fast frames, failed", fast)):
    p, k = psd(spans)
    if k:
        rows[name] = (k, bands(p))
print("bins (Hz)".ljust(22), "windows", " ".join(f"{lo:>6d}" for lo in edges[:-1]))
for name, (k, b) in rows.items():
    print(name.ljust(22), str(k).rjust(7), " ".join(f"{v:6.1f}" for v in b))
if "gaps" in rows and "control frames" in rows:
    g, c = rows["gaps"][1], rows["control frames"][1]
    print(
        "control - gaps".ljust(22),
        " " * 7,
        " ".join(f"{x - y:+6.1f}" for x, y in zip(c, g, strict=True)),
    )
if "gaps" in rows and "fast frames, failed" in rows:
    g, c = rows["gaps"][1], rows["fast frames, failed"][1]
    print(
        "fast failed - gaps".ljust(22),
        " " * 7,
        " ".join(f"{x - y:+6.1f}" for x, y in zip(c, g, strict=True)),
    )
