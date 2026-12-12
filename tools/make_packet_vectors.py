"""Generate legacy packet's cross-validation vectors for the Rust core (ADR-0125 K4).

    python tools/make_packet_vectors.py [--out core/aether-packet/tests/data/packet_vectors.json]

The model (``aether_model.packet``) is the specification; ``core/aether-packet`` is its port.
Exact: FCS bytes, stuffed bits, NRZI levels, AX.25 frames and their monitor form, the bits each
slicer reads and the frames the receiver decodes. To a tolerance: filter taps, the modulator's
audio, the front end's output and the tone envelopes.

The noisy audio adds SplitMix64 draws uniform in ``[−1, 1)``, which both languages compute alike.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))

from aether_model.packet import afsk, ax25, hdlc

MASK64 = (1 << 64) - 1


def draws(n: int, seed: int) -> np.ndarray:
    out = np.empty(n)
    state = seed & MASK64
    for i in range(n):
        state = (state + 0x9E3779B97F4A7C15) & MASK64
        z = state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK64
        z ^= z >> 31
        out[i] = (z >> 11) * 2.0**-53 * 2.0 - 1.0
    return out


def floats(x: Any) -> list[float]:
    return [float(v) for v in x]


def build() -> dict[str, Any]:
    fcs_cases = [b"", b"123456789", bytes(range(40)), bytes([0xFF] * 20)]
    frames = [
        ax25.ui_frame("KK4ODA-1", "APRS", b"!3349.00N/08423.00W-Aether", ("WIDE1-1", "WIDE2-2")),
        ax25.ui_frame("W4ODA", "APZ001", b">" + bytes([0x7E, 0xFF, 0x00]) * 8),
        ax25.ui_frame("N0CALL-15", "CQ", b""),
    ]
    ui_cases = [
        {
            "source": "KK4ODA-1",
            "dest": "APRS",
            "via": ["WIDE1-1", "WIDE2-2"],
            "info": list(b"!3349.00N/08423.00W-Aether"),
            "frame": list(frames[0]),
            "monitor": ax25.decode(frames[0]).monitor(),
        },
        {
            "source": "N0CALL-15",
            "dest": "CQ",
            "via": [],
            "info": [],
            "frame": list(frames[2]),
            "monitor": ax25.decode(frames[2]).monitor(),
        },
    ]
    bits = hdlc.frame_bits(frames, preamble=3, postamble=2)
    modems = []
    for rate, noise, seed in ((48_000, 0.0, 1), (48_000, 0.35, 2), (12_000, 0.3, 3)):
        audio = afsk.modulate(frames, rate, preamble=8)
        audio = audio + noise * draws(len(audio), seed)
        x = afsk.front_end(audio, rate)
        mark, space = afsk.tone_envelopes(x)
        slicers = []
        for db in afsk.SLICER_DB[::3]:
            d = mark - 10.0 ** (db / 20.0) * space
            sliced = afsk.slice_bits(d)
            slicers.append({"db": db, "bits": [b for b, _ in sliced], "at": [n for _, n in sliced]})
        heard = afsk.demodulate(audio, rate)
        modems.append(
            {
                "rate": rate,
                "noise": noise,
                "seed": seed,
                "audio_head": floats(audio[:400]),
                "audio_len": len(audio),
                "front_end": floats(x[::7]),
                "mark": floats(mark[::7]),
                "space": floats(space[::7]),
                "slicers": slicers,
                "heard": [{"frame": list(h.frame), "end": h.end} for h in heard],
            }
        )
    return {
        "fcs": [{"data": list(d), "fcs": list(hdlc.fcs(d))} for d in fcs_cases],
        "stuffed": [{"data": list(f), "bits": hdlc.stuffed(f)} for f in frames],
        "frame_bits": {"frames": [list(f) for f in frames], "bits": bits},
        "nrzi": {"bits": bits[:200], "levels": hdlc.nrzi_encode(bits[:200])},
        "ui": ui_cases,
        "taps": {
            "decim_48k": floats(afsk.lowpass_taps(afsk.DECIM_CUTOFF_HZ, 48_000, afsk.DECIM_TAPS)),
            "band": floats(afsk.bandpass_taps(afsk.BAND_HZ, afsk.DEMOD_RATE, afsk.BAND_TAPS)),
        },
        "modems": modems,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument(
        "--out",
        type=Path,
        default=Path(__file__).resolve().parents[1]
        / "core/aether-packet/tests/data/packet_vectors.json",
    )
    args = parser.parse_args()
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(build(), separators=(",", ":")) + "\n")
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
