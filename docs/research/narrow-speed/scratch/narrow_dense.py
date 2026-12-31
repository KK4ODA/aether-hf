"""Bench-only: give the 500 Hz air the dense layout (ADR-0164) and its six modes, so the model
can send and receive them. Import before anything builds a Modem. Not a design: a screen."""
from __future__ import annotations

import dataclasses

from aether_model.frame import modes as M
from aether_model.waveform import Bandwidth, NARROW_500

NARROW_DENSE = M.FrameLayout("dense", data_symbols=32, waveform=NARROW_500, dense=True)
N0 = len(M.NARROW_MODES)
_SLOW = (
    (M.Modulation.QPSK, M._f(1, 2)), (M.Modulation.QPSK, M._f(2, 3)),
    (M.Modulation.PSK8, M._f(2, 3)), (M.Modulation.QAM16, M._f(1, 2)),
    (M.Modulation.QAM16, M._f(2, 3)),
)
"""Slower modes on the dense layout, rungs 21-25 here, for the weak points (screen 2)."""
NARROW_DENSE_MODES = tuple(
    M.Mode(N0 + i, mod, rate)
    for i, (mod, rate) in enumerate(
        [(m.modulation, m.code_rate) for m in M.DENSE_MODES] + list(_SLOW)
    )
)
NARROW_D = dataclasses.replace(M.NARROW, dense=NARROW_DENSE, dense_modes=NARROW_DENSE_MODES)
M.NARROW = NARROW_D
M.AIR_INTERFACES[Bandwidth.NARROW_500] = NARROW_D

# 500 Hz has too few chips a pilot symbol for 24 dense sequences at |rho| <= 0.45; the screen
# names frames by --genie, so the bound is lifted here (naming is a design question of its own).
from aether_model.phy import preamble as _P  # noqa: E402

_P.DENSE_CORRELATION_BOUND = 1.0
_P.MODE_INDICES = 32  # the slower dense modes go past the 20 a header names today
