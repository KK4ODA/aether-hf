"""Aether FM's waveform candidates (ADR-0116 §3): what the bench of step 10.2c compares.

* :class:`ScFde`, candidate A: a single carrier with root-raised-cosine pulses (roll-off 0.2),
  in blocks of ``n`` symbols whose last ``guard`` are a known unique word (UW). The UW before a
  block serves as its cyclic prefix, so every block is equalised in the frequency domain, and
  as a pilot (timing, phase and the block's noise).
* :class:`CpOfdm`, candidate B: carriers ``spacing`` apart across the same band, a cyclic
  prefix as long as A's guard, a pilot on every ``pilot_every``-th carrier and at both ends,
  peak reduction by clip and filter (ADR-0004's method, on the real audio).
* :class:`Cpfsk4`, candidate C: four tones a symbol rate apart (modulation index 1),
  continuous phase, detected by energy: the floor candidate.

Each takes symbols (or coded bits, for C) and gives the audio at unit RMS; the drive is set by
scaling it. Each receiver takes the audio heard and the sample where the transmission's audio
began (the bench knows it; ADR-0116 §4.4's detection rule is measured apart), finds the timing
itself, follows a sound card clock up to a few hundred ppm, and hands back, per codeword's
worth of symbols, the equalised symbols and their noise variance (or C's LLRs).

The audio channel after an FM discriminator does not rotate the signal's phase as a fading HF
path does: fading reaches the audio as noise and clicks (FM's threshold). So the receivers take
one channel estimate from the preamble and follow only timing and a common phase. A click is
blanked in the audio before anything else (:func:`blank_clicks`), the same for every
candidate, and the noise a block or symbol meets is read from its own pilots, so a block a
click hit is trusted less.
"""

from __future__ import annotations

import math
from dataclasses import dataclass

import numpy as np
from numpy.typing import NDArray
from scipy import signal
from scipy.special import i0e

from aether_model.fm.channel import FS
from aether_model.fm.signals import rrc_taps

FloatArray = NDArray[np.float64]
ComplexArray = NDArray[np.complex128]

SPS = 4
"""The fewest samples a symbol at which the single-carrier receiver interpolates."""
SPAN = 12
"""Symbols each side of the root-raised-cosine filter's centre."""


def chu(length: int, root: int = 1) -> ComplexArray:
    """A Chu (Zadoff–Chu, even length) sequence: constant amplitude, ideal periodic
    autocorrelation."""
    n = np.arange(length)
    return np.asarray(np.exp(-1j * math.pi * root * n * n / length), dtype=np.complex128)


RELAY_ROOT = 13
"""The Chu root of a digipeater's relay words (ADR-0152 §2.6): of the odd roots, 13 keeps a relay
word furthest from every other word (a real correlation of 0.252 at most, against 0.29 to 0.5)."""


def word_codebook(length: int) -> ComplexArray:
    """The frame words (ADR-0116 §8.2): ``8·length`` words of ``length`` symbols. Word ``k`` under
    ``4·length`` is the Walsh-Hadamard row ``k mod length`` turned a quarter ``k // length``
    times, chip by chip times a Chu sequence of root 3 so that every word's spectrum is flat; any
    two of them are ``2·length`` apart in squared distance or more. The next ``4·length`` are the
    same rows over a Chu sequence of root :data:`RELAY_ROOT`: a digipeater's relay of the word
    ``k − 4·length`` (ADR-0152 §2.6), at least ``1.49·length`` from every other word."""
    if length < 1 or length & (length - 1):
        raise ValueError("a frame word's length is a power of two")
    i = np.arange(length)
    # Sylvester's Hadamard matrix: (-1) to the number of bits row and column share
    shared = np.bitwise_and(i[:, None], i[None, :])
    ones = np.array([bin(int(v)).count("1") for v in shared.ravel()]).reshape(length, length)
    signs = np.where(ones % 2 == 0, 1.0, -1.0)
    turns = np.array([1, 1j, -1, -1j])
    words = [t * signs * chu(length, root)[None, :] for root in (3, RELAY_ROOT) for t in turns]
    return np.asarray(np.concatenate(words), dtype=np.complex128)


def _ortho_fft(x: ComplexArray) -> ComplexArray:
    return np.asarray(np.fft.fft(x, norm="ortho"), dtype=np.complex128)


def _ortho_ifft(x: ComplexArray) -> ComplexArray:
    return np.asarray(np.fft.ifft(x, norm="ortho"), dtype=np.complex128)


