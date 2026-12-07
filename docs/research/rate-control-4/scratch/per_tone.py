# SPDX-License-Identifier: MIT OR Apache-2.0
"""Decode each fast or medium tone data frame of a recording twice: as built (one noise level
for the data's tones) and with each data tone's own noise (tone_noise over the data symbols).

    python -I per_tone.py WAV SIDECAR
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
from aether_model.phy import tone as T  # noqa: E402
from aether_model.phy.passband import AudioToBaseband  # noqa: E402

AIR = B.AIRS[2300]
FS = AIR.params.fs_baseband
BUILT = T.fast_metrics


def per_tone_fast(kind, energies, layout, noise, data):
    centres, levels = T.block_levels(energies / noise, layout)
    speed = kind.speed
    slots = np.flatnonzero(layout < 0)
    at = np.repeat(slots, speed) + (np.tile(np.arange(speed), len(slots)) + 0.5) / speed - 0.5
    s = np.maximum(np.interp(at, centres, levels) / speed, 0.1)
    own = T.tone_noise(data, np.full(len(data), -1, dtype=np.int64))
    e = data / own[None, :]
    if kind.data.tones > T.TRACKED_TONES:
        return T._log_i0(2.0 * np.sqrt(e * s[:, None]))
    held = T.tone_levels(e, np.repeat(s[:, None], kind.data.tones, axis=1))
    return T.tracked_metrics(e, held, T.fade_wobble(energies / noise, layout))


def decode(seg, s, metrics):
    T.fast_metrics = metrics
    try:
        fr = T.demodulate(seg, s.kind, s.rv, s.start, s.cfo_hz, middle=s.middle)
        got, _ = fr.decode()
        return got is not None
    finally:
        T.fast_metrics = BUILT


def main(wav, side):
    with wave.open(wav) as w:
        audio = np.frombuffer(w.readframes(w.getnframes()), dtype=np.int16) / 32768.0
    conv = AudioToBaseband(AIR.params)
    y = conv.process(audio)
    delay = conv.rx_delay_samples / (AIR.params.audio_rate / FS)
    det = T.ToneDetector((AIR.tone_control, *AIR.tone_data))
    tally = {}
    for f in json.loads(Path(side).read_text()).get("frames", []):
        if f.get("kind") != "data" or f.get("start_s") is None:
            continue
        a = int((float(f["start_s"]) - 0.6) * FS + delay)
        b = int((float(f["end_s"]) + 0.6) * FS + delay)
        seg = y[max(a, 0) : b]
        found = [
            s
            for s in det.detect(seg, max_frames=3)
            if s.kind.speed > 1 or s.kind.data.tones <= T.TRACKED_TONES
        ]
        if not found:
            continue
        s = found[0]
        built = decode(seg, s, BUILT)
        shaped = decode(seg, s, per_tone_fast)
        key = s.kind.name
        t = tally.setdefault(key, [0, 0, 0])
        t[0] += 1
        t[1] += built
        t[2] += shaped
        live = "ok " if f.get("decoded") else "bad"
        snr = f.get("snr_3k_db") or float("nan")
        print(
            f"{f['start_s']:7.2f} {key:12s} live {live} snr {snr:6.1f}",
            f" built {'ok ' if built else 'bad'}  per-tone {'ok ' if shaped else 'bad'}",
        )
    for k, (n, a, b) in tally.items():
        print(f"  {k}: {n} frames, built {a}, per-tone noise {b}")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
