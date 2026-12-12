"""AX.25 2.2's address field and UI frames (TAPR, AX.25 2.2 §3.12, §4.3.3.6).

An address is six characters shifted left one bit, space-padded, then an SSID byte
`0b0RR_SSSS_E` (the two reserved bits set, E the last-address extension bit). In a destination
or source address, the SSID byte's top bit is the command/response bit; in a digipeater's it is
"has been repeated"."""

from __future__ import annotations

from dataclasses import dataclass

UI = 0x03
NO_LAYER3 = 0xF0


@dataclass(frozen=True)
class Address:
    call: str
    ssid: int = 0
    flag: bool = False  # C bit, or H bit in a digipeater's address

    @classmethod
    def parse(cls, text: str) -> Address:
        call, _, ssid = text.upper().partition("-")
        repeated = call.endswith("*")
        call = call.rstrip("*")
        if not 1 <= len(call) <= 6 or not call.isalnum():
            raise ValueError(f"not an AX.25 callsign: {text!r}")
        return cls(call, int(ssid or 0), repeated)

    def encode(self, last: bool) -> bytes:
        body = bytes((ord(c) << 1) for c in self.call.ljust(6))
        return body + bytes([(0x80 if self.flag else 0) | 0x60 | (self.ssid & 0x0F) << 1 | last])

    def __str__(self) -> str:
        return self.call + (f"-{self.ssid}" if self.ssid else "")


def ui_frame(source: str, dest: str, info: bytes, via: tuple[str, ...] = ()) -> bytes:
    """A UI command frame, no layer 3 protocol (APRS and beacons)."""
    addrs = [
        Address(Address.parse(dest).call, Address.parse(dest).ssid, True),
        Address.parse(source),
        *(Address(a.call, a.ssid, False) for a in map(Address.parse, via)),
    ]
    out = b"".join(a.encode(i == len(addrs) - 1) for i, a in enumerate(addrs))
    return out + bytes([UI, NO_LAYER3]) + info


@dataclass(frozen=True)
class Frame:
    dest: Address
    source: Address
    via: tuple[Address, ...]
    control: int
    pid: int | None
    info: bytes

    def monitor(self) -> str:
        """`SRC>DST,VIA*:info`, the monitor form most programs print."""
        path = "".join("," + str(a) + ("*" if a.flag else "") for a in self.via)
        return f"{self.source}>{self.dest}{path}:" + self.info.decode("latin-1")


def decode(frame: bytes) -> Frame:
    addrs: list[Address] = []
    i = 0
    while True:
        chunk = frame[i : i + 7]
        if len(chunk) < 7:
            raise ValueError("address field runs off the frame")
        call = "".join(chr(b >> 1) for b in chunk[:6]).rstrip()
        addrs.append(Address(call, (chunk[6] >> 1) & 0x0F, bool(chunk[6] & 0x80)))
        i += 7
        if chunk[6] & 1:
            break
        if len(addrs) == 10:
            raise ValueError("more than eight digipeaters")
    if len(addrs) < 2 or i >= len(frame):
        raise ValueError("no control byte")
    control = frame[i]
    i += 1
    pid = None
    if control & 0x01 == 0 or control & 0xEF == UI:
        if i >= len(frame):
            raise ValueError("no PID")
        pid = frame[i]
        i += 1
    return Frame(addrs[0], addrs[1], tuple(addrs[2:]), control, pid, frame[i:])