def _sinc_interp(z: ComplexArray, positions: FloatArray, half: int = 8) -> ComplexArray:
    """Windowed-sinc interpolation of an oversampled signal at fractional positions."""
    p = np.asarray(positions, dtype=np.float64)
    base = np.floor(p).astype(np.int64)
    frac = p - base
    k = np.arange(-half + 1, half + 1)
    idx = np.clip(base[:, None] + k[None, :], 0, len(z) - 1)
    d = frac[:, None] - k[None, :]
    w = np.sinc(d) * np.cos(math.pi * d / (2 * half)) ** 2
    out = (z[idx] * w).sum(axis=1)
    return np.asarray(out, dtype=np.complex128)


def _peak(c: FloatArray) -> float:
    """The fractional position of the largest value, by a parabola through it and its
    neighbours."""
    i = int(np.argmax(c))
    if 0 < i < len(c) - 1:
        a, b, d = c[i - 1], c[i], c[i + 1]
        den = a - 2 * b + d
        if den < 0:
            return i + 0.5 * (a - d) / den
    return float(i)


def _robust_line(x: FloatArray, y: FloatArray, tolerance: float) -> tuple[float, float]:
    """A least-squares line through the points, refitted without those off it by more than
    ``tolerance``."""
    keep = np.ones(len(x), dtype=bool)
    slope, icept = 0.0, float(np.median(y))
    for _ in range(3):
        if keep.sum() >= 2:
            slope, icept = (float(v) for v in np.polyfit(x[keep], y[keep], 1))
        elif keep.sum() == 1:
            slope, icept = 0.0, float(y[keep][0])
        r = np.abs(y - (slope * x + icept))
        new = r <= max(tolerance, float(np.median(r)) * 3)
        if np.array_equal(new, keep):
            break
        keep = new
    return slope, icept


def _smooth_noise(
    level: FloatArray, freq: FloatArray, weight: FloatArray | None = None
) -> FloatArray:
    """A noise spectrum read from few samples a bin: a quadratic in frequency fitted to the
    logarithm (an FM discriminator's noise is a power law of frequency, the radio's filters
    bend it smoothly), never more than 20 dB from the median."""
    lv = np.log(np.maximum(level, 1e-12))
    f = (freq - freq.mean()) / max(float(np.ptp(freq)), 1e-9)
    w = np.ones_like(lv) if weight is None else weight
    coef = np.polyfit(f, lv, 2, w=w)
    fit = np.polyval(coef, f)
    med = float(np.median(lv))
    fit = np.clip(fit, med - 2.3, med + 2.3)
    # the log of an exponential's samples reads 0.577 nepers low on average
    return np.asarray(np.exp(fit + 0.5772), dtype=np.float64)


def blank_clicks(audio: FloatArray, threshold_db: float = 13.0, window: int = 48) -> FloatArray:
    """FM clicks blanked: a millisecond whose power stands ``threshold_db`` over the median
    millisecond's is set to zero, with its neighbours. The same for every candidate."""
    x = np.asarray(audio, dtype=np.float64).copy()
    n = len(x) // window
    if n < 3:
        return x
    p = (x[: n * window].reshape(n, window) ** 2).mean(axis=1)
    med = float(np.median(p[p > 0])) if np.any(p > 0) else 0.0
    if med <= 0:
        return x
    hot = p > med * 10 ** (threshold_db / 10)
    hot = hot | np.roll(hot, 1) | np.roll(hot, -1)
    for i in np.flatnonzero(hot):
        x[i * window : (i + 1) * window] = 0.0
    return x


@dataclass(frozen=True)
class Received:
    """What a receiver hands the decoder for a transmission: per block, the data symbols as
    equalised (unit mean power where sent) and the noise variance each carries; the SNR the
    receiver read from its pilots; and the timing it found."""

    symbols: list[ComplexArray]
    noise_var: list[FloatArray]
    snr_db: float
    start: float
    clock_ppm: float
    word: int | None = None
    """The frame word's value (:func:`word_codebook`), when the transmission has one."""
    word_margin: float = 0.0
    """How far the best word stands above the next, per symbol, in units of the symbols' power:
    1 for a clean word, near 0 for a guess."""


# ── Candidate A: SC-FDE ────────────────────────────────────────────────


