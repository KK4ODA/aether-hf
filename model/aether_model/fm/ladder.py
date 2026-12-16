"""Stage 1's level ladder on the air: the training signal it is made of and what the far
station measures in each step (ADR-0117 §2.2, §8).

The ladder is :data:`~aether_model.fm.level.STEPS` steps of
:data:`~aether_model.fm.level.STEP_S` each, 3 dB apart, ahead of a call try's frame and an
acceptance's. Each step is a piece of one training signal: 16-QAM on the waveform's own carrier
and symbol rate, root-raised-cosine shaped, so it has the data's spectrum and peaks (a tone would
mislead the radio's limiter). Both stations make the same samples from :data:`SEED`, so the far
station knows exactly what was sent and measures each step's SNDR as the share of the received
power a short linear filter of the sent signal explains (:func:`measure`).

This is Aether FM Bench's level test (``app/fm-bench/src-tauri/src/level/``), which was tried on
the air in Phase A, taken into the model; ``core/aether-phy-fm/src/ladder.rs`` is its port.
"""

from __future__ import annotations

import math
from dataclasses import dataclass

import numpy as np
from numpy.typing import NDArray

from aether_model.fm import level as lv
from aether_model.fm.channel import FS

FloatArray = NDArray[np.float64]

RATE = 2000.0
"""Symbols a second: the waveform's."""
CENTRE = 1650.0
"""The carrier, hertz: the waveform's."""
BAND = (450.0, 2850.0)
"""The band the measurement keeps, hertz."""
ALPHA = 0.2
SPAN = 8
"""Symbols the pulse spans on each side of its centre."""
SEED = 0x4145_5448_4552_4C44
"""The ladder's training seed: every FM station sends the same samples."""

TAPS = 160
"""The fitted filter's length: 3.3 ms, longer than the in-band ring of a 300 Hz high-pass and a
750 µs de-emphasis."""
LEAD_TAPS = 48
"""Where in the filter the signal's own delay sits: taps before it take up a filter that
leads."""
RIDGE = 1e-6
"""The ridge on the fit's diagonal, as a share of its mean."""
TRIM_S = 0.01
"""Left out at each end of a step: the level changes there, and the filters ring."""
BANDPASS_TAPS = 255
CLIP = 0.98

STEP_SAMPLES = round(lv.STEP_S * FS)
LADDER_SAMPLES = lv.STEPS * STEP_SAMPLES

MASK64 = (1 << 64) - 1


class SplitMix64:
    """The generator both ends reproduce exactly."""

    def __init__(self, seed: int) -> None:
        self.state = seed & MASK64

    def next(self) -> int:
        self.state = (self.state + 0x9E3779B97F4A7C15) & MASK64
        z = self.state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK64
        return z ^ (z >> 31)


def rrc(sps: int) -> FloatArray:
    """The root-raised-cosine pulse at ``sps`` samples a symbol, unit energy."""
    n = 2 * SPAN * sps + 1
    t = (np.arange(n) - SPAN * sps) / sps
    out = np.empty(n)
    for i, ti in enumerate(t):
        if abs(ti) < 1e-12:
            out[i] = 1.0 - ALPHA + 4.0 * ALPHA / math.pi
        elif abs(abs(4.0 * ALPHA * ti) - 1.0) < 1e-9:
            a = math.pi / (4.0 * ALPHA)
            out[i] = (
                ALPHA
                / math.sqrt(2.0)
                * ((1.0 + 2.0 / math.pi) * math.sin(a) + (1.0 - 2.0 / math.pi) * math.cos(a))
            )
        else:
            pt = math.pi * ti
            out[i] = (
                math.sin(pt * (1.0 - ALPHA)) + 4.0 * ALPHA * ti * math.cos(pt * (1.0 + ALPHA))
            ) / (pt * (1.0 - (4.0 * ALPHA * ti) ** 2))
    return np.asarray(out / math.sqrt(float(np.sum(out * out))), dtype=np.float64)


_LEVELS = (-3.0, -1.0, 3.0, 1.0)
"""Gray order by two bits: 00 −3, 01 −1, 11 +1, 10 +3."""


def training(seed: int, samples: int) -> FloatArray:
    """``samples`` of the training signal for ``seed``, at unit RMS."""
    sps = round(FS / RATE)
    pulse = rrc(sps)
    lead = SPAN * sps
    total = samples + 2 * lead
    symbols = total // sps + 1
    rng = SplitMix64(seed)
    i_sym = np.empty(symbols)
    q_sym = np.empty(symbols)
    for k in range(symbols):
        d = rng.next()
        i_sym[k] = _LEVELS[d & 3]
        q_sym[k] = _LEVELS[(d >> 2) & 3]
    length = total + len(pulse)
    i_line = np.zeros(length)
    q_line = np.zeros(length)
    up_i = np.zeros(symbols * sps)
    up_q = np.zeros(symbols * sps)
    up_i[::sps] = i_sym
    up_q[::sps] = q_sym
    ci = np.convolve(up_i, pulse)[:length]
    cq = np.convolve(up_q, pulse)[:length]
    i_line[: len(ci)] = ci
    q_line[: len(cq)] = cq
    n = np.arange(samples)
    phase = 2.0 * math.pi * CENTRE / FS * n
    x = i_line[n + 2 * lead] * np.cos(phase) - q_line[n + 2 * lead] * np.sin(phase)
    rms = math.sqrt(float(np.mean(x * x))) if samples else 1.0
    return np.asarray(x / max(rms, 1e-12), dtype=np.float64)


