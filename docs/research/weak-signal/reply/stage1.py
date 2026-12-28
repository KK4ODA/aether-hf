# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 3, stage 1: how often a reply frame of each kind gets through the IONOS firmware.

    python -I stage1.py --kind short|long|floor|r1|r2 --profile MPG|MPP --snr S [--frames N]
        [--gap SECONDS] [--seed N]

A reply is one frame alone, as an acknowledgement goes. N frames of one kind are sent --gap
seconds apart through one ionos-stream process (the fading runs on), each with its own random
7-byte body, and found and decoded as the modem does: the OFDM detector for ``short`` (the
ordinary SHORT control frame) and ``long`` (R3: the body in a LONG frame at the control mode,
as a connect request goes); the tone detector of the 2300 Hz air with R1 and R2 added for the
tone kinds (``floor`` is today's tone-control frame). A frame counts when the payload decoded
from the frame found at its place is its own body.

S:N is A2's (docs/research/weak-signal/00-method.md §2): the noise is set against an OFDM
frame's mean square, as ionos_frames.py of study 2 does. The equal-peak point at X dB is the A2
point at X - 5.5 dB, so one sweep gives both.

Prints one JSON line. ``through`` and ``noise_power`` are study 2's
(docs/research/weak-overhead/scratch/ionos_frames.py at 96c13a5), copied so this file runs on
its own branch.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
import time
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "model"))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from aether_model.phy.passband import AudioToBaseband  # noqa: E402
from aether_model.phy.pipeline import Modem  # noqa: E402
from aether_model.phy.tone import ToneDetector, burst  # noqa: E402
from aether_model.waveform import WIDE_2300  # noqa: E402
from kinds import R1, R2  # noqa: E402

HELPER = ROOT / "bench/arsfi/ionos-stream/target/release/ionos-stream"
CAL = json.loads((ROOT / "bench/arsfi/calibration.json").read_text())
LEVEL = 0.25
BLOCK = 960
DELAY = 1920
FS = 48000
DECIM = 6
BODY = 7
CONTROL_RUNG = 6


def through(audio: np.ndarray, profile: str, seed: int, noise: float) -> np.ndarray:
    pad = (-len(audio)) % BLOCK
    x = np.concatenate([audio, np.zeros(pad + 3 * BLOCK, np.float32)]).astype("<f4")
    p = subprocess.Popen(
        [str(HELPER), "--mode", profile, "--seed", str(seed), "--noise", repr(noise),
         "--block", str(BLOCK)], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    out = []
    for i in range(0, len(x), BLOCK):
        p.stdin.write(x[i:i + BLOCK].tobytes())
        p.stdin.flush()
        b = np.frombuffer(p.stdout.read(8 * BLOCK), "<f4")
        out.append(b[:BLOCK] + b[BLOCK:])
    p.stdin.close()
    p.wait()
    return np.concatenate(out)[DELAY:DELAY + len(audio)]


def noise_power(profile: str, snr_db: float, frame_ms: float) -> float:
    sig = frame_ms * 10 ** (CAL["gain"][profile]["gain_db"] / 10)
    return sig / 10 ** (snr_db / 10) / CAL["noise_in_band"]


def frame(modem: Modem, kind: str, body: bytes) -> np.ndarray:
    if kind == "short":
        return modem.control_burst(body)
    if kind == "long":
        return modem.rung_burst(body.ljust(modem.rung_payload_bytes(CONTROL_RUNG), b"\0"),
                                CONTROL_RUNG)
    k = {"floor": modem.air.tone_control, "r1": R1, "r2": R2}[kind]
    return burst(k, body.ljust(k.payload_bytes, b"\0"), 0)


def run(kind: str, profile: str, snr: float, frames: int, gap_s: float, seed: int) -> dict:
    modem = Modem(WIDE_2300)
    tones = ToneDetector((modem.air.tone_control, *modem.air.tone_data, R1, R2))
    rng = np.random.default_rng(seed)
    bodies = [rng.integers(0, 256, BODY, dtype=np.uint8).tobytes() for _ in range(frames)]
    gap = np.zeros(int(gap_s * FS), np.float32)
    pieces, spans, pos = [gap], [], len(gap)
    for b in bodies:
        au = modem.audio(frame(modem, kind, b), LEVEL)
        spans.append((pos, pos + len(au)))
        pieces += [au, gap]
        pos += len(au) + len(gap)
    audio = np.concatenate(pieces)
    ref = modem.audio(modem.rung_burst(bytes(modem.rung_payload_bytes(7)), 7), LEVEL)
    frame_ms = float(np.mean(ref.astype(np.float64) ** 2))
    t0 = time.time()
    y = through(audio, profile, seed, noise_power(profile, snr, frame_ms))
    bb = modem.detector.condition(AudioToBaseband(WIDE_2300).process(y))
    found = decoded = 0
    for (s, e), b in zip(spans, bodies):
        lo = max(0, s // DECIM - 600)
        seg = bb[lo:e // DECIM + 600]
        want = s // DECIM - lo
        got = None
        if kind in ("short", "long"):
            syncs = [q for q in modem.detector.detect(seg, max_frames=3)
                     if abs(q.start - want) < 400]
            if syncs:
                found += 1
                try:
                    got = modem.decode_sync(seg, syncs[0]).payload
                except (ValueError, IndexError):
                    got = None
        else:
            syncs = [q for q in tones.detect(seg, max_frames=3) if abs(q.start - want) < 400]
            if syncs:
                found += 1
                got = modem.decode_tone(seg, syncs[0]).payload
        decoded += int(got is not None and got[:BODY] == b)
    return {"kind": kind, "profile": profile, "snr": snr, "frames": frames, "found": found,
            "decoded": decoded, "seed": seed, "seconds": round(time.time() - t0, 1)}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--kind", required=True, choices=("short", "long", "floor", "r1", "r2"))
    ap.add_argument("--profile", required=True)
    ap.add_argument("--snr", type=float, required=True)
    ap.add_argument("--frames", type=int, default=400)
    ap.add_argument("--gap", type=float, default=1.5)
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()
    print(json.dumps(run(a.kind, a.profile, a.snr, a.frames, a.gap, a.seed)), flush=True)


if __name__ == "__main__":
    main()
