"""The tone floor (P9-8, ADR-0013): a steady-envelope M-FSK frame family.

Below the ordinary tables an OFDM frame spends its energy on things a weak signal cannot
afford: a peak-to-average ratio of 5.6–5.9 dB that a peak-limited transmitter takes out of
the average power (``bench/baselines/peak_to_average.csv``), pilots and a cyclic prefix, and
channel estimates that fail before the code does. The tone floor sends **one tone at a
time** with a continuous phase, so its envelope is constant and it goes out at the OFDM
frames' *peak* amplitude (:data:`TONE_GAIN_DB` above their average power) — the transmitter
turns its whole peak power into average power — and it is detected **non-coherently**, from
the energy in each tone, so it needs no channel estimate at all. It is the classic
weak-signal design, taken from textbooks and public sources, not from any other modem:

* **Orthogonal M-FSK detected by energy** (Proakis & Salehi, *Digital Communications*,
  non-coherent orthogonal signalling): sixteen tones spaced at the symbol rate, each symbol
  carrying four Gray-labelled coded bits; a bit's soft decision is the log-sum of the tone
  metrics labelled 0 against those labelled 1.
* **Costas-array synchronisation** (J. P. Costas, *Proc. IEEE*, 1984): sync blocks whose
  tones have distinct time–frequency displacements, so a shifted copy of a block matches it
  in at most one symbol — timing and carrier offset are found together — and three blocks a
  frame (start, middle, end) survive a fade that swallows one. The same idea synchronises
  MIL-STD-188-141's link establishment and the published FT4/FT8 design; the patterns here
  are Aether's own (:data:`SYNC_PATTERNS`), and the pattern also names the frame's kind and
  redundancy version.
* **Aether's own code**: the CRC-24 and the TS 38.212 LDPC with its rate matching and
  redundancy versions, and the golden-ratio interleaver of :mod:`aether_model.frame.codec`,
  so a fade in time is spread over the whole codeword and a retransmission adds parity.

The family sits at the centre of the passband and inside 500 Hz, so the same frames serve
both air interfaces. What it costs is rate: tens of bits per second, the bottom of a table
rather than a replacement for it.

The **fast kinds** (P9-9, ADR-0014) fill the 2 300 Hz table's gap between the floor and the
OFDM modes with the same frame: its sync blocks, its length, its code — and two or four data
symbols a slot, at 50 or 100 Bd on tones 50 or 100 Hz apart, so the data spreads over 800 or
1 600 Hz and the same detector finds every kind, far below where any of them decodes.
"""

from __future__ import annotations

import math
from dataclasses import dataclass, replace
from functools import cached_property

import numpy as np
from numpy.typing import NDArray

from aether_model.frame.codec import gray_labels, tone_codec
from aether_model.frame.modes import (
    SYNC_SYMBOLS,
    TONE_CONTROL,
    TONE_DATA,
    TONE_FAST,
    TONE_NUMEROLOGY,
    ToneKind,
    ToneNumerology,
)
from aether_model.phy.noise import shaped_levels

ComplexArray = NDArray[np.complex128]
FloatArray = NDArray[np.float64]
IntArray = NDArray[np.int64]
BoolArray = NDArray[np.bool_]

TONE_GAIN_DB = 5.5
"""Power of a tone-floor frame above an OFDM frame's average, both at the same transmit
level: the tone goes out at the OFDM frames' peak amplitude. The OFDM PSK modes peak
5.6–5.9 dB above their average (QAM 7.4), so 5.5 dB keeps the tone at or under every OFDM
frame's peak — equal peak power, which is what an ALC-limited transmitter delivers.
Every SNR the tone floor reports is taken back to the OFDM reference by this much, so the
link layer compares the two families in one currency."""


# ── modulation ─────────────────────────────────────────────────────────


def modulate(
    tones: IntArray, num: ToneNumerology = TONE_NUMEROLOGY, gain_db: float = 0.0
) -> ComplexArray:
    """Continuous-phase FSK at one numerology (:func:`cpfsk`)."""
    t = np.asarray(tones, dtype=np.int64)
    return cpfsk(
        num.tone_hz(t),
        np.full(len(t), num.symbol_samples),
        np.full(len(t), num.ramp_samples),
        num.fs,
        edge=num.edge_samples,
        gain_db=gain_db,
    )


def cpfsk(
    hz: FloatArray,
    lengths: IntArray,
    ramps: IntArray,
    fs: float,
    *,
    edge: int,
    gain_db: float = 0.0,
) -> ComplexArray:
    """Continuous-phase FSK: symbol ``i`` holds ``hz[i]`` for ``lengths[i]`` samples, the
    frequency glides into it over ``ramps[i]`` samples on a raised cosine centred on its
    first sample, the phase accumulates, and only the frame's own fade in and out over
    ``edge`` samples touches the amplitude — a constant envelope, at ``gain_db`` above unit
    power."""
    hz = np.asarray(hz, dtype=np.float64)
    lengths = np.asarray(lengths, dtype=np.int64)
    starts = np.concatenate(([0], np.cumsum(lengths)[:-1]))
    freq = np.repeat(hz, lengths)
    for i in np.flatnonzero(np.diff(hz)) + 1:
        ramp = int(ramps[i])
        if ramp <= 0:
            continue
        shape = 0.5 - 0.5 * np.cos(np.pi * (np.arange(ramp) + 0.5) / ramp)
        start = int(starts[i]) - ramp // 2
        freq[start : start + ramp] = hz[i - 1] + (hz[i] - hz[i - 1]) * shape
    # the phase at the *start* of each sample, so the first sample has phase zero
    phase = (2.0 * np.pi / fs) * np.concatenate(([0.0], np.cumsum(freq[:-1])))
    x = np.exp(1j * phase) * 10.0 ** (gain_db / 20.0)
    if edge > 0:
        win = 0.5 - 0.5 * np.cos(np.pi * (np.arange(edge) + 0.5) / edge)
        x[:edge] *= win
        x[-edge:] *= win[::-1]
    return np.asarray(x, dtype=np.complex128)


def frame_symbols(
    kind: ToneKind, data: IntArray, rv: int = 0, follows: int = 0
) -> tuple[IntArray, NDArray[np.bool_]]:
    """The whole frame's tones in time order, and which of them are sync symbols: a sync
    slot is one symbol at the sync numerology, a data slot :attr:`ToneKind.speed` symbols at
    the data's. The middle sync block says how many frames follow (ADR-0068)."""
    layout = kind.layout(rv, follows)
    sync = layout >= 0
    is_sync = np.repeat(sync, np.where(sync, 1, kind.speed))
    tones = np.empty(len(is_sync), dtype=np.int64)
    tones[is_sync] = layout[sync]
    tones[~is_sync] = data
    return tones, is_sync


def frame_tones(kind: ToneKind, data: IntArray, rv: int = 0, follows: int = 0) -> IntArray:
    """The whole frame's tones: the sync blocks with the data between them."""
    return frame_symbols(kind, data, rv, follows)[0]


def modulate_frame(
    kind: ToneKind, tones: IntArray, is_sync: NDArray[np.bool_], gain_db: float = 0.0
) -> ComplexArray:
    """A frame's tones on the air: each at its own numerology, a glide between two symbols
    as short as the shorter of their own, the frame's edges the sync numerology's."""
    s, d = kind.num, kind.data
    hz = np.where(is_sync, s.tone_hz(tones), d.tone_hz(tones))
    lengths = np.where(is_sync, s.symbol_samples, d.symbol_samples)
    own = np.where(is_sync, s.ramp_samples, d.ramp_samples)
    ramps = np.minimum(own, np.concatenate((own[:1], own[:-1])))
    return cpfsk(hz, lengths, ramps, s.fs, edge=s.edge_samples, gain_db=gain_db)


def burst(kind: ToneKind, payload: bytes, rv: int = 0, follows: int = 0) -> ComplexArray:
    """A frame as the transmitter sends it: at :data:`TONE_GAIN_DB` above an OFDM frame,
    saying ``follows`` more frames of its burst (ADR-0068; none is the frame before it)."""
    tones, is_sync = frame_symbols(kind, tone_codec(kind).encode(payload, rv), rv, follows)
    return modulate_frame(kind, tones, is_sync, TONE_GAIN_DB)


# ── demodulation ───────────────────────────────────────────────────────


def tone_energies(
    x: ComplexArray, start: int, cfo_hz: float, symbols: int, num: ToneNumerology = TONE_NUMEROLOGY
) -> FloatArray:
    """Energy of every tone in every symbol of a frame starting at ``start`` with carrier
    offset ``cfo_hz`` (symbols × tones); white noise of unit power per sample gives one."""
    n = num.symbol_samples
    if start < 0 or start + symbols * n > len(x):
        raise ValueError("the frame runs past the buffer")
    seg = np.asarray(x[start : start + symbols * n], dtype=np.complex128)
    t = np.arange(n) / num.fs
    ref = np.exp(-2j * np.pi * (num.tone_hz(np.arange(num.tones))[:, None] + cfo_hz) * t)
    return np.asarray(np.abs(seg.reshape(symbols, n) @ ref.T) ** 2 / n, dtype=np.float64)


