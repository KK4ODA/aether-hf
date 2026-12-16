"""IL2P, the Improved Layer 2 Protocol (ADR-0125; the IL2P specification draft 0.6, 16 March 2024,
TARPN): an AX.25 frame carried with Reed-Solomon parity, a scrambler and a compact header.

On the air: an alternating preamble, the sync word 0xF15E48, a 13-byte header with 2 parity
bytes, the payload in blocks of at most 239 bytes with 16 parity bytes each (large blocks
first), and an optional trailing CRC: the AX.25 FCS in four Hamming (7,4) codewords. Bits go
most significant first, mark is 1, and no differential encoding is used.

The header is scrambled, then encoded; so is each payload block. The scrambler's LFSR,
x^9 + x^4 + 1 in Galois form, starts afresh for the header and for every block.

A frame whose header translates (a "type 1" header: two addresses in DEC SIXBIT, no digipeaters,
a modulo-8 control field, a known PID) carries only its information field as the payload; any
other goes whole ("type 0"). The encoder takes type 1 only when the frame translated back is the
same bytes, so the receiver always hands on exactly what was sent.
"""

from __future__ import annotations

from collections.abc import Iterable, Iterator

from . import hdlc, rs

SYNC = 0xF15E48
SYNC_BITS = 24
#: A sync word is taken with at most this many bits wrong (the specification's 23 of 24).
SYNC_TOLERANCE = 1
HEADER_BYTES = 13
HEADER_PARITY = 2
BLOCK_PARITY = 16
BLOCK_MOST = 239
MOST_PAYLOAD = 1023
CRC_BYTES = 4

#: Hamming (7,4) codewords of the sixteen nibbles (the specification's encode table).
HAMMING = (
    0x00, 0x71, 0x62, 0x13, 0x54, 0x25, 0x36, 0x47,
    0x38, 0x49, 0x5A, 0x2B, 0x6C, 0x1D, 0x0E, 0x7F,
)  # fmt: skip

#: The IL2P PID nibble of each AX.25 PID a type 1 header carries.
PID_NIBBLE = {0x01: 0x3, 0x06: 0x4, 0x07: 0x5, 0x08: 0x6, 0xCC: 0xB, 0xCD: 0xC, 0xCE: 0xD,
              0xCF: 0xE, 0xF0: 0xF}  # fmt: skip
PID_BYTE = {v: k for k, v in PID_NIBBLE.items()}
#: AX.25 U-frame control bytes (the P/F bit clear) by IL2P opcode.
U_CONTROL = (0x2F, 0x43, 0x0F, 0x63, 0x87, 0x03, 0xAF, 0xE3)
UI_OPCODE = 5
S_FRAME = 0x0
U_FRAME = 0x1


def hamming_decode(code: int) -> int:
    """The nibble nearest a 7-bit word: the code is perfect, so it is the one within one bit."""
    for nibble, word in enumerate(HAMMING):
        if bin((code & 0x7F) ^ word).count("1") <= 1:
            return nibble
    raise AssertionError("a perfect code leaves no word unmatched")


# ── the scrambler ───────────────────────────────────────────────────────


def _bits(data: bytes) -> Iterator[int]:
    for byte in data:
        for k in range(7, -1, -1):
            yield (byte >> k) & 1


def _bytes(bits: list[int]) -> bytes:
    return bytes(int("".join(map(str, bits[i : i + 8])), 2) for i in range(0, len(bits) - 7, 8))


def scramble(data: bytes) -> bytes:
    """The transmit LFSR over one header or block, from its initial state, flushed: the output
    lags the input five bits, so five zeros push the last bits out and the first five out are
    dropped."""
    r = [0, 0, 0, 0, 0, 1, 1, 1, 1]
    out: list[int] = []
    for b in [*_bits(data), 0, 0, 0, 0, 0]:
        fb = r[8]
        o = r[4] ^ fb
        r = [b ^ fb, *r[0:4], o, *r[5:8]]
        out.append(o)
    return _bytes(out[5:])


def descramble(data: bytes) -> bytes:
    """The receive LFSR: the inverse of `scramble`."""
    r = [1, 1, 1, 1, 1, 0, 0, 0, 0]
    out: list[int] = []
    for b in _bits(data):
        out.append(r[8] ^ b)
        r = [b, *r[0:4], r[4] ^ b, *r[5:8]]
    return _bytes(out)


# ── the header ──────────────────────────────────────────────────────────


