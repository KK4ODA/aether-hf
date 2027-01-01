"""Link-layer frame formats — the bytes inside a PHY DATA or CONTROL payload (P2-1).

Two containers exist at the PHY: a DATA frame (a rung of the air's ladder — a tone-floor
kind, or an OFDM mode on the LONG layout with the mode signalled in the pilot chips — 15 … 732
payload bytes) and a CONTROL frame (7 bytes: the tone floor's control frame, or the SHORT
layout at the control mode). The link layer puts its own header at the front of each:

DATA container, 3-byte header (5 with an explicit length, 2 more for a piece)::

    0: kind (3 bits) | flags (5 bits)
    1: seq                                         8-bit sequence number
    2: session id
    3–4: offset (12 bits) | last (1) | 0 (3)       only when flags & FRAGMENT
    then data length (2 bytes)                     only when flags & PARTIAL; otherwise full

Nothing in the header may change between transmissions of the same codeword: a
retransmission is the *same codeword* under another redundancy version, and the receiver
soft-combines them. That is why the header carries no burst position — the receiver takes
the slot of a frame from its air time (frames of a burst are contiguous) and the end of a
burst from the silence after it. Kinds carried in the DATA container: DATA (user bytes),
MEASURE (a rung measured, never delivered: protocol 9), CONNECT_REQ and CONNECT_ACK (callsigns
do not fit a control frame), and — outside sessions — BEACON, PROBE, PROBE_ACK and DATAGRAM.

CONTROL container, 7 bytes: :class:`GrantFrame` (ADR-0069), whose docstring has the layout.
Kinds: HEADER (the master's, which grants the slave its slot), ANSWER (the slave's, in it),
DISC / DISC_ACK. Everything is big-endian; nothing here depends on the PHY.

Callsigns are packed 6 bits per character (``A–Z 0–9 - /``), 9 characters in 7 bytes.
"""

from __future__ import annotations

import math
import struct
import zlib
from dataclasses import dataclass, field, replace
from enum import Enum, IntFlag

WINDOW = 16
"""Selective-repeat window: ACK bitmap width and the most frames in flight per burst."""
SEQ_MOD = 256
MAX_BURST = 16
CALL_ALPHABET = "\0ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-/"
CALL_MAX_CHARS = 9
CALL_BYTES = 7
DATA_HEADER = 3
CONTROL_BYTES = 7
SNR_UNKNOWN = 0x7F


class DataKind(Enum):
    DATA = 0
    CONNECT_REQ = 1
    CONNECT_ACK = 2
    BEACON = 3
    """Unproto: sent outside any session, addressed to nobody, carrying this station's
    callsign. It is how an operator answers "can anybody hear me?" without arranging a
    contact first, which on HF is most of what a new station needs to know."""
    PROBE = 4
    """A beacon with a destination (P7-1): "can *you* hear me, and how well?" — sent outside
    any session, answered with a PROBE_ACK carrying the SNR the answering station measured
    on it, so both operators see both directions of the path without arranging a contact.
    The one thing a receiver cannot measure is how it is heard; this is how it asks."""
    PROBE_ACK = 5
    """The answer to a PROBE: the probed station's callsign, the prober's, and the SNR the
    probe arrived at. Answering is a *response* in the sense of §97.221(c), so a station
    that may only answer may answer this too; sending a probe is a call, and may not."""
    DATAGRAM = 6
    """A fragment of another program's frame — an AX.25 frame a KISS client handed the modem —
    sent outside any session, with no acknowledgement, to be handed to the KISS clients of
    every station that decodes it (ADR-0019). ``seq`` is the fragment's index in its high
    nibble and the last index in its low one; ``session`` is the datagram's number (1–255).
    See ``datagram.py``."""
    MEASURE = 7
    """A frame that measures a rung of the path (protocol 9, ADR-0077): filler at the rung
    measured, sent once in a transmission of its own and never delivered or sent again. Its
    ``seq`` is its index among the transmission's measurement frames, not a sequence number:
    it takes none, so a frame of it that does not arrive leaves nothing to deliver. The other
    station reports which arrived (:data:`REPORT`). The Test's ladder is built of them; it had
    pinned the session's own data at each rung, and on WC4Y's Test of 2026-10-17 delivering the
    rungs' failed frames took 93 s of 435 (13-wc4y-beta111.md §10)."""


class DataFlags(IntFlag):
    NONE = 0
    PARTIAL = 0x01
    """An explicit data length follows the header (the frame is not full)."""
    FRAGMENT = 0x02
    """The frame carries a piece of the body of the frame with its sequence number (protocol 11,
    ADR-0086): two more header bytes say where in that body the piece starts and whether it ends
    it. A frame stranded at a rung its body fits, which the path refuses, is sent again in
    pieces at a rung the other station recommends; its sequence number is acknowledged once all
    its bytes have arrived. Pieces are placed by offset, so a body split again later, at another
    rung and at other boundaries, still reassembles."""


FRAGMENT_HEADER = 2
"""The bytes a piece's header adds: the offset (12 bits) and the last flag."""
FRAGMENT_MAX_OFFSET = 0x0FFF


# ── callsigns ─────────────────────────────────────────────────────────


