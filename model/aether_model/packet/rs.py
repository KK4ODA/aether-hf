"""Reed-Solomon over GF(256) as IL2P and FX.25 use it (ADR-0125, IL2P draft 0.6 "Reed Solomon
Forward Error Correction"; FX.25): the field's reducing polynomial x^8 + x^4 + x^3 + x^2 + 1
(0x11D), parity appended after the data. The generator's first root is alpha^`first`: alpha^0 for
IL2P, alpha^1 for FX.25. A shortened code is the caller's: IL2P drops the leading zeros, FX.25
puts them between the data and the parity.

The decoder is the textbook one: syndromes, Berlekamp-Massey for the error locator, a Chien
search for its roots and Forney's formula for the values. It corrects up to half the parity
symbols and says when it cannot, never handing back a word that is not a codeword.
"""

from __future__ import annotations

POLY = 0x11D

EXP = [0] * 512
LOG = [0] * 256
_x = 1
for _i in range(255):
    EXP[_i] = _x
    LOG[_x] = _i
    _x <<= 1
    if _x & 0x100:
        _x ^= POLY
for _i in range(255, 512):
    EXP[_i] = EXP[_i - 255]


def mul(a: int, b: int) -> int:
    """The product of two field elements."""
    return 0 if a == 0 or b == 0 else EXP[LOG[a] + LOG[b]]


def inverse(a: int) -> int:
    """The multiplicative inverse of a nonzero element."""
    return EXP[255 - LOG[a]]


def generator(parity: int, first: int = 0) -> list[int]:
    """The generator polynomial, highest degree first: the product of (x - alpha^i), i from
    `first`."""
    g = [1]
    for i in range(parity):
        root = EXP[i + first]
        nxt = [0] * (len(g) + 1)
        for j, c in enumerate(g):
            nxt[j] ^= c
            nxt[j + 1] ^= mul(c, root)
        g = nxt
    return g


def encode(data: bytes, parity: int, first: int = 0) -> bytes:
    """The `parity` check symbols of `data`: the remainder of data * x^parity by the generator."""
    g = generator(parity, first)
    rem = [0] * parity
    for d in data:
        f = d ^ rem[0]
        rem = [*rem[1:], 0]
        if f:
            for j in range(parity):
                rem[j] ^= mul(f, g[j + 1])
    return bytes(rem)


def _eval(poly_low_first: list[int], x: int) -> int:
    """A polynomial, lowest degree first, at x."""
    y = 0
    for c in reversed(poly_low_first):
        y = mul(y, x) ^ c
    return y


def decode(word: bytes, parity: int, first: int = 0) -> bytes | None:  # noqa: PLR0911
    """`word` (data then parity) corrected, data and parity both, or None past what it corrects.

    Position k of the word is the coefficient of x^(n-1-k).
    """
    n = len(word)
    if n > 255 or parity <= 0 or n <= parity:
        return None
    # syndromes S_j = r(alpha^(first + j))
    synd = []
    for j in range(parity):
        s = 0
        a = EXP[first + j]
        for c in word:
            s = mul(s, a) ^ c
        synd.append(s)
    if not any(synd):
        return bytes(word)
    # Berlekamp-Massey: the error locator, lowest degree first
    lam = [1]
    prev = [1]
    length = 0
    shift = 1
    b = 1
    for k in range(parity):
        d = synd[k]
        for i in range(1, length + 1):
            if i < len(lam):
                d ^= mul(lam[i], synd[k - i])
        if d == 0:
            shift += 1
            continue
        coef = mul(d, inverse(b))
        t = lam[:]
        need = len(prev) + shift
        if len(lam) < need:
            lam = lam + [0] * (need - len(lam))
        for i, p in enumerate(prev):
            lam[i + shift] ^= mul(coef, p)
        if 2 * length <= k:
            length = k + 1 - length
            prev = t
            b = d
            shift = 1
        else:
            shift += 1
    while len(lam) > 1 and lam[-1] == 0:
        lam.pop()
    errors = len(lam) - 1
    if errors == 0 or 2 * errors > parity:
        return None
    # Chien search over the word's own positions: X = alpha^(n-1-k) is a root's inverse
    positions = []
    for k in range(n):
        power = n - 1 - k
        if _eval(lam, EXP[(255 - power) % 255]) == 0:
            positions.append(k)
    if len(positions) != errors:
        return None
    # Forney: e = X^(1 - first) * Omega(X^-1) / Lambda'(X^-1)
    omega = [0] * parity
    for i, s in enumerate(synd):
        for j, lc in enumerate(lam):
            if i + j < parity:
                omega[i + j] ^= mul(s, lc)
    deriv = [lam[i] if i % 2 == 1 else 0 for i in range(1, len(lam))]
    fixed = bytearray(word)
    for k in positions:
        power = n - 1 - k
        x_inv = EXP[(255 - power) % 255]
        den = _eval(deriv, x_inv)
        if den == 0:
            return None
        scale = EXP[(power * (1 - first)) % 255]
        fixed[k] ^= mul(scale, mul(_eval(omega, x_inv), inverse(den)))
    # what was corrected must be a codeword
    if encode(bytes(fixed[: n - parity]), parity, first) != bytes(fixed[n - parity :]):
        return None
    return bytes(fixed)
