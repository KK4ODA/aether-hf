"""HDLC as AX.25 2.2 uses it: flags, bit stuffing, the frame check sequence and NRZI.

Bits go least significant first in each byte (AX.25 2.2 §3.8). The FCS is CRC-16/X.25:
the reflected polynomial 0x8408, initial value 0xFFFF, the result inverted and sent low byte
first. A good frame's FCS over its bytes and FCS together leaves 0xF0B8.
"""

from __future__ import annotations

from collections.abc import Iterable, Iterator

FLAG = 0x7E
#: The residue a frame's bytes with their own FCS leave in the CRC register.
GOOD_RESIDUE = 0xF0B8
#: The shortest frame: two addresses of seven bytes and a control byte (AX.25 2.2 §3.12).
MIN_FRAME = 15
#: The longest frame the deframer keeps: 256 bytes of information and a full address field.
MAX_FRAME = 330


def crc_register(data: bytes, crc: int = 0xFFFF) -> int:
    """The CRC register after `data`, from `crc`."""
    for byte in data:
        crc ^= byte
        for _ in range(8):
            crc = (crc >> 1) ^ 0x8408 if crc & 1 else crc >> 1
    return crc


def fcs(data: bytes) -> bytes:
    """The two FCS bytes for `data`, low byte first."""
    value = crc_register(data) ^ 0xFFFF
    return bytes((value & 0xFF, value >> 8))


def fcs_ok(frame_with_fcs: bytes) -> bool:
    """Whether a frame's last two bytes are its FCS."""
    return len(frame_with_fcs) >= 3 and crc_register(frame_with_fcs) == GOOD_RESIDUE


def bits_lsb_first(data: bytes) -> Iterator[int]:
    for byte in data:
        for k in range(8):
            yield (byte >> k) & 1


def stuffed(data: bytes) -> list[int]:
    """A frame's bits with its FCS appended, a 0 inserted after every five 1s."""
    out: list[int] = []
    ones = 0
    for bit in bits_lsb_first(data + fcs(data)):
        out.append(bit)
        ones = ones + 1 if bit else 0
        if ones == 5:
            out.append(0)
            ones = 0
    return out


def flag_bits(count: int) -> list[int]:
    return list(bits_lsb_first(bytes([FLAG]) * count))


def frame_bits(frames: Iterable[bytes], preamble: int, postamble: int = 2) -> list[int]:
    """The bits of a transmission: `preamble` flags, each frame closed by a flag, then
    `postamble` flags more (a flag between frames is shared)."""
    out = flag_bits(preamble)
    for frame in frames:
        out += stuffed(frame)
        out += flag_bits(1)
    out += flag_bits(postamble)
    return out


def nrzi_encode(bits: Iterable[int], level: int = 1) -> list[int]:
    """NRZI: a 0 changes the line, a 1 keeps it. Returns the line levels (1 mark, 0 space)."""
    out = []
    for bit in bits:
        if bit == 0:
            level ^= 1
        out.append(level)
    return out


class Deframer:
    """Bits in (after NRZI), frames out: those whose FCS checks, without their FCS.

    A flag (01111110) ends what came before it and starts a frame; seven 1s in a row abort it;
    a 0 after five 1s is stuffing and dropped."""

    def __init__(self) -> None:
        self.shift = 0
        self.ones = 0
        self.byte = 0
        self.nbits = 0
        self.buf = bytearray()
        self.inside = False

    def push(self, bit: int) -> bytes | None:
        """One bit; the frame it ends, when it ends a good one."""
        self.shift = ((self.shift << 1) | bit) & 0xFF
        found: bytes | None = None
        if self.shift == 0x7E:
            # the flag's own first seven bits went into the buffer: drop them
            if self.inside and self.nbits == 7 and MIN_FRAME + 2 <= len(self.buf) <= MAX_FRAME:
                frame = bytes(self.buf)
                if fcs_ok(frame):
                    found = frame[:-2]
            self.inside = True
            self.buf.clear()
            self.byte = 0
            self.nbits = 0
            self.ones = 0
            return found
        if bit:
            self.ones += 1
            if self.ones >= 7:
                self.inside = False
                return None
        else:
            if self.ones == 5:
                self.ones = 0
                return None
            self.ones = 0
        if not self.inside:
            return None
        self.byte |= bit << self.nbits
        self.nbits += 1
        if self.nbits == 8:
            if len(self.buf) >= MAX_FRAME:
                self.inside = False
                return None
            self.buf.append(self.byte)
            self.byte = 0
            self.nbits = 0
        return None


def deframe(bits: Iterable[int]) -> list[bytes]:
    d = Deframer()
    return [f for b in bits if (f := d.push(b)) is not None]
