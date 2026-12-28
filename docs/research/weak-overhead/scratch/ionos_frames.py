# SPDX-License-Identifier: MIT OR Apache-2.0
"""Data frames of one rung through the IONOS firmware, decoded by the model, with HARQ copies.

    python -I ionos_frames.py --rung R --profile MPG|MPP|WGN --snr S --payloads N
        [--per-tx F] [--copies K] [--ref ofdm|tone] [--gap SECONDS] [--seed N]
        [--arm w0|w1] [--llr OUT.npz]

The shared frame-level tool of the weak-signal studies (docs/research/weak-signal/00-method.md
§3.3). A transmission is F frames back to back at 48 kHz audio, RMS 0.25, as the link sends
them, the count of frames to follow in each; transmissions are --gap seconds apart (set it from
the baseline's exchange time less the transmission). Each payload is sent K times, in K
successive rounds, at the link's RV sequence (0, 0, 2, 3, ...), and the receiver combines the
copies as the engine does: the decode after 1, 2, ... K copies is recorded. All audio of a point
goes through one ionos-stream process (bench/arsfi/ionos-stream), so the fading runs on.

S:N is A2's: the OFDM frames' mean square after the profile's calibrated mean gain
(bench/arsfi/calibration.json) over the noise in 300-3300 Hz, for --ref ofdm; 5.5 dB more noise
for --ref tone, the equal-peak point. Real mode naming: a frame is read with the mode and RV its
chips name, as the modem does.

Prints one JSON line: decoded[k] = payloads whole after k+1 copies. --llr keeps, for every frame
received, its own rate-dematched LLR buffer before combining (llr<payload>_<copy>), and its
equalised data symbols and their noise variances (sym…, nv…), for studies that combine or
deinterleave otherwise. Frames are found by the real detector; a frame the detector misses has
no entry. --arm w1 is the LONG receiver with the Wiener estimate (no change on the air).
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
from aether_model.phy.passband import AudioToBaseband  # noqa: E402
from aether_model.phy.pipeline import Modem  # noqa: E402
from aether_model.waveform import WIDE_2300  # noqa: E402

HELPER = ROOT / "bench/arsfi/ionos-stream/target/release/ionos-stream"
CAL = json.loads((ROOT / "bench/arsfi/calibration.json").read_text())
LEVEL = 0.25
TONE_GAIN_DB = 5.5
RV_SEQUENCE = (0, 0, 2, 3)
BLOCK = 960
DELAY = 1920
FS_AUDIO = 48000
DECIM = 6


def through(audio: np.ndarray, profile: str, seed: int, noise: float) -> np.ndarray:
    """``audio`` through one direction of the firmware, faded signal plus noise, aligned."""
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


def noise_power(profile: str, snr_db: float, ref: str, frame_ms: float) -> float:
    """A2's noise for ``frame_ms``, the mean square of the OFDM frames' active audio."""
    sig = frame_ms * 10 ** (CAL["gain"][profile]["gain_db"] / 10)
    noise = sig / 10 ** (snr_db / 10) / CAL["noise_in_band"]
    return noise * (10 ** (TONE_GAIN_DB / 10) if ref == "tone" else 1.0)


def run(rung: int, profile: str, snr: float, payloads: int, per_tx: int = 4, copies: int = 1,
        ref: str = "ofdm", gap_s: float = 4.0, seed: int = 1, arm: str = "w0",
        keep_llr: dict | None = None) -> dict:
    modem = Modem(WIDE_2300)
    if arm == "w1":
        modem.rx.channel_estimator = "wiener"
    rng = np.random.default_rng(seed)
    n = modem.rung_payload_bytes(rung)
    data = [rng.integers(0, 256, n, dtype=np.uint8).tobytes() for _ in range(payloads)]
    gap = np.zeros(int(gap_s * FS_AUDIO), np.float32)
    pieces, sent = [gap], []  # sent: (payload index, copy, start sample at 48 kHz, end)
    pos = len(gap)
    for c in range(copies):
        rv = RV_SEQUENCE[c % len(RV_SEQUENCE)]
        for t0 in range(0, payloads, per_tx):
            group = range(t0, min(t0 + per_tx, payloads))
            bb = [modem.rung_burst(data[i], rung, rv=rv, follows=min(3, len(group) - 1 - j))
                  for j, i in enumerate(group)]
            lengths = [len(b) for b in bb]
            au = modem.audio(np.concatenate(bb), LEVEL)
            start = pos
            for j, i in enumerate(group):
                s = start + sum(lengths[:j]) * DECIM
                sent.append((i, c, s, s + lengths[j] * DECIM))
            pieces += [au, gap]
            pos += len(au) + len(gap)
    audio = np.concatenate(pieces)
    active = np.concatenate([audio[s:e] for _, _, s, e in sent])
    frame_ms = float(np.mean(active.astype(np.float64) ** 2))
    t_run = time.time()
    y = through(audio, profile, seed, noise_power(profile, snr, ref, frame_ms))
    rx = AudioToBaseband(WIDE_2300)
    bb_all = modem.detector.condition(rx.process(y))
    # where each frame lands in the baseband: found once on the whole stream, by the offset
    # that best fits every sync the detector reports
    syncs_all = modem.detector.detect(bb_all, max_frames=len(sent) + 16)
    starts = np.array(sorted(q.start for q in syncs_all))
    want_all = np.array([s // DECIM for _, _, s, _ in sent])
    offset = 0
    if len(starts):
        cands = [st - w for st in starts[:8] for w in want_all[:8] if abs(st - w) < 2000]
        cands = cands or [0]
        offset = min(cands, key=lambda o: np.sum(np.min(np.abs(starts[:, None] - (want_all + o)[None, :]), axis=0) > 40))
    buffers: dict[int, np.ndarray | None] = {}
    whole_at: dict[int, int] = {}
    named_right = named = 0
    for i, c, s, e in sent:
        if i in whole_at:
            continue
        lo = max(0, s // DECIM + offset - 400)
        hi = e // DECIM + offset + 400
        seg = bb_all[lo:hi]
        syncs = modem.detector.detect(seg, max_frames=3)
        if not syncs:
            continue
        want = s // DECIM + offset - lo
        sync = min(syncs, key=lambda q: abs(q.start - want))
        if abs(sync.start - want) > 40:
            continue
        try:
            frame = modem.rx.receive(seg, sync)
            payload, buf = modem.decode_frame(frame, buffers.get(i))
        except (ValueError, IndexError):
            continue
        named += 1
        named_right += int(modem.air.rung_of(frame.mode) == rung
                           and frame.rv == RV_SEQUENCE[c % len(RV_SEQUENCE)])
        if keep_llr is not None:
            own = buf if buffers.get(i) is None else modem.decode_frame(frame, None)[1]
            keep_llr[f"llr{i}_{c}"] = np.asarray(own)
            keep_llr[f"sym{i}_{c}"] = np.asarray(frame.symbols)
            keep_llr[f"nv{i}_{c}"] = np.asarray(frame.noise_var)
        buffers[i] = buf
        if payload is not None and payload[:n] == data[i]:
            whole_at[i] = c
    decoded = [sum(1 for c in whole_at.values() if c <= k) for k in range(copies)]
    return {"rung": rung, "profile": profile, "snr": snr, "ref": ref, "arm": arm,
            "payloads": payloads, "per_tx": per_tx, "copies": copies, "gap_s": gap_s,
            "seed": seed, "bytes": n, "decoded": decoded, "named": named,
            "named_right": named_right, "seconds": round(time.time() - t_run, 1)}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--rung", type=int, required=True)
    ap.add_argument("--profile", required=True)
    ap.add_argument("--snr", type=float, required=True)
    ap.add_argument("--payloads", type=int, default=20)
    ap.add_argument("--per-tx", type=int, default=4)
    ap.add_argument("--copies", type=int, default=1)
    ap.add_argument("--ref", default="ofdm", choices=("ofdm", "tone"))
    ap.add_argument("--gap", type=float, default=4.0)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--arm", default="w0")
    ap.add_argument("--llr")
    a = ap.parse_args()
    keep = {} if a.llr else None
    print(json.dumps(run(a.rung, a.profile, a.snr, a.payloads, a.per_tx, a.copies, a.ref,
                         a.gap, a.seed, a.arm, keep)))
    if keep is not None:
        np.savez_compressed(a.llr, **keep)


if __name__ == "__main__":
    main()
