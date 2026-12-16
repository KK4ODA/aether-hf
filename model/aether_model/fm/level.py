"""The far station calibrates the level (ADR-0117, the FM proposal's FM-5).

Stage 1 is a ladder of :data:`STEPS` training segments 3 dB apart in the call and in the
acceptance: :func:`ladder_levels` places them and :func:`judge_ladder` reads what the far
station measured into a level and, where the received level shows one, a fault to name.
Stage 2 is a two-level probe on the data: :class:`LevelLoop` gives each data frame its level by
parity and moves the level by the Δ the far station reports.

Levels are the modem's drive, the audio's RMS in dB against full scale (``fm_bench``'s
convention). Nothing here moves the operating system's volume or the radio's menus (§2.1).
"""

from __future__ import annotations

import math
from dataclasses import dataclass, field
from enum import Enum

import numpy as np

STEPS = 11
STEP_DB = 3.0
STEP_S = 0.25
"""A ladder step's length (§8: a 120 ms step's reading moved several decibels with one block's
fade)."""
LADDER_S = STEPS * STEP_S
"""The ladder's air: 2.75 s before the call try's frame and the acceptance's."""
BACK_OFF_DB = 1.0
KNEE_DB = 1.0
"""The AGC test reads only steps more than this under the best."""
UNREAD_DB = 0.0
"""SNDR under which a step is noise to the far station: below the lowest rung's reach, its
reading scatters by several decibels and says nothing of the curve's shape."""
AGC_GAIN = 0.25
"""Below the best step, the received level should rise as the signal over the noise does:
``10·log10(1 + SNDR)`` on the steps the far station reads. A level that follows less than this
share of that rise is held by an AGC at the receiver. On the recorded radios it follows
0.4-1.0 of it, the least where the receiver's own noise floor is high (the FTM-6000)."""
AGC_SPREAD_DB = 3.0
"""The expected rise those steps must span before the share is read at all."""
COMPRESSED_STEPS = 4
COMPRESSED_KNEE_DB = 2.0
LEVELLED_SLOPE = 0.2
"""Across at least :data:`COMPRESSED_STEPS` steps within :data:`COMPRESSED_KNEE_DB` of the
best SNDR (wider than the knee: a fading path scatters each step's reading by a decibel or
more), a received level rising less than this many dB a dB is levelled at the sender (a
compressor): the drive grew 9 dB or more and the deviation did not. The IC-9700's compressor
lets 0.06-0.09 through. A deviation limiter past the best is no fault: the SNDR falls there, so
few steps are within the knee, and the level still rises 0.33-0.5 dB a dB over them."""
CLIP_PEAK = 0.99
CLIP_SHARE = 1e-3
"""A step with this share of its samples at :data:`CLIP_PEAK` of full scale or more is the
receiver's own ADC clipping. A lone peak is not: FM clicks in a fade reach full scale."""

RETRY_UP_DB = 9.0
"""A call's second try goes this much louder than its first, under the ceiling, and so does
the acceptance that answers a try heard again: a station that starts 12-15 dB under its best
on a weak path is not heard at all, and a ladder it is not heard on calibrates nothing."""

PROBE_DB = 1.5
"""Stage 2's frames go this far either side of the level, by parity."""
DELTA_STEP_DB = 0.25
#: The data frames one step of Stage 2's rate limits stands for (ADR-0151 §2.6). A Δ measured over
#: a room of 22 frames is a steadier reading than one over six, and an exchange of 22 frames takes
#: three times as long: the limits scale with the room, so the level climbs as fast in time.
FRAMES_A_STEP = 6
DELTA_BITS = 6


class Fault(Enum):
    NONE = "none"
    COMPRESSED = "compressed at the sender"
    AGC = "an AGC at the receiver"
    CLIPPING = "receive clipping"


def ladder_levels(centre: float, ceiling: float, step: float = STEP_DB) -> list[float]:
    """``STEPS`` levels ``step`` apart around ``centre``, the whole ladder moved down so its top
    step is no higher than the ceiling."""
    offsets = (np.arange(STEPS) - (STEPS - 1) / 2) * step
    top = centre + offsets[-1]
    shift = min(0.0, ceiling - top)
    return [float(centre + o + shift) for o in offsets]


@dataclass(frozen=True)
class Judgement:
    level: float
    """Where the far station puts the sender's level."""
    sndr_db: float
    """The SNDR the ladder measured there (the parabola's peak through the best step)."""
    fault: Fault = Fault.NONE


