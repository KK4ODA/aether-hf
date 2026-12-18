"""Aether Chat's record format, version 1 (ADR-0154, `docs/spec/chat-protocol.md`).

A record is::

    header (1) | counter (varint, 1–3 bytes) | length (varint, 1–2 bytes) | payload (length)

The header's high four bits are the record's kind, its low four its flags: bits 0–1 the
precedence (routine, welfare, priority, emergency), bit 2 "an acknowledgement by a person is
asked", bit 3 "refers to a message", in which case the payload starts with that message's
counter as a varint. The counter numbers the sender's messages, from 1, one store at a time; 0
marks a record that is not a message (a greeting, a receipt). File data and a file's end carry
the counter of the offer they belong to.

Varints are unsigned LEB128, seven bits a byte, least significant first, and must be minimal:
an encoding that ends in a zero byte after a continuation is refused, so every value has one
encoding and the two implementations agree byte for byte.

A receiver steps over a record whose kind it does not know by its length, so a later version
may add kinds (15 is reserved for that) without breaking an earlier one.
"""

from __future__ import annotations

import enum
import struct
from dataclasses import dataclass, field

VERSION = 1
"""The record format this model reads and writes."""

COUNTER_BYTES = 3
"""A counter's varint is at most three bytes."""

LENGTH_BYTES = 2
"""A length's varint is at most two bytes."""

MAX_COUNTER = (1 << (7 * COUNTER_BYTES)) - 1
"""2 097 151 messages a store."""

MAX_LENGTH = (1 << (7 * LENGTH_BYTES)) - 1
"""16 383 bytes a record."""

OFFSET_BYTES = 5
"""A file's size or an offset in it: up to 2^35 − 1 bytes, more than any radio carries."""

MAX_OFFSET = (1 << (7 * OFFSET_BYTES)) - 1

FLAG_ACK_ASKED = 0x04
FLAG_REFERS = 0x08
PRECEDENCE_MASK = 0x03

FINGERPRINT_BYTES = 8
"""A form's template is named by 8 bytes of SHA-256 of its CBOR (RadioPost's RP-2 §8)."""

SHA256_BYTES = 32


class Kind(enum.IntEnum):
    GREETING = 0
    TEXT = 1
    RECEIPT = 2
    ACK = 3
    FORM = 4
    FILE_OFFER = 5
    FILE_DATA = 6
    FILE_END = 7
    SEAL = 8
    """A broadcast file's round is over: what was sent, and the window to ask for more in
    (ADR-0160)."""
    REPAIR = 9
    """A listener's count of the pieces of a broadcast file it still needs (ADR-0160)."""
    STATUS = 10
    CHECKIN = 11
    TASK = 12
    ROLL_CALL = 13
    """Net control's roll call: the stations to answer, in order, and each one's slot
    (ADR-0158)."""
    PIECE = 14
    """One coded piece of a broadcast file (ADR-0160)."""


class Precedence(enum.IntEnum):
    """The four precedences of ARRL's radiogram and ICS practice, lowest first."""

    ROUTINE = 0
    WELFARE = 1
    PRIORITY = 2
    EMERGENCY = 3


MESSAGE_KINDS = frozenset(
    {
        Kind.TEXT,
        Kind.ACK,
        Kind.FORM,
        Kind.FILE_OFFER,
        Kind.STATUS,
        Kind.CHECKIN,
        Kind.TASK,
        Kind.ROLL_CALL,
    }
)
"""Kinds that are messages: each has a counter of its own, at least 1, and is acknowledged by a
receipt and kept until it is."""

UNNUMBERED_KINDS = frozenset({Kind.GREETING, Kind.RECEIPT, Kind.SEAL, Kind.REPAIR, Kind.PIECE})
"""Kinds whose counter is always 0. A broadcast file's seal, repair and pieces name the file by
its id instead, so a station that did not offer it can fill it."""

OFFER_KINDS = frozenset({Kind.FILE_DATA, Kind.FILE_END})
"""Kinds that carry the counter of the file offer they belong to."""


class Malformed(ValueError):
    """Bytes that are not a record of this format: the stream cannot be read past them."""


class Incomplete(Exception):
    """More bytes are needed before the record can be read."""


# ── varints ─────────────────────────────────────────────────────────