def steps() -> list[tuple[int, int]]:
    """Each step's samples in the ladder."""
    return [(k * STEP_SAMPLES, (k + 1) * STEP_SAMPLES) for k in range(lv.STEPS)]


def ladder_audio(offsets_db: list[float], rms: float = 1.0, seed: int = SEED) -> FloatArray:
    """The ladder's audio: each step the training signal at ``rms`` moved by its offset."""
    if len(offsets_db) != lv.STEPS:
        raise ValueError(f"{lv.STEPS} steps")
    x = training(seed, LADDER_SAMPLES) * rms
    for (a, b), o in zip(steps(), offsets_db, strict=True):
        x[a:b] *= 10.0 ** (o / 20.0)
    return x


def bandpass(band: tuple[float, float], n: int) -> FloatArray:
    """A linear-phase band-pass, Blackman-windowed, ``n`` taps (odd)."""
    m = n - 1
    lo, hi = band[0] / FS, band[1] / FS
    k = np.arange(n) - m / 2
    ideal = np.empty(n)
    for i, ki in enumerate(k):
        if ki == 0:
            ideal[i] = 2.0 * (hi - lo)
        else:
            ideal[i] = (math.sin(2 * math.pi * hi * ki) - math.sin(2 * math.pi * lo * ki)) / (
                math.pi * ki
            )
    x = 2 * math.pi * np.arange(n) / m
    return np.asarray(ideal * (0.42 - 0.5 * np.cos(x) + 0.08 * np.cos(2 * x)), dtype=np.float64)


def filt(x: FloatArray, h: FloatArray) -> FloatArray:
    """``x`` through ``h``, output ``n`` aligned with input ``n``; zeros beyond the ends."""
    half = len(h) // 2
    return np.asarray(np.convolve(x, h)[half : half + len(x)], dtype=np.float64)


def fitted_sndr(y: FloatArray, x: FloatArray) -> float:
    """SNDR of ``y`` against ``x``; ``x`` is :data:`TAPS` − 1 samples longer, and
    ``x[n + TAPS − 1 − k]`` is the tap ``k`` sample for ``y[n]``."""
    m = len(y)
    cols = np.lib.stride_tricks.sliding_window_view(x, TAPS)[:m, ::-1]
    a = cols.T @ cols
    a[np.diag_indices(TAPS)] += RIDGE * float(np.trace(a)) / TAPS
    b = cols.T @ y
    try:
        h = np.linalg.solve(a, b)
    except np.linalg.LinAlgError:
        return math.nan
    fit = cols @ h
    signal = float(np.sum(fit * fit))
    error = float(np.sum((y - fit) ** 2)) * m / max(m - TAPS, 1)
    return 10.0 * math.log10(signal / max(error, 1e-30))


@dataclass(frozen=True)
class Reading:
    """A step as the far station measured it."""

    sndr_db: float
    level_db: float
    """The level the step arrived at in the band, dB (power, full scale 1)."""
    clipped: bool


def measure(
    rx: FloatArray,
    start: int,
    reference: FloatArray,
    spans: list[tuple[int, int]],
    band: tuple[float, float] = BAND,
) -> list[Reading]:
    """Measure each span of ``reference`` (its sample ranges) as it arrived at ``start`` in
    ``rx``."""
    h = bandpass(band, BANDPASS_TAPS)
    trim = int(TRIM_S * FS)
    out = []
    for a0, b0 in spans:
        a, b = a0 + trim, b0 - trim
        if b <= a + TAPS * 4 or start + b > len(rx) or a < TAPS:
            out.append(Reading(math.nan, math.nan, False))
            continue
        raw = rx[start + a : start + b]
        clipped = bool(np.any(np.abs(raw) >= CLIP))
        margin = len(h)
        lo = max(start + a - margin, 0)
        hi = min(start + b + margin, len(rx))
        y = filt(np.asarray(rx[lo:hi], dtype=np.float64), h)[start + a - lo : start + b - lo]
        x_lo = max(a + LEAD_TAPS + 1 - (TAPS + margin), 0)
        x_hi = min(b + LEAD_TAPS + margin, len(reference))
        xb = filt(np.asarray(reference[x_lo:x_hi], dtype=np.float64), h)
        first = a + LEAD_TAPS + 1 - TAPS - x_lo
        x = xb[first : first + len(y) + TAPS - 1]
        level = float(np.mean(y * y))
        out.append(Reading(fitted_sndr(y, x), 10.0 * math.log10(max(level, 1e-20)), clipped))
    return out


def locate(x: FloatArray, template: FloatArray, lo: int, hi: int) -> tuple[int, float] | None:
    """Where ``template`` starts in ``x``, searched from ``lo`` to ``hi``: the position and the
    normalised correlation there."""
    hi = min(hi, len(x) - len(template))
    if lo >= hi or len(template) == 0:
        return None
    et = float(np.sum(template * template))
    best = (lo, -math.inf)
    for at in range(lo, hi):
        seg = x[at : at + len(template)]
        s = float(np.dot(seg, template)) / max(math.sqrt(float(np.sum(seg * seg)) * et), 1e-12)
        if s > best[1]:
            best = (at, s)
    return best
