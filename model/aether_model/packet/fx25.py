"""FX.25: AX.25 with Reed-Solomon parity that a plain AX.25 receiver still reads (ADR-0125; the
Stensat Group's FX.25 draft, 2006).

On the air, after the preamble flags: a 64-bit correlation tag that names the block's size, then
the block: the AX.25 frame as HDLC sends it (opening flag, the stuffed frame and FCS, closing
flag), padded to the block's data size with more flag bits, then the parity bytes. The whole is
NRZI, like plain AX.25, so a receiver that does not know FX.25 sees flags, a frame and noise.

What fixes the format here: the tag table of the TAPR DCC 2020 paper "FX.25 KISS TNC development
and proposed extensions to the standard" (JE1WAZ), and Dire Wolf 1.7's own transmissions read
with this module, Dire Wolf being the test instrument (its code is not read). They agree with the
draft's design: tags go least significant bit first; data bytes are packed least significant bit
first, as HDLC sends them; the code is RS(255, 255 - check) over 0x11D with first root alpha^1,
shortened by zeros between the data and the parity, which are not sent. The draft itself
(stensat.org) could not be fetched.
"""

from __future__ import annotations

from collections.abc import Iterable
from dataclasses import dataclass

from . import hdlc, rs

#: The tag's bits.
TAG_BITS = 64
#: A tag is taken with at most this many bits wrong. Two tags differ in 32 bits at least, a tag
#: and any run of flags in 22.
TAG_TOLERANCE = 5
#: RS(255, 255 - check), first root alpha^1.
FIRST_ROOT = 1
#: The check-byte counts a sender may choose.
CHECKS = (16, 32, 64)


@dataclass(frozen=True)
class Tag:
    number: int
    value: int
    data: int
    check: int


TAGS = (
    Tag(0x01, 0xB74DB7DF8A532F3E, 239, 16),
    Tag(0x02, 0x26FF60A600CC8FDE, 128, 16),
    Tag(0x03, 0xC7DC0508F3D9B09E, 64, 16),
    Tag(0x04, 0x8F056EB4369660EE, 32, 16),
    Tag(0x05, 0x6E260B1AC5835FAE, 223, 32),
    Tag(0x06, 0xFF94DC634F1CFF4E, 128, 32),
    Tag(0x07, 0x1EB7B9CDBC09C00E, 64, 32),
    Tag(0x08, 0xDBF869BD2DBB1776, 32, 32),
    Tag(0x09, 0x3ADB0C13DEAE2836, 191, 64),
    Tag(0x0A, 0xAB69DB6A543188D6, 128, 64),
    Tag(0x0B, 0x4A4ABEC4A724B796, 64, 64),
)


def _pack(bits: list[int]) -> bytes:
    return bytes(
        sum(bits[i + k] << k for k in range(8)) for i in range(0, len(bits) - len(bits) % 8, 8)
    )


def frame_bits_of(frame: bytes) -> list[int]:
    """The frame as HDLC sends it: a flag, the stuffed frame and its FCS, a flag."""
    return hdlc.flag_bits(1) + hdlc.stuffed(frame) + hdlc.flag_bits(1)


def tag_for(frame: bytes, check: int) -> Tag | None:
    """The tag with `check` parity bytes and the fewest data bytes that hold the frame, if any."""
    need = -(-len(frame_bits_of(frame)) // 8)
    fits = [t for t in TAGS if t.check == check and t.data >= need]
    return min(fits, key=lambda t: t.data) if fits else None


def parity(data: bytes, check: int) -> bytes:
    """The check bytes of a block's data: the shortened code's zeros go between the two."""
    return rs.encode(data + bytes(255 - check - len(data)), check, FIRST_ROOT)


def block(frame: bytes, check: int) -> tuple[Tag, bytes] | None:
    """The tag and the block (data then parity) for a frame, or None when no block holds it."""
    tag = tag_for(frame, check)
    if tag is None:
        return None
    bits = frame_bits_of(frame)
    while len(bits) < 8 * tag.data:
        bits += hdlc.flag_bits(1)
    data = _pack(bits[: 8 * tag.data])
    return tag, data + parity(data, check)


def tag_bits(tag: Tag) -> list[int]:
    return [(tag.value >> k) & 1 for k in range(TAG_BITS)]


def frame_bits(
    frames: Iterable[bytes], preamble: int, postamble: int = 2, check: int = 16
) -> list[int]:
    """A transmission's bits before NRZI: `preamble` flags, each frame as an FX.25 block with its
    tag (a frame no block holds goes as plain AX.25), a flag after each, `postamble` flags."""
    if check not in CHECKS:
        raise ValueError(f"FX.25 sends 16, 32 or 64 check bytes, not {check}")
    out = hdlc.flag_bits(preamble)
    for frame in frames:
        blk = block(frame, check)
        if blk is None:
            out += hdlc.stuffed(frame)
        else:
            out += tag_bits(blk[0])
            out += list(hdlc.bits_lsb_first(blk[1]))
        out += hdlc.flag_bits(1)
    out += hdlc.flag_bits(postamble)
    return out


def decode_block(tag: Tag, raw: bytes) -> tuple[bytes, int] | None:
    """The AX.25 frame in a received block, corrected, and how many of the block's bits follow
    its closing flag (the padding and the parity); or None."""
    word = raw[: tag.data] + bytes(255 - tag.check - tag.data) + raw[tag.data :]
    fixed = rs.decode(word, tag.check, FIRST_ROOT)
    if fixed is None or any(fixed[tag.data : 255 - tag.check]):
        return None
    deframer = hdlc.Deframer()
    for k, bit in enumerate(hdlc.bits_lsb_first(fixed[: tag.data])):
        frame = deframer.push(bit)
        if frame is not None:
            return frame, 8 * (tag.data + tag.check) - (k + 1)
    return None


class Deframer:
    """Bits in (after NRZI), frames out: a tag within `TAG_TOLERANCE` bits, then the block it
    names, corrected and read as HDLC.

    `tail` is, after a frame, the bits its block sent after the frame's closing flag: a plain
    HDLC receiver reading the same transmission has the frame that many bits sooner."""

    def __init__(self) -> None:
        self.shift = 0
        self.tag: Tag | None = None
        self.got: list[int] = []
        self.tail = 0

    def push(self, bit: int) -> bytes | None:
        """One bit; the frame it completes, when its block decodes."""
        if self.tag is None:
            self.shift = (self.shift >> 1) | (bit << (TAG_BITS - 1))
            for tag in TAGS:
                if (self.shift ^ tag.value).bit_count() <= TAG_TOLERANCE:
                    self.tag = tag
                    self.got = []
                    break
            return None
        self.got.append(bit)
        if len(self.got) < 8 * (self.tag.data + self.tag.check):
            return None
        tag = self.tag
        self.tag = None
        self.shift = 0
        found = decode_block(tag, _pack(self.got))
        if found is None:
            return None
        frame, self.tail = found
        return frame


def deframe(bits: Iterable[int]) -> list[bytes]:
    d = Deframer()
    return [f for b in bits if (f := d.push(b)) is not None]
