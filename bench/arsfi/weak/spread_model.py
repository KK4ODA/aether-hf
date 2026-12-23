# SPDX-License-Identifier: MIT OR Apache-2.0
"""Prototype: tone100-153 codewords spread over a transmission's four frames (time diversity)."""

import sys

import numpy as np

sys.path.insert(0, "/home/user/aether-hf/model")
from aether_model.channel import make_channel
from aether_model.frame.modes import WIDE
from aether_model.phy import tone as T

kind = {k.name: k for k in WIDE.tone_data}[sys.argv[1] if len(sys.argv) > 1 else "tone100-153"]
codec = T.tone_codec(kind)
F = 4


def trial(channel, snr, rng):
    pays = [bytes(rng.integers(0, 256, kind.payload_bytes, dtype=np.uint8)) for _ in range(F)]
    D = np.stack([codec.encode(p, 0) for p in pays])  # (F, L)
    L = D.shape[1]
    k = np.arange(L)
    out = {}
    for mode in ("plain", "spread"):
        data = D if mode == "plain" else np.stack([D[(f + k) % F, k] for f in range(F)])
        frames = [
            T.modulate_frame(kind, *T.frame_symbols(kind, data[f], 0, F - 1 - f), T.TONE_GAIN_DB)
            for f in range(F)
        ]
        starts = np.cumsum([0] + [len(x) for x in frames[:-1]]) + 2000
        buf = np.concatenate([np.zeros(2000, complex), *frames, np.zeros(2000, complex)])
        ch = make_channel(
            channel,
            snr_db=float(snr),
            fs=kind.num.fs,
            seed=int(rng.integers(0, 2**31)),
            signal_power=1.0,
            cfo_hz=0.0,
        )
        y = ch.process(buf)
        llrs = [
            T.demodulate(y, kind, 0, int(starts[f]), 0.0, middle=F - 1 - f).llr.reshape(L, -1)
            for f in range(F)
        ]
        ok = 0
        for c in range(F):
            if mode == "plain":
                ll = llrs[c]
            else:
                ll = np.stack([llrs[(c - kk) % F][kk] for kk in range(L)])
            got, _ = codec.decode(ll.reshape(-1), 0)
            ok += got == pays[c]
        out[mode] = ok
    return out


channel = sys.argv[2]
snrs = [float(s) for s in sys.argv[3].split(",")]
n = int(sys.argv[4])
for snr in snrs:
    rng = np.random.default_rng(int(snr * 10) + 1000)
    tot = {"plain": 0, "spread": 0}
    for _ in range(n):
        r = trial(channel, snr, rng)
        for m in tot:
            tot[m] += r[m]
    print(
        f"{kind.name} {channel} {snr:+.1f}: plain {tot['plain']}/{n * F}  "
        f"spread {tot['spread']}/{n * F}",
        flush=True,
    )