def noise_level(energies: FloatArray, layout: IntArray) -> float:
    """The noise energy per bin: the median of the bins that should hold only noise — every
    tone but the sync tone in a sync symbol, every tone but the strongest in a data symbol —
    over ln 2, the median of an exponential. A silent symbol (the receiver muted while its
    station transmitted) measures nothing and is left out: counted, a frame half under the
    station's own transmission read its noise as zero and its SNR as 290 dB."""
    e = np.array(energies, dtype=np.float64)
    known = layout >= 0
    rows = np.arange(len(e))
    top = np.where(known, layout, e.argmax(axis=1))
    mask = np.ones_like(e, dtype=bool)
    mask[rows, top] = False
    mask[e.max(axis=1) <= 0] = False
    if not mask.any():
        return 1e-30
    return max(float(np.median(e[mask])) / math.log(2.0), 1e-30)


NOISE_SHAPE = True
"""Read the noise tone by tone at the sync numerology (ADR-0104, :mod:`aether_model.phy.noise`,
:func:`tone_noise`): the floor's kinds' data and every kind's sync blocks. Off, one level for
every tone, :func:`noise_level`, as the band's noise would be if nothing shaped it — under a
passband 20 dB down at the 500 Hz signal's edge no frame of the floor's decoded, a symbol sent on
a cut tone taken for the uncut tones' noise. A fast or four-tone kind's data keeps one level:
read tone by tone, on ITU NVIS (two rays 7 ms apart) a tone's own faded and smeared symbols
counted as its noise, the readings followed each tone's gain, and those kinds decoded fewer
frames than with one level (ADR-0104 §3)."""


def tone_noise(energies: FloatArray, layout: IntArray) -> FloatArray:
    """The noise energy per bin of each tone at the sync numerology (:data:`NOISE_SHAPE`): each
    tone's median over the symbols it should hold only noise in — every symbol but those it is
    the sync tone of or, in a data symbol, the strongest — over ln 2, shaped by
    :func:`~aether_model.phy.noise.shaped_levels` about :func:`noise_level`. The strongest is
    judged against each tone's own noise, read twice: against one level a tone the filter cut,
    sent, is seldom the strongest, and its own signal would be counted as its noise. Where the
    tones differ by no more than their own medians scatter, every tone gets :func:`noise_level`."""
    flat = noise_level(energies, layout)
    tones = energies.shape[1]
    if not NOISE_SHAPE or tones < 3:
        return np.full(tones, flat)
    e = np.asarray(energies, dtype=np.float64)
    known = layout >= 0
    rows = np.arange(len(e))
    live = e.max(axis=1) > 0
    noise = np.full(tones, flat)
    for _ in range(2):
        top = np.where(known, layout, (e / noise).argmax(axis=1))
        mask = np.ones_like(e, dtype=bool)
        mask[rows, top] = False
        mask[~live] = False
        counts = mask.sum(axis=0)
        if counts.min() < NOISE_MIN_SYMBOLS:
            return np.full(tones, flat)
        per = np.array([np.median(e[mask[:, t], t]) for t in range(tones)]) / math.log(2.0)
        level = np.log(np.maximum(per, 1e-30))
        # the median of n exponential draws scatters by 1/(n·ln²2) in nepers squared
        scatter = float(np.mean(1.0 / counts)) / math.log(2.0) ** 2
        noise = np.exp(shaped_levels(level, scatter, math.log(flat)))
    return np.asarray(noise, dtype=np.float64)


NOISE_MIN_SYMBOLS = 8
"""The fewest noise-only symbols a tone's own noise is read from; under it, every tone gets the
one level."""


def symbol_metrics(energies: FloatArray, layout: IntArray, noise: float | FloatArray) -> FloatArray:
    """Log-likelihood of each tone in each data symbol (data symbols × tones), up to a
    per-symbol constant: ``log I0(2·sqrt(E·s)/σ)`` — the non-coherent detector's own metric,
    which trusts a strong tone by its amplitude rather than its energy — with ``s`` the
    symbol SNR the sync blocks measure, interpolated between the three blocks so a slow fade
    sets the weight of the symbols it covers."""
    e = energies / noise
    known = layout >= 0
    centres, levels = block_levels(e, layout)
    data = np.flatnonzero(~known)
    s = np.maximum(np.interp(data, centres, levels), 0.1)
    return _log_i0(2.0 * np.sqrt(e[data] * s[:, None]))


def block_levels(e: FloatArray, layout: IntArray) -> tuple[FloatArray, FloatArray]:
    """The symbol SNR each sync block measures (its sync tones' normalised energy less the
    noise's one), at the block's middle slot — one estimate per block, from slot energies
    already divided by the noise."""
    idx = np.flatnonzero(layout >= 0)
    held = np.clip(e[idx, layout[idx]] - 1.0, 0.0, None)
    centres = idx.reshape(-1, SYNC_SYMBOLS).mean(axis=1)
    return centres, held.reshape(-1, SYNC_SYMBOLS).mean(axis=1)


def fast_metrics(
    kind: ToneKind,
    energies: FloatArray,
    layout: IntArray,
    noise: float | FloatArray,
    data: FloatArray,
) -> FloatArray:
    """:func:`symbol_metrics` for a fast kind (ADR-0014): the sync blocks' levels come from
    the slot energies at the sync numerology, the data symbols' energies at their own. A
    data symbol is ``speed`` times shorter than a slot and carries that much less energy, so
    the level interpolated at its middle is scaled down by the same factor; each family is
    divided by its own noise, measured on its own bins."""
    centres, levels = block_levels(energies / noise, layout)
    speed = kind.speed
    slots = np.flatnonzero(layout < 0)
    at = np.repeat(slots, speed) + (np.tile(np.arange(speed), len(slots)) + 0.5) / speed - 0.5
    s = np.maximum(np.interp(at, centres, levels) / speed, 0.1)
    e = data / noise_level(data, np.full(len(data), -1, dtype=np.int64))
    if kind.data.tones > TRACKED_TONES:
        return _log_i0(2.0 * np.sqrt(e * s[:, None]))
    held = tone_levels(e, np.repeat(s[:, None], kind.data.tones, axis=1))
    return tracked_metrics(e, held, fade_wobble(energies / noise, layout))


TRACKED_TONES = 4
"""The most data tones whose levels the receiver reads from the data itself (ADR-0080): the
500 Hz air's four-tone kinds. A window of :data:`TRACK_WINDOW` symbols sends each of four
tones about six times; each of sixteen, one and a half — too few to tell a fade from noise."""
TRACK_WINDOW = 25
"""Data symbols either side of each one, together, that its tones' levels are read over
(:func:`tone_levels`): a quarter second at 100 Bd. Moderate's fading (0.5 Hz, 2σ) turns over
in about a second and Poor's in half that, while the sync blocks that set the level today
are 2.4 s apart; a shorter window is noisier on every channel."""
TRACK_HALF = TRACK_WINDOW // 2
LEVEL_FLOOR = 0.05
"""The least SNR a tone is given: a tone in a deep fade still counts for something."""
WEIGHT_FLOOR = 0.025
"""The least total weight a level is divided by: a tone the window hardly ever sends."""


def tone_levels(e: FloatArray, s: FloatArray) -> FloatArray:
    """Each tone's SNR at each data symbol of a four-tone kind (ADR-0080), from the data's
    energies ``e`` (over the noise) and the sync blocks' level ``s`` (the same shape).

    The four tones are 100 Hz apart, so on a path with a millisecond or two of delay spread
    they fade apart, and they fade within the 2.4 s between sync blocks; the sync blocks'
    level, the same for every tone, then weighs a symbol by a figure that is wrong for most of
    them. Each tone's level is read where it was probably sent: every tone's probability in
    every symbol under the sync blocks' level, each tone's energy less the noise's weighted by
    it and averaged over :data:`TRACK_WINDOW` symbols — a symbol a tone was not sent in adds
    nothing. A silent symbol (the receiver muted) adds nothing either.

    On a steady channel that figure is noisier than the sync blocks' — 24 known symbols —
    so it is pulled toward theirs by how far the two disagree beyond its own noise, over the
    frame (an empirical-Bayes shrinkage): on AWGN the sync blocks' level stands, in a fade the
    data's."""
    m = _log_i0(2.0 * np.sqrt(e * s))
    p = np.exp(m - m.max(axis=1, keepdims=True))
    p /= p.sum(axis=1, keepdims=True)
    p[e.max(axis=1) <= 0] = 0.0
    weight = _window_sums(p, TRACK_HALF)
    found = _window_sums(p * (e - 1.0), TRACK_HALF) / np.maximum(weight, WEIGHT_FLOOR)
    found = np.maximum(found, LEVEL_FLOOR)
    noise = float(np.mean((1.0 + 2.0 * found) / np.maximum(weight, 1.0)))
    spread = float(np.mean((found - s) ** 2))
    keep = max(0.0, 1.0 - noise / max(spread, 1e-9))
    return np.asarray(s + keep * (found - s), dtype=np.float64)