def encode_varint(value: int, max_bytes: int) -> bytes:
    """``value`` as unsigned LEB128 in at most ``max_bytes`` bytes."""
    if value < 0 or value >= 1 << (7 * max_bytes):
        raise ValueError(f"{value} does not fit a {max_bytes}-byte varint")
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        if value:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def decode_varint(data: bytes, pos: int, max_bytes: int) -> tuple[int, int]:
    """The varint at ``pos`` and the position after it.

    Raises :class:`Incomplete` when the data ends inside it, :class:`Malformed` when it runs
    past ``max_bytes`` or is not minimal."""
    value = 0
    for i in range(max_bytes):
        if pos + i >= len(data):
            raise Incomplete
        byte = data[pos + i]
        value |= (byte & 0x7F) << (7 * i)
        if not byte & 0x80:
            if byte == 0 and i > 0:
                raise Malformed("a varint that is not minimal")
            return value, pos + i + 1
    raise Malformed(f"a varint longer than {max_bytes} bytes")


def _varint_whole(data: bytes, pos: int, max_bytes: int) -> tuple[int, int]:
    """A varint inside a payload already whole: running off its end is malformed."""
    try:
        return decode_varint(data, pos, max_bytes)
    except Incomplete:
        raise Malformed("a payload that ends inside a varint") from None


# ── records ─────────────────────────────────────────────────────────


@dataclass(frozen=True)
class Record:
    """One record. ``payload`` is what follows the referred counter, if any."""

    kind: int
    counter: int = 0
    payload: bytes = b""
    precedence: int = Precedence.ROUTINE
    ack_asked: bool = False
    refers: int | None = None

    @property
    def known(self) -> bool:
        """Whether this version reads the kind (13–15 are not, and are stepped over)."""
        return self.kind in Kind.__members__.values()

    @property
    def is_message(self) -> bool:
        return self.kind in MESSAGE_KINDS

    def encode(self) -> bytes:
        if not 0 <= self.kind <= 15:
            raise ValueError("a kind is four bits")
        if not 0 <= self.precedence <= 3:
            raise ValueError("a precedence is two bits")
        _check_counter(self.kind, self.counter, ValueError)
        flags = self.precedence
        body = b""
        if self.ack_asked:
            flags |= FLAG_ACK_ASKED
        if self.refers is not None:
            flags |= FLAG_REFERS
            if self.refers < 1:
                raise ValueError("a record refers to a message, whose counter is at least 1")
            body = encode_varint(self.refers, COUNTER_BYTES)
        elif self.kind == Kind.ACK:
            raise ValueError("an acknowledgement refers to the message it acknowledges")
        body += self.payload
        if len(body) > MAX_LENGTH:
            raise ValueError(f"a record carries at most {MAX_LENGTH} bytes")
        return (
            bytes([(self.kind << 4) | flags])
            + encode_varint(self.counter, COUNTER_BYTES)
            + encode_varint(len(body), LENGTH_BYTES)
            + body
        )


def _check_counter(kind: int, counter: int, error: type[Exception]) -> None:
    if not 0 <= counter <= MAX_COUNTER:
        raise error(f"a counter is 0 to {MAX_COUNTER}")
    if kind in UNNUMBERED_KINDS and counter != 0:
        raise error(f"a {Kind(kind).name.lower()} record's counter is 0")
    if (kind in MESSAGE_KINDS or kind in OFFER_KINDS) and counter == 0:
        raise error(f"a {Kind(kind).name.lower()} record's counter is at least 1")


def read_record(data: bytes, pos: int = 0) -> tuple[Record, int]:
    """The record at ``pos`` and the position after it.

    Raises :class:`Incomplete` when ``data`` ends inside the record, :class:`Malformed` when the
    bytes are not a record."""
    if pos >= len(data):
        raise Incomplete
    header = data[pos]
    kind = header >> 4
    flags = header & 0x0F
    counter, at = decode_varint(data, pos + 1, COUNTER_BYTES)
    length, at = decode_varint(data, at, LENGTH_BYTES)
    if at + length > len(data):
        raise Incomplete
    body = data[at : at + length]
    _check_counter(kind, counter, Malformed)
    refers = None
    if flags & FLAG_REFERS:
        refers, used = _varint_whole(body, 0, COUNTER_BYTES)
        if refers == 0:
            raise Malformed("a record that refers to counter 0")
        body = body[used:]
    elif kind == Kind.ACK:
        raise Malformed("an acknowledgement that refers to nothing")
    return (
        Record(
            kind=kind,
            counter=counter,
            payload=bytes(body),
            precedence=flags & PRECEDENCE_MASK,
            ack_asked=bool(flags & FLAG_ACK_ASKED),
            refers=refers,
        ),
        at + length,
    )


