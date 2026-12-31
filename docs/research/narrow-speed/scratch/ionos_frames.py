# SPDX-License-Identifier: MIT OR Apache-2.0
"""Data frames of one rung through the IONOS firmware, decoded by the model, with HARQ copies.

    python -I ionos_frames.py --rung R --profile MPG|MPP|WGN --snr S --payloads N
        [--per-tx F] [--copies K] [--ref ofdm|tone] [--gap SECONDS] [--seed N]
        [--arm w0|w1|d8|d8x2|d12[:rate]] [--llr OUT.npz]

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
no entry. --arm w1 is the LONG receiver with the Wiener estimate (no change on the air); d8, d8x2 and d12
send the rung's modulation and code rate on that grid (arms.py), ":rate" keeping LONG's bytes at
a lower code rate.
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
from aether_model.phy.pipeline import MODE_RETRY_CONFIDENCE, Modem  # noqa: E402
from aether_model.waveform import NARROW_500, WIDE_2300  # noqa: E402

if "--dense500" in sys.argv:
    sys.argv.remove("--dense500")
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import narrow_dense  # noqa: E402, F401  (bench only: the dense layout on the 500 Hz air)

PARAMS = WIDE_2300
"""The air: --bw 500 sets NARROW_500 (the 500 Hz study, docs/research/narrow-speed)."""

HELPER = ROOT / "bench/arsfi/ionos-stream/target/release/ionos-stream"
CAL = json.loads((ROOT / "bench/arsfi/calibration.json").read_text())
LEVEL = 0.25
TONE_GAIN_DB = 5.5
RV_SEQUENCE = (0, 0, 2, 3)
BLOCK = 960
DELAY = 1920
FS_AUDIO = 48000
DECIM = 6
DEBUG = bool(__import__("os").environ.get("IONOS_FRAMES_DEBUG"))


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


MODEL_PROFILES = ("awgn", "good", "moderate", "poor", "nvis", "flutter", "low-moderate",
                  "low-disturbed", "high-moderate", "high-disturbed")
"""Lower-case profiles are the model's channel (aether_model.channel), not the firmware's."""


def arms_names() -> tuple[str, ...]:
    return ("d8", "d8x2", "d8x2c", "d12", "d12x2c", "c6x2c", "c8x2c", "c4m")


def run(rung: int, profile: str, snr: float, payloads: int, per_tx: int = 4, copies: int = 1,
        ref: str = "ofdm", gap_s: float = 4.0, seed: int = 1, arm: str = "w0",
        keep_llr: dict | None = None, genie: bool = False,
        long: bool = False, cfo: float = 0.0) -> dict:
    asked = rung
    if arm.split(":")[0] in tuple(arms_names()):
        import sys

        sys.path.insert(0, str(Path(__file__).resolve().parent))
        import arms

        grid, _, spend = arm.partition(":")
        arms.install(grid, spend or "bytes")
        if not long:
            rung = arms.twin(rung)
    modem = Modem(PARAMS)
    if arm == "w1":
        modem.rx.channel_estimator = "wiener"
    rng = np.random.default_rng(seed)
    n = modem.rung_payload_bytes(rung)
    data = [rng.integers(0, 256, n, dtype=np.uint8).tobytes() for _ in range(payloads)]
    gap = np.zeros(int(gap_s * FS_AUDIO), np.float32)
    frames_bb: list = []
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
                frames_bb.append(bb[j])
            pieces += [au, gap]
            pos += len(au) + len(gap)
    audio = np.concatenate(pieces)
    active = np.concatenate([audio[s:e] for _, _, s, e in sent])
    frame_ms = float(np.mean(active.astype(np.float64) ** 2))
    t_run = time.time()
    if profile in MODEL_PROFILES:
        # study 2b (§12): the model's own channel on the baseband, its S:N in 3 kHz against the
        # frames' mean power (no firmware, no audio stage)
        from aether_model.channel import ChannelConfig, HfChannel

        stream = np.zeros(len(audio) // DECIM + 8, np.complex128)
        for (i, c, s, e), piece in zip(sent, frames_bb, strict=True):
            stream[s // DECIM : s // DECIM + len(piece)] = piece
        power = float(np.mean(np.concatenate(frames_bb).__abs__() ** 2))
        ch = HfChannel(ChannelConfig(profile=profile, snr_db=snr, fs=PARAMS.fs_baseband,
                                     signal_power=power, cfo_hz=cfo, seed=seed))
        bb_all = modem.detector.condition(ch.process(stream))
    else:
        y = through(audio, profile, seed, noise_power(profile, snr, ref, frame_ms))
        rx = AudioToBaseband(PARAMS)
        bb_all = modem.detector.condition(rx.process(y))
    # where each frame lands in the baseband: found once on the whole stream, by the offset
    # that best fits every sync the detector reports
    syncs_all = modem.detector.detect(bb_all, max_frames=len(sent) + 16)
    starts = np.array(sorted(q.start for q in syncs_all))
    want_all = np.array([s // DECIM for _, _, s, _ in sent])
    offset = 0
    if len(starts):
        # every start against every frame sent near it; the offset that puts most of the sent
        # frames within 40 samples of a detection wins (a false detection, or a missed frame,
        # among the first few no longer decides it)
        diff = starts[:, None] - want_all[None, :]
        cands = np.unique(diff[np.abs(diff) < 2000]) if np.any(np.abs(diff) < 2000) else [0]
        offset = int(min(cands, key=lambda o: int(np.sum(
            np.min(np.abs(starts[:, None] - (want_all + o)[None, :]), axis=0) > 40))))
    buffers: dict[int, np.ndarray | None] = {}
    whole_at: dict[int, int] = {}
    named_right = named = 0
    readings = []  # study 2c: [copy, payload, Doppler pick Hz, delay window ms] a frame read
    reads = None
    if arm.split(":")[0] in tuple(arms_names()):
        reads = arms.READINGS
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
        rv_sent = RV_SEQUENCE[c % len(RV_SEQUENCE)]
        try:
            truth = modem.rx.pre.chip_index(modem.air.ladder[rung].mode.index, rv_sent)
            frame = modem.rx.receive(seg, sync, hypothesis=truth if genie else None)
            try:
                payload, buf = modem.decode_frame(frame, buffers.get(i))
            except (ValueError, IndexError):
                payload, buf = None, None
            if payload is None and not genie and frame.mode_confidence < MODE_RETRY_CONFIDENCE:
                # the receiver's own retry of the runner-up (mode, rv), as decode_sync does
                alt = modem.rx.receive(seg, sync, hypothesis=frame.chip_runner_up)
                try:
                    p2, b2 = modem.decode_frame(alt, buffers.get(i))
                except (ValueError, IndexError):
                    p2, b2 = None, None
                if p2 is not None:
                    frame, payload, buf = alt, p2, b2
            if buf is None:
                continue
        except (ValueError, IndexError) as err:
            if DEBUG:
                print(f"frame {i} copy {c}: {err!r}", file=sys.stderr)
            continue
        named += 1
        if reads:
            readings.append([c, i, reads[-1][0], round(reads[-1][1] * 1000, 2)])
        named_right += int(modem.air.rung_of(frame.mode) == rung
                           and frame.rv == rv_sent)
        if keep_llr is not None:
            own = buf if buffers.get(i) is None else modem.decode_frame(frame, None)[1]
            keep_llr[f"llr{i}_{c}"] = np.asarray(own)
            keep_llr[f"sym{i}_{c}"] = np.asarray(frame.symbols)
            keep_llr[f"nv{i}_{c}"] = np.asarray(frame.noise_var)
        buffers[i] = buf
        if payload is not None and payload[:n] == data[i]:
            whole_at[i] = c
    decoded = [sum(1 for c in whole_at.values() if c <= k) for k in range(copies)]
    return {"rung": asked, "sent_rung": rung, "profile": profile, "snr": snr, "ref": ref, "arm": arm, "genie": genie, "long": long,
            "payloads": payloads, "per_tx": per_tx, "copies": copies, "gap_s": gap_s,
            "seed": seed, "cfo": cfo, "bytes": n, "decoded": decoded, "named": named,
            "named_right": named_right, "readings": readings, "seconds": round(time.time() - t_run, 1)}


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
    ap.add_argument("--long", action="store_true",
                    help="with a d arm: send today's LONG rung to the arm's receiver")
    ap.add_argument("--genie", action="store_true",
                    help="tell the receiver the mode and RV (to explain a loss, never to decide)")
    ap.add_argument("--cfo", type=float, default=0.0,
                    help="with a model profile: the carrier offset, Hz")
    ap.add_argument("--bw", type=int, default=2300, choices=(500, 2300))
    a = ap.parse_args()
    global PARAMS
    PARAMS = NARROW_500 if a.bw == 500 else WIDE_2300
    keep = {} if a.llr else None
    print(json.dumps(run(a.rung, a.profile, a.snr, a.payloads, a.per_tx, a.copies, a.ref,
                         a.gap, a.seed, a.arm, keep, a.genie, a.long, a.cfo)))
    if keep is not None:
        np.savez_compressed(a.llr, **keep)


if __name__ == "__main__":
    main()
