# SPDX-License-Identifier: MIT OR Apache-2.0
"""A scripted program on an AGW port (SV2AGW's AGWPE protocol), for the harness and the benches.

It speaks only the frames a packet program uses: ``X`` to register a callsign, ``C`` to call,
``D`` to send, ``d`` to end, ``Y`` to ask how many frames are outstanding, and it reads what the
port answers. Frames are read on a thread of their own into a queue, so a caller can wait on the
air clock while they arrive.

Written from the AGWPE protocol's published frame layout (a 36-byte header: port, kind, PID,
two 10-byte callsigns, a 32-bit little-endian data length).
"""

from __future__ import annotations

import contextlib
import queue
import socket
import struct
import threading
import time
from dataclasses import dataclass

HEADER = struct.Struct("<B3xBxB x10s10sII")


@dataclass
class Frame:
    port: int
    kind: str
    pid: int
    source: str
    dest: str
    data: bytes

    def text(self) -> str:
        return self.data.rstrip(b"\0").decode("latin-1")


def _call(text: str) -> bytes:
    return text.encode("ascii")[:9].ljust(10, b"\0")


def encode(
    kind: str, source: str = "", dest: str = "", data: bytes = b"", pid: int = 0xF0
) -> bytes:
    return HEADER.pack(0, ord(kind), pid, _call(source), _call(dest), len(data), 0) + data


class AgwClient:
    """One connection to an AGW port."""

    def __init__(self, port: int, host: str = "127.0.0.1", wait_s: float = 10.0) -> None:
        # the daemon opens its AGW port as it starts; a program started with it waits for it
        deadline = time.monotonic() + wait_s
        while True:
            try:
                self.sock = socket.create_connection((host, port), timeout=10)
                break
            except ConnectionRefusedError:
                if time.monotonic() > deadline:
                    raise
                time.sleep(0.2)
        self.sock.settimeout(None)
        self.frames: queue.Queue[Frame] = queue.Queue()
        self.closed = False
        self._reader = threading.Thread(target=self._read, daemon=True)
        self._reader.start()

    def _read(self) -> None:
        buffer = b""
        try:
            while True:
                chunk = self.sock.recv(65536)
                if not chunk:
                    break
                buffer += chunk
                while len(buffer) >= HEADER.size:
                    port, kind, pid, src, dst, length, _ = HEADER.unpack_from(buffer)
                    if len(buffer) < HEADER.size + length:
                        break
                    data = buffer[HEADER.size : HEADER.size + length]
                    buffer = buffer[HEADER.size + length :]
                    self.frames.put(
                        Frame(
                            port,
                            chr(kind),
                            pid,
                            src.split(b"\0", 1)[0].decode("ascii", "replace"),
                            dst.split(b"\0", 1)[0].decode("ascii", "replace"),
                            data,
                        )
                    )
        except OSError:
            pass
        self.closed = True

    def say(self, kind: str, source: str = "", dest: str = "", data: bytes = b"") -> None:
        self.sock.sendall(encode(kind, source, dest, data))

    def register(self, callsign: str) -> None:
        self.say("X", callsign)

    def connect(self, me: str, other: str) -> None:
        self.say("C", me, other)

    def send(self, me: str, other: str, data: bytes, piece: int = 256) -> None:
        for at in range(0, len(data), piece):
            self.say("D", me, other, data[at : at + piece])

    def disconnect(self, me: str, other: str) -> None:
        self.say("d", me, other)

    def take(self) -> list[Frame]:
        """Every frame that has arrived since the last call."""
        out = []
        while True:
            try:
                out.append(self.frames.get_nowait())
            except queue.Empty:
                return out

    def close(self) -> None:
        # shut down first: a close alone leaves the connection open while the reader thread
        # still waits in recv, and the server holds this client's callsigns until it returns
        with contextlib.suppress(OSError):
            self.sock.shutdown(socket.SHUT_RDWR)
        with contextlib.suppress(OSError):
            self.sock.close()