def read_all(data: bytes) -> list[Record]:
    """Every record in ``data``, which must end where a record ends."""
    out = []
    pos = 0
    while pos < len(data):
        try:
            record, pos = read_record(data, pos)
        except Incomplete:
            raise Malformed("bytes that end inside a record") from None
        out.append(record)
    return out


@dataclass
class StreamReader:
    """Records out of a session's byte stream, however the link cuts it.

    The stream is the session's delivered bytes in order; a record may arrive in any number of
    pieces. Once a malformed record is met the reader stops: nothing after it can be framed, and
    the service falls back to showing the stream as text (ADR-0154 §2.6)."""

    buffer: bytearray = field(default_factory=bytearray)
    broken: bool = False

    def feed(self, data: bytes) -> list[Record]:
        if self.broken:
            raise Malformed("the stream already held a malformed record")
        self.buffer += data
        out = []
        pos = 0
        while True:
            try:
                record, pos = read_record(bytes(self.buffer), pos)
            except Incomplete:
                break
            except Malformed:
                self.broken = True
                raise
            out.append(record)
        del self.buffer[:pos]
        return out

    def feed_or_rest(self, data: bytes) -> tuple[list[Record], bytes | None]:
        """The records ``data`` completes and, once a malformed record is met, the bytes from it
        on: what the service shows as text (ADR-0154 §2.6). The records before it stand."""
        if self.broken:
            return [], bytes(data)
        self.buffer += data
        out: list[Record] = []
        pos = 0
        while True:
            try:
                record, pos = read_record(bytes(self.buffer), pos)
            except Incomplete:
                break
            except Malformed:
                self.broken = True
                rest = bytes(self.buffer[pos:])
                self.buffer.clear()
                return out, rest
            out.append(record)
        del self.buffer[:pos]
        return out, None


# ── payloads ────────────────────────────────────────────────────────


class Tag(enum.IntEnum):
    """A greeting's optional items, each tag, length (one byte) and value."""

    TACTICAL = 1
    """The station's tactical call, as "EOC" or "Shelter 3"."""
    INCIDENT = 2
    """The incident or net the station is working, by name."""
    EXERCISE = 3
    """This is an exercise: every message is marked so. The value names it, or is empty."""


@dataclass(frozen=True)
class Greeting:
    """What a station says first in a session: the record version, the store its messages are
    numbered in (a new store when its journal starts afresh), the highest counter of the other
    station's store it holds with nothing missing below it, and who it is in the net."""

    store: int
    have_up_to: int = 0
    version: int = VERSION
    tactical: str | None = None
    incident: str | None = None
    exercise: str | None = None

    def record(self) -> Record:
        payload = bytearray([self.version]) + struct.pack(">I", self.store)
        payload += encode_varint(self.have_up_to, COUNTER_BYTES)
        for tag, value in (
            (Tag.TACTICAL, self.tactical),
            (Tag.INCIDENT, self.incident),
            (Tag.EXERCISE, self.exercise),
        ):
            if value is not None:
                raw = value.encode("utf-8")
                if len(raw) > 255:
                    raise ValueError("a greeting's item is at most 255 bytes")
                payload += bytes([tag, len(raw)]) + raw
        return Record(Kind.GREETING, 0, bytes(payload))

    @classmethod
    def read(cls, record: Record) -> Greeting:
        data = record.payload
        if len(data) < 5:
            raise Malformed("a greeting shorter than its version and store")
        version = data[0]
        (store,) = struct.unpack(">I", data[1:5])
        have, pos = _varint_whole(data, 5, COUNTER_BYTES)
        items: dict[int, str] = {}
        while pos < len(data):
            if pos + 2 > len(data) or pos + 2 + data[pos + 1] > len(data):
                raise Malformed("a greeting item that runs past the record")
            tag, size = data[pos], data[pos + 1]
            items[tag] = data[pos + 2 : pos + 2 + size].decode("utf-8", errors="replace")
            pos += 2 + size
        return cls(
            store=store,
            have_up_to=have,
            version=version,
            tactical=items.get(Tag.TACTICAL),
            incident=items.get(Tag.INCIDENT),
            exercise=items.get(Tag.EXERCISE),
        )


