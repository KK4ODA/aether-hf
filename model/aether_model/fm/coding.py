"""Aether FM's constellations, rungs and codewords (ADR-0116 §2, §4.4).

The code is NR LDPC from ``aether_model.fec``, as on HF (ADR-0116 §2). One codeword fills one
block of data symbols: ``E = data_symbols · bits_per_symbol`` coded bits, rate-matched from a
K′-bit information block (payload and CRC-24). Coded bits are interleaved by HF's coprime
stride (``aether_model.frame.codec``) and Gray-mapped.

The constellations are TS 38.211 §5.1's: QPSK to 64-QAM from HF's
:mod:`aether_model.phy.constellation`, 256-QAM by §5.1.6's formula here, and π/2-BPSK (§5.1.2:
BPSK turned a quarter more each symbol, ``(1 + j)/√2`` rotations), which keeps a single
carrier's envelope low. All have unit mean power; LLRs are max-log, positive for bit 0.
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from fractions import Fraction
from functools import cache

import numpy as np
from numpy.typing import NDArray

from aether_model.fec.nr_ldpc import FILLER_LLR, RateMatcher, nr_ldpc_code, select_lifting_size
from aether_model.frame.codec import coprime_stride
from aether_model.frame.modes import PAYLOAD_CRC, select_base_graph

BitArray = NDArray[np.uint8]
FloatArray = NDArray[np.float64]
ComplexArray = NDArray[np.complex128]

MODULATIONS = ("pi2bpsk", "qpsk", "qam16", "qam64", "qam256")
BITS = {"pi2bpsk": 1, "qpsk": 2, "qam16": 4, "qam64": 6, "qam256": 8}

EXPERIMENTAL_MODULATIONS = ("psk8", "apsk16", "apsk32", "apsk64")
"""Bench candidates for an experimental ladder (``docs/research/aether-fm/
12-experimental-waveforms.md``): none is on :data:`LADDER`."""
BITS.update({"psk8": 3, "apsk16": 4, "apsk32": 5, "apsk64": 6})

APSK_RINGS: dict[str, tuple[tuple[int, float], ...]] = {
    "apsk16": ((4, 1.0), (12, 2.85)),
    "apsk32": ((4, 1.0), (12, 2.84), (16, 5.27)),
    "apsk64": ((4, 1.0), (12, 2.4), (20, 4.3), (28, 7.0)),
}
"""Points and radius of each ring, inner first: DVB-S2's 16- and 32-APSK and DVB-S2X's
4+12+20+28 64-APSK, with the ratios NewModem V5's frame specification states for every code
rate of an order."""

APSK_LABEL_SNR_DB = {"apsk16": 11.0, "apsk32": 14.0, "apsk64": 17.0}
"""The operating point the labels are optimised at (Es/N0, near the 3/4 rung's need)."""


def _bits_of(index: NDArray[np.integer], m: int) -> BitArray:
    shifts = np.arange(m - 1, -1, -1)
    return ((index[:, None] >> shifts[None, :]) & 1).astype(np.uint8)


def _points(name: str) -> ComplexArray:
    """Every point by its label (MSB first), TS 38.211 §5.1; π/2-BPSK before its rotation."""
    m = BITS[name]
    b = _bits_of(np.arange(2**m), m).astype(np.float64)
    s = 1.0 - 2.0 * b
    if name == "pi2bpsk":
        return np.asarray((s[:, 0] + 1j * s[:, 0]) / math.sqrt(2.0), dtype=np.complex128)
    if name == "qpsk":
        return np.asarray((s[:, 0] + 1j * s[:, 1]) / math.sqrt(2.0), dtype=np.complex128)
    if name == "qam16":
        i = s[:, 0] * (2.0 - s[:, 2])
        q = s[:, 1] * (2.0 - s[:, 3])
        return np.asarray((i + 1j * q) / math.sqrt(10.0), dtype=np.complex128)
    if name == "qam64":
        i = s[:, 0] * (4.0 - s[:, 2] * (2.0 - s[:, 4]))
        q = s[:, 1] * (4.0 - s[:, 3] * (2.0 - s[:, 5]))
        return np.asarray((i + 1j * q) / math.sqrt(42.0), dtype=np.complex128)
    if name == "qam256":  # 38.211 5.1.6
        i = s[:, 0] * (8.0 - s[:, 2] * (4.0 - s[:, 4] * (2.0 - s[:, 6])))
        q = s[:, 1] * (8.0 - s[:, 3] * (4.0 - s[:, 5] * (2.0 - s[:, 7])))
        return np.asarray((i + 1j * q) / math.sqrt(170.0), dtype=np.complex128)
    return _experimental_points(name)


def _experimental_points(name: str) -> ComplexArray:
    """8-PSK (Gray) and the DVB-S2 APSK rings: the experimental ladder's bench only."""
    if name == "psk8":
        g = np.arange(8) ^ (np.arange(8) >> 1)  # Gray: position k holds label g[k]
        out = np.empty(8, dtype=np.complex128)
        out[g] = np.exp(1j * (math.pi / 8 + 2 * math.pi * np.arange(8) / 8))
        return out
    if name in APSK_RINGS:
        return _apsk_points(name)
    raise ValueError(f"unknown modulation {name}")


def _apsk_geometry(name: str) -> ComplexArray:
    """The points in quadrant order: each ring's points a quadrant, symmetric about the
    quadrant's diagonal, at unit mean power."""
    pts = []
    for n, r in APSK_RINGS[name]:
        q = n // 4
        for k in range(n):
            pts.append(r * np.exp(1j * (math.pi / (2 * q) * (k + 0.5))))
    x = np.asarray(pts, dtype=np.complex128)
    return np.asarray(x / math.sqrt(float(np.mean(np.abs(x) ** 2))), dtype=np.complex128)


def _quadrant(z: ComplexArray) -> NDArray[np.int64]:
    a = np.mod(np.angle(z), 2 * math.pi)
    return np.asarray(np.floor(a / (math.pi / 2)).astype(np.int64) % 4)


def _bicm_cost(x: ComplexArray, labels: NDArray[np.int64], m: int, n0: float) -> float:
    """The binary switching algorithm's cost: for each bit, the pairwise error terms between
    points whose labels differ in it (a bound on the BICM bit error)."""
    d2 = np.abs(x[:, None] - x[None, :]) ** 2
    w = np.exp(-d2 / (4 * n0))
    diff = labels[:, None] ^ labels[None, :]
    cost = 0.0
    for i in range(m):
        cost += float(w[((diff >> i) & 1) == 1].sum())
    return cost


@cache
def _apsk_points(name: str) -> ComplexArray:
    """APSK points indexed by label. The label's first two bits name the quadrant (Gray, as the
    QAMs do); the others, inside the quadrant, are chosen by pairwise swaps that lower
    :func:`_bicm_cost` at :data:`APSK_LABEL_SNR_DB`, from a fixed start (deterministic)."""
    m = BITS[name]
    x = _apsk_geometry(name)
    quad = _quadrant(x)
    gray = np.array([0, 1, 3, 2])
    labels = np.empty(len(x), dtype=np.int64)
    inner = m - 2
    for q in range(4):
        idx = np.flatnonzero(quad == q)
        idx = idx[
            np.argsort(np.abs(x[idx]) * 100 + np.angle(x[idx] * np.exp(-1j * q * math.pi / 2)))
        ]
        sub = np.arange(len(idx)) ^ (np.arange(len(idx)) >> 1)
        labels[idx] = (gray[q] << inner) | sub
    n0 = 10 ** (-APSK_LABEL_SNR_DB[name] / 10)
    best = _bicm_cost(x, labels, m, n0)
    improved = True
    while improved:
        improved = False
        for q in range(4):
            idx = np.flatnonzero(quad == q)
            for a in range(len(idx)):
                for b in range(a + 1, len(idx)):
                    i, j = idx[a], idx[b]
                    labels[i], labels[j] = labels[j], labels[i]
                    c = _bicm_cost(x, labels, m, n0)
                    if c < best - 1e-12:
                        best = c
                        improved = True
                    else:
                        labels[i], labels[j] = labels[j], labels[i]
    out = np.empty(len(x), dtype=np.complex128)
    out[labels] = x
    return out


TRACK_WINDOW = 8
"""Symbols over which :meth:`Constellation.track_noise` reads the noise (4 ms at 2 000 Bd)."""
TRACK_FACTOR = 2.0
"""The decision error's scale in :meth:`Constellation.track_noise`."""


class Constellation:
    """Mapper and max-log demapper for one of :data:`MODULATIONS`.

    π/2-BPSK's rotation depends on the symbol's index in the transmission, so :meth:`map` and
    :meth:`llr` take ``first``, the index of their first symbol."""

    def __init__(self, name: str) -> None:
        self.name = name
        self.bits_per_symbol = BITS[name]
        self.points = _points(name)
        m = self.bits_per_symbol
        labels = _bits_of(np.arange(len(self.points)), m)
        self._zero = [np.flatnonzero(labels[:, i] == 0) for i in range(m)]
        self._one = [np.flatnonzero(labels[:, i] == 1) for i in range(m)]
        self.peak = float(np.max(np.abs(self.points)))

    def _rotation(self, n: int, first: int) -> ComplexArray:
        if self.name != "pi2bpsk":
            return np.ones(n, dtype=np.complex128)
        return np.asarray(1j ** ((first + np.arange(n)) % 4), dtype=np.complex128)

    def map(self, bits: NDArray[np.integer], first: int = 0) -> ComplexArray:
        b = np.asarray(bits).reshape(-1, self.bits_per_symbol).astype(np.int64)
        idx = (b << np.arange(self.bits_per_symbol - 1, -1, -1)[None, :]).sum(axis=1)
        return np.asarray(self.points[idx] * self._rotation(len(idx), first), dtype=np.complex128)

    def derotate(self, symbols: ComplexArray, first: int = 0) -> ComplexArray:
        y = np.asarray(symbols, dtype=np.complex128)
        return np.asarray(y * np.conj(self._rotation(len(y), first)), dtype=np.complex128)

    def nearest(self, symbols: ComplexArray, first: int = 0) -> ComplexArray:
        """The constellation point nearest each symbol, rotated back into place."""
        y = self.derotate(symbols, first)
        idx = np.argmin(np.abs(y[:, None] - self.points[None, :]), axis=1)
        return np.asarray(self.points[idx] * self._rotation(len(y), first), dtype=np.complex128)

    def track_noise(
        self,
        symbols: ComplexArray,
        noise_var: float | FloatArray,
        first: int = 0,
        window: int = TRACK_WINDOW,
        factor: float = TRACK_FACTOR,
    ) -> FloatArray:
        """Each symbol's noise variance read near it in time: the decision error over
        ``window`` symbols, scaled by ``factor``, never under the pilots' reading.

        Fading on the radio path reaches the audio as noise that swells and fades over a few
        milliseconds; a block's one figure from its pilots makes the symbols inside a fade
        overconfident. The decision error underestimates the noise when decisions go wrong,
        so the pilots' figure stays the floor.
        """
        e = np.abs(symbols - self.nearest(symbols, first)) ** 2
        kernel = np.ones(window) / window
        local = np.convolve(
            np.pad(e, (window // 2, window - 1 - window // 2), mode="edge"), kernel, "valid"
        )
        floor = np.broadcast_to(np.asarray(noise_var, dtype=np.float64), e.shape)
        return np.asarray(np.maximum(floor, factor * local), dtype=np.float64)

    def llr(
        self, symbols: ComplexArray, noise_var: float | FloatArray, first: int = 0
    ) -> FloatArray:
        """Flat max-log LLRs, ``m`` a symbol; ``noise_var`` total complex noise a symbol."""
        y = self.derotate(symbols, first)
        d = y[:, None] - self.points[None, :]
        d2 = d.real**2 + d.imag**2
        out = np.empty((len(y), self.bits_per_symbol), dtype=np.float64)
        for i in range(self.bits_per_symbol):
            out[:, i] = d2[:, self._one[i]].min(axis=1) - d2[:, self._zero[i]].min(axis=1)
        nv = np.asarray(noise_var, dtype=np.float64)
        if nv.ndim == 1:
            nv = nv[:, None]
        return np.asarray((out / nv).reshape(-1), dtype=np.float64)


@cache
def constellation(name: str) -> Constellation:
    return Constellation(name)


@dataclass(frozen=True)
class Rung:
    """A modulation and a code rate."""

    modulation: str
    rate: Fraction

    @property
    def name(self) -> str:
        return f"{self.modulation} {self.rate.numerator}/{self.rate.denominator}"

    @property
    def bits_per_symbol(self) -> int:
        return BITS[self.modulation]


CANDIDATE_RUNGS: tuple[Rung, ...] = tuple(
    Rung(m, Fraction(r))
    for m, rates in (
        ("pi2bpsk", ("1/5", "1/3", "1/2")),
        ("qpsk", ("1/3", "1/2", "2/3", "3/4", "5/6")),
        ("qam16", ("1/2", "2/3", "3/4", "5/6")),
        ("qam64", ("2/3", "3/4", "5/6")),
        ("qam256", ("3/4", "5/6", "7/8")),
    )
    for r in rates
)
"""Every rung the waveform bench measures; ADR-0116 §4.4's rules pick the ladder from them."""

EXPERIMENTAL_RUNGS: tuple[Rung, ...] = tuple(
    Rung(m, Fraction(r))
    for m, rates in (
        ("psk8", ("2/3", "3/4", "5/6")),
        ("apsk16", ("2/3", "3/4", "5/6")),
        ("apsk32", ("3/4", "5/6")),
        ("apsk64", ("3/4", "5/6")),
    )
    for r in rates
)
"""The experimental candidates' rungs (``12-experimental-waveforms.md`` §2)."""


class Codeword:
    """One codeword of ``data_symbols`` symbols at one rung: encode and decode, and the
    all-codewords decoding the bench uses (:meth:`decode_scrambled`)."""

    def __init__(self, rung: Rung, data_symbols: int) -> None:
        self.rung = rung
        self.coded_bits = data_symbols * rung.bits_per_symbol
        raw = int(self.coded_bits * rung.rate)
        self.payload_bytes = (raw - PAYLOAD_CRC.width) // 8
        self.info_bits = self.payload_bytes * 8 + PAYLOAD_CRC.width
        self.bg = select_base_graph(self.payload_bytes * 8, rung.rate)
        self.z = select_lifting_size(self.bg, self.info_bits)
        self.code = nr_ldpc_code(self.bg, self.z)
        self.matcher = RateMatcher(self.code, self.info_bits, self.coded_bits)
        # one matcher a copy (redundancy version): a copy sends another part of the mother
        # code, and the receiver adds each copy's LLRs into one buffer (HARQ)
        self.matchers = [self.matcher] + [
            RateMatcher(self.code, self.info_bits, self.coded_bits, rv) for rv in (1, 2, 3)
        ]
        self.constellation = constellation(rung.modulation)
        stride = coprime_stride(self.coded_bits)
        k = np.arange(self.coded_bits, dtype=np.int64)
        self._perm = (k * stride) % self.coded_bits

    def encode(self, payload: bytes, first: int = 0, copy: int = 0) -> ComplexArray:
        bits = np.unpackbits(np.frombuffer(payload, dtype=np.uint8))
        info = np.zeros(self.code.k, dtype=np.uint8)
        info[: self.info_bits] = PAYLOAD_CRC.attach(bits)
        e = self.matchers[copy].match(self.code.encode(info))
        interleaved = np.empty_like(e)
        interleaved[self._perm] = e
        return self.constellation.map(interleaved, first)

    def _full(self, llr_interleaved: FloatArray) -> FloatArray:
        return self.matcher.recover(llr_interleaved[self._perm])

    def decode(
        self, symbols: ComplexArray, noise_var: float | FloatArray, first: int = 0, copy: int = 0
    ) -> bytes | None:
        """The payload, or None when the CRC fails or the block is all zeros. Each symbol's
        noise is read near it (:meth:`Constellation.track_noise`), as Gate 3 measured."""
        return self.decode_soft(self.soft(symbols, noise_var, first, copy))

    def soft(
        self,
        symbols: ComplexArray,
        noise_var: float | FloatArray,
        first: int = 0,
        copy: int = 0,
        buffer: FloatArray | None = None,
    ) -> FloatArray:
        """The mother code's LLRs from one copy, added to ``buffer`` when one is given (the
        copies of a frame combine there). Each symbol's noise is read near it."""
        noise = self.constellation.track_noise(symbols, noise_var, first)
        llr = self.constellation.llr(symbols, noise, first)
        return self.matchers[copy].recover(llr[self._perm], buffer)

    def decode_soft(self, full: FloatArray) -> bytes | None:
        """The payload from the mother code's LLRs, or None when the CRC fails or the block is
        all zeros."""
        hard, _, _ = self.code.decode(full)
        block = hard[: self.info_bits]
        if not PAYLOAD_CRC.check(block) or not block.any():
            return None
        return np.packbits(block[: -PAYLOAD_CRC.width]).tobytes()

    def decode_scrambled(self, llr: FloatArray, sent: BitArray) -> NDArray[np.bool_]:
        """Codeword successes for a batch of blocks that carried the random bits ``sent``.

        The bench sends random bits, not codewords, so one run serves every code rate. A
        decoder of a linear code with a symmetric channel and message rule decodes every
        codeword alike, so the LLRs are turned to the all-zero codeword's (their sign flipped
        where a one was sent) and the block counts as decoded when the decoder reaches it.
        ``llr`` and ``sent`` are ``(blocks, coded_bits)`` in the transmitted (interleaved)
        order."""
        flipped = llr * (1.0 - 2.0 * sent.astype(np.float64))
        e = flipped[:, self._perm]
        full = np.stack([self.matcher.recover(row) for row in e])
        full[:, self.info_bits : self.code.k] = FILLER_LLR
        hard, ok, _ = self.code.decode(full)
        return np.asarray(ok & ~hard[:, : self.info_bits].any(axis=1), dtype=bool)


FRAME_BLOCKS = 2
"""Blocks a frame: every FM frame, data or control, is one codeword over two blocks (960 data
symbols at the shipped numerology, 0.51 s at 2 000 Bd; the author's choice, 2026-12-12)."""

LADDER: tuple[Rung, ...] = tuple(
    Rung(m, Fraction(r))
    for m, r in (
        ("pi2bpsk", "1/4"),
        ("qpsk", "1/2"),
        ("qpsk", "2/3"),
        ("qam16", "1/2"),
        ("qam16", "3/4"),
        ("qam16", "5/6"),
        ("qam64", "3/4"),
        ("qam64", "5/6"),
        ("qam256", "3/4"),
        ("qam256", "5/6"),
    )
)
"""The ladder Gate 3 accepted (ADR-0116 §8.1, 05-waveform.md), slowest first, its lowest rung at
1/4 in place of 1/5 so that a call fits it (§8.2, the author's choice, 2026-12-12)."""


def frame_codeword(rung: Rung, data_per_block: int) -> Codeword:
    """The codeword of one frame at ``rung``: :data:`FRAME_BLOCKS` blocks of data symbols."""
    return Codeword(rung, FRAME_BLOCKS * data_per_block)


WORD_SYMBOLS = 64
"""The frame word's length (ADR-0116 §8.2): 256 words, one a value of :class:`FrameWord`."""

MAX_COPY = 3
MAX_FOLLOWING = 3


@dataclass(frozen=True)
class FrameWord:
    """What a frame's word says (ADR-0116 §8.2): the rung its codeword is at (``None`` for a
    control frame, which is always at the lowest), the copy (the redundancy version) and how
    many frames of the transmission follow it. Value: the rung plus one in the top four bits,
    the copy in the next two, the count in the last two; 0 to 175 in use."""

    rung: int | None
    copy: int = 0
    following: int = 0

    def __post_init__(self) -> None:
        if self.rung is not None and not 0 <= self.rung < len(LADDER):
            raise ValueError(f"no rung {self.rung}")
        if not 0 <= self.copy <= MAX_COPY or not 0 <= self.following <= MAX_FOLLOWING:
            raise ValueError("a copy and a count from 0 to 3")

    @property
    def value(self) -> int:
        top = 0 if self.rung is None else self.rung + 1
        return top << 4 | self.copy << 2 | self.following

    @classmethod
    def of(cls, value: int) -> FrameWord | None:
        """The word a value names, or ``None`` for a value no frame sends."""
        top = value >> 4
        if not 0 <= value < 256 or top > len(LADDER):
            return None
        return cls(None if top == 0 else top - 1, value >> 2 & 3, value & 3)
