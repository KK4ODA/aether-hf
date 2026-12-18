"""Broadcast files in coded pieces (ADR-0160): a random linear code over GF(256).

A file of ``size`` bytes is cut into ``k`` pieces of ``piece`` bytes, the last padded with
zeros. A piece is named by its index. Pieces ``0`` to ``k - 1`` are the file's own bytes; a piece
of index ``k`` or more is a sum of all ``k``, each multiplied by a coefficient drawn from the
index (:func:`coefficients`). A receiver that holds any ``k`` pieces whose coefficient rows are
independent has the file, whichever stations sent them and in whatever order, so one repair
piece helps every listener that lacks any piece, and any station that holds the whole file can
make more (FLAMP's "anyone may fill", Ragtime's repair by count).

Nothing is hidden: the coefficients come from a published generator (SplitMix64, seeded by the
index), so anyone can read the file from the pieces with this text.

GF(256) is the field of the polynomial x^8 + x^4 + x^3 + x^2 + 1 (0x11d), the one Reed-Solomon
codes on CDs and in QR codes use.
"""

from __future__ import annotations

POLY = 0x11D
"""The field's polynomial."""

MAX_PIECES = 256
"""The most pieces a broadcast file is cut into: elimination costs ``k`` cubed."""

_EXP = [0] * 512
_LOG = [0] * 256
_x = 1
for _i in range(255):
    _EXP[_i] = _x
    _LOG[_x] = _i
    _x <<= 1
    if _x & 0x100:
        _x ^= POLY
for _i in range(255, 512):
    _EXP[_i] = _EXP[_i - 255]


def mul(a: int, b: int) -> int:
    """The product of two field elements."""
    if a == 0 or b == 0:
        return 0
    return _EXP[_LOG[a] + _LOG[b]]


def inverse(a: int) -> int:
    """The element whose product with ``a`` is 1."""
    if a == 0:
        raise ZeroDivisionError("0 has no inverse")
    return _EXP[255 - _LOG[a]]


_MASK = (1 << 64) - 1


def _splitmix(state: int) -> tuple[int, int]:
    state = (state + 0x9E3779B97F4A7C15) & _MASK
    z = state
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & _MASK
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & _MASK
    return state, z ^ (z >> 31)


def coefficients(index: int, k: int) -> list[int]:
    """The coefficient of each of the ``k`` file pieces in piece ``index``.

    A file piece (``index < k``) is itself: one coefficient 1, the rest 0. A repair piece's are
    drawn from SplitMix64 seeded with the index, eight bytes a draw, least significant first,
    a zero byte skipped, so every coefficient is 1 to 255.
    """
    if not 0 <= index < 1 << 32:
        raise ValueError("a piece's index is 0 to 2^32 - 1")
    if not 1 <= k <= MAX_PIECES:
        raise ValueError(f"a file is 1 to {MAX_PIECES} pieces")
    if index < k:
        return [1 if i == index else 0 for i in range(k)]
    out: list[int] = []
    state = index
    while len(out) < k:
        state, word = _splitmix(state)
        for _ in range(8):
            byte = word & 0xFF
            word >>= 8
            if byte and len(out) < k:
                out.append(byte)
    return out


def pieces_of(data: bytes, piece: int) -> list[bytes]:
    """The file's own pieces: ``piece`` bytes each, the last padded with zeros."""
    if piece < 1:
        raise ValueError("a piece holds at least one byte")
    if not data:
        raise ValueError("an empty file has no pieces")
    k = -(-len(data) // piece)
    if k > MAX_PIECES:
        raise ValueError(f"the file needs more than {MAX_PIECES} pieces of {piece} bytes")
    padded = data + bytes(k * piece - len(data))
    return [padded[i * piece : (i + 1) * piece] for i in range(k)]


def make_piece(own: list[bytes], index: int) -> bytes:
    """Piece ``index`` of the file whose own pieces are ``own``."""
    k = len(own)
    if index < k:
        return own[index]
    out = bytearray(len(own[0]))
    for c, src in zip(coefficients(index, k), own, strict=True):
        for j, byte in enumerate(src):
            if byte:
                out[j] ^= mul(c, byte)
    return bytes(out)


class Decoder:
    """What a receiver holds of a broadcast file: rows kept reduced as pieces come, so it knows
    at each piece how many more it needs (``k - rank``)."""

    def __init__(self, k: int, piece: int) -> None:
        if not 1 <= k <= MAX_PIECES or piece < 1:
            raise ValueError("a decoder needs 1 to 256 pieces of at least one byte")
        self.k = k
        self.piece = piece
        # pivot column -> (coefficient row, data), each row 1 at its pivot and 0 at every
        # other row's pivot
        self._rows: dict[int, tuple[list[int], bytearray]] = {}

    @property
    def rank(self) -> int:
        return len(self._rows)

    @property
    def needs(self) -> int:
        return self.k - self.rank

    def add(self, index: int, data: bytes) -> bool:
        """Take piece ``index``; True when it brought something new."""
        if len(data) != self.piece:
            raise ValueError("a piece of another size")
        if self.rank == self.k:
            return False
        row = coefficients(index, self.k)
        body = bytearray(data)
        for col, (prow, pdata) in self._rows.items():
            c = row[col]
            if c:
                _axpy(row, prow, c)
                _axpy_bytes(body, pdata, c)
        lead = next((i for i, c in enumerate(row) if c), None)
        if lead is None:
            return False
        inv = inverse(row[lead])
        row = [mul(c, inv) for c in row]
        body = bytearray(mul(b, inv) for b in body)
        for prow, pdata in self._rows.values():
            c = prow[lead]
            if c:
                _axpy(prow, row, c)
                _axpy_bytes(pdata, body, c)
        self._rows[lead] = (row, body)
        return True

    def file(self, size: int) -> bytes:
        """The file, once ``rank`` is ``k``."""
        if self.rank < self.k:
            raise ValueError("the file is not whole yet")
        joined = b"".join(bytes(self._rows[i][1]) for i in range(self.k))
        return joined[:size]


def _axpy(target: list[int], source: list[int], c: int) -> None:
    for i, s in enumerate(source):
        if s:
            target[i] ^= mul(c, s)


def _axpy_bytes(target: bytearray, source: bytearray, c: int) -> None:
    for i, s in enumerate(source):
        if s:
            target[i] ^= mul(c, s)