def pack_callsign(call: str) -> bytes:
    call = call.upper().strip()
    if not 1 <= len(call) <= CALL_MAX_CHARS:
        raise ValueError(f"callsign must be 1 … {CALL_MAX_CHARS} characters")
    value = 0
    for ch in call.ljust(CALL_MAX_CHARS, "\0"):
        if ch not in CALL_ALPHABET:
            raise ValueError(f"character {ch!r} not allowed in a callsign")
        value = (value << 6) | CALL_ALPHABET.index(ch)
    return (value << 2).to_bytes(CALL_BYTES, "big")


def unpack_callsign(raw: bytes) -> str:
    value = int.from_bytes(raw[:CALL_BYTES], "big") >> 2
    chars = []
    for i in range(CALL_MAX_CHARS):
        code = (value >> (6 * (CALL_MAX_CHARS - 1 - i))) & 0x3F
        if code >= len(CALL_ALPHABET):
            raise ValueError("corrupt callsign")
        chars.append(CALL_ALPHABET[code])
    return "".join(chars).rstrip("\0")


# ── DATA container ────────────────────────────────────────────────────


@dataclass(frozen=True)
class DataHeader:
    kind: DataKind
    seq: int
    session: int
    flags: DataFlags = DataFlags.NONE
    offset: int = 0
    """A piece's place in its frame's body (``flags & FRAGMENT``)."""
    last: bool = False
    """The piece ends its frame's body."""

    def __post_init__(self) -> None:
        if not 0 <= self.seq < SEQ_MOD or not 0 <= self.session < 256:
            raise ValueError("seq and session are 8-bit")
        if not 0 <= self.offset <= FRAGMENT_MAX_OFFSET:
            raise ValueError("a piece's offset is 12-bit")

    @property
    def fragment(self) -> bool:
        return bool(self.flags & DataFlags.FRAGMENT)


def encode_data(header: DataHeader, body: bytes, capacity: int) -> bytes:
    """Header + body padded to ``capacity`` (the PHY payload size for the mode)."""
    room = capacity - DATA_HEADER - (FRAGMENT_HEADER if header.fragment else 0)
    partial = len(body) < room
    flags = header.flags | (DataFlags.PARTIAL if partial else DataFlags.NONE)
    out = bytes([(header.kind.value << 5) | int(flags), header.seq, header.session])
    if header.fragment:
        out += struct.pack(">H", (header.offset << 4) | (int(header.last) << 3))
    if partial:
        if len(body) > room - 2:
            raise ValueError("body does not fit with an explicit length")
        out += struct.pack(">H", len(body))
    out += body
    if len(out) > capacity:
        raise ValueError(f"frame body too long for capacity {capacity}")
    return out + bytes(capacity - len(out))


def decode_data(payload: bytes) -> tuple[DataHeader, bytes]:
    if len(payload) < DATA_HEADER:
        raise ValueError("short DATA payload")
    kind = DataKind(payload[0] >> 5)
    flags = DataFlags(payload[0] & 0x1F)
    at = DATA_HEADER
    offset, last = 0, False
    if flags & DataFlags.FRAGMENT:
        if len(payload) < at + FRAGMENT_HEADER:
            raise ValueError("short DATA payload")
        (word,) = struct.unpack(">H", payload[at : at + FRAGMENT_HEADER])
        offset, last = word >> 4, bool(word & 0x08)
        at += FRAGMENT_HEADER
    header = DataHeader(
        kind=kind,
        seq=payload[1],
        session=payload[2],
        flags=flags & ~DataFlags.PARTIAL,
        offset=offset,
        last=last,
    )
    if flags & DataFlags.PARTIAL:
        (length,) = struct.unpack(">H", payload[at : at + 2])
        if length > len(payload) - at - 2:
            raise ValueError("corrupt DATA length")
        return header, payload[at + 2 : at + 2 + length]
    return header, payload[at:]


def data_capacity(phy_payload_bytes: int) -> int:
    """User bytes per full DATA frame for a PHY payload of the given size."""
    return phy_payload_bytes - DATA_HEADER


def pieces(body: bytes, phy_payload_bytes: int) -> list[tuple[int, bytes, bool]]:
    """``body`` in pieces for frames of ``phy_payload_bytes``: each ``(offset, piece, last)``,
    a full frame's worth at a time (ADR-0086). A piece one byte short of full is the one length
    the container cannot carry (a partial frame spends two bytes on its length), so such a last
    piece goes as two."""
    room = phy_payload_bytes - DATA_HEADER - FRAGMENT_HEADER
    if room < 3:
        raise ValueError("no room for a piece")
    out: list[tuple[int, bytes, bool]] = []
    at = 0
    while True:
        take = min(room, len(body) - at)
        if take == room - 1 and at + take == len(body):
            take -= 1
        out.append((at, body[at : at + take], at + take == len(body)))
        at += take
        if at >= len(body):
            return out


CAP_COMPRESSION = 0x01
"""Capability bit 0: stream compression (deflate) — offered, and used only if both offer."""
CAP_BANDWIDTH_SHIFT = 1
CAP_BANDWIDTH_MASK = 0x03 << CAP_BANDWIDTH_SHIFT
"""Capability bits 1–2: the bandwidth of the waveform the frame was sent in. Not a
negotiation — a receiver knows the waveform from having decoded the frame — but a
statement, so a station can refuse a request that claims a bandwidth other than the one
it arrived in, and a station listening in more than one answers in the one it was called
in. A session lives its whole life in one bandwidth."""
BANDWIDTH_CODES: dict[int, int] = {2300: 0, 500: 1, 2750: 2}
"""Bandwidth in hertz → the code in the capability byte (3 is reserved)."""