def block_sizes(count: int) -> list[int]:
    """The payload's block sizes, large blocks first."""
    if count == 0:
        return []
    blocks = -(-count // BLOCK_MOST)
    small = count // blocks
    large = count - blocks * small
    return [small + 1] * large + [small] * (blocks - large)


def _sixbit(byte: int) -> int | None:
    """A shifted AX.25 address character in DEC SIXBIT, if it is one."""
    if byte & 1:
        return None
    char = byte >> 1
    return char - 0x20 if 0x20 <= char <= 0x5F else None


def _translate(frame: bytes) -> tuple[list[int], bytes] | None:  # noqa: PLR0911
    """A type 1 header (13 bytes, unscrambled) and the payload, if the frame's fields fit one."""
    if len(frame) < 15 or frame[6] & 1 or not frame[13] & 1:
        return None
    chars = [_sixbit(b) for b in (*frame[0:6], *frame[7:13])]
    if any(c is None for c in chars):
        return None
    command = (frame[6] >> 7) & 1
    control = frame[14]
    rest = frame[15:]
    ui = 0
    p = (control >> 4) & 1
    if control & 1 == 0:  # I-frame, with a PID
        if not rest or rest[0] not in PID_NIBBLE:
            return None
        pid = PID_NIBBLE[rest[0]]
        ctrl = p << 6 | (control >> 5) << 3 | (control >> 1) & 7
        rest = rest[1:]
    elif control & 3 == 1:  # S-frame
        pid = S_FRAME
        ctrl = p << 6 | (control >> 5) << 3 | command << 2 | (control >> 2) & 3
    else:  # U-frame
        base = control & 0xEF
        if base not in U_CONTROL:
            return None
        opcode = U_CONTROL.index(base)
        ctrl = p << 6 | opcode << 3 | command << 2
        if opcode == UI_OPCODE:
            if not rest or rest[0] not in PID_NIBBLE:
                return None
            ui = 1
            pid = PID_NIBBLE[rest[0]]
            rest = rest[1:]
        else:
            pid = U_FRAME
    if len(rest) > MOST_PAYLOAD:
        return None
    header = [0] * HEADER_BYTES
    for i, c in enumerate(chars):
        header[i] = c or 0
    header[0] |= ui << 6
    for i in range(4):
        header[1 + i] |= (pid >> (3 - i) & 1) << 6
    for i in range(7):
        header[5 + i] |= (ctrl >> (6 - i) & 1) << 6
    header[12] = ((frame[6] >> 1) & 0x0F) << 4 | (frame[13] >> 1) & 0x0F
    return header, bytes(rest)


def _with_type_and_count(header: list[int], kind: int, count: int) -> bytes:
    out = list(header)
    out[1] |= kind << 7
    for i in range(10):
        out[2 + i] |= (count >> (9 - i) & 1) << 7
    return bytes(out)


def _ax25_of(header: bytes, payload: bytes) -> bytes | None:
    """The AX.25 frame a type 1 header and its payload stand for."""
    bit6 = [(b >> 6) & 1 for b in header]
    ui = bit6[0]
    pid = bit6[1] << 3 | bit6[2] << 2 | bit6[3] << 1 | bit6[4]
    ctrl = 0
    for i in range(7):
        ctrl = ctrl << 1 | bit6[5 + i]
    p = ctrl >> 6
    if ui:
        if pid not in PID_BYTE or (ctrl >> 3) & 7 != UI_OPCODE:
            return None
        command = (ctrl >> 2) & 1
        tail = bytes([0x03 | p << 4, PID_BYTE[pid]])
    elif pid == S_FRAME:
        command = (ctrl >> 2) & 1
        tail = bytes([((ctrl >> 3) & 7) << 5 | p << 4 | (ctrl & 3) << 2 | 1])
    elif pid == U_FRAME:
        opcode = (ctrl >> 3) & 7
        if opcode == UI_OPCODE:
            return None
        command = (ctrl >> 2) & 1
        tail = bytes([U_CONTROL[opcode] | p << 4])
    elif pid in PID_BYTE:
        command = 1
        tail = bytes([((ctrl >> 3) & 7) << 5 | p << 4 | (ctrl & 7) << 1, PID_BYTE[pid]])
    else:
        return None

    def call(start: int) -> bytes:
        return bytes(((b & 0x3F) + 0x20) << 1 for b in header[start : start + 6])

    dest_ssid = header[12] >> 4
    src_ssid = header[12] & 0x0F
    return (
        call(0)
        + bytes([command << 7 | 0x60 | dest_ssid << 1])
        + call(6)
        + bytes([(1 - command) << 7 | 0x60 | src_ssid << 1 | 1])
        + tail
        + payload
    )


# ── encoding ────────────────────────────────────────────────────────────


def trailing_crc(frame: bytes) -> bytes:
    """The AX.25 FCS of `frame` in four Hamming codewords, its high nibble first."""
    value = hdlc.crc_register(frame) ^ 0xFFFF
    return bytes(HAMMING[(value >> s) & 0xF] for s in (12, 8, 4, 0))


def encode(frame: bytes, crc: bool = True, max_fec: bool = True) -> bytes:
    """The IL2P packet after its sync word: header and parity, blocks and parity, and the
    trailing CRC when asked.

    `max_fec` sets the header's reserved bit, which drafts 0.4 and 0.5 named Max FEC: 16 parity
    bytes a block, what draft 0.6 always sends. A decoder of draft 0.6 ignores it; Dire Wolf 1.7
    reads a clear bit as the older, weaker parity and decodes nothing else (5 of 100 frames with
    it clear, 100 of 100 with it set, measured with its `atest`). So it is set on the air; the
    draft's own examples have it clear."""
    translated = _translate(frame)
    if (
        translated is not None
        and _ax25_of(_with_type_and_count(translated[0], 1, len(translated[1])), translated[1])
        == frame
    ):
        header = _with_type_and_count(translated[0], 1, len(translated[1]))
        payload = translated[1]
    else:
        if len(frame) > MOST_PAYLOAD:
            raise ValueError(f"{len(frame)} bytes: IL2P carries at most {MOST_PAYLOAD}")
        header = _with_type_and_count([0] * HEADER_BYTES, 0, len(frame))
        payload = frame
    if max_fec:
        header = bytes([header[0] | 0x80]) + header[1:]
    scrambled = scramble(header)
    out = bytearray(scrambled + rs.encode(scrambled, HEADER_PARITY))
    at = 0
    for size in block_sizes(len(payload)):
        block = scramble(payload[at : at + size])
        out += block + rs.encode(block, BLOCK_PARITY)
        at += size
    if crc:
        out += trailing_crc(frame)
    return bytes(out)


def packet_bits(
    frames: Iterable[bytes], preamble: int, crc: bool = True, max_fec: bool = True
) -> list[int]:
    """A transmission's bits: `preamble` alternating bits, then each frame's sync word and packet
    back to back (the specification sends no preamble between packets)."""
    bits = [(i + 1) & 1 for i in range(preamble)]
    for frame in frames:
        bits += [(SYNC >> (SYNC_BITS - 1 - k)) & 1 for k in range(SYNC_BITS)]
        bits += list(_bits(encode(frame, crc, max_fec)))
    return bits


# ── decoding ────────────────────────────────────────────────────────────


def decode_header(raw: bytes) -> tuple[bytes, int, int] | None:
    """A received header's 15 bytes: the descrambled header, its type and its payload count."""
    fixed = rs.decode(raw, HEADER_PARITY)
    if fixed is None:
        return None
    header = descramble(fixed[:HEADER_BYTES])
    kind = header[1] >> 7
    count = 0
    for i in range(10):
        count = count << 1 | (header[2 + i] >> 7)
    return header, kind, count


def payload_length(count: int) -> int:
    """The bytes on the air after the header for a payload of `count` bytes, its parity
    included."""
    return count + BLOCK_PARITY * len(block_sizes(count))


def decode_payload(header: bytes, kind: int, count: int, raw: bytes) -> bytes | None:
    """The AX.25 frame of a decoded header and its payload's bytes as received."""
    payload = bytearray()
    at = 0
    for size in block_sizes(count):
        fixed = rs.decode(raw[at : at + size + BLOCK_PARITY], BLOCK_PARITY)
        if fixed is None:
            return None
        payload += descramble(fixed[:size])
        at += size + BLOCK_PARITY
    if kind == 0:
        frame = bytes(payload)
        return frame if len(frame) >= hdlc.MIN_FRAME else None
    return _ax25_of(header, bytes(payload))


class Deframer:
    """Line levels in (mark 1), frames out: a sync word within one bit, a header that decodes,
    then the payload its count says. A sync word with every bit inverted is taken too, and what
    follows it read inverted: some radios swap the tones (the specification's advice)."""

    def __init__(self) -> None:
        self.shift = 0
        self.inverted = 0
        self.want = 0  # bytes still to collect; 0 while hunting
        self.got = bytearray()
        self.byte = 0
        self.nbits = 0
        self.header: tuple[bytes, int, int] | None = None

    def _hunt(self) -> None:
        self.shift = 0
        self.want = 0
        self.header = None
        self.got.clear()

    def push(self, level: int) -> bytes | None:  # noqa: PLR0911
        """One bit; the frame it completes, when it completes a good one."""
        bit = level ^ self.inverted
        if self.want == 0:
            self.shift = ((self.shift << 1) | level) & 0xFFFFFF
            if bin(self.shift ^ SYNC).count("1") <= SYNC_TOLERANCE:
                self.inverted = 0
            elif bin(self.shift ^ SYNC ^ 0xFFFFFF).count("1") <= SYNC_TOLERANCE:
                self.inverted = 1
            else:
                return None
            self.shift = 0
            self.want = HEADER_BYTES + HEADER_PARITY
            self.byte = 0
            self.nbits = 0
            return None
        self.byte = self.byte << 1 | bit
        self.nbits += 1
        if self.nbits < 8:
            return None
        self.got.append(self.byte)
        self.byte = 0
        self.nbits = 0
        if len(self.got) < self.want:
            return None
        if self.header is None:
            self.header = decode_header(bytes(self.got))
            if self.header is None:
                self._hunt()
                return None
            _, kind, count = self.header
            if count == 0 and kind == 0:
                self._hunt()
                return None
            self.got.clear()
            self.want = payload_length(count)
            if self.want == 0:
                header = self.header
                self._hunt()
                return decode_payload(header[0], header[1], header[2], b"")
            return None
        header = self.header
        raw = bytes(self.got)
        self._hunt()
        return decode_payload(header[0], header[1], header[2], raw)


def deframe(levels: Iterable[int]) -> list[bytes]:
    d = Deframer()
    return [f for b in levels if (f := d.push(b)) is not None]
