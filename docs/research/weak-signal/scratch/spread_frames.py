# SPDX-License-Identifier: MIT OR Apache-2.0
"""OFDM data frames with their codewords spread over a transmission, through the IONOS firmware.

    python -I spread_frames.py --rung R --profile MPG|MPP --snr S --groups G --per-tx N
        [--copies K] [--ref ofdm|tone] [--arm plain|spread|long] [--gap SECONDS] [--seed N]

Study 1 of the weak-signal studies (``docs/research/weak-signal/01-time-spreading.md``). A
transmission is N data frames of one rung back to back, as the link sends them; G transmissions
make a point, ``--gap`` seconds apart. The three arms carry the same N payloads a transmission:

* ``plain``: today's frames, one codeword each.
* ``spread``: the N codewords of the transmission, each as long as today's, their symbols dealt
  out across the N frames (symbol k of codeword c goes in frame (c + k) mod N), so every codeword
  sees every frame's fades.
* ``long``: one LDPC codeword carrying the N payloads at the rung's rate, its symbols dealt out
  across the N frames the same way (symbol k in frame k mod N).

Each transmission is sent again, at the link's RV sequence (0, 0, 2, 3), while any of its
codewords is undecoded, up to K copies, and the receiver combines each codeword's copies as the
engine does. A frame the detector misses is an erasure (zero LLRs for its symbols), which a spread
codeword survives in part. The frame's mode and RV are taken as sent (the header would carry
them); ``named_right`` reports how often the chips named them.

The channel and the noise are the shared tool's (``docs/research/weak-overhead/scratch/
ionos_frames.py``: one ionos-stream process a point, A2's noise for ``--ref ofdm``, equal peak for
``--ref tone``). Prints one JSON line: ``decoded[k]`` = codewords' payload bytes whole after k + 1
copies of their transmission, ``bytes`` = payload bytes sent once.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "model"))
sys.path.insert(0, str(ROOT / "docs/research/weak-overhead/scratch"))
from aether_model.fec.nr_ldpc import RateMatcher, nr_ldpc_code, select_lifting_size  # noqa: E402
from aether_model.frame.codec import coprime_stride  # noqa: E402
from aether_model.frame.modes import PAYLOAD_CRC, select_base_graph  # noqa: E402
from aether_model.phy.constellation import constellation  # noqa: E402
from aether_model.phy.passband import AudioToBaseband  # noqa: E402
from aether_model.phy.pipeline import Modem  # noqa: E402
from aether_model.phy.preamble import FrameHeader, FrameType  # noqa: E402
from aether_model.waveform import WIDE_2300  # noqa: E402
from ionos_frames import BLOCK, DECIM, FS_AUDIO, LEVEL, RV_SEQUENCE, noise_power, through  # noqa: E402,F401

ERASED_VAR = 1e6


class LongCodec:
    """One LDPC codeword over ``n`` frames' worth of symbols at a rung's rate: the frame codec's
    chain (CRC, NR LDPC, rate matching, the coprime bit interleaver, the mapping) at n times the
    length."""

    def __init__(self, frame_codec, n: int) -> None:
        self.n = n
        self.payload_bytes = frame_codec.payload_bytes * n
        self.info_bits = self.payload_bytes * 8 + PAYLOAD_CRC.width
        self.coded_bits = frame_codec.coded_bits * n
        rate = self.info_bits / self.coded_bits
        from fractions import Fraction

        bg = select_base_graph(self.payload_bytes * 8, Fraction(rate).limit_denominator(64))
        self.code = nr_ldpc_code(bg, select_lifting_size(bg, self.info_bits))
        self.constellation = frame_codec.constellation
        stride = coprime_stride(self.coded_bits)
        k = np.arange(self.coded_bits, dtype=np.int64)
        self._perm = (k * stride) % self.coded_bits

    def _matcher(self, rv: int) -> RateMatcher:
        return RateMatcher(self.code, self.info_bits, self.coded_bits, rv=rv)

    def encode(self, payload: bytes, rv: int) -> np.ndarray:
        bits = np.unpackbits(np.frombuffer(payload, dtype=np.uint8))
        info = np.zeros(self.code.k, dtype=np.uint8)
        info[: self.info_bits] = PAYLOAD_CRC.attach(bits)
        e = self._matcher(rv).match(self.code.encode(info))
        out = np.empty_like(e)
        out[self._perm] = e
        return self.constellation.map(out)

    def decode(self, y, nv, rv: int, buffer=None):
        llr = self.constellation.llr(np.asarray(y, np.complex128), nv)[self._perm]
        full = self._matcher(rv).recover(llr, buffer=buffer)
        hard, _, _ = self.code.decode(full, max_iter=25)
        part = hard[: self.info_bits]
        if not (PAYLOAD_CRC.check(part) and part.any()):
            return None, full
        return np.packbits(part[: self.info_bits - PAYLOAD_CRC.width]).tobytes(), full


def deal(words: list[np.ndarray], n: int) -> list[np.ndarray]:
    """``n`` codewords of L symbols into n frames: symbol k of word c in frame (c + k) mod n."""
    w = np.stack(words)
    k = np.arange(w.shape[1])
    return [w[(f - k) % n, k] for f in range(n)]


def gather(frames: list[np.ndarray], n: int) -> list[np.ndarray]:
    w = np.stack(frames)
    k = np.arange(w.shape[1])
    return [w[(c + k) % n, k] for c in range(n)]


def run(rung, profile, snr, groups, per_tx, copies, ref, arm, gap_s, seed):
    modem = Modem(WIDE_2300)
    r = modem.air.ladder[rung]
    assert r.mode is not None, "OFDM rungs only"
    mode = r.mode
    layout = modem.air.mode_layout(mode)
    codec = modem.codec(mode, layout)
    L = layout.qam_symbols
    n = per_tx
    lc = LongCodec(codec, n) if arm == "long" else None
    rng = np.random.default_rng(seed)
    nb = codec.payload_bytes
    words = n if arm != "long" else 1
    wb = nb if arm != "long" else lc.payload_bytes
    data = [[rng.integers(0, 256, wb, dtype=np.uint8).tobytes() for _ in range(words)]
            for _ in range(groups)]

    def frames_of(g: int, rv: int) -> list[np.ndarray]:
        if arm == "plain":
            return [codec.encode(p, rv) for p in data[g]]
        if arm == "spread":
            return deal([codec.encode(p, rv) for p in data[g]], n)
        s = lc.encode(data[g][0], rv)
        return [s[f::n] for f in range(n)]

    whole: dict[tuple[int, int], int] = {}
    buffers: dict[tuple[int, int], np.ndarray | None] = {}
    named = named_right = missed = frames_sent = 0
    t0 = time.time()
    gap = np.zeros(int(gap_s * FS_AUDIO), np.float32)
    for c in range(copies):
        rv = RV_SEQUENCE[c % len(RV_SEQUENCE)]
        live = [g for g in range(groups) if any((g, w) not in whole for w in range(words))]
        if not live:
            break
        pieces, sent, pos = [gap], [], len(gap)
        for g in live:
            # plain resends only its undecoded frames; a spread or long group goes whole
            idx = ([w for w in range(n) if (g, w) not in whole] if arm == "plain"
                   else list(range(n)))
            syms = frames_of(g, rv)
            bb = [modem.tx.baseband(FrameHeader(FrameType.DATA, mode.index, rv,
                                                min(3, len(idx) - 1 - j)), layout, syms[f])
                  for j, f in enumerate(idx)]
            frames_sent += len(bb)
            au = modem.audio(np.concatenate(bb), LEVEL)
            off = 0
            for f, b in zip(idx, bb):
                sent.append((g, f, pos + off * DECIM, pos + (off + len(b)) * DECIM))
                off += len(b)
            pieces += [au, gap]
            pos += len(au) + len(gap)
        audio = np.concatenate(pieces)
        active = np.concatenate([audio[s:e] for _, _, s, e in sent])
        frame_ms = float(np.mean(active.astype(np.float64) ** 2))
        y = through(audio, profile, seed * 101 + c, noise_power(profile, snr, ref, frame_ms))
        bb_all = modem.detector.condition(AudioToBaseband(WIDE_2300).process(y))
        # the stream's delay, fitted once to every sync found (as ionos_frames.py does)
        found = np.array(sorted(q.start for q in modem.detector.detect(
            bb_all, max_frames=len(sent) + 16)))
        want_all = np.array([s // DECIM for _, _, s, _ in sent])
        offset = 0
        if len(found):
            cands = [a - w for a in found[:8] for w in want_all[:8] if abs(a - w) < 2000] or [0]
            offset = min(cands, key=lambda o: np.sum(np.min(
                np.abs(found[:, None] - (want_all + o)[None, :]), axis=0) > 40))
        got: dict[tuple[int, int], tuple[np.ndarray, np.ndarray]] = {}
        for g, f, s, e in sent:
            lo = max(0, s // DECIM + offset - 400)
            seg = bb_all[lo : e // DECIM + offset + 400]
            syncs = modem.detector.detect(seg, max_frames=3)
            want = s // DECIM + offset - lo
            sync = min(syncs, key=lambda q: abs(q.start - want)) if syncs else None
            if sync is None or abs(sync.start - want) > 40:
                missed += 1
                continue
            try:
                fr = modem.rx.receive(seg, sync)
            except (ValueError, IndexError):
                missed += 1
                continue
            named += 1
            named_right += int(fr.mode == mode.index and fr.rv == rv)
            nv = np.broadcast_to(np.asarray(fr.noise_var, np.float64), (L,)).copy()
            got[(g, f)] = (np.asarray(fr.symbols), nv)
        for g in live:
            ys = [got.get((g, f), (np.zeros(L, complex), np.full(L, ERASED_VAR)))
                  for f in range(n)]
            sy, nvs = [y for y, _ in ys], [v for _, v in ys]
            if arm == "plain":
                parts = list(zip(sy, nvs))  # decoded words are skipped below
            elif arm == "spread":
                parts = list(zip(gather(sy, n), gather(nvs, n)))
            else:
                ylong = np.empty(L * n, complex)
                vlong = np.empty(L * n)
                for f in range(n):
                    ylong[f::n], vlong[f::n] = sy[f], nvs[f]
                parts = [(ylong, vlong)]
            for w, (yy, vv) in enumerate(parts):
                key = (g, w)
                if key in whole:
                    continue
                dec = lc.decode if arm == "long" else codec.decode
                payload, buf = dec(yy, vv, rv=rv, buffer=buffers.get(key))
                buffers[key] = buf
                if payload is not None and payload[:wb] == data[g][w]:
                    whole[key] = c
    decoded = [wb * sum(1 for v in whole.values() if v <= k) for k in range(copies)]
    return {"rung": rung, "profile": profile, "snr": snr, "ref": ref, "arm": arm,
            "groups": groups, "per_tx": n, "copies": copies, "gap_s": gap_s, "seed": seed,
            "bytes": groups * n * nb, "decoded": decoded, "named": named,
            "named_right": named_right, "missed": missed, "frames_sent": frames_sent,
            "frames_once": groups * n,
            "seconds": round(time.time() - t0, 1)}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--rung", type=int, required=True)
    ap.add_argument("--profile", required=True)
    ap.add_argument("--snr", type=float, required=True)
    ap.add_argument("--groups", type=int, default=10)
    ap.add_argument("--per-tx", type=int, default=4)
    ap.add_argument("--copies", type=int, default=4)
    ap.add_argument("--ref", default="ofdm", choices=("ofdm", "tone"))
    ap.add_argument("--arm", default="plain", choices=("plain", "spread", "long"))
    ap.add_argument("--gap", type=float, default=4.0)
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()
    print(json.dumps(run(a.rung, a.profile, a.snr, a.groups, a.per_tx, a.copies, a.ref, a.arm,
                         a.gap, a.seed)))


if __name__ == "__main__":
    main()