def bandwidth_code(caps: int) -> int:
    """The bandwidth code stated in a capability byte."""
    return (caps & CAP_BANDWIDTH_MASK) >> CAP_BANDWIDTH_SHIFT


def bandwidth_hz_of(caps: int) -> int | None:
    """The bandwidth in hertz a capability byte states; ``None`` for the reserved code."""
    code = bandwidth_code(caps)
    return next((hz for hz, c in BANDWIDTH_CODES.items() if c == code), None)


def with_bandwidth(caps: int, bandwidth_hz: int) -> int:
    """A capability byte with the bandwidth bits set for ``bandwidth_hz``."""
    code = BANDWIDTH_CODES[bandwidth_hz]
    return (caps & ~CAP_BANDWIDTH_MASK & 0xFF) | (code << CAP_BANDWIDTH_SHIFT)


MAX_FOLLOWS = 3
"""The largest count of frames to follow a DATA frame carries (ADR-0041, ADR-0068 §2.1): the PHY
turns an ordinary frame's mode chips a quarter turn a step, and a tone frame's middle sync block
names one of four, so four values — 3 for three or more."""


GRANTED_VERSION = 8
"""The first link protocol of granted slots (ADR-0069): the caller is the session's master and
the only station that keys on its own initiative; every master transmission grants the other
station one slot, defined by what it states; a station keys only in a slot granted by a frame it
decoded in time. Its control frame (:class:`GrantFrame`) and its connect body's two more bytes
are not version 7's, and neither is any of its timing."""

FM_PROTOCOL_BASE = 32
"""Version fields from here up name FM's link protocols (ADR-0119 §2.4): FM's protocol ``n`` is
carried as ``FM_PROTOCOL_BASE + n``, HF's stay under it."""

PROTOCOL_VERSION = 14
"""The link protocol a station speaks, in the connect body's version byte; what a release
states (``link_protocol``); a station ignores a call of another, and says so. The same number
names different frames in different versions, so a session between two versions cannot run.

2 since the tone floor (ADR-0013): a mode number is a rung of the air's ladder — on the
2 300 Hz air two above the OFDM mode of version 1. 3 since the fast kinds (ADR-0014): four more
rungs on the 2 300 Hz air, and a control frame whose recommended mode has five bits. 4 since the
narrow middle kinds (ADR-0015): two more rungs on the 500 Hz air. 5 since the burst countdown
(ADR-0041): an ordinary DATA frame's mode chips are turned by the number of frames of its burst
that follow it. 6 since the countdown counts in pairs (ADR-0046). 7 since the turn offered at
the end of a burst (ADR-0047), the last of the turn engine, retired in ADR-0069's Step 5. 8,
:data:`GRANTED_VERSION`, since granted slots. 9 since the measurement frames (ADR-0077): a
MEASURE frame, the control frame's ``measure`` bit in the place of version 8's identifier
request inside a session, and an acknowledgement that reports a measurement (:data:`REPORT`),
none of which a station of version 8 reads. 10 since tone4x100-93 (ADR-0081): rung 4 of the
500 Hz ladder is a tone kind where it was QPSK ⅓. 11 since a stuck frame is sent in pieces
(ADR-0086): a DATA frame's FRAGMENT flag and its two header bytes, which a station of version 10
does not read. 12 since one rate controller, at the sender (ADR-0099): the control frame's five
bits that recommended a rung say the family a header's slot is sized in and how many frames of
the transmission answered the receiver never detected (:class:`GrantFrame`). 13 since the capped
call (ADR-0126): a call is at most a set number of tries chosen by what was heard, and its
acceptance is the control frame :class:`AcceptFrame`, not a CONNECT_ACK data frame. 14 since
shorter answers, longer transmissions and the grid (ADR-0170): on the 2 300 Hz air a session's
floor control frames are the reply frame R1 and its rooms hold 15 data frames; both airs' sessions
are fast (:data:`CAP_FAST`), their control frames carry the grid ``wish`` and a two-bit ``missed``,
and a rung may go as its grid twin."""

MISSED_UNKNOWN = 7
"""A control frame's ``missed`` when its sender read no count for the transmission it answers,
so cannot say how many of its frames it never detected (ADR-0099)."""

WIDE_WINDOW = 24
"""FM protocol 2's selective-repeat window (ADR-0151): the bitmap's width when a control frame
carries its two more bytes, and the most frames in flight. HF keeps :data:`WINDOW`."""

WIDE_FIELD_MAX = 31
"""The largest ``count``, ``n`` or ``missed`` a control frame's two more bytes carry (ADR-0151):
three bits in the seven bytes and two in the eighth."""

WIDE_MISSED_UNKNOWN = WIDE_FIELD_MAX
"""``missed`` when its sender read no count, in FM protocol 2's frames (ADR-0151)."""

GRANT_WIDE_BYTES = 2
"""The bytes after a control frame's seven when one of its fields needs them (ADR-0151)::

    7: count, high (2) | n, high (2) | missed, high (2) | 0 (2)
    8: bitmap bits 16-23

Sent only by FM protocol 2 and only when a field needs them; a frame without them reads as
their zeros, so a seven-byte frame means what it always meant."""

CAP_LEVEL_SHIFT = 3
CAP_LEVEL_MASK = 0x03 << CAP_LEVEL_SHIFT
"""Capability bits 3–4, in a request (a call, a probe) of protocol 8: the gap level of the slot
its answer goes in (ADR-0069). A caller raises it every second try, so a called station whose
computer decodes late is reached; an answer carries 0."""


