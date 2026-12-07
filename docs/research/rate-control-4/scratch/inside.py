# SPDX-License-Identifier: MIT OR Apache-2.0
"""Inside a fast tone frame's data: each data tone's noise against the median tone (dB), the
share of data symbols whose strongest tone stands 6 dB over the next, and the strongest tones'
histogram spread. Field frames from a recording, or model frames through a channel.

    python -I inside.py field WAV SIDECAR
    python -I inside.py synth PATH SNR N RUNG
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


def look(seg, s):
    data = T.data_energies(seg, s.kind, s.start, s.cfo_hz)
    noise = T.tone_noise(data, np.full(len(data), -1, dtype=np.int64))
    prof = 10 * np.log10(noise / np.median(noise))
    srt = np.sort(data, axis=1)
    clear = float(np.mean(srt[:, -1] > 4.0 * srt[:, -2]))
    top = np.bincount(data.argmax(axis=1), minlength=data.shape[1]) / len(data)
    e = data / noise[None, :]
    srt2 = np.sort(e, axis=1)
    sure = srt2[:, -1] > 4.0 * srt2[:, -2]
    idx = e.argmax(axis=1)
    sig = np.array(
        [
            np.median(e[sure & (idx == t), t]) if np.any(sure & (idx == t)) else np.nan
            for t in range(e.shape[1])
        ]
    )
    return prof, clear, top, 10 * np.log10(sig / np.nanmedian(sig))


def fmt(prof, clear, top, sig):
    """The clear share, each data tone's noise and signal against the median tone's (dB), and
    the largest share of symbols whose strongest tone was one tone (1/16 for random data)."""
    noise = " ".join(f"{v:+3.0f}" for v in prof)
    level = " ".join("  ." if np.isnan(v) else f"{v:+3.0f}" for v in sig)
    head = f"clear {clear:4.0%}  top share {top.max():.2f}"
    return f"{head}\n    noise dB  {noise}\n    signal dB {level}"


def field(wav, side):
    with wave.open(wav) as w:
        audio = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16) / 32768.0
    conv = AudioToBaseband(AIR.params)
    y = conv.process(audio)
    delay = conv.rx_delay_samples / (AIR.params.audio_rate / FS)
    det = T.ToneDetector((AIR.tone_control, *AIR.tone_data))
    for f in json.loads(Path(side).read_text()).get("frames", []):
        if f.get("kind") != "data" or f.get("start_s") is None:
            continue
        a = int((float(f["start_s"]) - 0.6) * FS + delay)
        b = int((float(f["end_s"]) + 0.6) * FS + delay)
        seg = y[max(a, 0) : b]
        found = [s for s in det.detect(seg, max_frames=3) if s.kind.speed > 1]
        if not found:
            continue
        s = found[0]
        live = "ok " if f.get("decoded") else "bad"
        snr = f.get("snr_3k_db") or float("nan")
        print(f"{f['start_s']:7.2f} {s.kind.name:12s} {live} snr {snr:6.1f}  " + fmt(*look(seg, s)))


def synth(path, snr, n, rung):
    rng = np.random.default_rng(9)
    kind = AIR.ladder[rung].tone
    det = T.ToneDetector((AIR.tone_control, *AIR.tone_data))
    for _ in range(n):
        payload = rng.integers(0, 256, AIR.ladder[rung].payload_bytes, dtype=np.uint8).tobytes()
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
        found = [s for s in det.detect(y, max_frames=2) if s.kind == kind]
        if not found:
            print(f"{path} {snr:+.0f} not found")
            continue
        s = found[0]
        fr = T.demodulate(y, s.kind, s.rv, s.start, s.cfo_hz, middle=s.middle)
        ok = fr.decode()[0] == payload
        print(
            f"{path:8s} {snr:+.0f} {'ok ' if ok else 'bad'} read {fr.snr_db:6.1f}  "
            + fmt(*look(y, s))
        )


if __name__ == "__main__":
    if sys.argv[1] == "field":
        field(sys.argv[2], sys.argv[3])
    else:
        synth(sys.argv[2], float(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]))