def text(counter: int, words: str, **kwargs: object) -> Record:
    return Record(Kind.TEXT, counter, words.encode("utf-8"), **kwargs)  # type: ignore[arg-type]


def read_text(record: Record) -> str:
    """A text's words; bytes that are not UTF-8 show as replacement characters."""
    return record.payload.decode("utf-8", errors="replace")


def receipt(up_to: int, refers: int | None = None) -> Record:
    """ "I hold every message of your store up to ``up_to``": what the transport's own
    acknowledgement cannot say, since a station restarted holds what its journal kept.

    ``refers`` names one message it confirms whatever the gaps below it: a datagram's receipt
    (ADR-0158), for a message that came without a session, out of the session's order."""
    return Record(Kind.RECEIPT, 0, encode_varint(up_to, COUNTER_BYTES), refers=refers)


def read_receipt(record: Record) -> int:
    value, pos = _varint_whole(record.payload, 0, COUNTER_BYTES)
    if pos != len(record.payload):
        raise Malformed("a receipt with bytes after its counter")
    return value


class AckKind(enum.IntEnum):
    """A person's acknowledgement of a message."""

    RECEIVED = 1
    UNDERSTOOD = 2
    WILL_DO = 3
    UNABLE = 4


ACK_OF_BROADCAST = 0x80
"""An acknowledgement's flag (ADR-0161): the message it refers to is one of the receiver's
broadcasts, named by its counter there, not a message to the sender."""


def ack(
    counter: int,
    refers: int,
    kind: AckKind,
    comment: str = "",
    *,
    of_broadcast: bool = False,
    **kwargs: object,
) -> Record:
    code = kind | (ACK_OF_BROADCAST if of_broadcast else 0)
    payload = bytes([code]) + comment.encode("utf-8")
    return Record(Kind.ACK, counter, payload, refers=refers, **kwargs)  # type: ignore[arg-type]


def read_ack(record: Record) -> tuple[int, str]:
    """The acknowledgement's kind (a number: one this version does not name is kept as it
    came) and its comment."""
    if not record.payload:
        raise Malformed("an acknowledgement without its kind")
    return record.payload[0], record.payload[1:].decode("utf-8", errors="replace")


def form(counter: int, fingerprint: bytes, values: bytes, **kwargs: object) -> Record:
    """A form, as RadioPost carries one (RP-2 §8): its template's fingerprint and its values in
    CBOR by field number. This layer does not read the values."""
    if len(fingerprint) != FINGERPRINT_BYTES:
        raise ValueError("a fingerprint is 8 bytes")
    return Record(Kind.FORM, counter, fingerprint + values, **kwargs)  # type: ignore[arg-type]


def read_form(record: Record) -> tuple[bytes, bytes]:
    if len(record.payload) < FINGERPRINT_BYTES:
        raise Malformed("a form shorter than its fingerprint")
    return record.payload[:FINGERPRINT_BYTES], record.payload[FINGERPRINT_BYTES:]


@dataclass(frozen=True)
class FileOffer:
    """A file the sender offers: its size, its SHA-256, its media type and its name. The
    receiver keeps it as data; nothing runs it (ADR-0157)."""

    size: int
    sha256: bytes
    media_type: str
    name: str

    def record(self, counter: int, **kwargs: object) -> Record:
        if len(self.sha256) != SHA256_BYTES:
            raise ValueError("a SHA-256 is 32 bytes")
        media = self.media_type.encode("ascii")
        if len(media) > 255:
            raise ValueError("a media type is at most 255 bytes")
        payload = (
            encode_varint(self.size, OFFSET_BYTES)
            + self.sha256
            + bytes([len(media)])
            + media
            + self.name.encode("utf-8")
        )
        return Record(Kind.FILE_OFFER, counter, payload, **kwargs)  # type: ignore[arg-type]

    @classmethod
    def read(cls, record: Record) -> FileOffer:
        data = record.payload
        size, pos = _varint_whole(data, 0, OFFSET_BYTES)
        if pos + SHA256_BYTES + 1 > len(data):
            raise Malformed("a file offer that ends inside its hash")
        sha = data[pos : pos + SHA256_BYTES]
        pos += SHA256_BYTES
        media_len = data[pos]
        pos += 1
        if pos + media_len > len(data):
            raise Malformed("a file offer that ends inside its media type")
        media = data[pos : pos + media_len].decode("ascii", errors="replace")
        name = data[pos + media_len :].decode("utf-8", errors="replace")
        return cls(size, bytes(sha), media, name)