CAP_VIA = 0x20
"""Capability bit 5, in a call of the FM air (ADR-0152): the call goes through a digipeater,
named in the frame after it (:class:`ViaBody`). The try is the connect request and that frame,
back to back; the called station answers only the digipeater's relay of it."""

CAP_FAST = 0x80
"""Capability bit 7, in a call of the 2 300 Hz air (ADR-0165): the caller decodes the dense rungs
(20-25, ADR-0164) and reads :data:`FAST_MAX_DATA` data frames a transmission. The called station
states the same in its acceptance (:attr:`AcceptFrame.fast`), and only to a caller that said it;
when both do, the session may use both. A station of an earlier version leaves the bit clear and
ignores it. Since protocol 14 (ADR-0170) a 500 Hz station sets it too: its sessions have 12-frame
rooms and the fast control frame, the 500 Hz air having no dense rungs."""

FAST_MAX_DATA = 12
"""The most data frames of a transmission in a session whose two stations offer
:data:`CAP_FAST` (ADR-0165): twice :data:`~aether_model.link.granted.MAX_DATA`, so that an
exchange's fixed 2.6 s weigh on 12.6 s of data where they weighed on 6.3."""

LONG_MAX_DATA = 15
"""The most data frames of a transmission in a fast session on the 2 300 Hz air (ADR-0170): the
largest a header's four-bit ``count`` says. The 500 Hz air keeps :data:`FAST_MAX_DATA`."""

FAST_ROOMS = (0, 1, 2, 3, 4, 5, 8, FAST_MAX_DATA)
"""What a control frame's three-bit ``n`` means in such a session: the floor's rooms exactly
(five of its frames fill the 30 s a key may last), the ordinary family's in three larger steps.
In a session of :data:`LONG_MAX_DATA` rooms the last index means 15 (:meth:`GrantFrame.decode`'s
``long``)."""

FAST_MISSED_UNKNOWN = 3
"""A fast session's ``missed`` on the air (ADR-0170): two bits, 3 for "three or more, or no
count read", which a receiver reads as :data:`MISSED_UNKNOWN`."""

CAP_CHAT = 0x40
"""Capability bit 6, in a call (ADR-0155): the caller speaks Aether Chat's records (ADR-0154). The
called station states the same in its acceptance (:attr:`AcceptFrame.chat`); when both do, the
session's bytes are records, otherwise plain text. A station of an earlier version leaves the bit
clear and ignores it."""


def with_level(caps: int, level: int) -> int:
    """A capability byte with the answer slot's gap level set (bits 3–4)."""
    return (caps & ~CAP_LEVEL_MASK & 0xFF) | ((level & 0x03) << CAP_LEVEL_SHIFT)


def level_of(caps: int) -> int:
    """The answer slot's gap level a request's capability byte states."""
    return (caps & CAP_LEVEL_MASK) >> CAP_LEVEL_SHIFT


@dataclass(frozen=True)
class ConnectBody:
    """Body of CONNECT_REQ / CONNECT_ACK: who is calling whom, and what they can do."""

    src: str
    dst: str
    caps: int = 0
    """Capability bits: compression (bit 0) and the bandwidth this frame was sent in
    (bits 1–2, :func:`bandwidth_code`); in a request of protocol 8, the gap level of the
    acceptance's slot (bits 3–4, :func:`level_of`)."""
    version: int = PROTOCOL_VERSION
    snr_db: float | None = None
    """In an acceptance: the SNR (3 kHz) the request arrived at, whole decibels, in the
    CONTROL frame's byte — what the caller starts its first burst from (P9-2). Absent
    in a request, and from a station of an earlier version, whose body stops at the
    version byte; a receiver takes a short body as "not measured"."""
    turnaround_s: float = 0.0
    """Protocol 8: how long the sender's radio takes to hear again after it stops sending —
    its VOX hold and receiver recovery — in 0.1 s steps up to 1.5 s. The other station's slot
    starts no sooner after this station's transmission, and its transmissions no sooner after
    this station's slot (ADR-0069). Absent before protocol 8."""
    identifier_s: float = 0.0
    """Protocol 8: how long the sender's Morse identifier lasts, in 0.5 s steps (0 for none):
    a master grants a slot that time longer when the slave's identifier is due. Absent before
    protocol 8."""

    def encode(self) -> bytes:
        snr = SNR_UNKNOWN if self.snr_db is None else max(-40, min(40, round(self.snr_db)))
        out = (
            pack_callsign(self.src)
            + pack_callsign(self.dst)
            + bytes([self.caps, self.version, snr & 0xFF])
        )
        if self.version >= GRANTED_VERSION:
            turnaround = max(0, min(15, math.ceil(self.turnaround_s * 10 - 1e-9)))
            identifier = max(0, min(255, math.ceil(self.identifier_s * 2 - 1e-9)))
            out += bytes([turnaround, identifier])
        return out

    @classmethod
    def decode(cls, body: bytes) -> ConnectBody:
        if len(body) < 2 * CALL_BYTES + 2:
            raise ValueError("short connect body")
        raw = body[2 * CALL_BYTES + 2] if len(body) > 2 * CALL_BYTES + 2 else SNR_UNKNOWN
        snr = None if raw == SNR_UNKNOWN else float(raw - 256 if raw >= 128 else raw)
        version = body[2 * CALL_BYTES + 1]
        turnaround = identifier = 0.0
        if version >= GRANTED_VERSION and len(body) >= CONNECT_BODY_8_BYTES:
            turnaround = (body[2 * CALL_BYTES + 3] & 0x0F) / 10.0
            identifier = body[2 * CALL_BYTES + 4] / 2.0
        return cls(
            src=unpack_callsign(body[:CALL_BYTES]),
            dst=unpack_callsign(body[CALL_BYTES : 2 * CALL_BYTES]),
            caps=body[2 * CALL_BYTES],
            version=version,
            snr_db=snr,
            turnaround_s=turnaround,
            identifier_s=identifier,
        )