FADE_SCALE = 2.0
"""The Nakagami order a frame's data is read at is this over its :func:`fade_wobble`. A
quarter-second window centred on each symbol follows a fade better than a straight line through
a block of eight 40 ms symbols does, so the wobble overstates how far a level read from the data
misses the instant: at 1, ITU Poor (whose blocks wobble about 0.3) gave back 4 frames in 60 of
what the known-level metric decodes, at 2 one or two, and flutter (about 0.7) lost none."""
FADE_ORDER_MAX = 8
"""Above this order the level read from the data is taken as known (:func:`tracked_metrics`)."""


def fade_wobble(e: FloatArray, layout: IntArray) -> float:
    """How much the sync tones' energy moves within each block beyond a straight line through
    it and beyond the noise, in units of the block's level squared, averaged over the blocks
    (slot energies already divided by the noise): about 0 when the channel holds steady or
    fades smoothly over a block (0.32 s), about 1 when it goes through Rayleigh fades within
    one — ITU flutter's 10 Hz. A block with a silent symbol (the receiver muted) or at most half
    the noise's level says nothing."""
    idx = np.flatnonzero(layout >= 0)
    held = e[idx, layout[idx]].reshape(-1, SYNC_SYMBOLS)
    k = np.arange(SYNC_SYMBOLS, dtype=np.float64) - (SYNC_SYMBOLS - 1) / 2.0
    out = []
    for row, whole in zip(held, e[idx].reshape(-1, SYNC_SYMBOLS, e.shape[1]), strict=True):
        if (whole.max(axis=1) <= 0).any():
            continue
        level = float(row.mean()) - 1.0
        if level <= 0.5:
            continue
        fit = row.mean() + k * float(np.dot(k, row - row.mean()) / np.dot(k, k))
        resid = float(np.sum((row - fit) ** 2)) / (SYNC_SYMBOLS - 2)
        excess = resid - float(np.mean(1.0 + 2.0 * np.maximum(fit - 1.0, 0.0)))
        out.append(excess / (level * level))
    return float(np.mean(out)) if out else 0.0


def tracked_metrics(e: FloatArray, s: FloatArray, wobble: float) -> FloatArray:
    """Each tone's log-likelihood in each data symbol of a four-tone kind, from its energies
    ``e`` and each tone's level ``s`` read from the data (:func:`tone_levels`).

    Where the channel holds steady within a sync block the level is the instant's, and the
    metric is the known level's, ``−s + log I0(2·sqrt(E·s))``. Where it fades within a block —
    flutter — the level is only the window's mean, and that metric turns an instant's deep
    fade of a tone with a high mean into a confident error: tone4x100-93 decoded 12 frames in
    60 at 0 dB on ITU flutter where the sync blocks' common level decoded 60. There the tone's
    power is taken as Nakagami-distributed about its level, of order ``m`` =
    :data:`FADE_SCALE` over the frame's :func:`fade_wobble`, whose energy-detector likelihood
    over noise alone is, for a whole ``m``,
    ``m·ln(m/(m+s)) + x + ln Σ_{k<m} C(m−1,k)·x^k/k!`` with ``x = E·s/(m+s)`` — Rayleigh at
    ``m = 1``, the known level as ``m`` grows. A silent symbol is no evidence for any tone."""
    silent = e.max(axis=1) <= 0
    order = FADE_SCALE / wobble if wobble > 0 else math.inf
    if order > FADE_ORDER_MAX + 0.5:
        out = -s + _log_i0(2.0 * np.sqrt(e * s))
    else:
        # half rounds up, as in the port (Python's round() rounds half to even)
        m = min(FADE_ORDER_MAX, max(1, math.floor(order + 0.5)))
        x = e * s / (m + s)
        poly = np.zeros_like(x)
        for k in range(m):
            poly = poly + math.comb(m - 1, k) * x**k / math.factorial(k)
        out = m * np.log(m / (m + s)) + x + np.log(poly)
    out[silent] = 0.0
    return np.asarray(out, dtype=np.float64)


def _window_sums(x: FloatArray, half: int) -> FloatArray:
    """Each row's sum with the ``half`` rows either side of it, clipped at the ends."""
    c = np.concatenate((np.zeros((1, x.shape[1])), np.cumsum(x, axis=0)))
    i = np.arange(len(x))
    return np.asarray(
        c[np.minimum(i + half + 1, len(x))] - c[np.maximum(i - half, 0)], dtype=np.float64
    )


def _log_i0(arg: FloatArray) -> FloatArray:
    """``log I0``, exact below 3 and by its asymptotic series above."""
    big = np.maximum(arg, 3.0)
    return np.asarray(
        np.where(
            arg > 3.0,
            big - 0.5 * np.log(2.0 * np.pi * big) + 1.0 / (8.0 * big),
            np.log(np.i0(np.minimum(arg, 3.0))),
        ),
        dtype=np.float64,
    )


def data_energies(x: ComplexArray, kind: ToneKind, start: int, cfo_hz: float) -> FloatArray:
    """Energy of every tone in every data symbol of a fast kind's frame, at the data's
    numerology (data symbols × tones), segment by segment between the sync blocks."""
    slot = kind.num.symbol_samples
    return np.concatenate(
        [
            tone_energies(x, start + first * slot, cfo_hz, slots * kind.speed, kind.data)
            for first, slots in kind.data_segments()
        ]
    )


def sync_noise(energies: FloatArray, layout: IntArray, kind: ToneKind) -> float:
    """The noise per bin at the sync numerology: :func:`noise_level` over the whole frame for
    the floor's own kinds, over the sync slots alone for a fast one — whose data slots, read
    at a sync symbol's length, hold its data's energy smeared across the bins."""
    if kind.speed == 1:
        return noise_level(energies, layout)
    known = layout >= 0
    return noise_level(energies[known], layout[known])


def sync_tone_noise(energies: FloatArray, layout: IntArray, kind: ToneKind) -> FloatArray:
    """:func:`sync_noise` tone by tone (:func:`tone_noise`)."""
    if kind.speed == 1:
        return tone_noise(energies, layout)
    known = layout >= 0
    return tone_noise(energies[known], layout[known])


def _block_hits(e: FloatArray, kind: ToneKind, rv: int, middle: int = 0) -> list[int]:
    """Per sync block, the symbols whose own tone is the strongest of the slot's energies
    ``e`` (a frame's, at the sync numerology); a silent symbol is no hit. ``middle`` is the
    count the middle block is read with."""
    layout = kind.layout(rv, middle)
    out = []
    for o in kind.block_offsets:
        rows = e[o : o + SYNC_SYMBOLS]
        hit = (rows.argmax(axis=1) == layout[o : o + SYNC_SYMBOLS]) & (rows.max(axis=1) > 0)
        out.append(int(np.sum(hit)))
    return out


def bit_llrs(metrics: FloatArray, bits: int) -> FloatArray:
    """Soft bits (positive = 0) from the per-tone metrics: log-sum over the tones labelled 0
    less the log-sum over those labelled 1, bit by bit, in transmission order."""
    labels = gray_labels(bits)
    out = np.empty((metrics.shape[0], bits))
    for b in range(bits):
        zero = labels[:, b] == 0
        out[:, b] = _logsumexp(metrics[:, zero]) - _logsumexp(metrics[:, ~zero])
    return out.reshape(-1)


def _logsumexp(a: FloatArray) -> FloatArray:
    top = a.max(axis=1)
    return np.asarray(top + np.log(np.exp(a - top[:, None]).sum(axis=1)), dtype=np.float64)


ECHO_SPACING = 2
"""How many bins at least a neighbouring symbol's tone must stand from a symbol's own for its
energy there to count as echo (:func:`echo_share`): a Doppler spread or a residual offset puts a
tone's energy into the bins beside it, an echo puts the neighbour's tone wherever it is."""

ECHO_QRM_SHARE = 0.01
"""How far above the frame's median bin, as a share of its tones' mean energy less the noise, a
bin's energy where no tone of the frame put any may stand before :func:`echo_share` leaves the
bin out (:func:`interfered_bins`). An echo's spill raises every bin together, by up to 0.005 on
ITU NVIS; noise lifts one bin of a frame at −5 dB to 0.0097 at most; RTTY or a carrier inside the
span stands at 0.02–0.2 in its own bins (ADR-0087 §3)."""


