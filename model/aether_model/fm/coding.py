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
    raise ValueError(f"unknown modulation {name}")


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
"""The frame word's length (ADR-0116 §8.2): 512 words, one a value of :class:`FrameWord`."""

MAX_COPY = 3
MAX_FOLLOWING = 3

RELAY_WORDS = 256
"""Where the relay words begin (ADR-0152 §2.6): a digipeater's relay of a frame sends the word
256 above the original's."""


@dataclass(frozen=True)
class FrameWord:
    """What a frame's word says (ADR-0116 §8.2): the rung its codeword is at (``None`` for a
    control frame, which is always at the lowest), the copy (the redundancy version), how many
    frames of the transmission follow it, and whether a digipeater relays it (ADR-0152 §2.6).
    Value: the rung plus one in bits 4 to 7, the copy in bits 2 and 3, the count in bits 0 and
    1, and 256 more for a relay; 0 to 175 and 256 to 431 in use. The mark is in the word, not
    the codeword, so a receiver knows a relay before it decodes it, and the relay's codeword is
    the original's."""

    rung: int | None
    copy: int = 0
    following: int = 0
    relay: bool = False

    def __post_init__(self) -> None:
        if self.rung is not None and not 0 <= self.rung < len(LADDER):
            raise ValueError(f"no rung {self.rung}")
        if not 0 <= self.copy <= MAX_COPY or not 0 <= self.following <= MAX_FOLLOWING:
            raise ValueError("a copy and a count from 0 to 3")

    @property
    def value(self) -> int:
        top = 0 if self.rung is None else self.rung + 1
        return (RELAY_WORDS if self.relay else 0) | top << 4 | self.copy << 2 | self.following

    @classmethod
    def of(cls, value: int) -> FrameWord | None:
        """The word a value names, or ``None`` for a value no frame sends."""
        relay = value >= RELAY_WORDS
        v = value - RELAY_WORDS if relay else value
        top = v >> 4
        if not 0 <= value < 2 * RELAY_WORDS or top > len(LADDER):
            return None
        return cls(None if top == 0 else top - 1, v >> 2 & 3, v & 3, relay)