@dataclass(frozen=True)
class ViaBody:
    """The second frame of a call through a digipeater (ADR-0152 §2.5): a CONNECT_REQ whose body
    is the caller's callsign and the digipeater's. Fourteen bytes, short of every connect body, so
    a station that knows no digipeating reads it as no call. With its DATA header it fits FM's
    lowest rung, which the connect body and a third callsign do not."""

    src: str
    via: str

    def encode(self) -> bytes:
        return pack_callsign(self.src) + pack_callsign(self.via)

    @classmethod
    def decode(cls, body: bytes) -> ViaBody:
        if len(body) != VIA_BODY_BYTES:
            raise ValueError("not a via body")
        return cls(
            src=unpack_callsign(body[:CALL_BYTES]),
            via=unpack_callsign(body[CALL_BYTES : 2 * CALL_BYTES]),
        )


VIA_BODY_BYTES = 2 * CALL_BYTES


CONNECT_BODY_BYTES = 2 * CALL_BYTES + 3
CONNECT_BODY_8_BYTES = CONNECT_BODY_BYTES + 2
"""Protocol 8's connect body: the turnaround and the identifier's length after the SNR. With
a DATA header and an explicit length it fills the 24 bytes of the tone floor's slowest rung."""


@dataclass(frozen=True)
class ProbeBody:
    """Body of PROBE / PROBE_ACK: who is asking whom, the SNR the answer reports, and the
    capability bits (the bandwidth the frame was sent in, so a probe in another bandwidth
    than it arrived in is ignored like a connect request would be)."""

    src: str
    dst: str
    snr_db: float | None = None
    """PROBE_ACK: the SNR (3 kHz) the probe arrived at, as the control frame carries it —
    whole decibels, ties to even, clamped to −40 … +40; PROBE: absent."""
    caps: int = 0

    def encode(self) -> bytes:
        snr = SNR_UNKNOWN if self.snr_db is None else max(-40, min(40, round(self.snr_db)))
        return (
            pack_callsign(self.src)
            + pack_callsign(self.dst)
            + (snr & 0xFF).to_bytes(1, "big")
            + bytes([self.caps])
        )

    @classmethod
    def decode(cls, body: bytes) -> ProbeBody:
        if len(body) < PROBE_BODY_BYTES:
            raise ValueError("short probe body")
        raw = body[2 * CALL_BYTES]
        snr = None if raw == SNR_UNKNOWN else float(raw - 256 if raw >= 128 else raw)
        return cls(
            src=unpack_callsign(body[:CALL_BYTES]),
            dst=unpack_callsign(body[CALL_BYTES : 2 * CALL_BYTES]),
            snr_db=snr,
            caps=body[2 * CALL_BYTES + 1],
        )


PROBE_BODY_BYTES = 2 * CALL_BYTES + 2


# ── CONTROL container ─────────────────────────────────────────────────


class GrantKind(Enum):
    HEADER = 0
    """The master's: what this transmission carries, what it acknowledges, and the slot it
    grants the slave."""
    ANSWER = 1
    """The slave's, in its slot: what it acknowledges, what follows, what it has queued."""
    DISC = 2
    """Either's: the session ends. A master's grants the DISC_ACK's slot; a slave's goes in a
    slot it was granted, the last it uses."""
    DISC_ACK = 3


GRANT_SNR_UNKNOWN = 0x20
"""The six-bit SNR field's "not measured": −32 in two's complement, outside −31 … +31."""

REPORT = 0x0001
"""An acknowledgement's bitmap bit 0, set: the bitmap reports the other station's last
measurement — bit ``i + 1`` set ⇔ its measurement frame ``i`` arrived — and acknowledges nothing
at or above ``base`` (protocol 9, ADR-0077). In a plain acknowledgement the bit is always clear:
``base`` is the first sequence number not received."""


