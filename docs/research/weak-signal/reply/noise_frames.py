# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 3: frames the 2300 Hz tone detector finds on noise alone, with and without R1 and R2.

    python -I noise_frames.py --minutes M --seed N

White noise through the 2300 Hz air's band (no signal), in independent 30 s pieces, read
by the air's own ToneDetector and by one with R1 and R2 added. Prints one JSON line: frames
found by each, by kind, and how many of them decoded (a decode on noise is a false frame).
"""
from __future__ import annotations
import argparse, json, sys
from collections import Counter
from pathlib import Path
import numpy as np
ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "model")); sys.path.insert(0, str(Path(__file__).resolve().parent))
from aether_model.phy.passband import AudioToBaseband  # noqa: E402
from aether_model.phy.pipeline import Modem  # noqa: E402
from aether_model.phy.tone import ToneDetector  # noqa: E402
from aether_model.waveform import WIDE_2300  # noqa: E402
from kinds import R1, R2  # noqa: E402

def main() -> None:
    ap = argparse.ArgumentParser(); ap.add_argument("--minutes", type=float, default=10)
    ap.add_argument("--seed", type=int, default=1); a = ap.parse_args()
    m = Modem(WIDE_2300); air = m.air
    dets = {"air": m.tone_detector, "with_r": ToneDetector((air.tone_control, *air.tone_data, R1, R2))}
    rng = np.random.default_rng(a.seed)
    piece = step = 30 * 48000
    found = {k: Counter() for k in dets}; dec = {k: 0 for k in dets}; seen = {k: set() for k in dets}
    total = int(a.minutes * 60 * 48000); pos = 0
    while pos < total:
        au = (rng.standard_normal(piece) * 0.05).astype(np.float32)
        bb = m.detector.condition(AudioToBaseband(WIDE_2300).process(au))
        for k, d in dets.items():
            for q in d.detect(bb, max_frames=8):
                found[k][q.kind.name] += 1
                if m.decode_tone(bb, q).payload is not None:
                    dec[k] += 1
        pos += step
    print(json.dumps({"minutes": a.minutes, "seed": a.seed,
                      "found": {k: dict(v) for k, v in found.items()}, "decoded": dec}))

if __name__ == "__main__":
    main()