def file_data(offer: int, offset: int, chunk: bytes) -> Record:
    return Record(Kind.FILE_DATA, offer, encode_varint(offset, OFFSET_BYTES) + chunk)


def read_file_data(record: Record) -> tuple[int, bytes]:
    offset, pos = _varint_whole(record.payload, 0, OFFSET_BYTES)
    return offset, record.payload[pos:]


def file_want(offer: int, held: int) -> Record:
    """The receiver's word that it wants offer ``offer``'s file from byte ``held``: file data
    with no bytes, carrying the offer's counter in the sender's store (chat-protocol.md
    §4.2). It accepts the offer, asks for the rest after a session dropped, and with ``held``
    equal to the size says the file came whole and its SHA-256 matched."""
    return file_data(offer, held, b"")


class FileEnd(enum.IntEnum):
    COMPLETE = 0
    CANCELLED = 1
    REFUSED = 2
    """Sent by the receiver: it will not take the file."""


def file_end(offer: int, why: FileEnd) -> Record:
    return Record(Kind.FILE_END, offer, bytes([why]))


def read_file_end(record: Record) -> int:
    if len(record.payload) != 1:
        raise Malformed("a file's end is one byte")
    return record.payload[0]


class Status(enum.IntEnum):
    """A station's status, as a net control station keeps it."""

    AVAILABLE = 1
    BUSY = 2
    ON_ASSIGNMENT = 3
    AWAY = 4
    NEEDS_ASSISTANCE = 5
    CLOSING = 6
    """Leaving the net."""


def status(counter: int, code: Status, remark: str = "", **kwargs: object) -> Record:
    payload = bytes([code]) + remark.encode("utf-8")
    return Record(Kind.STATUS, counter, payload, **kwargs)  # type: ignore[arg-type]


def read_coded(record: Record) -> tuple[int, str]:
    """A status's, check-in's or task's leading byte and its words."""
    if not record.payload:
        raise Malformed(f"a {Kind(record.kind).name.lower()} record without its code")
    return record.payload[0], record.payload[1:].decode("utf-8", errors="replace")


CHECKIN_TRAFFIC = 0x01
"""The station checking in has traffic to pass."""
CHECKIN_PRIORITY_TRAFFIC = 0x02
"""… and some of it is priority or emergency."""


def checkin(counter: int, flags: int, remark: str = "", **kwargs: object) -> Record:
    payload = bytes([flags & 0xFF]) + remark.encode("utf-8")
    return Record(Kind.CHECKIN, counter, payload, **kwargs)  # type: ignore[arg-type]


class TaskState(enum.IntEnum):
    ASSIGNED = 1
    ACCEPTED = 2
    DONE = 3
    CANCELLED = 4
    UNABLE = 5


TASK_BY_SENDER = 0x80
"""A task record's flag (ADR-0161): the task it refers to is one the sender assigned, named by
the sender's counter; without it, the task is one the receiver assigned."""


def task(
    counter: int,
    state: TaskState,
    words: str,
    *,
    by_sender: bool = False,
    **kwargs: object,
) -> Record:
    code = state | (TASK_BY_SENDER if by_sender else 0)
    payload = bytes([code]) + words.encode("utf-8")
    return Record(Kind.TASK, counter, payload, **kwargs)  # type: ignore[arg-type]


# ── the roll call (ADR-0158) ─────────────────────────────────────────

MAX_ROLL = 32
"""The most stations one roll call names."""

ROLL_STEP_S = 0.1
"""The roll call's times are in tenths of a second."""


