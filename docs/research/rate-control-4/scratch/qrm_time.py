# SPDX-License-Identifier: MIT OR Apache-2.0
"""The 700-1300 Hz band's power over the 1500-2300 Hz band's, every 0.5 s through a recording,
marking what was on the air then (the other station's frame, this station's own transmission)."""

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
spans = [(f["start_s"], f["end_s"], "F") for f in doc["frames"] if f.get("start_s") is not None]
spans += [
    (f["start_s"], f["end_s"] + 0.8, "T")
    for f in doc.get("sent", [])
    if f.get("start_s") is not None
]
n = int(0.5 * fs)
freqs = np.fft.rfftfreq(n, 1 / fs)
lo = (freqs >= 700) & (freqs < 1300)
hi = (freqs >= 1500) & (freqs < 2300)
row = []
for i in range(0, len(a) - n, n):
    t = i / fs
    seg = a[i : i + n]
    if np.max(np.abs(seg)) == 0:
        row.append("_")
        continue
    p = np.abs(np.fft.rfft(seg * np.hanning(n))) ** 2
    d = 10 * np.log10(p[lo].mean() / p[hi].mean())
    tag = next((k for s0, s1, k in spans if s0 <= t + 0.25 <= s1), " ")
    if tag == "T":
        row.append("t")
    elif tag == "F":
        row.append("f")
    else:
        row.append("0123456789ABCDEF"[int(min(max(d, 0), 15))])
print("each char = 0.5 s; gaps show the 700-1300 Hz band's excess over 1500-2300 Hz in dB (0-F);")
print("f = the other station's frame, t = own transmission, _ = silence")
s = "".join(row)
for k in range(0, len(s), 120):
    print(f"{k * 0.5:6.0f}s {s[k : k + 120]}")
