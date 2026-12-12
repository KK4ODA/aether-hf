"""Generate legacy packet's cross-validation vectors for the Rust core (ADR-0125 K4).

    python tools/make_packet_vectors.py [--out core/aether-packet/tests/data/packet_vectors.json]

The model (``aether_model.packet``) is the specification; ``core/aether-packet`` is its port.
Exact: FCS bytes, stuffed bits, NRZI levels, AX.25 frames and their monitor form, the bits each
slicer reads and the frames the receiver decodes; IL2P's scrambler, Reed-Solomon parity and
corrections, packets, packet bits and the frames deframed from damaged bits; FX.25's parity,
blocks, transmission bits and the frames deframed from damaged bits. To a tolerance: filter taps, the modulator's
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

from aether_model.packet import afsk, ax25, fx25, hdlc, il2p, rs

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
        "il2p": build_il2p(),
        "fx25": build_fx25(),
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


def _damage(word: bytes, rng: np.random.Generator, count: int) -> bytes:
    out = bytearray(word)
    for i in rng.choice(len(out), count, replace=False):
        out[i] ^= int(rng.integers(1, 256))
    return bytes(out)


def build_il2p() -> dict[str, Any]:
    rng = np.random.default_rng(125)
    rs_cases = []
    for parity, n, errors in ((2, 13, 1), (16, 100, 8), (16, 239, 5), (16, 50, 9), (2, 13, 2)):
        data = bytes(rng.integers(0, 256, n, dtype=np.uint8))
        word = data + rs.encode(data, parity)
        damaged = _damage(word, rng, errors)
        fixed = rs.decode(damaged, parity)
        rs_cases.append(
            {
                "data": list(data),
                "parity": parity,
                "check": list(rs.encode(data, parity)),
                "damaged": list(damaged),
                "decoded": None if fixed is None else list(fixed),
            }
        )
    scrambled = [bytes(rng.integers(0, 256, n, dtype=np.uint8)) for n in (1, 13, 200)]
    frames = [
        ax25.ui_frame("KK4ODA-1", "APRS", b"!3349.00N/08423.00W-", ("WIDE1-1",)),
        ax25.ui_frame("KK4ODA-1", "APZ001", bytes(rng.integers(0, 256, 400, dtype=np.uint8))),
        bytes.fromhex("96 82 64 88 8A AE E4 96 96 68 90 8A 94 6F 81"),
        bytes.fromhex("86 A2 40 40 40 40 60 96 96 68 90 8A 94 FF 03 F0"),
        bytes.fromhex("96 82 64 88 8A AE E4 96 96 68 90 8A 94 65 B8 CF 30 31 32 33 34 35 36 37 38"),
        ax25.ui_frame("N0CALL", "CQ", b""),
    ]
    packets = [
        {
            "frame": list(f),
            "crc": crc,
            "max_fec": max_fec,
            "packet": list(il2p.encode(f, crc, max_fec)),
        }
        for f in frames
        for crc, max_fec in ((True, True), (False, False))
    ]
    bits = il2p.packet_bits(frames, preamble=16)
    damaged = list(bits)
    for at in rng.choice(len(bits), 40, replace=False):
        damaged[at] ^= 1
    inverted = [b ^ 1 for b in damaged]
    # one bit wrong in every sync word, nothing else: each is taken (23 of 24 bits right)
    sync_hit = list(bits)
    at = 16
    for f in frames:
        sync_hit[at + int(rng.integers(0, il2p.SYNC_BITS))] ^= 1
        at += il2p.SYNC_BITS + 8 * len(il2p.encode(f))
    rate = 48_000
    audio = afsk.modulate_il2p(frames[:2], rate, preamble=32)
    audio = audio + 0.35 * draws(len(audio), 4)
    heard = afsk.demodulate(audio, rate)
    return {
        "hamming": [il2p.hamming_decode(c) for c in range(128)],
        "rs": rs_cases,
        "scramble": [{"data": list(d), "out": list(il2p.scramble(d))} for d in scrambled],
        "descramble": [{"data": list(d), "out": list(il2p.descramble(d))} for d in scrambled],
        "packets": packets,
        "bits": {"frames": [list(f) for f in frames], "bits": bits},
        "deframed": {
            "levels": damaged,
            "frames": [list(f) for f in il2p.deframe(damaged)],
            "inverted_frames": [list(f) for f in il2p.deframe(inverted)],
            "sync_hit": sync_hit,
            "sync_hit_frames": [list(f) for f in il2p.deframe(sync_hit)],
        },
        "modem": {
            "rate": rate,
            "noise": 0.35,
            "seed": 4,
            "audio_head": floats(audio[:400]),
            "audio_len": len(audio),
            "heard": [{"frame": list(h.frame), "end": h.end} for h in heard],
        },
    }


def build_fx25() -> dict[str, Any]:
    rng = np.random.default_rng(25)
    rs_cases = []
    for check, n, errors in ((16, 239, 8), (32, 223, 3), (64, 191, 32), (16, 64, 9)):
        data = bytes(rng.integers(0, 256, n, dtype=np.uint8))
        word = data + rs.encode(data, check, fx25.FIRST_ROOT)
        damaged = _damage(word, rng, errors)
        fixed = rs.decode(damaged, check, fx25.FIRST_ROOT)
        rs_cases.append(
            {
                "data": list(data),
                "parity": check,
                "check": list(rs.encode(data, check, fx25.FIRST_ROOT)),
                "damaged": list(damaged),
                "decoded": None if fixed is None else list(fixed),
            }
        )
    frames = [
        ax25.ui_frame("KK4ODA-1", "APRS", b"!3349.00N/08423.00W-", ("WIDE1-1",)),
        ax25.ui_frame("KK4ODA-1", "APZ001", bytes(rng.integers(0, 256, 150, dtype=np.uint8))),
        ax25.ui_frame("N0CALL", "CQ", b""),
        ax25.ui_frame("KK4ODA-1", "APZ001", bytes(rng.integers(0, 256, 256, dtype=np.uint8))),
    ]
    blocks = []
    for f in frames:
        for check in fx25.CHECKS:
            blk = fx25.block(f, check)
            blocks.append(
                {
                    "frame": list(f),
                    "check": check,
                    "tag": None if blk is None else blk[0].number,
                    "block": None if blk is None else list(blk[1]),
                }
            )
    bits = {c: fx25.frame_bits(frames, preamble=8, check=c) for c in fx25.CHECKS}
    damaged = list(bits[32])
    for at in rng.choice(len(damaged), 60, replace=False):
        damaged[at] ^= 1
    rate = 48_000
    audio = afsk.modulate_fx25(frames[:3], rate)
    audio = audio + 0.4 * draws(len(audio), 6)
    heard = afsk.demodulate(audio, rate)
    return {
        "tags": [[t.number, t.value, t.data, t.check] for t in fx25.TAGS],
        "rs": rs_cases,
        "blocks": blocks,
        "frames": [list(f) for f in frames],
        "bits": {str(c): b for c, b in bits.items()},
        "deframed": {
            "bits": damaged,
            "frames": [list(f) for f in fx25.deframe(damaged)],
            "plain": [list(f) for f in hdlc.deframe(damaged)],
        },
        "modem": {
            "rate": rate,
            "noise": 0.4,
            "seed": 6,
            "audio_head": floats(audio[:400]),
            "audio_len": len(audio),
            "heard": [{"frame": list(h.frame), "end": h.end} for h in heard],
        },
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