def interfered_bins(energies: FloatArray, tones: IntArray, noise: float) -> BoolArray:
    """The bins a narrowband signal not the frame's holds: a bin's mean energy over the symbols
    where neither the symbol's tone, the bins beside it, nor its neighbours' tones are — what no
    tone of the frame or its echo put there — standing more than :data:`ECHO_QRM_SHARE` of the
    tones' mean energy above the median bin's. An RTTY station or a carrier in the span reads
    there as a neighbour's tone would, and the echo share took it for an echo: on the scenario
    harness's RTTY contest the floor's frames read 0.01–0.18 on a path that carried every rung."""
    n, m = energies.shape
    total = np.zeros(m)
    count = np.zeros(m)
    for k in range(n):
        b = int(tones[k])
        if b < 0:
            continue
        cells = np.ones(m, dtype=bool)
        cells[max(0, b - 1) : b + 2] = False
        for j in (k - 1, k + 1):
            if 0 <= j < n and tones[j] >= 0:
                cells[int(tones[j])] = False
        total[cells] += energies[k, cells]
        count[cells] += 1
    known = tones >= 0
    if not known.any():
        return np.zeros(m, dtype=bool)
    own = float(np.mean(energies[np.flatnonzero(known), tones[known]])) - noise
    if own <= 0:
        return np.zeros(m, dtype=bool)
    excess = np.where(count > 0, total / np.maximum(count, 1) - noise, 0.0) / own
    return np.asarray(excess - float(np.median(excess)) > ECHO_QRM_SHARE)


def echo_share(
    energies: FloatArray, layout: IntArray, kind: ToneKind, noise: float
) -> float | None:
    """How much of the neighbouring symbols' tones a symbol window holds, over its own tone's
    energy, each less the noise: what an echo spills across the symbol boundaries (ADR-0087).

    The tone floor's symbols are 40 ms long, so a path's echo leaves them almost intact — they
    decode at any SNR on a 7 ms two-ray path — while it smears the fast kinds' 10 ms symbols and
    outruns OFDM's 5 ms prefix. The floor's SNR reading cannot tell that path from a quiet one at
    a few decibels: the echo counts as noise and the reading saturates near −3 dB whatever the
    SNR. What the echo does that noise does not is put the previous symbol's tone at the start of
    a window and, the receiver's timing being on the later ray, the next symbol's tone at its end.
    Both sides are counted, so either choice of ray reads the same; only neighbours at least
    :data:`ECHO_SPACING` bins from the symbol's tone, so a Doppler spread does not; and only
    triples of known tones — the sync symbols' and, for the floor's own kinds, the data symbols'
    strongest. About 0 on AWGN and ITU Good, Moderate and Poor; 0.0015 for a 4 ms two-ray path,
    0.0035 for 5, 0.006 for 6, 0.010 for 7 (``bench/baselines/echo.csv``). Only the floor's own
    kinds read it — the control frame, every call, acceptance, header and answer on the floor
    among them: a fast kind's sync blocks alone hold too few triples, and read lower. A triple
    with a bin another signal holds (:func:`interfered_bins`) is left out. ``None`` for a fast
    kind, or a frame that holds no such triple."""
    if kind.speed != 1:
        return None
    live = energies.max(axis=1) > 0
    tones = np.where(live, np.where(layout >= 0, layout, energies.argmax(axis=1)), -1)
    held = interfered_bins(energies, tones, noise)
    spill = own = 0.0
    for k in range(1, len(tones) - 1):
        a, b, c = int(tones[k - 1]), int(tones[k]), int(tones[k + 1])
        if min(a, b, c) < 0 or a == c:
            continue
        if abs(a - b) < ECHO_SPACING or abs(c - b) < ECHO_SPACING:
            continue
        if held[a] or held[b] or held[c]:
            continue
        spill += float(energies[k, a] + energies[k, c]) - 2.0 * noise
        own += max(float(energies[k, b]) - noise, 0.0)
    return spill / own if own > 0 else None


@dataclass(frozen=True)
class ToneFrame:
    """A detected tone frame's soft information, ready to decode or to combine."""

    kind: ToneKind
    rv: int
    llr: FloatArray
    snr_db: float
    """SNR (3 kHz) in the OFDM reference: what this path gives an ordinary frame."""
    echo: float | None = None
    """The frame's :func:`echo_share`: what of the path's echo its symbols show."""
    data_noise: FloatArray | None = None
    """A fast kind's noise per bin on each of its data tones, from the lowest tone up
    (:func:`data_tone_noise`); ``None`` for the floor's own kinds. What a signal covering part
    of the span does to the data, which the sync blocks never see (ADR-0147 §8)."""

    def decode(self, buffer: FloatArray | None = None) -> tuple[bytes | None, FloatArray]:
        return tone_codec(self.kind).decode(self.llr, self.rv, buffer)


def demodulate(
    x: ComplexArray, kind: ToneKind, rv: int, start: int, cfo_hz: float, *, middle: int = 0
) -> ToneFrame:
    """Soft bits and SNR of a frame of ``kind`` at a known start and carrier offset, its
    middle sync block read with the count ``middle``."""
    layout = kind.layout(rv, middle)
    energies = tone_energies(x, start, cfo_hz, kind.symbols, kind.num)
    noise = sync_noise(energies, layout, kind)
    shaped = sync_tone_noise(energies, layout, kind)
    if kind.speed == 1:
        metrics = symbol_metrics(energies, layout, shaped)
        data_noise = None
    else:
        data = data_energies(x, kind, start, cfo_hz)
        metrics = fast_metrics(kind, energies, layout, shaped, data)
        data_noise = data_tone_noise(data)
    llr = bit_llrs(metrics, kind.data.bits_per_symbol)
    idx = np.flatnonzero(layout >= 0)
    # the SNR is read against the one level, as before ADR-0104: tone by tone, on ITU NVIS the
    # readings follow the echo, the floor's frames read 1–2 dB higher, and the rate controller
    # tried rungs the echo kills
    es = float(np.mean(energies[idx, layout[idx]])) / noise - 1.0
    return ToneFrame(
        kind,
        rv,
        llr,
        snr_from_es(es, kind.num),
        echo_share(energies, layout, kind, noise),
        data_noise,
    )


def data_tone_noise(data: FloatArray) -> FloatArray:
    """Each data tone's noise per bin over a fast kind's data symbols (:func:`data_energies`):
    :func:`tone_noise` with no tone known, the strongest of each symbol taken for the signal.
    The data decodes against one level (ADR-0104 §3); this reads what lies under it tone by
    tone, for the advice (ADR-0147 §8)."""
    return tone_noise(data, np.full(len(data), -1, dtype=np.int64))


def snr_from_es(es_over_n0: float, num: ToneNumerology = TONE_NUMEROLOGY) -> float:
    """SNR (3 kHz, OFDM reference) from a measured symbol energy over noise density."""
    return 10.0 * math.log10(max(es_over_n0, 1e-3) / num.snr_scale()) - TONE_GAIN_DB


# ── acquisition ────────────────────────────────────────────────────────


@dataclass(frozen=True)
class ToneSync:
    """A tone frame found in a buffer."""

    start: int
    cfo_hz: float
    kind: ToneKind
    rv: int
    statistic: float
    """Mean normalised energy of the 24 sync tones: 1 on noise, 1 + Es/N0 on a frame."""
    middle: int = 0
    """The count the middle sync block reads best as: its pattern is the kind's for redundancy
    version ``rv + middle`` (ADR-0068). What the frame's sync tones are taken to be."""
    follows: int | None = 0
    """How many frames of its burst follow this one, when the middle block says so clearly
    (:meth:`ToneDetector.read_middle`); ``None`` when it does not — a faded block states
    nothing. A control frame's count is in its body: 0 here."""


MAX_CFO_HZ = 150.0
"""The carrier offset the detector searches either side of the dial (ADR-0064). ±100 Hz lost a
rig 70 Hz off and warming 0.3 Hz/s three minutes into a 500 Hz session: its data, in OFDM
(±300 Hz), still decoded, but the floor's control frames — the DISC and its answer — went
unheard and both stations waited out the link timeout. On noise the wider search announced 4
first blocks in thirty minutes against 3 and found no frame at either width; the outer tones of a
frame 150 Hz off still sit inside the 500 Hz air's band filter."""