@dataclass(frozen=True)
class ScFdeParams:
    rate: float = 2000.0
    """Symbol rate, Bd."""
    centre_hz: float = 1650.0
    alpha: float = 0.2
    n: int = 512
    """Block length in symbols, the UW included."""
    guard: int = 32
    """UW length: the cyclic prefix and pilot of each block."""
    sync: int = 64
    """Length of each of the preamble's two repeated sync sequences."""
    word: int = 0
    """Length of the frame word that follows the preamble (ADR-0116 §8.2), in symbols; the UW
    after it makes it a block of its own. 0: no word (the transmissions Gate 3 measured)."""

    @property
    def data(self) -> int:
        return self.n - self.guard

    @property
    def low_hz(self) -> float:
        return self.centre_hz - self.rate * (1 + self.alpha) / 2

    @property
    def high_hz(self) -> float:
        return self.centre_hz + self.rate * (1 + self.alpha) / 2

    @property
    def preamble_s(self) -> float:
        return (self.guard + 2 * self.sync + self.guard) / self.rate

    @property
    def word_block(self) -> int:
        """Symbols the frame word's block takes, its UW included: 0 when there is no word."""
        return self.word + self.guard if self.word else 0

    @property
    def block_s(self) -> float:
        return self.n / self.rate

    def symbol_rate(self) -> float:
        """Data symbols a second in a long transmission."""
        return self.data / self.block_s


SCFDE_VOICE = ScFdeParams()
SCFDE_NARROW = ScFdeParams(rate=1600.0, centre_hz=1650.0)
SCFDE_FLAT = ScFdeParams(rate=4000.0, centre_hz=2700.0)