@dataclass(frozen=True)
class RollCall:
    """Net control's roll call: ``stations`` answer in this order, the first ``gap_ds`` tenths
    of a second after the roll call's datagram ends, each ``slot_ds`` tenths after the one
    before."""

    stations: tuple[str, ...]
    slot_ds: int
    gap_ds: int

    def record(self, counter: int, **kwargs: object) -> Record:
        if not 1 <= len(self.stations) <= MAX_ROLL:
            raise ValueError(f"a roll call names 1 to {MAX_ROLL} stations")
        if not 1 <= self.slot_ds <= 255 or not 0 <= self.gap_ds <= 255:
            raise ValueError("a roll call's slot is 1 to 255 tenths, its gap 0 to 255")
        payload = bytes([self.gap_ds, self.slot_ds])
        for call in self.stations:
            raw = call.upper().encode("ascii")
            if not 1 <= len(raw) <= MAX_TO:
                raise ValueError(f"a callsign in a roll call is 1 to {MAX_TO} characters")
            payload += bytes([len(raw)]) + raw
        return Record(Kind.ROLL_CALL, counter, payload, **kwargs)  # type: ignore[arg-type]

    @classmethod
    def read(cls, record: Record) -> RollCall:
        p = record.payload
        if len(p) < 2:
            raise Malformed("a roll call shorter than its times")
        gap, slot = p[0], p[1]
        if slot == 0:
            raise Malformed("a roll call with no slot")
        stations = []
        pos = 2
        while pos < len(p):
            n = p[pos]
            if not 1 <= n <= MAX_TO or pos + 1 + n > len(p):
                raise Malformed("a roll call's callsign runs past it, or is empty or too long")
            try:
                stations.append(p[pos + 1 : pos + 1 + n].decode("ascii"))
            except UnicodeDecodeError:
                raise Malformed("a roll call's callsign that is not ASCII") from None
            pos += 1 + n
        if not 1 <= len(stations) <= MAX_ROLL:
            raise Malformed(f"a roll call names 1 to {MAX_ROLL} stations")
        return cls(stations=tuple(stations), slot_ds=slot, gap_ds=gap)

    def slot_start_s(self, callsign: str) -> float | None:
        """Seconds after the roll call's end at which ``callsign`` keys its answer; None when
        the roll call does not name it."""
        call = callsign.upper()
        if call not in self.stations:
            return None
        index = self.stations.index(call)
        return (self.gap_ds + index * self.slot_ds) * ROLL_STEP_S


# ── broadcast files (ADR-0160) ───────────────────────────────────────

FILE_ID_BYTES = 4
"""A broadcast file is named by the first four bytes of its SHA-256."""

MAX_PIECE = 4096
"""The largest piece a seal may state."""

MAX_INDEX = (1 << 32) - 1
"""The largest index a piece may have."""


def file_id(sha256: bytes) -> bytes:
    """The id the seal, repair and pieces of a broadcast file name it by."""
    if len(sha256) != SHA256_BYTES:
        raise ValueError("a SHA-256 is 32 bytes")
    return sha256[:FILE_ID_BYTES]


def _id_of(record: Record, kind: Kind) -> tuple[bytes, int]:
    if record.kind != kind:
        raise ValueError(f"not a {kind.name.lower()} record")
    if len(record.payload) < FILE_ID_BYTES:
        raise Malformed(f"a {kind.name.lower()} shorter than its file id")
    return record.payload[:FILE_ID_BYTES], FILE_ID_BYTES


@dataclass(frozen=True)
class Seal:
    """The end of a round of a broadcast file: the file is ``pieces`` pieces of ``piece``
    bytes, pieces 0 to ``sent - 1`` of its sender's have gone (repair pieces of a filler are
    counted apart), and a listener that still needs some says how many within ``window_ds``
    tenths of a second of the seal's end."""

    file: bytes
    pieces: int
    piece: int
    sent: int
    window_ds: int

    def record(self) -> Record:
        if len(self.file) != FILE_ID_BYTES:
            raise ValueError("a file id is 4 bytes")
        if not 1 <= self.pieces <= 256 or not 1 <= self.piece <= MAX_PIECE:
            raise ValueError("a seal states 1 to 256 pieces of 1 to 4096 bytes")
        if not 0 <= self.sent <= MAX_INDEX + 1 or not 1 <= self.window_ds <= 3000:
            raise ValueError("a seal's count or window is out of range")
        payload = (
            self.file
            + encode_varint(self.pieces, 2)
            + encode_varint(self.piece, 2)
            + encode_varint(self.sent, OFFSET_BYTES)
            + encode_varint(self.window_ds, 2)
        )
        return Record(Kind.SEAL, 0, payload)

    @classmethod
    def read(cls, record: Record) -> Seal:
        file, pos = _id_of(record, Kind.SEAL)
        p = record.payload
        pieces, pos = _varint_whole(p, pos, 2)
        piece, pos = _varint_whole(p, pos, 2)
        sent, pos = _varint_whole(p, pos, OFFSET_BYTES)
        window, pos = _varint_whole(p, pos, 2)
        if pos != len(p):
            raise Malformed("a seal with bytes past its window")
        if not 1 <= pieces <= 256 or not 1 <= piece <= MAX_PIECE or not 1 <= window <= 3000:
            raise Malformed("a seal's pieces, piece size or window out of range")
        if sent > MAX_INDEX + 1:
            raise Malformed("a seal's count out of range")
        return cls(file=file, pieces=pieces, piece=piece, sent=sent, window_ds=window)