def judge_ladder(
    levels: list[float],
    sndr: list[float],
    heard_db: list[float] | None = None,
    heard_clip: list[float] | None = None,
) -> Judgement:
    """Stage 1's decision from the steps' SNDR (§2.2): the parabola's vertex through the best
    step and its neighbours, :data:`BACK_OFF_DB` under, and the fault the received level names.

    The curve classes §2.2 first named (peaked, rising, falling, flat, irregular) are gone:
    with eleven steps a level 15 dB off still lands on the ladder, and taking them out failed
    no criterion (C8, ``06-calibration.md``)."""
    lv = np.asarray(levels, dtype=np.float64)
    s = np.asarray(sndr, dtype=np.float64)
    s = np.where(np.isfinite(s), s, -30.0)
    i = int(np.argmax(s))
    step = float(np.mean(np.diff(lv))) if len(lv) > 1 else STEP_DB
    fault = Fault.NONE
    if heard_clip is not None and max(heard_clip) >= CLIP_SHARE:
        fault = Fault.CLIPPING
    elif heard_db is not None:
        fault = _levelled(lv, s, np.asarray(heard_db, dtype=np.float64), i)
    level, peak = float(lv[i]), float(s[i])
    if 0 < i < len(s) - 1:
        a, b, c = s[i - 1], s[i], s[i + 1]
        den = a - 2 * b + c
        if den < 0:
            x = max(-0.5, min(0.5, 0.5 * (a - c) / den))
            level, peak = float(lv[i] + x * step), float(b - 0.25 * (a - c) * x)
    return Judgement(level - BACK_OFF_DB, peak, fault)


def _levelled(lv: np.ndarray, s: np.ndarray, h: np.ndarray, best: int) -> Fault:
    """The fault the received level names: a compressor holds it flat where the SNDR is at its
    best, an AGC holds it flat where the SNDR still rises."""
    # against the second best step: one step's lucky reading in a fade does not narrow it
    top = (s >= np.sort(s)[-2] - COMPRESSED_KNEE_DB) & np.isfinite(h)
    levelled = top.sum() >= COMPRESSED_STEPS
    if levelled and float(np.polyfit(lv[top], h[top], 1)[0]) < LEVELLED_SLOPE:
        return Fault.COMPRESSED
    rising = (np.arange(len(s)) < best) & (s < s.max() - KNEE_DB) & (s > UNREAD_DB)
    rising &= np.isfinite(h)
    if rising.sum() >= 3:
        expect = 10 * np.log10(1 + 10 ** (s[rising] / 10))
        if float(np.ptp(expect)) >= AGC_SPREAD_DB:
            gain = float(np.polyfit(expect, h[rising], 1)[0])
            if gain < AGC_GAIN:
                return Fault.AGC
    return Fault.NONE


def quantise_delta(delta: float) -> float:
    """Δ as the answer carries it: 0.25 dB steps in six signed bits."""
    top = (2 ** (DELTA_BITS - 1) - 1) * DELTA_STEP_DB
    return float(max(-top - DELTA_STEP_DB, min(top, round(delta / DELTA_STEP_DB) * DELTA_STEP_DB)))


@dataclass
class LevelLoop:
    """Stage 2's control law (§2.3): d ← d + μΔ with a deadband, rate limits, a window round
    the calibrated level and the ceiling. The ceiling binds every frame, so the level stays
    :data:`PROBE_DB` under it."""

    level: float
    calibrated: float
    ceiling: float
    mu: float = 0.5
    deadband: float = 0.5
    up: float = 0.5
    down: float = 1.0
    window: float = 6.0
    history: list[float] = field(default_factory=list)

    def __post_init__(self) -> None:
        self.level = self._bound(self.level)

    def _bound(self, d: float) -> float:
        d = max(self.calibrated - self.window, min(self.calibrated + self.window, d))
        return min(d, self.ceiling - PROBE_DB)

    def frame_level(self, index: int) -> float:
        """Frame ``index`` of a transmission: odd frames high, even frames low."""
        return self.level + (PROBE_DB if index % 2 else -PROBE_DB)

    def update(
        self, delta: float | None, frozen: bool = False, frames: int = FRAMES_A_STEP
    ) -> float:
        """The level after an answer reporting ``delta`` (None: no report), measured over
        ``frames`` data frames: the rate limits are per :data:`FRAMES_A_STEP` of them."""
        self.history.append(self.level)
        if delta is None or frozen:
            return self.level
        if abs(delta) <= self.deadband:
            return self.level
        n = max(1, math.ceil(frames / FRAMES_A_STEP))
        step = max(-self.down * n, min(self.up * n, self.mu * delta))
        self.level = self._bound(self.level + step)
        return self.level


def measure_delta(high: list[float], low: list[float]) -> float | None:
    """The Δ a receiver reports: the mean SNDR of the decoded high frames less the low ones'
    (None when either group has none)."""
    if not high or not low:
        return None
    return quantise_delta(float(np.mean(high) - np.mean(low)))


def peak_offset_db(audio: np.ndarray, level: float = 1e-4) -> float:
    """The audio's peak at the given exceedance (its ``1 − level`` quantile of |x|) over its
    RMS, in dB: what sets a rung's level against the training sequence's."""
    a = np.abs(np.asarray(audio, dtype=np.float64))
    q = float(np.quantile(a, 1.0 - level))
    return 20 * math.log10(q / math.sqrt(float(np.mean(a * a))))