class ScFde:
    """Candidate A as shipped (ADR-0116 §8.1).

    The transmitter shapes the symbols with a root-raised-cosine filter at the audio rate,
    ``FS / rate`` samples a symbol, and the receiver filters the mixed-down audio with the same
    filter and keeps every ``decimation``-th sample, ``sps`` a symbol. Both ratios are whole
    numbers, so the port computes the same filter (no resampler between the two)."""

    def __init__(self, p: ScFdeParams = SCFDE_VOICE) -> None:
        self.p = p
        self.uw = chu(p.guard, 1)
        self.sync = chu(p.sync, 1)
        self.words = word_codebook(p.word) if p.word else np.zeros((0, 0), dtype=np.complex128)
        audio_sps = FS / p.rate
        if abs(audio_sps - round(audio_sps)) > 1e-9:
            raise ValueError(f"rate {p.rate} is not a whole number of samples at {FS}")
        self.audio_sps = round(audio_sps)
        # the fewest samples a symbol, four or more, that divide the audio's
        self.sps = next(k for k in range(SPS, self.audio_sps + 1) if self.audio_sps % k == 0)
        self.decimation = self.audio_sps // self.sps
        self.audio_taps = rrc_taps(p.alpha, self.audio_sps, SPAN)
        self.taps = rrc_taps(p.alpha, self.sps, SPAN)
        self._up = self.decimation
        self._down = 1

    # transmit

    def symbols(self, blocks: list[ComplexArray], word: int | None = None) -> ComplexArray:
        """The transmission's symbols: the sync's cyclic prefix, the sync twice, a UW, the
        frame word and a UW when the profile has one, and each block's data followed by a
        UW."""
        p = self.p
        parts = [self.sync[-p.guard :], self.sync, self.sync, self.uw]
        if p.word:
            if word is None or not 0 <= word < len(self.words):
                raise ValueError(f"a frame word from 0 to {len(self.words) - 1}, not {word}")
            parts += [self.words[word], self.uw]
        elif word is not None:
            raise ValueError("this profile has no frame word")
        for b in blocks:
            if len(b) != p.data:
                raise ValueError(f"a block carries {p.data} symbols, not {len(b)}")
            parts += [np.asarray(b, dtype=np.complex128), self.uw]
        return np.concatenate(parts)

    def audio(self, blocks: list[ComplexArray], word: int | None = None) -> FloatArray:
        """The transmission's audio, unit RMS for unit-power symbols: the filter has unit
        energy at ``audio_sps`` samples a symbol, and the real part of the carrier halves the
        power, so the scale is ``sqrt(2·audio_sps)``. Fixed, so the level does not depend on
        what a transmission carries."""
        s = self.symbols(blocks, word)
        up = np.zeros(len(s) * self.audio_sps, dtype=np.complex128)
        up[:: self.audio_sps] = s
        bb = np.convolve(up, self.audio_taps)
        t = np.arange(len(bb)) / FS
        x = np.real(bb * np.exp(2j * math.pi * self.p.centre_hz * t))
        return np.asarray(x * math.sqrt(2.0 * self.audio_sps), dtype=np.float64)

    def length(self, n_blocks: int) -> int:
        """Audio samples of a transmission of ``n_blocks`` (the filter's tails included)."""
        p = self.p
        n_sym = 2 * p.guard + 2 * p.sync + p.word_block + n_blocks * p.n
        return n_sym * self.audio_sps + len(self.audio_taps) - 1

    # receive

    def _baseband(self, audio: FloatArray) -> ComplexArray:
        """The audio mixed down, filtered by the matched filter and decimated to ``sps``
        samples a symbol. Output ``k`` is the full-rate filter's output at audio sample
        ``k·decimation``."""
        t = np.arange(len(audio)) / FS
        y = 2.0 * np.asarray(audio, dtype=np.float64) * np.exp(-2j * math.pi * self.p.centre_hz * t)
        z = signal.fftconvolve(y, self.audio_taps, mode="full")[:: self.decimation]
        return np.asarray(z, dtype=np.complex128)

    def receive(
        self, audio: FloatArray, start: int, n_blocks: int, search_s: float = 0.05
    ) -> Received | None:
        """The blocks of a transmission whose sample ``start`` is known, or None when the
        channel estimate carries nothing (silence, a closed squelch)."""
        p = self.p
        z = self._baseband(audio)
        # the RRC filter's delay twice (transmit and receive), at self.sps samples a symbol
        delay = len(self.taps) - 1
        nominal = start * self._down / self._up + delay
        # timing: the two sync sequences, searched around where they should be
        ref = np.zeros(2 * p.sync * self.sps, dtype=np.complex128)
        ref[:: self.sps] = np.concatenate([self.sync, self.sync])
        first_sync = nominal + p.guard * self.sps
        span = int(search_s * p.rate * self.sps)
        lo = max(0, int(first_sync) - span)
        hi = min(len(z) - len(ref), int(first_sync) + span)
        seg = z[lo : hi + len(ref)]
        c = np.abs(signal.correlate(seg, ref, mode="valid", method="fft"))
        t_sync = lo + _peak(c)
        # the UWs: each found near where a fixed clock puts it, then one line through them
        base = p.guard + 2 * p.sync
        wb = p.word_block
        uw_at = np.array(
            ([base] if wb else []) + [base + wb + i * p.n for i in range(n_blocks + 1)],
            dtype=np.float64,
        )
        origin = t_sync - p.guard * self.sps  # sample of symbol 0 (the sync's prefix)
        ref_uw = np.zeros(p.guard * self.sps, dtype=np.complex128)
        ref_uw[:: self.sps] = self.uw
        slope = float(self.sps)
        icept = origin
        found = []
        for i, k in enumerate(uw_at):
            guess = icept + slope * k
            a = round(guess) - 2 * self.sps
            if a < 0 or a + len(ref_uw) + 4 * self.sps > len(z):
                found.append(np.nan)
                continue
            cc = np.abs(
                signal.correlate(z[a : a + len(ref_uw) + 4 * self.sps], ref_uw, mode="valid")
            )
            found.append(a + _peak(cc))
            if i >= 3:
                ok = ~np.isnan(found)
                slope, icept = _robust_line(uw_at[: i + 1][ok], np.array(found)[ok], 1.0)
        found_a = np.array(found)
        ok = ~np.isnan(found_a)
        anchors = np.concatenate([[p.guard], uw_at[ok]])
        values = np.concatenate([[t_sync], found_a[ok]])
        slope, icept = _robust_line(anchors, values, 1.0)
        n_sym = p.guard * 2 + 2 * p.sync + wb + n_blocks * p.n
        r = _sinc_interp(z, np.asarray(icept + slope * np.arange(n_sym), dtype=np.float64))
        # a clock off by ε moves the carrier by ε·fc: the UWs' phases, one line through them
        uw_ph = []
        for k in uw_at:
            kk = int(k)
            uw_ph.append(np.angle(np.sum(r[kk : kk + p.guard] * np.conj(self.uw))))
        if len(uw_ph) >= 2:
            ph = np.unwrap(np.array(uw_ph))
            w_slope, _ = _robust_line(uw_at, ph, 0.5)
            r = r * np.exp(-1j * w_slope * np.arange(n_sym))
        # channel and noise from the two sync periods, at symbol spacing
        s0 = p.guard
        y1 = _ortho_fft(r[s0 : s0 + p.sync])
        y2 = _ortho_fft(r[s0 + p.sync : s0 + 2 * p.sync])
        sf = _ortho_fft(self.sync)
        h_s = (y1 + y2) / 2 / sf
        noise_s = np.abs(y1 - y2) ** 2 / 2 / np.abs(sf) ** 2
        # the impulse response, kept inside a window as long as the guard and a half
        h_t = np.fft.ifft(h_s)
        pre, post = p.guard // 4, p.guard + p.guard // 4
        f_s = np.fft.fftfreq(p.sync)
        level = _smooth_noise(noise_s, f_s, weight=np.abs(sf))
        order = np.argsort(f_s)

        def equalised(a: int, m: int) -> tuple[ComplexArray, float, float] | None:
            """The ``m`` symbols from ``r[a]`` (a block whose last ``guard`` are the UW),
            equalised and turned by the UW's gain, with the UW's error and the MMSE's own."""
            h_full = np.zeros(m, dtype=np.complex128)
            h_full[:post] = h_t[:post]
            h_full[-pre:] = h_t[-pre:]
            h = np.fft.fft(h_full)
            f_n = np.fft.fftfreq(m)
            noise = np.interp(f_n, f_s[order], level[order])
            y = _ortho_fft(r[a : a + m])
            w = np.conj(h) / (np.abs(h) ** 2 + noise)
            mu = float(np.mean(np.real(w * h)))
            if not mu > 1e-12:
                return None
            x = _ortho_ifft(w * y) / mu
            g = np.sum(x[-p.guard :] * np.conj(self.uw)) / p.guard
            x = x / g
            err = float(np.mean(np.abs(x[-p.guard :] - self.uw) ** 2))
            return x, err, (1 - mu) / mu

        word: int | None = None
        word_margin = 0.0
        if wb:
            got = equalised(base + p.guard, wb)
            if got is None:
                return None
            scores = np.real(np.conj(self.words) @ got[0][: p.word]) / p.word
            best = np.argsort(scores)[::-1]
            word = int(best[0])
            word_margin = float(scores[best[0]] - scores[best[1]])
        symbols = []
        noises = []
        for b in range(n_blocks):
            got = equalised(base + p.guard + wb + b * p.n, p.n)
            if got is None:
                return None
            x, err, model = got
            symbols.append(x[: p.data])
            noises.append(np.array([err, model]))
        errs = np.array([e[0] for e in noises])
        models = np.array([e[1] for e in noises])
        # the UW's error is read from 32 symbols: one scale for the transmission from the
        # median block, and a block's own only where it stands well above it (a click)
        scale = max(1.0, float(np.median(errs / models)))
        out_noise = []
        for e, m in zip(errs, models, strict=True):
            v = m * scale
            if e > 4 * v:
                v = e
            out_noise.append(np.full(p.data, v))
        snr = -10 * math.log10(max(float(np.median(models * scale)), 1e-12))
        start_s = (icept - delay) * self._up / self._down
        return Received(
            symbols,
            out_noise,
            snr,
            float(start_s),
            (slope / self.sps - 1) * 1e6,
            word,
            word_margin,
        )