@dataclass(frozen=True)
class GrantFrame:
    """Protocol 8's control frame (ADR-0069): seven bytes, 56 bits::

        0: kind (2) | count (3) | data family (1) | level (2)
        1: session (7) | fam (1)
        2: flag (1) | id / measure (1) | SNR (6)
        3: base       4–5: bitmap         (selective acknowledgement)
        6: slot family (1) | missed (3) | 0 (1) | n (3)

    ``count``: data frames after this one in its transmission, exactly (0–6), and their family
    (``data_floor``) — with it a receiver that reads this frame and none of them still knows
    where the transmission ends. ``level``: in a header, the gap level of the slot it grants;
    in an answer, the level its sender needs. ``fam``: in a header, the family the answer goes
    in; in an answer, the family its sender needs headers in. ``flag``: the header's slot is an
    open window; the answer asks to leave. ``ident`` (a DISC, a DISC_ACK): the slot includes
    the slave's closing Morse identifier (ADR-0075). ``measure`` (a header, an answer; the same
    bit, protocol 9): the data frames after this one are measurement frames (:class:`DataKind`
    ``MEASURE``), and with none after it, the sender's last were and it has not read their
    report — it sends no data until it has (ADR-0077). ``base``/``bitmap``: what the sender has
    received of the other station's data, or with :data:`REPORT` set, which of its last
    measurement's frames arrived. ``snr_db``: how the sender hears the other
    station, −31 … +31 dB (ADR-0021). ``slot_floor`` (a header): the slot's ``n`` frames are the
    floor's — the family the slave says its data goes in, which the slave reckons its room in.
    ``missed``: frames of the other station's last transmission, by a count its sender stated,
    that this station neither decoded nor detected — 0–6, :data:`MISSED_UNKNOWN` when it read no
    count (protocol 12, ADR-0099: only the receiver can know it; in protocol 11 these five bits
    recommended a rung). ``n``: frames granted (or an open window's size step) / frames queued,
    at most 7.
    ``session`` is the session number's low seven bits: data frames carry all eight."""

    kind: GrantKind
    session: int
    count: int = 0
    data_floor: bool = False
    level: int = 0
    fam: bool = False
    flag: bool = False
    ident: bool = False
    measure: bool = False
    base: int = 0
    bitmap: int = 0
    snr_db: float | None = None
    slot_floor: bool = False
    missed: int = 0
    n: int = 0
    wide: bool = field(default=False, compare=False)
    """Encode with FM protocol 2's two more bytes when a field needs them (ADR-0151): ``count``,
    ``n`` and ``missed`` up to :data:`WIDE_FIELD_MAX`, the bitmap :data:`WIDE_WINDOW` bits. A
    decoded frame reads them whenever they are there."""

    fast: bool = field(default=False, compare=False)
    """Encode as a session of two :data:`CAP_FAST` stations does (ADR-0165): byte 6's spare bit
    is ``count``'s fourth, and ``n`` is an index into :data:`FAST_ROOMS` — of the frames granted
    in a header; in an answer, of the frames queued beyond the ``count`` it carries. An open
    window's ``n`` is its size step, as ever. Since protocol 14 (ADR-0170) byte 6's bit 6 is
    :attr:`wish` and ``missed`` keeps two bits (:data:`FAST_MISSED_UNKNOWN`)."""

    wish: bool = False
    """In a fast session (ADR-0170): the sender asks for the grid twins of the rungs that have
    one, from the Doppler spread of the first OFDM data it read."""

    def encode(self) -> bytes:
        snr = (
            GRANT_SNR_UNKNOWN
            if self.snr_db is None
            else max(-31, min(31, round(self.snr_db))) & 0x3F
        )
        if self.fast:
            n = self.n if self._window_step else room_index(self.n - self._rooms_after)
            missed = min(self.missed, FAST_MISSED_UNKNOWN)
            seven = bytearray(self._seven(self.count & 0x07, n, missed, snr))
            seven[6] |= (self.count & 0x08) | (int(self.wish) << 6)
            return bytes(seven)
        if self.wide:
            count = min(self.count, WIDE_FIELD_MAX)
            n = min(self.n, WIDE_FIELD_MAX)
            missed = min(self.missed, WIDE_MISSED_UNKNOWN)
            high = ((count >> 3) << 6) | ((n >> 3) << 4) | ((missed >> 3) << 2)
            more = (self.bitmap >> 16) & 0xFF
            tail = bytes([high, more]) if high or more else b""
            return self._seven(count & 0x07, n & 0x07, missed & 0x07, snr) + tail
        return self._seven(
            min(self.count, 7), min(self.n, 7), min(self.missed, MISSED_UNKNOWN), snr
        )

    @property
    def _window_step(self) -> bool:
        """``n`` is an open window's size step, not a number of frames."""
        return self.kind is GrantKind.HEADER and self.flag

    @property
    def _rooms_after(self) -> int:
        """The frames ``n`` counts from in a fast session: an answer's own."""
        return self.count if self.kind is GrantKind.ANSWER else 0

    def _seven(self, count: int, n: int, missed: int, snr: int) -> bytes:
        return bytes(
            [
                (self.kind.value << 6)
                | (count << 3)
                | (int(self.data_floor) << 2)
                | (self.level & 0x03),
                ((self.session & 0x7F) << 1) | int(self.fam),
                (int(self.flag) << 7) | (int(self.ident or self.measure) << 6) | snr,
                self.base & 0xFF,
                (self.bitmap >> 8) & 0xFF,
                self.bitmap & 0xFF,
                (int(self.slot_floor) << 7) | (missed << 4) | (n & 0x07),
            ]
        )

    @classmethod
    def decode(cls, payload: bytes, *, fast: bool = False, long: bool = False) -> GrantFrame:
        """``fast``: read it as a frame of a session of two :data:`CAP_FAST` stations; ``long``:
        of one whose largest room is :data:`LONG_MAX_DATA` (ADR-0170)."""
        if len(payload) < CONTROL_BYTES:
            raise ValueError("short CONTROL payload")
        if fast:
            ctl = cls.decode(payload[:CONTROL_BYTES])
            missed = (payload[6] >> 4) & 0x03
            ctl = replace(
                ctl,
                count=ctl.count | (payload[6] & 0x08),
                wish=bool(payload[6] & 0x40),
                missed=MISSED_UNKNOWN if missed == FAST_MISSED_UNKNOWN else missed,
                fast=True,
            )
            if ctl._window_step:
                return ctl
            room = FAST_ROOMS[ctl.n]
            if long and ctl.n == len(FAST_ROOMS) - 1:
                room = LONG_MAX_DATA
            return replace(ctl, n=room + ctl._rooms_after)
        raw = payload[2] & 0x3F
        snr = None if raw == GRANT_SNR_UNKNOWN else float(raw - 64 if raw >= 32 else raw)
        kind = GrantKind(payload[0] >> 6)
        bit = bool(payload[2] & 0x40)
        closing = kind in (GrantKind.DISC, GrantKind.DISC_ACK)
        wide = len(payload) >= CONTROL_BYTES + GRANT_WIDE_BYTES
        high, more = (payload[7], payload[8]) if wide else (0, 0)
        return cls(
            kind=kind,
            count=((payload[0] >> 3) & 0x07) | ((high >> 6) << 3),
            data_floor=bool(payload[0] & 0x04),
            level=payload[0] & 0x03,
            session=payload[1] >> 1,
            fam=bool(payload[1] & 0x01),
            flag=bool(payload[2] & 0x80),
            ident=bit and closing,
            measure=bit and not closing,
            snr_db=snr,
            base=payload[3],
            bitmap=(more << 16) | (payload[4] << 8) | payload[5],
            slot_floor=bool(payload[6] & 0x80),
            missed=((payload[6] >> 4) & 0x07) | (((high >> 2) & 0x03) << 3),
            n=(payload[6] & 0x07) | (((high >> 4) & 0x03) << 3),
        )

    def received(self, seq: int) -> bool:
        """Acknowledgement semantics: has ``seq`` been received — below ``base``, or set in the
        bitmap? A report (:attr:`reports`) acknowledges only what is below ``base``."""
        d = (seq - self.base) % SEQ_MOD
        if d >= WIDE_WINDOW:
            return d >= SEQ_MOD // 2  # far behind base: already acknowledged
        return not self.reports and bool((self.bitmap >> d) & 1)

    @property
    def reports(self) -> bool:
        """Whether the bitmap reports the other station's last measurement (:data:`REPORT`)."""
        return bool(self.bitmap & REPORT)

    def measured(self, index: int) -> bool:
        """In a report: whether the measurement's frame ``index`` arrived."""
        return (
            self.reports and 0 <= index < WIDE_WINDOW - 1 and bool((self.bitmap >> (index + 1)) & 1)
        )