def repair(file: bytes, needs: int) -> Record:
    """A listener still needs ``needs`` pieces of the file."""
    if len(file) != FILE_ID_BYTES or not 1 <= needs <= 256:
        raise ValueError("a repair names a 4-byte file and asks for 1 to 256 pieces")
    return Record(Kind.REPAIR, 0, file + encode_varint(needs, 2))


def read_repair(record: Record) -> tuple[bytes, int]:
    file, pos = _id_of(record, Kind.REPAIR)
    needs, pos = _varint_whole(record.payload, pos, 2)
    if pos != len(record.payload) or not 1 <= needs <= 256:
        raise Malformed("a repair asks for 1 to 256 pieces and says nothing more")
    return file, needs


def piece(file: bytes, index: int, data: bytes) -> Record:
    """Piece ``index`` of the file."""
    if len(file) != FILE_ID_BYTES or not 0 <= index <= MAX_INDEX:
        raise ValueError("a piece names a 4-byte file and an index of 32 bits")
    if not 1 <= len(data) <= MAX_PIECE:
        raise ValueError("a piece holds 1 to 4096 bytes")
    return Record(Kind.PIECE, 0, file + encode_varint(index, OFFSET_BYTES) + data)


def read_piece(record: Record) -> tuple[bytes, int, bytes]:
    file, pos = _id_of(record, Kind.PIECE)
    index, pos = _varint_whole(record.payload, pos, OFFSET_BYTES)
    data = record.payload[pos:]
    if index > MAX_INDEX or not 1 <= len(data) <= MAX_PIECE:
        raise Malformed("a piece's index past 32 bits, or no bytes")
    return file, index, data


# ── the datagram's body (frame type 3, ADR-0156) ─────────────────────

FRAME_TYPE = 3
"""The datagram frame type that carries chat (ADR-0156). KISS clients never see it."""

MAX_TO = 10
"""The longest callsign a datagram is addressed to."""


@dataclass(frozen=True)
class ChatDatagram:
    """What a chat datagram carries after the datagram's own sender and type: whom it is for
    (empty: every station), the store its messages are numbered in, and records."""

    store: int
    records: tuple[Record, ...]
    to: str = ""

    def encode(self) -> bytes:
        to = self.to.upper().encode("ascii")
        if len(to) > MAX_TO:
            raise ValueError(f"a datagram is addressed to at most {MAX_TO} characters")
        if not self.records:
            raise ValueError("a chat datagram carries at least one record")
        if any(r.kind == Kind.GREETING for r in self.records):
            raise ValueError("a datagram's store is in its header: it carries no greeting")
        return (
            bytes([len(to)])
            + to
            + struct.pack(">I", self.store)
            + b"".join(r.encode() for r in self.records)
        )

    @classmethod
    def decode(cls, body: bytes) -> ChatDatagram:
        if not body:
            raise Malformed("an empty chat datagram")
        to_len = body[0]
        if to_len > MAX_TO:
            raise Malformed("a chat datagram addressed to too long a callsign")
        if len(body) < 1 + to_len + 4:
            raise Malformed("a chat datagram shorter than its header")
        try:
            to = body[1 : 1 + to_len].decode("ascii")
        except UnicodeDecodeError:
            raise Malformed("a chat datagram addressed to bytes that are not ASCII") from None
        (store,) = struct.unpack(">I", body[1 + to_len : 5 + to_len])
        records = read_all(body[5 + to_len :])
        if not records:
            raise Malformed("a chat datagram without a record")
        if any(r.kind == Kind.GREETING for r in records):
            raise Malformed("a chat datagram carrying a greeting")
        return cls(store=store, records=tuple(records), to=to)
