# SPDX-License-Identifier: MIT OR Apache-2.0
"""Power spectra of a recording in bands, during the frames of each kind and outcome, and in
what lies between them and the station's own transmissions (the start review, Gate 0).

    python -I frame_spectra.py WAV SIDECAR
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
# KK4ODA-1's own transmissions: deaf spans, from the sidecar's sent frames
sent = [f for f in doc.get("sent", []) if f.get("start_s") is not None]
busy = [(f["start_s"] - 0.3, f["end_s"] + 1.0) for f in frames + sent]
n = 4096
win = np.hanning(n)


def psd(spans):
    acc, k = np.zeros(n // 2 + 1), 0
    for s0, s1 in spans:
        i0, i1 = int(s0 * fs), int(s1 * fs)
        for i in range(max(i0, 0), min(i1, len(a)) - n, n // 2):
            seg = a[i : i + n]
            if np.max(np.abs(seg)) == 0:
                continue
            acc += np.abs(np.fft.rfft(seg * win)) ** 2
            k += 1
    return acc / max(k, 1), k


f = np.fft.rfftfreq(n, 1 / fs)
quiet = []
t = 0.0
for s0, s1 in sorted(busy):
    if s0 > t + 0.5:
        quiet.append((t, s0))
    t = max(t, s1)
quiet.append((t, len(a) / fs))
groups = {"quiet": quiet}
for fr in frames:
    key = f"{fr['kind']} r{fr.get('mode')} {'ok' if fr.get('decoded') else 'fail'}"
    groups.setdefault(key, []).append((fr["start_s"] + 0.1, fr["end_s"] - 0.1))
bands = [
    (300, 700),
    (700, 1100),
    (1100, 1300),
    (1300, 1500),
    (1500, 1700),
    (1700, 1900),
    (1900, 2300),
    (2300, 2700),
]
q, _ = psd(quiet)


def band(p, lo, hi):
    sel = (f >= lo) & (f < hi)
    return 10 * np.log10(p[sel].mean() + 1e-20)


print("group".ljust(22), "windows", " ".join(f"{lo}-{hi}".rjust(10) for lo, hi in bands))
for name, spans in groups.items():
    p, k = psd(spans)
    print(name.ljust(22), str(k).rjust(7), " ".join(f"{band(p, lo, hi):10.1f}" for lo, hi in bands))
# fine view of quiet: 50 Hz bins, peaks over the median
sel = (f >= 300) & (f < 2700)
qq = 10 * np.log10(q[sel] + 1e-20)
med = np.median(qq)
peaks = [(round(float(f[sel][i])), round(float(qq[i] - med), 1)) for i in np.argsort(qq)[::-1][:12]]
print("quiet: strongest bins over the median (Hz, dB):", sorted(peaks))