class ToneDetector:
    """Finds tone frames: a spectrogram at a quarter-symbol hop with bins a quarter of the
    tone spacing, and for every start, carrier-offset bin and pattern the mean of the 24 sync
    bins' energies. The best hypothesis above the threshold is refined to a sixteenth of a
    symbol and a fraction of a hertz by direct correlation.

    What is summed is not the sync tone's energy but its *ratio* to the mean of the other
    fifteen tones in the same symbol (as the published FT8 decoders weigh their Costas
    arrays): noise gives about one, a frame ``1 + Es/N0``. A wideband burst — an OFDM frame,
    a static crash — lifts every tone together and leaves the ratio at one; a strong carrier
    or another narrowband signal on one of our tones scores in the few symbols whose sync tone
    it happens to sit on and costs every other symbol its ratio, and :attr:`CLIP` keeps those
    few from carrying the rest."""

    HOP_DIV = 4
    BIN_DIV = 4
    CLIP = 10.0
    MIN_HITS = 12
    MIN_BLOCK_HITS = 4
    """Hits the second-best sync block of a confirmed frame must have: evidence in two of the
    three blocks, which is what three blocks are for — a fade may swallow one. A hypothesis
    read a block-spacing early against a strong frame has one block on the frame's own and the
    others over its data or silence; with eight hits there and the data's coincidences it
    reached twelve, and a receiver taking frames as they end took it first — found by two
    daemons over ``[sim]``, where it was the silence a station keeps while it transmits."""
    MIN_FIRST_HITS = 5
    CONTRADICTION = 12.0
    """A sync symbol *contradicts* its frame when its strongest tone is another one, at least
    this many times the noise per bin — which noise alone reaches once in ten thousand
    symbols — and not a tone that is as strong across the frame's sync symbols (a carrier or
    a spur on it, steady, is interference the frame may still decode through; see
    :meth:`contradictions`)."""
    CONTRADICTION_SHARE = 0.5
    """For a frame all three of whose sync blocks hold it (:attr:`FADED_BLOCK_HITS`), the
    share of its own sync level — the median energy of its own tone over the sync symbols
    where it is the strongest — a contradiction must also reach to count (ADR-0083). On ITU
    flutter (10 Hz) a sync tone fades out inside its 40 ms now and then, and what is left
    strongest is the glide and the neighbouring symbols' tones spread by the fading: at +9 dB
    a tenth of the frame's level and more than twelve times the noise, three to five such
    symbols in one frame in eight, and the detector refused frames that decode. A ghost's
    contradictions are a real frame's tones at its level: 0.3–1.2 of the ghost's own, seven
    to nine of them at half or more."""
    FADED_BLOCK_HITS = 5
    """Hits each of the three sync blocks must have for :attr:`CONTRADICTION_SHARE` to apply.
    The frames flutter cost had five to eight in every block. A hypothesis read a block early
    (ADR-0014) has none in the silence before the frame, and a fast kind's data under its end
    block contradicts it at a fifth of its level — weak, as a fade's leakage is, and refused
    because its first block is empty."""
    MAX_CONTRADICTIONS = 2
    """Contradictions a confirmed frame may have. Found with the 500 Hz air's middle kinds
    (ADR-0015): a strong frame of one air's kinds, read by the other air's detector — which
    does not look for it — at a part-symbol and part-bin offset has two of its tones in every
    window, and one pattern of the other's matched twelve and fourteen of 24 sync symbols
    there; the other twelve were full of the real frame's tones. Measured: 8–12 contradictions
    for every such ghost, at most one for a real frame of any kind from its decode threshold
    to 30 dB on AWGN and ITU Poor."""
    CLEAN_BLOCK_HITS = 7
    """Hits each of a frame's two best sync blocks must have, with no contradiction in either,
    for the frame to stand whatever its third block holds (ADR-0049). WC4Y's audio of
    2026-10-05 held two acceptances read 8/8 and 8/8 in their start and middle blocks and
    refused on the end block: the frame had slipped 40 ms on its way, its end block sat a
    symbol late, and its own tones there were five contradictions. No shift of a frame lines
    up two of its blocks (:attr:`~aether_model.frame.modes.ToneKind.block_offsets`), and a
    ghost is contradicted in every block, so two clean blocks are a frame's alone."""

    COUNT_HITS = 5
    """Hits the middle block needs under one count for the frame to state it (ADR-0068)."""
    COUNT_MARGIN = 3
    """And by how many hits it must beat every other count. A kind's four patterns share at
    most two symbols in a slot, so a whole block reads eight against two; a count read under
    these is no count — ``None``, which states nothing — rather than a guess."""

    def __init__(
        self,
        kinds: tuple[ToneKind, ...] = (TONE_CONTROL, *TONE_DATA, *TONE_FAST),
        max_cfo_hz: float = MAX_CFO_HZ,
        threshold: float = 3.0,
    ) -> None:
        self.kinds = kinds
        self.num = kinds[0].num
        if any(k.num != self.num for k in kinds):
            raise ValueError("one sync numerology per detector")
        self.hop = self.num.symbol_samples // self.HOP_DIV
        self.nfft = self.num.symbol_samples * self.BIN_DIV
        self.bin_hz = self.num.fs / self.nfft
        self.cfo_bins = round(max_cfo_hz / self.bin_hz)
        self.threshold = threshold
        # tone k sits at bin (k − 7.5)·BIN_DIV = BIN_DIV·k − 30
        centre = (self.num.tones - 1) * self.BIN_DIV // 2
        self._tone_bin = np.arange(self.num.tones) * self.BIN_DIV - centre
        self._lo = int(self._tone_bin[0]) - self.cfo_bins
        self._hi = int(self._tone_bin[-1]) + self.cfo_bins

    @cached_property
    def hypotheses(self) -> list[tuple[ToneKind, int]]:
        return [(k, rv) for k in self.kinds for rv in range(len(k.patterns))]

    def spectrogram(self, x: ComplexArray) -> FloatArray:
        """``(hops, bins)``: energy at every quarter symbol of every bin from the lowest
        tone less the offset search to the highest plus it, unit for unit noise power."""
        n = self.num.symbol_samples
        hops = max(0, (len(x) - n) // self.hop + 1)
        if hops == 0:
            return np.zeros((0, self._hi - self._lo + 1))
        frames = np.lib.stride_tricks.sliding_window_view(np.asarray(x, np.complex128), n)[
            :: self.hop
        ][:hops]
        spec = np.fft.fft(frames, self.nfft, axis=1)
        cols = np.arange(self._lo, self._hi + 1) % self.nfft
        return np.asarray(np.abs(spec[:, cols]) ** 2 / n, dtype=np.float64)

    def ratios(self, spec: FloatArray) -> FloatArray:
        """``(hops, tones, offsets)``: every tone's energy at every hop and carrier-offset bin
        over the mean of the other fifteen tones there, clipped at :attr:`CLIP`."""
        width = 2 * self.cfo_bins + 1
        cols = (self._tone_bin - self.cfo_bins - self._lo)[:, None] + np.arange(width)
        e = spec[:, cols]  # (hops, tones, offsets)
        others = (e.sum(axis=1, keepdims=True) - e) / (self.num.tones - 1)
        return np.asarray(np.minimum(e / np.maximum(others, 1e-30), self.CLIP), np.float64)

    def statistics(self, spec: FloatArray) -> tuple[FloatArray, IntArray, IntArray]:
        """For every start hop: the best statistic over hypotheses and offsets, the
        hypothesis and the offset bin it came from."""
        r = self.ratios(spec)
        q = self.HOP_DIV
        width = 2 * self.cfo_bins + 1
        best = np.full(len(r), -np.inf)
        best_h = np.zeros(len(r), dtype=np.int64)
        best_c = np.zeros(len(r), dtype=np.int64)
        middles: dict[str, FloatArray] = {}
        for h, (kind, rv) in enumerate(self.hypotheses):
            size = len(r) - q * (kind.symbols - 1)
            if size <= 0:
                continue

            def block(o: int, pattern: tuple[int, ...], size: int = size) -> FloatArray:
                out = np.zeros((size, width))
                for i, tone in enumerate(pattern):
                    row = q * (o + i)
                    out += r[row : row + size, tone, :]
                return out

            start, mid, end = kind.block_offsets
            if kind.name not in middles:
                # the middle block carries the count: the best of the kind's patterns there
                middles[kind.name] = np.stack(
                    [block(mid, kind.sync(p)) for p in range(len(kind.patterns))]
                ).max(axis=0)
            acc = block(start, kind.sync(rv)) + middles[kind.name] + block(end, kind.sync(rv))
            acc /= 3 * SYNC_SYMBOLS
            c = acc.argmax(axis=1)
            v = acc[np.arange(size), c]
            better = v > best[:size]
            best[:size] = np.where(better, v, best[:size])
            best_h[:size] = np.where(better, h, best_h[:size])
            best_c[:size] = np.where(better, c - self.cfo_bins, best_c[:size])
        return best, best_h, best_c

    def detect(self, x: ComplexArray, max_frames: int = 8) -> list[ToneSync]:
        """Frames in ``x``, earliest first: peaks of the statistic above the threshold,
        strongest first, each refined and kept if it passes :meth:`confirmed`; a kept frame
        rules out every other start inside its span."""
        spec = self.spectrogram(x)
        stat, hyp, cbin = self.statistics(spec)
        found: list[ToneSync] = []
        taken = np.zeros(len(stat), dtype=bool)
        for p in np.argsort(-stat):
            if stat[p] < self.threshold or len(found) >= max_frames:
                break
            if taken[p]:
                continue
            kind, rv = self.hypotheses[int(hyp[p])]
            sync = self.refine(x, kind, rv, int(p) * self.hop, float(cbin[p]) * self.bin_hz)
            if not self.confirmed(x, sync):
                # a coincidence of data symbols with a pattern: rule out its neighbourhood
                taken[max(0, p - self.HOP_DIV) : p + self.HOP_DIV + 1] = True
                continue
            # nothing else starts inside it; a frame right after it may start a hop or two
            # before its nominal end, where the peak's rounding puts it
            span = self.HOP_DIV * kind.symbols - self.HOP_DIV // 2
            taken[max(0, p - span + 1) : min(len(stat), p + span)] = True
            found.append(sync)
        return sorted(found, key=lambda s: s.start)

    def block_hits(
        self, x: ComplexArray, kind: ToneKind, rv: int, start: int, cfo: float, *, middle: int = 0
    ) -> list[int]:
        """Per sync block, the symbols of a frame placed at ``start``/``cfo`` whose own tone
        is the strongest of the sixteen. A symbol with no energy at all is no evidence: a
        receiver hears exact silence only while it is muted — its own transmission — and
        there every tone ties."""
        e = tone_energies(x, start, cfo, kind.symbols, kind.num)
        return _block_hits(e, kind, rv, middle)

    def sync_hits(
        self, x: ComplexArray, kind: ToneKind, rv: int, start: int, cfo: float, *, middle: int = 0
    ) -> int:
        """Sync symbols of a frame placed at ``start``/``cfo`` whose own tone is the strongest
        of the sixteen (:meth:`block_hits`, summed)."""
        return sum(self.block_hits(x, kind, rv, start, cfo, middle=middle))

    def read_middle(self, e: FloatArray, kind: ToneKind, rv: int) -> tuple[int, int | None]:
        """The count a frame's middle sync block reads best as, and the count it states — the
        same when :attr:`COUNT_HITS` of its eight symbols have that count's tone strongest and
        no other count comes within :attr:`COUNT_MARGIN`, ``None`` otherwise (ADR-0068). ``e``
        is the frame's energies at the sync numerology."""
        n = len(kind.patterns)
        if n == 1:
            return 0, 0
        o = kind.block_offsets[1]
        rows = e[o : o + SYNC_SYMBOLS]
        top = rows.argmax(axis=1)
        live = rows.max(axis=1) > 0
        hits = [
            int(np.sum((top == np.asarray(kind.sync(kind.middle_rv(rv, f)))) & live))
            for f in range(n)
        ]
        best = int(np.argmax(hits))
        rest = max(h for f, h in enumerate(hits) if f != best)
        clear = hits[best] >= self.COUNT_HITS and hits[best] - rest >= self.COUNT_MARGIN
        return best, (best if clear else None)

    def confirmed(self, x: ComplexArray, sync: ToneSync) -> bool:
        """Whether a refined candidate is a frame: at least :attr:`MIN_HITS` of its 24 sync
        symbols have their own tone strongest, and at least :attr:`MIN_BLOCK_HITS` of them in
        a second block. Inside a strong frame the data symbols line up with some pattern at
        some offset on a handful of positions — about seven of 24, each clipped at the top —
        which can lift the statistic over the threshold; they do not make the pattern's tones
        the strongest at half the positions, which a frame at its decode threshold does 999
        times in 1000. A hypothesis a block-spacing off a strong frame has eight hits in one
        block and chance in the others, which the second condition refuses. And no more than
        :attr:`MAX_CONTRADICTIONS` of its sync symbols may hold another tone, strong
        (:meth:`contradictions`): a pattern read at a part-symbol offset inside a strong frame
        it does not name matches half its symbols and is contradicted in the rest — unless its
        two best blocks are whole and uncontradicted (ADR-0049), or all three blocks hold it
        and only its weak contradictions, under :attr:`CONTRADICTION_SHARE` of its own level,
        are over the limit: a fast fade's, not another frame's (ADR-0083)."""
        kind = sync.kind
        e = tone_energies(x, sync.start, sync.cfo_hz, kind.symbols, kind.num)
        blocks = _block_hits(e, kind, sync.rv, sync.middle)
        hits = sorted(blocks)
        if sum(hits) < self.MIN_HITS or hits[-2] < self.MIN_BLOCK_HITS:
            return False
        against = self._block_contradictions(e, kind, sync.rv, sync.middle)
        if sum(against) <= self.MAX_CONTRADICTIONS:
            return True
        # a frame spoiled in one block — a slip or a burst of interference over it — still
        # stands on the other two when both are whole and uncontradicted (ADR-0049)
        if self._two_clean(blocks, against):
            return True
        # a frame held by all three blocks, its sync tones faded out here and there by a fast
        # fade: only a contradiction as strong as half its own level counts (ADR-0083)
        if hits[0] < self.FADED_BLOCK_HITS:
            return False
        strong = self._block_contradictions(
            e, kind, sync.rv, sync.middle, share=self.CONTRADICTION_SHARE
        )
        return sum(strong) <= self.MAX_CONTRADICTIONS

    def two_clean_blocks(self, x: ComplexArray, sync: ToneSync) -> bool:
        """Whether the two best of a refined frame's sync blocks each have
        :attr:`CLEAN_BLOCK_HITS` of their eight tones strongest and no contradiction: evidence
        that is a frame's alone (ADR-0049), whatever its third block holds."""
        kind = sync.kind
        e = tone_energies(x, sync.start, sync.cfo_hz, kind.symbols, kind.num)
        blocks = _block_hits(e, kind, sync.rv, sync.middle)
        return self._two_clean(blocks, self._block_contradictions(e, kind, sync.rv, sync.middle))

    def _two_clean(self, blocks: list[int], against: list[int]) -> bool:
        best = sorted(range(len(blocks)), key=lambda b: blocks[b], reverse=True)[:2]
        return all(blocks[b] >= self.CLEAN_BLOCK_HITS and against[b] == 0 for b in best)

    def contradictions(self, x: ComplexArray, sync: ToneSync) -> int:
        """Sync symbols of ``sync`` whose strongest tone is not their own, holds at least
        :attr:`CONTRADICTION` times the noise per bin, and at least four times its own median
        over the frame's sync symbols — so a steady carrier or spur, strong in every symbol,
        contradicts nothing."""
        kind = sync.kind
        e = tone_energies(x, sync.start, sync.cfo_hz, kind.symbols, kind.num)
        return self._contradictions(e, kind, sync.rv, sync.middle)

    def _contradictions(self, e: FloatArray, kind: ToneKind, rv: int, middle: int = 0) -> int:
        return sum(self._block_contradictions(e, kind, rv, middle))

    def _block_contradictions(
        self, e: FloatArray, kind: ToneKind, rv: int, middle: int = 0, share: float = 0.0
    ) -> list[int]:
        """:meth:`contradictions`, per sync block (start, middle, end); with ``share``, only
        those at least that share of the frame's own level (:attr:`CONTRADICTION_SHARE`)."""
        layout = kind.layout(rv, middle)
        idx = np.flatnonzero(layout >= 0)
        rows = e[idx]
        top = rows.argmax(axis=1)
        peak = rows[np.arange(len(idx)), top]
        steady = np.median(rows, axis=0)[top]
        noise = sync_noise(e, layout, kind)
        hits = (top == layout[idx]) & (peak > 0)
        level = float(np.median(peak[hits])) if hits.any() else 0.0
        against = (
            (top != layout[idx])
            & (peak >= self.CONTRADICTION * noise)
            & (peak >= 4 * steady)
            & (peak >= share * level)
        )
        per_block = against.reshape(len(kind.block_offsets), SYNC_SYMBOLS)
        return [int(n) for n in per_block.sum(axis=1)]

    def sync_statistic(
        self, x: ComplexArray, kind: ToneKind, rv: int, start: int, cfo: float, *, middle: int = 0
    ) -> float:
        """Mean normalised energy of the sync tones of a frame placed at ``start``/``cfo``."""
        layout = kind.layout(rv, middle)
        e = tone_energies(x, start, cfo, kind.symbols, kind.num)
        idx = np.flatnonzero(layout >= 0)
        return float(np.mean(e[idx, layout[idx]])) / sync_noise(e, layout, kind)

    def sync_energies(
        self,
        x: ComplexArray,
        kind: ToneKind,
        rv: int,
        start: int,
        cfos: FloatArray,
        *,
        middle: int = 0,
    ) -> FloatArray:
        """Mean energy of the 24 sync tones alone at ``start`` for each offset in ``cfos`` —
        unclipped and un-normalised, which is what a refinement at one noise level
        compares; ``-inf`` where the frame would leave the buffer."""
        cfos = np.atleast_1d(np.asarray(cfos, dtype=np.float64))
        if start < 0 or start + kind.samples > len(x):
            return np.full(len(cfos), -np.inf)
        n = self.num.symbol_samples
        layout = kind.layout(rv, middle)
        idx = np.flatnonzero(layout >= 0)
        seg = np.asarray(x[start : start + kind.samples], np.complex128).reshape(kind.symbols, n)
        t = np.arange(n) / self.num.fs
        base = seg[idx] * np.exp(-2j * np.pi * self.num.tone_hz(layout[idx])[:, None] * t)
        shift = np.exp(-2j * np.pi * t[:, None] * cfos[None, :])  # (n, offsets)
        return np.asarray(np.mean(np.abs(base @ shift) ** 2, axis=0) / n, dtype=np.float64)

    def refine(self, x: ComplexArray, kind: ToneKind, rv: int, start: int, cfo: float) -> ToneSync:
        """Timing and offset on the sync tones' own energy: a grid of two hops and two bins
        either side at half a hop and half a bin — the clipped statistic the search
        maximised is flat across a strong frame's neighbourhood, so its peak is only good to
        that — then to the sample and a fraction of a hertz. A strong frame read a few
        samples off smears the neighbouring symbol's tone over every bin, and the noise
        estimate with it. The middle block is read where the search put the frame, and again
        where the refinement does: the count it carries decides which tones are the frame's
        (ADR-0068)."""
        m = self._middle_at(x, kind, rv, start, cfo)[0]
        half = self.hop // 2
        cfos = cfo + self.bin_hz * np.arange(-2.0, 2.01, 0.5)
        starts = [start + k * half for k in range(-4, 5)]
        grid = np.array([self.sync_energies(x, kind, rv, s, cfos, middle=m) for s in starts])
        i, j = np.unravel_index(int(np.argmax(grid)), grid.shape)
        start, cfo = starts[int(i)], float(cfos[int(j)])
        starts = list(range(start - half, start + half + 1, 4))
        one = np.array([cfo])
        values = [float(self.sync_energies(x, kind, rv, s, one, middle=m)[0]) for s in starts]
        start = starts[int(np.argmax(values))]
        starts = list(range(start - 3, start + 4))
        values = [float(self.sync_energies(x, kind, rv, s, one, middle=m)[0]) for s in starts]
        start = starts[int(np.argmax(values))]
        offsets = cfo + self.bin_hz * np.linspace(-0.5, 0.5, 21)
        energy = self.sync_energies(x, kind, rv, start, offsets, middle=m)
        k = int(np.argmax(energy))
        cfo = float(offsets[k])
        if 0 < k < len(offsets) - 1:
            a, b, c = energy[k - 1], energy[k], energy[k + 1]
            denom = a - 2 * b + c
            if denom < 0:
                cfo += 0.5 * (a - c) / denom * (offsets[1] - offsets[0])
        m, follows = self._middle_at(x, kind, rv, start, cfo)
        statistic = self.sync_statistic(x, kind, rv, start, cfo, middle=m)
        return ToneSync(start, cfo, kind, rv, statistic, m, follows)

    def _middle_at(
        self, x: ComplexArray, kind: ToneKind, rv: int, start: int, cfo: float
    ) -> tuple[int, int | None]:
        """:meth:`read_middle` for a frame placed at ``start``/``cfo``; nothing to read where
        the frame would leave the buffer."""
        if len(kind.patterns) == 1 or start < 0 or start + kind.samples > len(x):
            return 0, 0
        return self.read_middle(tone_energies(x, start, cfo, kind.symbols, kind.num), kind, rv)


# ── streaming ──────────────────────────────────────────────────────────

ANNOUNCE_THRESHOLD = 4.8
"""The first sync block's statistic (eight ratios, averaged) above which a frame is announced
as arriving. Its noise maximum is 4.0–4.6 a minute; at the slowest data kind's decode
threshold a first block reaches 4.8 five times in six, and a decibel above it every time."""


def announce_delay_s(num: ToneNumerology = TONE_NUMEROLOGY, receiver_s: float = 0.1) -> float:
    """How long after a tone frame starts a :class:`ToneStream` has announced it: its first
    sync block and the neighbourhood it must beat (:attr:`ToneStream.ANNOUNCE_LOOKAHEAD`),
    eleven symbols, plus ``receiver_s`` for the stream's own lateness — the impulse
    blanker's 57 ms, the band filter's 9 ms and a 20 ms block: 0.54 s."""
    lookahead = ToneStream.ANNOUNCE_LOOKAHEAD // ToneDetector.HOP_DIV
    return (SYNC_SYMBOLS + lookahead) * num.symbol_s + receiver_s


@dataclass(frozen=True)
class ToneArrival:
    """A tone frame whose first sync block is in and whose end is not: evidence that a frame
    of ``kind`` is arriving, ``start`` to a hop (absolute samples)."""

    start: int
    kind: ToneKind
    rv: int
    statistic: float

    @property
    def end(self) -> int:
        return self.start + self.kind.samples


class ToneStream:
    """The streaming counterpart of :meth:`ToneDetector.detect`: fed the receiver's rolling
    buffer, it keeps the spectrogram's ratio rows by absolute hop — each computed once — and
    evaluates every hypothesis at every start once, when the rows it needs are in.

    A frame is final when its statistic is the largest within :attr:`LOOKAHEAD` hops either
    side (the statistic is a symbol wide at its top), it passes
    :meth:`ToneDetector.confirmed`, and no frame already taken overlaps it — a symbol and a
    hop after its end. A frame whose *first* sync block is in, above
    :data:`ANNOUNCE_THRESHOLD` and the largest within :attr:`ANNOUNCE_LOOKAHEAD` hops, is
    announced as arriving meanwhile (:attr:`arriving`), 0.44 s after it starts: what a
    receiving station needs to hold its acknowledgement while a burst is still coming.

    Two frames of a half-duplex burst never overlap, and two rules act on it (ADR-0014). A
    first block inside a frame already arriving is that frame's own middle or end block and
    is not announced — unless it is somewhere else, and stronger: then the arrival it falls
    in was the false one, and it gives way. And a candidate is not taken while a frame
    announced as arriving starts inside it with a first block as strong as the candidate's
    whole: that is the hypothesis read a block-spacing early, its middle block on the
    frame's first and its first in the silence before the burst, which a fast kind's data
    under its end block can carry past :meth:`ToneDetector.confirmed`. An arrival at one of
    the candidate's own later blocks does not refuse it when the candidate's first block stands
    (ADR-0060) or two of its blocks are clean (:meth:`ToneDetector.two_clean_blocks`): the
    reading a block-spacing early has neither."""

    LOOKAHEAD = 4
    ANNOUNCE_LOOKAHEAD = 12
    """Hops either side a first block must beat to be announced: three symbols, because a
    block read two or three symbols early against the true one can put five of eight of
    another pattern's tones on top — only at part-symbol offsets, only on a strong frame,
    and always below the true start's eight. A hypothesis further off that still shares a
    symbol or two with the true block and passes on noise is announced, and gives way to the
    true block when that is announced inside it."""

    def __init__(
        self, detector: ToneDetector | None = None, announce_threshold: float = ANNOUNCE_THRESHOLD
    ) -> None:
        self.det = detector or ToneDetector()
        self.announce_threshold = announce_threshold
        q = self.det.HOP_DIV
        self._groups: dict[int, list[int]] = {}
        """Hops from a frame's first sync hop to its last → the hypotheses of that length:
        each length is evaluated as soon as its own frames are in, so a control frame is not
        held back for a data frame's worth of rows."""
        for i, (kind, _) in enumerate(self.det.hypotheses):
            self._groups.setdefault(q * (kind.symbols - 1), []).append(i)
        self._first_hops = q * (SYNC_SYMBOLS - 1)
        self._rows: dict[int, FloatArray] = {}
        self._next_hop = 0
        self._next_start = dict.fromkeys(self._groups, 0)
        """Per length: starts before this hop have been evaluated in full."""
        self._next_first = 0
        """Starts before this hop have had their first block evaluated."""
        self._candidates: list[tuple[int, float, int, int]] = []
        self._firsts: list[tuple[int, float, int, int]] = []
        self._taken: list[tuple[int, int, float]] = []
        """Frames taken: start, end and the statistic they were taken at."""
        self.arriving: list[ToneArrival] = []
        self._lapsed: list[ToneArrival] = []
        """Announcements whose frame has just ended untaken: their end block, which repeats
        their first, is read a moment after the frame ends (ADR-0067)."""

    def feed(self, buf: ComplexArray, abs0: int) -> list[ToneSync]:
        """Frames final in ``buf`` (whose first sample is absolute index ``abs0``), with
        absolute starts; :attr:`arriving` holds the frames announced and not yet final."""
        det = self.det
        n, hop = det.num.symbol_samples, det.hop
        end = abs0 + len(buf)
        self._next_hop = max(self._next_hop, -(-abs0 // hop))
        while self._next_hop * hop + n <= end:
            a = self._next_hop * hop - abs0
            self._rows[self._next_hop] = det.ratios(det.spectrogram(buf[a : a + n]))[0]
            self._next_hop += 1
        top = self._next_hop
        oldest = min(self._rows, default=top)
        # every hypothesis at every start whose rows are all in
        for length, hyps in self._groups.items():
            last_full = top - 1 - length
            for h in range(max(self._next_start[length], oldest), last_full + 1):
                v, i, c = self._best(h, hyps, first_only=False)
                if v >= det.threshold:
                    self._candidates.append((h, v, i, c))
            self._next_start[length] = max(self._next_start[length], last_full + 1)
        # the first blocks, for the frames arriving
        last_first = top - 1 - self._first_hops
        for h in range(max(self._next_first, oldest), last_first + 1):
            v, i, c = self._best(h, range(len(det.hypotheses)), first_only=True)
            if v >= self.announce_threshold:
                self._firsts.append((h, v, i, c))
        self._next_first = max(self._next_first, last_first + 1)
        found = self._settle(buf, abs0)
        self._announce()
        # drop the rows no start still to be evaluated needs
        need = min(
            [*self._next_start.values(), self._next_first]
            + [x[0] for x in self._candidates]
            + [x[0] for x in self._firsts]
        )
        for h in [h for h in self._rows if h < need]:
            del self._rows[h]
        return found

    def _best(
        self, h: int, hypotheses: list[int] | range, *, first_only: bool
    ) -> tuple[float, int, int]:
        """The best hypothesis at start hop ``h``: statistic, hypothesis, offset bin. A first
        block counts only if :attr:`ToneDetector.MIN_FIRST_HITS` of its eight tones are the
        strongest in their symbols (see :meth:`ToneDetector.confirmed`)."""
        q = self.det.HOP_DIV
        best = (-np.inf, 0, 0)
        middles: dict[str, FloatArray] = {}

        def block(o: int, pattern: tuple[int, ...]) -> FloatArray:
            out = np.zeros(2 * self.det.cfo_bins + 1)
            for j, tone in enumerate(pattern):
                out += self._rows[h + q * (o + j)][tone]
            return out

        for i in hypotheses:
            kind, rv = self.det.hypotheses[i]
            if first_only:
                acc = block(kind.block_offsets[0], kind.sync(rv)) / SYNC_SYMBOLS
            else:
                start, mid, end = kind.block_offsets
                if kind.name not in middles:
                    # the middle block carries the count (ADR-0068): the best of the kind's
                    # patterns there, as the detector's own search has it
                    middles[kind.name] = np.stack(
                        [block(mid, kind.sync(p)) for p in range(len(kind.patterns))]
                    ).max(axis=0)
                acc = block(start, kind.sync(rv)) + middles[kind.name] + block(end, kind.sync(rv))
                acc /= 3 * SYNC_SYMBOLS
            c = int(np.argmax(acc))
            if acc[c] <= best[0]:
                continue
            if first_only:
                # a silent symbol (the receiver muted) ties every tone and is no evidence
                hits = sum(
                    int(
                        np.argmax(self._rows[h + q * j][:, c]) == tone
                        and self._rows[h + q * j][tone, c] > 0
                    )
                    for j, tone in enumerate(kind.sync(rv))
                )
                if hits < self.det.MIN_FIRST_HITS:
                    continue
            best = (float(acc[c]), i, c - self.det.cfo_bins)
        return best

    def _settle(self, buf: ComplexArray, abs0: int) -> list[ToneSync]:
        """The candidates now final, each refined, with absolute starts."""
        found: list[ToneSync] = []
        keep: list[tuple[int, float, int, int]] = []
        for cand in sorted(self._candidates):
            h, v, i, c = cand
            kind, rv = self.det.hypotheses[i]
            if h + self.LOOKAHEAD >= self._next_start[self.det.HOP_DIV * (kind.symbols - 1)]:
                keep.append(cand)  # its neighbourhood is not all evaluated yet
                continue
            start = h * self.det.hop
            near = [x[1] for x in self._candidates if abs(x[0] - h) <= self.LOOKAHEAD]
            if v < max(near) or self._overlaps((start, start + kind.samples), v):
                continue
            if self._announced_inside(start, kind, v, first=True):
                continue
            # refused, if at all, by an arrival at one of its own later blocks: that is its own
            # block read as a first when its first stands (ADR-0060), and when it does not, its
            # own block too if two of its blocks are clean — a frame whose first block faded
            # (ADR-0070) — or else the reading a block-spacing early (ADR-0014)
            own = not self._first_stands(h, i) and self._announced_inside(start, kind, v)
            sync = self.det.refine(buf, kind, rv, start - abs0, c * self.det.bin_hz)
            if not self.det.confirmed(buf, sync):
                continue
            if own and not self.det.two_clean_blocks(buf, sync):
                continue
            sync = replace(sync, start=sync.start + abs0)
            self._taken = [*self._taken, (sync.start, sync.start + kind.samples, v)][-16:]
            found.append(sync)
        self._candidates = keep
        return found

    def _announce(self) -> None:
        hop = self.det.hop
        keep: list[tuple[int, float, int, int]] = []
        for first in sorted(self._firsts):
            h, v, i, _ = first
            if h + self.ANNOUNCE_LOOKAHEAD >= self._next_first:
                keep.append(first)
                continue
            kind, rv = self.det.hypotheses[i]
            start = h * hop
            near = [x[1] for x in self._firsts if abs(x[0] - h) <= self.ANNOUNCE_LOOKAHEAD]
            if v < max(near) or self._overlaps((start, start + kind.samples)):
                continue
            inside = [
                a for a in (*self.arriving, *self._lapsed) if a.start - hop < start < a.end - hop
            ]
            if any(self._own_block(a, start) or v <= a.statistic for a in inside):
                # inside a frame already arriving: its own middle or end sync block, which
                # repeats the first, or a weaker reading than it — never a frame of its own,
                # in a half-duplex burst. A frame that never confirmed is still one: its end
                # block is read once the frame has ended and its announcement lapsed, and
                # announced as a frame it held the acknowledgement a whole frame for nothing
                # (the scenario harness, 20 m across the auroral zone; ADR-0067)
                continue
            # stronger, and not one of its blocks: the arrival it falls in was the false one
            self.arriving = [a for a in self.arriving if a not in inside]
            self.arriving.append(ToneArrival(start, kind, rv, v))
        self._firsts = keep
        # an announcement lasts until its frame is taken or its end has passed
        now = self._next_hop * hop
        grace = 2 * SYNC_SYMBOLS * self.det.num.symbol_samples
        self._lapsed = [
            a
            for a in (*self._lapsed, *(a for a in self.arriving if a.end <= now - hop))
            if a.end + grace > now
        ]
        self.arriving = [
            a
            for a in self.arriving
            if a.end > now - hop and not self._overlaps((a.start + hop, a.end - hop))
        ]

    def _own_block(self, arrival: ToneArrival, start: int) -> bool:
        """Whether a first block at ``start`` is ``arrival``'s own middle or end block, to a
        symbol."""
        n = self.det.num.symbol_samples
        return any(
            abs(start - (arrival.start + o * n)) <= n for o in arrival.kind.block_offsets[1:]
        )

    def _first_stands(self, h: int, i: int) -> bool:
        """Whether hypothesis ``i``'s first block at hop ``h`` passes on its own — the hits
        an announcement needs, a silent symbol counting for nothing."""
        v, _, _ = self._best(h, [i], first_only=True)
        return v >= self.announce_threshold

    def _announced_inside(
        self, start: int, kind: ToneKind, statistic: float, *, first: bool = False
    ) -> bool:
        """Whether a frame announced as arriving starts inside a ``kind`` frame at ``start`` —
        more than a symbol after its start — with a first block at least ``statistic``.

        With ``first``, an arrival at one of the candidate's middle or end blocks is not one:
        the caller has settled whether it is the candidate's own block read as a first block.
        It is when the candidate's first block stands (ADR-0060), as happens whenever the
        frame's real start went unannounced — counting it let one lost frame take every later
        frame of its burst with it, each frame's middle block refusing the next — and when two
        of the candidate's blocks are clean, its first faded (ADR-0070).
        Otherwise the arrival is the real frame and the candidate the reading a block-spacing
        early (ADR-0014), whose first block lies in the silence before the burst and whose end
        block over the frame's data."""
        n = self.det.num.symbol_samples
        end = start + kind.samples
        own = [start + o * n for o in kind.block_offsets[1:]] if first else []
        return any(
            start + n < a.start < end - n
            and a.statistic >= statistic
            and all(abs(a.start - b) > n for b in own)
            for a in self.arriving
        )

    def _overlaps(self, span: tuple[int, int], statistic: float = -np.inf) -> bool:
        """Whether ``span`` overlaps a frame taken, by more than the hop or two a coarse
        start is off by — back-to-back frames of a burst touch.

        A frame taken at a lower ``statistic`` than this one's that overlaps it by no more
        than a sync block does not count (ADR-0060): a phantom whose last block is a real
        frame's first, read before that frame's first block was in, must not keep the real
        frame out. Only a whole candidate settles that way: an announcement is one block, and
        the last frame of a burst repeats its first block at its end — announced past the
        frame, it held the acknowledgement for a frame that never came."""
        tol = self.det.HOP_DIV // 2 * self.det.hop
        block = SYNC_SYMBOLS * self.det.num.symbol_samples + tol
        for a, b, taken_at in self._taken:
            if not (span[0] < b - tol and a + tol < span[1]):
                continue
            overlap = min(b, span[1]) - max(a, span[0])
            if taken_at < statistic and overlap <= block:
                continue
            return True
        return False