def room_index(frames: int) -> int:
    """The index in :data:`FAST_ROOMS` of the smallest room that holds ``frames``, the largest
    room when none does."""
    return next((i for i, r in enumerate(FAST_ROOMS) if r >= frames), len(FAST_ROOMS) - 1)


def seq_after(seq: int, n: int = 1) -> int:
    return (seq + n) % SEQ_MOD


def seq_distance(seq: int, base: int) -> int:
    """Forward distance from ``base`` to ``seq`` (0 … 255)."""
    return (seq - base) % SEQ_MOD


def in_window(seq: int, base: int, width: int = WINDOW) -> bool:
    return seq_distance(seq, base) < width


# ── the call's acceptance (ADR-0126) ──────────────────────────────

CALLER_CODE_BITS = 7


def caller_code(call: str) -> int:
    """A caller's code: the low seven bits of the CRC-32 of its packed callsign. An acceptance
    names the call it answers by the session number and this."""
    return zlib.crc32(pack_callsign(call)) & ((1 << CALLER_CODE_BITS) - 1)


def is_acceptance(payload: bytes) -> bool:
    """A call's acceptance: an ANSWER whose session field is 0, which no session's
    control frame has (session numbers keep their low seven bits set)."""
    return (
        len(payload) >= CONTROL_BYTES
        and not payload[1] >> 1
        and payload[0] >> 6 == GrantKind.ANSWER.value
    )


def _tenths(seconds: float) -> int:
    return max(0, min(15, math.ceil(seconds * 10 - 1e-9)))


def _halves(seconds: float) -> int:
    return max(0, min(15, math.ceil(seconds * 2 - 1e-9)))


