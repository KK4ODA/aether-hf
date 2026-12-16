"""Aether FM's preamble detector (ADR-0116 §4.4, §8: the detection rule owed to step 10.4).

The SC-FDE preamble is a 32-symbol cyclic prefix, a 64-symbol Chu sequence twice, and a unique
word. The detector correlates the receiver's baseband (``sps`` samples a symbol, the matched
filter applied) against the two sync periods at symbol spacing, and normalises by the energy it
read there:

    ρ²(d) = |Σₖ z[d + k·sps]·conj(s[k])|² / (128 · Σₖ |z[d + k·sps]|²),  k = 0 … 127

ρ² is 1 for a clean preamble, about SNR/(1 + SNR) for a noisy one, and on noise alone an
exponential variable of mean 1/128. A candidate is a sample whose ρ² reaches :data:`THRESHOLD`
and is the largest within :data:`HOLD_SYMBOLS` either side; half a preamble away the correlation
of one sync period against the other reads a quarter of the peak, and the hold keeps it from
being a second candidate. A streaming detector decides a sample once the input is
``HOLD_SYMBOLS`` past it, so the decision is the offline one.

The position is refined by a parabola through the peak and its neighbours and given as the
audio sample where the transmission's audio began, which is what :meth:`ScFde.receive` takes.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np
from numpy.typing import NDArray
from scipy import signal

from aether_model.fm.waveform import ScFde, _peak

FloatArray = NDArray[np.float64]
ComplexArray = NDArray[np.complex128]

THRESHOLD = 0.25
"""ρ² a candidate needs. Noise alone exceeds it with probability e^(−32) a test."""
HOLD_SYMBOLS = 128
"""A candidate is the largest ρ² this many symbols either side (the two sync periods)."""
QUIET = 1e-9
"""The least mean power a sample of the baseband counts with (−90 dB under full scale). A
radio or a sound card that gives exact zeros (a closed squelch, a muted input) leaves ρ² the
ratio of two rounding errors, which can read 1; the floor reads such audio as ρ² near 0."""


@dataclass(frozen=True)
class Detection:
    """A preamble found: where its audio began (in audio samples, fractional) and its ρ²."""

    start: float
    rho2: float


def correlation(sc: ScFde, z: ComplexArray) -> FloatArray:
    """ρ² at every baseband sample whose two sync periods lie inside ``z``."""
    p = sc.p
    n = 2 * p.sync
    span = (n - 1) * sc.sps + 1
    if len(z) < span:
        return np.zeros(0)
    ref = np.zeros(span, dtype=np.complex128)
    ref[:: sc.sps] = np.concatenate([sc.sync, sc.sync])
    c = signal.correlate(z, ref, mode="valid", method="fft")
    comb = np.zeros(span)
    comb[:: sc.sps] = 1.0
    e = signal.correlate(np.abs(z) ** 2, comb, mode="valid", method="fft")
    rho2 = np.abs(c) ** 2 / (n * np.maximum(e, n * QUIET))
    return np.asarray(np.clip(rho2, 0.0, 1.0), dtype=np.float64)


def candidates(rho2: FloatArray, sps: int, threshold: float = THRESHOLD) -> list[int]:
    """Samples whose ρ² reaches ``threshold`` and is the largest within the hold either side
    (the first of equal values)."""
    hold = HOLD_SYMBOLS * sps
    out = []
    for at in np.flatnonzero(rho2 >= threshold):
        i = int(at)
        lo = max(0, i - hold)
        hi = min(len(rho2), i + hold + 1)
        window = rho2[lo:hi]
        if rho2[i] >= window.max() and int(np.argmax(window)) + lo == i:
            out.append(i)
    return out


def detect(sc: ScFde, audio: FloatArray, threshold: float = THRESHOLD) -> list[Detection]:
    """Every preamble in ``audio``, offline."""
    z = sc._baseband(np.asarray(audio, dtype=np.float64))
    rho2 = correlation(sc, z)
    delay = len(sc.taps) - 1
    out = []
    for i in candidates(rho2, sc.sps, threshold):
        lo, hi = max(0, i - 1), min(len(rho2), i + 2)
        at = lo + _peak(rho2[lo:hi])
        start = (at - delay - sc.p.guard * sc.sps) * sc.decimation
        out.append(Detection(float(start), float(rho2[i])))
    return out
