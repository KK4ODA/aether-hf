"""The FM air's control frame: the engine's seven bytes, the sender's callsign and the level's
reports, in the lowest rung's codeword (ADR-0119 §2.3, ADR-0117 §3).

Every FM control frame is a codeword of the lowest rung (27 bytes) under the control word
(ADR-0116 §8.2). The link engine fills seven of them (:class:`~aether_model.link.frames.GrantFrame`,
:class:`~aether_model.link.frames.AcceptFrame`); the air adds, after them::

    7: report (1) | delta (1) | 0 (2) | callsign length (4)
    8…: the callsign, ASCII
    then, when its bit is set, the report: the level offset (int8, 0.5 dB steps) and the SNDR
    there (int8, whole decibels); then Δ (int8, 0.25 dB steps)
    then zeros to the codeword's end.

The callsign identifies the transmission (ADR-0123) and lets a third station that hears only a
header keep off the session (ADR-0120). The report is Stage 1's answer to a level ladder, in an
acceptance or the caller's first header (ADR-0117 §8); Δ is Stage 2's, in an answer. Neither
belongs to the engine: the air adds them, as it adds the callsign.
"""

from __future__ import annotations

from dataclasses import dataclass

from aether_model.fm import air
from aether_model.link.frames import CONTROL_BYTES

MAX_CALLSIGN = 15
"""The longest callsign the length field names."""

_REPORT = 0x80
_DELTA = 0x40


@dataclass(frozen=True)
class LevelReport:
    """Stage 1's report (ADR-0117 §8): where the far station found the best level, as an offset
    from the ladder's centre, and the SNDR it measured there."""

    offset_db: float
    sndr_db: float


@dataclass(frozen=True)
class ControlFrame:
    """An FM control frame as the air carries it."""

    engine: bytes
    """The engine's seven bytes."""
    callsign: str
    report: LevelReport | None = None
    delta_db: float | None = None
    """Stage 2's Δ: the difference between the two levels' SNDR, in 0.25 dB steps."""

    def encode(self) -> bytes:
        if len(self.engine) != CONTROL_BYTES:
            raise ValueError(f"the engine's control frame is {CONTROL_BYTES} bytes")
        call = self.callsign.encode("ascii")
        if len(call) > MAX_CALLSIGN:
            raise ValueError(f"a callsign of {MAX_CALLSIGN} characters at most")
        flags = len(call)
        tail = b""
        if self.report is not None:
            flags |= _REPORT
            tail += _int8(self.report.offset_db * 2) + _int8(self.report.sndr_db)
        if self.delta_db is not None:
            flags |= _DELTA
            tail += _int8(self.delta_db * 4)
        out = self.engine + bytes([flags]) + call + tail
        room = air.capacities()[0]
        if len(out) > room:
            raise ValueError(f"{len(out)} bytes do not fit the lowest rung's {room}")
        return out + bytes(room - len(out))

    @classmethod
    def decode(cls, payload: bytes) -> ControlFrame:
        if len(payload) < CONTROL_BYTES + 1:
            raise ValueError("short control frame")
        flags = payload[CONTROL_BYTES]
        n = flags & 0x0F
        at = CONTROL_BYTES + 1
        call = payload[at : at + n]
        if len(call) != n or not call.isascii():
            raise ValueError("bad callsign")
        at += n
        report = delta = None
        if flags & _REPORT:
            report = LevelReport(_signed(payload[at]) / 2, float(_signed(payload[at + 1])))
            at += 2
        if flags & _DELTA:
            delta = _signed(payload[at]) / 4
        return cls(payload[:CONTROL_BYTES], call.decode("ascii"), report, delta)


def _int8(value: float) -> bytes:
    return (max(-128, min(127, round(value))) & 0xFF).to_bytes(1, "big")


def _signed(byte: int) -> int:
    return byte - 256 if byte >= 128 else byte