@dataclass(frozen=True)
class AcceptFrame:
    """A call's acceptance: an ANSWER with session field 0 (ADR-0126 §2.1)::

        0: kind ANSWER (2) | 0 (3) | 0 (1) | level (2)
        1: 0 (7) | chat (1)
        2: fast (1) | 0 (1) | SNR (6)
        3: bandwidth (2) | version (6)
        4: caller code (7) | compression (1)
        5: session (8)
        6: turnaround (4) | identifier (4)

    ``level``: the gap level the called station needs; ``SNR``: how it read the call;
    ``compression``: the called station offers stream compression (capability bit 0, §7.3: used
    only if both offer it); ``turnaround``: 0–1.5 s in 0.1 s steps; ``identifier``: its closing
    Morse identifier, 0–7.5 s in 0.5 s steps; ``chat``: the called station speaks Aether Chat's
    records (ADR-0155: byte 1's bit 0, which an acceptance of an earlier version leaves clear);
    ``fast``: it offers :data:`CAP_FAST` to a caller that did (ADR-0165)."""

    caller: int
    session: int
    level: int = 0
    snr_db: float | None = None
    bandwidth: int = 0
    version: int = PROTOCOL_VERSION
    turnaround_s: float = 0.0
    identifier_s: float = 0.0
    compression: bool = False
    chat: bool = False
    fast: bool = False

    def capabilities(self) -> int:
        """The called station's capability byte as the acceptance states it: its bandwidth, its
        compression, Aether Chat and the fast session (no level: an answer carries none)."""
        return (
            ((self.bandwidth & 0x03) << 1)
            | int(self.compression)
            | (CAP_CHAT if self.chat else 0)
            | (CAP_FAST if self.fast else 0)
        )

    def encode(self) -> bytes:
        snr = (
            GRANT_SNR_UNKNOWN
            if self.snr_db is None
            else max(-31, min(31, round(self.snr_db))) & 0x3F
        )
        return bytes(
            [
                (GrantKind.ANSWER.value << 6) | (self.level & 0x03),
                int(self.chat),
                (int(self.fast) << 7) | snr,
                ((self.bandwidth & 0x03) << 6) | (self.version & 0x3F),
                ((self.caller & 0x7F) << 1) | int(self.compression),
                self.session & 0xFF,
                (_tenths(self.turnaround_s) << 4) | _halves(self.identifier_s),
            ]
        )

    @classmethod
    def decode(cls, payload: bytes) -> AcceptFrame:
        if not is_acceptance(payload):
            raise ValueError("not an acceptance")
        raw = payload[2] & 0x3F
        return cls(
            caller=payload[4] >> 1,
            session=payload[5],
            level=payload[0] & 0x03,
            snr_db=None if raw == GRANT_SNR_UNKNOWN else float(raw - 64 if raw >= 32 else raw),
            bandwidth=payload[3] >> 6,
            version=payload[3] & 0x3F,
            turnaround_s=(payload[6] >> 4) / 10,
            identifier_s=(payload[6] & 0x0F) / 2,
            compression=bool(payload[4] & 0x01),
            chat=bool(payload[1] & 0x01),
            fast=bool(payload[2] & 0x80),
        )


# ── the identification frame (ADR-0127) ───────────────────────────

IDENT_CHARS = 6
"""Characters of the callsign one identification frame carries."""

IDENT_MAX_CHARS = 2 * IDENT_CHARS
"""The longest callsign the data identifier sends: two frames back to back."""


def ident_callsign(call: str) -> str:
    """The callsign as an identifier sends it — the Morse identifier's rule (``cwid::sent_as``,
    ADR-0076): upper case, no SSID, ``-T`` or ``-R``, every ``/`` part kept."""
    parts = [part.split("-")[0] for part in call.strip().upper().split("/")]
    return "/".join(part for part in parts if part)


def is_identification(payload: bytes) -> bool:
    """An identification frame: a DISC whose session field is 0, which no session's control
    frame has (session numbers keep their low seven bits set)."""
    return (
        len(payload) >= CONTROL_BYTES
        and not payload[1] >> 1
        and payload[0] >> 6 == GrantKind.DISC.value
    )


@dataclass(frozen=True)
class IdentFrame:
    """The data identifier (ADR-0127 §2.2): a DISC with session field 0, the callsign in 7-bit
    ASCII (ITU-T T.50)::

        0: kind DISC (2) | more (1) | 0 (3) | characters, bits 41–40
        1: 0 (7) | 0 (1)
        2–6: characters, bits 39–0

    The 42-bit character field holds six characters, the first in its top seven bits; a
    callsign shorter than six ends at the first NUL (0). ``more``: one frame more of the
    callsign follows, back to back (a callsign of 7–12 characters). The four zero bits are
    reserved: sent as 0, ignored."""

    text: str
    more: bool = False

    def encode(self) -> bytes:
        if len(self.text) > IDENT_CHARS:
            raise ValueError("an identification frame holds six characters")
        field_ = 0
        for i, ch in enumerate(self.text.ljust(IDENT_CHARS, "\0")):
            code = ord(ch)
            if code > 0x7F:
                raise ValueError("not 7-bit ASCII")
            field_ |= code << (7 * (IDENT_CHARS - 1 - i))
        return bytes(
            [
                (GrantKind.DISC.value << 6) | (int(self.more) << 5) | (field_ >> 40),
                0,
                *((field_ >> (8 * (4 - i))) & 0xFF for i in range(5)),
            ]
        )

    @classmethod
    def decode(cls, payload: bytes) -> IdentFrame:
        if not is_identification(payload):
            raise ValueError("not an identification frame")
        field_ = ((payload[0] & 0x03) << 40) | int.from_bytes(payload[2:7], "big")
        text = ""
        for i in range(IDENT_CHARS):
            code = (field_ >> (7 * (IDENT_CHARS - 1 - i))) & 0x7F
            if code == 0:
                break
            if not 0x20 < code < 0x7F:
                raise ValueError("not a printable character")
            text += chr(code)
        if not text:
            raise ValueError("an empty identification frame")
        return cls(text=text, more=bool(payload[0] & 0x20))


def identification_frames(call: str) -> list[IdentFrame]:
    """The identification frames of ``call``: one for up to six characters as it is sent
    (:func:`ident_callsign`), two back to back for seven to twelve. Longer callsigns are cut."""
    text = ident_callsign(call)[:IDENT_MAX_CHARS]
    if not text:
        return []
    pieces = [text[i : i + IDENT_CHARS] for i in range(0, len(text), IDENT_CHARS)]
    return [IdentFrame(p, more=i < len(pieces) - 1) for i, p in enumerate(pieces)]