# ── Candidate B: CP-OFDM ───────────────────────────────────────────────


@dataclass(frozen=True)
class OfdmParams:
    spacing: float = 40.0
    low_hz: float = 450.0
    high_hz: float = 2850.0
    cp_s: float = 0.016
    pilot_every: int = 4
    clip_db: float | None = 9.0
    """Peak reduction: the audio clipped at this many dB over its RMS and filtered back to
    the carriers, three passes (None: none)."""

    @property
    def nfft(self) -> int:
        return round(FS / self.spacing)

    @property
    def cp(self) -> int:
        return round(self.cp_s * FS)

    @property
    def carriers(self) -> NDArray[np.int64]:
        k0 = math.ceil(self.low_hz / self.spacing)
        k1 = math.floor(self.high_hz / self.spacing)
        return np.arange(k0, k1 + 1)

    @property
    def pilots(self) -> NDArray[np.int64]:
        n = len(self.carriers)
        idx = list(range(0, n, self.pilot_every))
        if idx[-1] != n - 1:
            idx.append(n - 1)
        return np.array(idx)

    @property
    def data_index(self) -> NDArray[np.int64]:
        mask = np.ones(len(self.carriers), dtype=bool)
        mask[self.pilots] = False
        return np.flatnonzero(mask)

    @property
    def symbol_s(self) -> float:
        return (self.nfft + self.cp) / FS

    def symbol_rate(self) -> float:
        return len(self.data_index) / self.symbol_s

    @property
    def preamble_s(self) -> float:
        return 2 * self.symbol_s


