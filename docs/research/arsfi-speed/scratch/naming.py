# SPDX-License-Identifier: MIT OR Apache-2.0
"""How sure the first pilot symbol names a dense frame (ADR-0164): the share of each frame's chip
energy the best dense sequence matches, for dense frames and for ordinary ones, by path.

    python naming.py CHANNEL SNR FRAMES
"""

import sys

import numpy as np

from aether_model.channel import make_channel
from aether_model.frame.modes import DENSE, LONG, MODES, DENSE_MODES
from aether_model.phy.dense import NAMED_SHARE, DenseReceiver
from aether_model.phy.pipeline import Modem

channel, snr, frames = sys.argv[1], float(sys.argv[2]), int(sys.argv[3])
modem = Modem(blank_impulses=True)
reader = DenseReceiver()
rows: dict[bool, list[float]] = {True: [], False: []}
wrong = 0
for i in range(frames):
    rng = np.random.default_rng([i, 7])
    for dense in (True, False):
        mode = DENSE_MODES[i % 6] if dense else MODES[i % 14]
        layout = DENSE if dense else LONG
        rv, follows = i // 6 % 4, i // 3 % 4
        payload = rng.bytes(modem.codec(mode, layout).payload_bytes)
        burst = modem.data_burst(payload, mode, rv, follows)
        y = make_channel(
            channel, snr_db=snr, fs=8000, seed=i, signal_power=1.0,
            cfo_hz=float(rng.uniform(-100, 100)),
        ).process(np.concatenate((np.zeros(1200), burst, np.zeros(1600))))
        # at the true start: what the chips say, not what the detector does
        at = 1200 + 2 * 248
        t = np.arange(248) / 8000
        best = 0.0
        for f in np.arange(-100, 101, 2.0):
            sym = reader.dem.carriers(y[at : at + 248] * np.exp(-2j * np.pi * f * t), 0)
            named, share = reader._read(sym, None)
            if share > best:
                best, held = share, named
        rows[dense].append(best)
        if dense and best >= NAMED_SHARE:
            want = reader.pre.chip_index(mode.index, rv) - 56
            wrong += held.index != want or held.follows != follows
d, o = np.array(rows[True]), np.array(rows[False])
print(
    f"{channel} {snr:+.0f} dB: dense share min {d.min():.2f} p1 {np.percentile(d, 1):.2f} "
    f"median {np.median(d):.2f}, missed {np.sum(d < NAMED_SHARE)}/{len(d)}, wrong {wrong}; "
    f"ordinary max {o.max():.2f}, false {np.sum(o >= NAMED_SHARE)}/{len(o)}"
)