OFDM_VOICE = OfdmParams()
"""Candidate B as ADR-0116 §3 registers it: 40 Hz carriers, A's guard as the prefix."""
OFDM_VOICE_FINE = OfdmParams(spacing=10.0, pilot_every=8)
"""B′, informative only: 10 Hz carriers, so the same prefix costs a seventh of the time."""
OFDM_NARROW = OfdmParams(low_hz=690.0, high_hz=2610.0)
OFDM_FLAT = OfdmParams(low_hz=300.0, high_hz=5100.0, cp_s=0.008)


class CpOfdm:
    def __init__(self, p: OfdmParams = OFDM_VOICE, seed: int = 7) -> None:
        self.p = p
        rng = np.random.default_rng(seed)
        nc = len(p.carriers)
        qpsk = (1 - 2 * rng.integers(0, 2, (3, nc))) + 1j * (1 - 2 * rng.integers(0, 2, (3, nc)))
        self.preamble = qpsk[:2] / math.sqrt(2)
        self.pilot = qpsk[2][p.pilots] / math.sqrt(2)

    def _time(self, grid: ComplexArray) -> FloatArray:
        """Real symbols (without prefix) from rows of carrier values."""
        p = self.p
        spec = np.zeros((grid.shape[0], p.nfft // 2 + 1), dtype=np.complex128)
        spec[:, p.carriers] = grid
        return np.asarray(np.fft.irfft(spec, n=p.nfft, axis=1), dtype=np.float64)

    def _clip(self, t: FloatArray) -> FloatArray:
        p = self.p
        if p.clip_db is None:
            return t
        rms = math.sqrt(float(np.mean(t**2)))
        thr = rms * 10 ** (p.clip_db / 20)
        y = t
        for _ in range(3):
            y = np.clip(y, -thr, thr)
            spec = np.fft.rfft(y, axis=1)
            keep = np.zeros(spec.shape[1], dtype=bool)
            keep[p.carriers] = True
            spec[:, ~keep] = 0
            y = np.fft.irfft(spec, n=p.nfft, axis=1)
        return np.asarray(y * rms / math.sqrt(float(np.mean(y**2))), dtype=np.float64)

    def grid(self, data: ComplexArray) -> ComplexArray:
        """Rows of carrier values: the preamble's two, then the data with pilots."""
        p = self.p
        nd = len(p.data_index)
        if len(data) % nd:
            raise ValueError(f"data fills whole symbols of {nd}")
        rows = data.reshape(-1, nd)
        g = np.zeros((rows.shape[0], len(p.carriers)), dtype=np.complex128)
        g[:, p.data_index] = rows
        g[:, p.pilots] = self.pilot
        return np.vstack([self.preamble, g])

    def audio(self, data: ComplexArray) -> FloatArray:
        p = self.p
        g = self.grid(data)
        t = self._time(g)
        t = np.vstack([t[:2], self._clip(t[2:])]) if len(t) > 2 else t
        with_cp = np.hstack([t[:, -p.cp :], t])
        x = with_cp.reshape(-1)
        return np.asarray(x / math.sqrt(float(np.mean(x**2))), dtype=np.float64)

    def length(self, n_symbols: int) -> int:
        return (n_symbols + 2) * (self.p.nfft + self.p.cp)

    def _smooth(self, h: ComplexArray, back: int) -> ComplexArray:
        p = self.p
        k = p.carriers.astype(np.float64)
        span = len(k) * p.spacing / FS  # carriers' bandwidth, cycles a sample
        n_delay = math.ceil((p.cp + back) * span) + 2
        if n_delay >= len(k):
            return h
        delays = np.linspace(-back, p.cp, n_delay)
        basis = np.exp(-2j * math.pi * np.outer(k, delays) / p.nfft)
        c, *_ = np.linalg.lstsq(basis, h, rcond=None)
        return np.asarray(basis @ c, dtype=np.complex128)

    def receive(
        self, audio: FloatArray, start: int, n_symbols: int, search_s: float = 0.05
    ) -> Received:
        p = self.p
        step = p.nfft + p.cp
        ref = self._time(np.asarray(self.preamble, dtype=np.complex128)).reshape(
            -1
        )  # both preamble symbols, without prefixes
        # the preamble's two symbols with the second's prefix between them
        ref = np.concatenate([ref[: p.nfft], ref[-p.cp :], ref[p.nfft :]])
        span = int(search_s * FS)
        lo = max(0, start + p.cp - span)
        hi = min(len(audio) - len(ref), start + p.cp + span)
        c = np.abs(signal.correlate(audio[lo : hi + len(ref)], ref, mode="valid", method="fft"))
        t0 = lo + _peak(c) - p.cp  # where symbol 0's prefix starts
        # take each symbol's FFT window a quarter of the prefix early: what echo the radio's
        # filters leave falls inside the prefix
        back = p.cp // 4
        total = n_symbols + 2
        k = p.carriers
        win_at = t0 + p.cp - back + step * np.arange(total)
        y = np.empty((total, len(k)), dtype=np.complex128)
        frac_all = np.empty(total)
        for i, w in enumerate(win_at):
            a = math.floor(w)
            frac_all[i] = w - a
            seg = audio[a : a + p.nfft]
            if len(seg) < p.nfft:
                seg = np.pad(seg, (0, p.nfft - len(seg)))
            y[i] = np.fft.rfft(seg)[k]
        # a fractional start is a phase ramp across the carriers
        y = y * np.exp(2j * math.pi * np.outer(frac_all, k) / p.nfft)
        # the common reference: the preamble
        h0 = y[:2] / self.preamble
        # the response is smooth across the carriers: projected onto the delays the prefix
        # spans (the same effort as A's impulse kept inside its guard)
        h = self._smooth(np.asarray(h0.mean(axis=0), dtype=np.complex128), back)
        # per symbol: the pilots against the reference give timing (a phase slope) and a
        # common phase; one line through the slopes follows the clock
        pk = k[p.pilots].astype(np.float64)
        slopes = np.zeros(total)
        phases = np.zeros(total)
        for i in range(2, total):
            ratio = y[i, p.pilots] / (h[p.pilots] * self.pilot)
            ang = np.unwrap(np.angle(ratio))
            s, c0 = np.polyfit(pk, ang, 1)
            slopes[i] = s
            phases[i] = c0
        idx = np.arange(2, total, dtype=np.float64)
        if total > 3:
            sl, ic = _robust_line(idx, slopes[2:], 0.002)
        else:
            sl, ic = 0.0, float(slopes[2]) if total > 2 else 0.0
        clock_ppm = -sl * p.nfft / (2 * math.pi) / step * 1e6
        # noise per carrier: the preamble's difference, smoothed across the band
        level = _smooth_noise(np.abs(h0[0] - h0[1]) ** 2 / 2, k.astype(np.float64))
        out_sym: list[ComplexArray] = []
        out_noise: list[FloatArray] = []
        errs = []
        for i in range(2, total):
            s = sl * i + ic
            rot = np.exp(1j * (s * k))
            ratio = y[i, p.pilots] / (h[p.pilots] * rot[p.pilots] * self.pilot)
            common = np.angle(np.mean(ratio))
            hi_ = h * rot * np.exp(1j * common)
            x = y[i] / hi_
            nv = level / np.abs(hi_) ** 2
            e = np.abs(x[p.pilots] - self.pilot) ** 2 / nv[p.pilots]
            errs.append(float(np.mean(e)))
            out_sym.append(x[p.data_index])
            out_noise.append(nv[p.data_index])
        e_arr = np.array(errs)
        scale = max(1.0, float(np.median(e_arr)))
        for j, e in enumerate(e_arr):
            f = scale if e <= 4 * scale else e
            out_noise[j] = out_noise[j] * f
        mean_nv = float(np.median([np.mean(nv) for nv in out_noise])) if out_noise else 1.0
        snr = -10 * math.log10(max(mean_nv, 1e-12))
        return Received(out_sym, out_noise, snr, float(t0), clock_ppm)


# ── Candidate C: 4-level CPFSK, the floor ─────────────────────────────


@dataclass(frozen=True)
class FskParams:
    rate: float = 400.0
    tones: tuple[float, ...] = (1050.0, 1450.0, 1850.0, 2250.0)
    preamble: int = 32

    @property
    def sps(self) -> int:
        return round(FS / self.rate)

    def symbol_rate(self) -> float:
        return self.rate


FSK_VOICE = FskParams()

GRAY4 = np.array([0, 1, 3, 2])
"""Tone of each two-bit label: Gray order, so a neighbouring tone costs one bit."""


class Cpfsk4:
    def __init__(self, p: FskParams = FSK_VOICE, seed: int = 11) -> None:
        self.p = p
        rng = np.random.default_rng(seed)
        self.training = rng.integers(0, 4, p.preamble)
        self.training[:4] = [0, 1, 2, 3]

    def tones_of(self, bits: NDArray[np.integer]) -> NDArray[np.int64]:
        b = np.asarray(bits).reshape(-1, 2).astype(np.int64)
        return np.asarray(GRAY4[b[:, 0] * 2 + b[:, 1]], dtype=np.int64)

    def audio(self, bits: NDArray[np.integer]) -> FloatArray:
        p = self.p
        sym = np.concatenate([self.training, self.tones_of(bits)])
        f = np.repeat(np.array(p.tones)[sym], p.sps)
        phase = 2 * math.pi * np.cumsum(f) / FS
        x = np.sin(phase)
        return np.asarray(x * math.sqrt(2), dtype=np.float64)

    def length(self, n_symbols: int) -> int:
        return (n_symbols + self.p.preamble) * self.p.sps

    def _energies(self, audio: FloatArray, at: FloatArray) -> ComplexArray:
        """Each tone's complex correlation over each symbol starting at ``at``."""
        p = self.p
        n = np.arange(p.sps)
        refs = np.exp(-2j * math.pi * np.outer(n, p.tones) / FS)
        base = np.round(np.asarray(at)).astype(np.int64)
        idx = np.clip(base[:, None] + n[None, :], 0, len(audio) - 1)
        seg = np.where(base[:, None] + n[None, :] < len(audio), audio[idx], 0.0)
        return np.asarray(seg @ refs / p.sps, dtype=np.complex128)

    def receive(
        self, audio: FloatArray, start: int, n_symbols: int, search_s: float = 0.03
    ) -> tuple[FloatArray, float]:
        """LLRs of the data's bits (positive for 0) and the SNR read from the training."""
        p = self.p
        # timing: the training's energy pattern, searched around the nominal start
        span = int(search_s * FS)
        best, best_at = -1.0, start
        cand = range(max(0, start - span), start + span + 1, 4)
        for a in cand:
            e = np.abs(self._energies(audio, a + p.sps * np.arange(p.preamble, dtype=np.float64)))
            score = float(np.sum(e[np.arange(p.preamble), self.training]) - np.sum(e) / 4)
            if score > best:
                best, best_at = score, a
        for a in range(best_at - 3, best_at + 4):
            e = np.abs(self._energies(audio, a + p.sps * np.arange(p.preamble, dtype=np.float64)))
            score = float(np.sum(e[np.arange(p.preamble), self.training]) - np.sum(e) / 4)
            if score > best:
                best, best_at = score, a
        # tone amplitudes and noise from the training
        e = self._energies(audio, best_at + p.sps * np.arange(p.preamble, dtype=np.float64))
        sent = np.zeros((p.preamble, 4), dtype=bool)
        sent[np.arange(p.preamble), self.training] = True
        amp = np.array([np.mean(np.abs(e[sent[:, j], j])) for j in range(4)])
        noise = float(np.mean(np.abs(e[~sent]) ** 2))
        # the data, its timing re-searched every 32 symbols by the symbols' own energy
        pos = float(best_at + p.sps * p.preamble)
        rows = []
        i = 0
        while i < n_symbols:
            m = min(32, n_symbols - i)
            scores = []
            for d in range(-3, 4):
                ee = np.abs(self._energies(audio, pos + d + p.sps * np.arange(m, dtype=np.float64)))
                scores.append(float(np.sum(ee.max(axis=1))))
            d = int(np.argmax(scores)) - 3
            pos += d
            rows.append(self._energies(audio, pos + p.sps * np.arange(m, dtype=np.float64)))
            pos += p.sps * m
            i += m
        r = np.abs(np.vstack(rows))
        # noncoherent likelihood of each tone: log I0(2 A |r| / N0)
        x = 2 * amp[None, :] * r / max(noise, 1e-12)
        ll = np.log(i0e(x)) + x
        # bit LLRs, max-log over the tones with each label
        labels = np.zeros((4, 2), dtype=np.int64)
        for lab in range(4):
            labels[GRAY4[lab]] = [lab >> 1, lab & 1]
        out = np.empty((len(r), 2))
        for bit in range(2):
            z = labels[:, bit] == 0
            out[:, bit] = ll[:, z].max(axis=1) - ll[:, ~z].max(axis=1)
        snr = 10 * math.log10(max(float(np.mean(amp**2)) / max(noise, 1e-12), 1e-12))
        return out.reshape(-1), snr
