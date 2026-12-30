# SPDX-License-Identifier: MIT OR Apache-2.0
"""The open benchmark's driver for modems that speak the VARA TNC command set
(``docs/spec/modem-benchmark.md`` §4.1 to §4.4): one trial between two stations.

    python bench/open/vara_driver.py --a HOST:PORT --b HOST:PORT --seed K [--window 600]
        [--call-a CALL] [--call-b CALL] [--bw 2300] [--out trial.json]

Each station is a modem's command port; its data port is the command port plus one, as VARA's
published commands have it. Station A calls and sends on odd seeds, station B on even ones
(§4.3). The sender writes the SplitMix64 stream of the seed (§4.4), keeping the modem's buffer
topped up from its ``BUFFER`` reports; the receiver counts the bytes that arrive in order and
match the stream. The window starts when ``CONNECT`` is sent and lasts ``--window`` seconds
(600 in the method). The result is one JSON object; ``goodput_bpm`` is the matching bytes
x 60 / window.

Nothing here knows which modem it drives. Standard library only.
"""

from __future__ import annotations

import argparse
import contextlib
import json
import socket
import sys
import threading
import time
from dataclasses import dataclass, field

MASK = (1 << 64) - 1


class SplitMix64:
    """The data stream: SplitMix64 seeded with the trial's seed, each output's eight bytes
    little-endian, in order."""

    def __init__(self, seed: int) -> None:
        self.state = seed & MASK
        self.pending = b""

    def _next(self) -> int:
        self.state = (self.state + 0x9E3779B97F4A7C15) & MASK
        z = self.state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK
        return z ^ (z >> 31)

    def take(self, n: int) -> bytes:
        while len(self.pending) < n:
            self.pending += self._next().to_bytes(8, "little")
        out, self.pending = self.pending[:n], self.pending[n:]
        return out


@dataclass
class Station:
    """One modem's two ports and what came from them, read on threads of their own."""

    name: str
    host: str
    port: int
    lines: list[tuple[float, str]] = field(default_factory=list)
    buffer: int = 0
    connected_at: float | None = None
    disconnected_at: float | None = None
    received: int = 0
    matched: int = 0
    mismatch_at: int | None = None
    expect: SplitMix64 | None = None
    lock: threading.Lock = field(default_factory=threading.Lock)

    def open(self) -> None:
        self.cmd = socket.create_connection((self.host, self.port), 10)
        self.data = socket.create_connection((self.host, self.port + 1), 10)
        self.cmd.settimeout(None)
        self.data.settimeout(None)
        threading.Thread(target=self._read_cmd, daemon=True).start()
        threading.Thread(target=self._read_data, daemon=True).start()

    def send(self, line: str) -> None:
        self.cmd.sendall((line + "\r").encode("ascii"))
        with self.lock:
            self.lines.append((time.monotonic(), "> " + line))

    def _read_cmd(self) -> None:
        pending = b""
        while True:
            try:
                chunk = self.cmd.recv(4096)
            except OSError:
                return
            if not chunk:
                return
            pending += chunk
            while b"\r" in pending:
                raw, pending = pending.split(b"\r", 1)
                line = raw.decode("ascii", "replace").strip()
                if line:
                    self._heard(line)

    def _heard(self, line: str) -> None:
        now = time.monotonic()
        with self.lock:
            if line != "IAMALIVE":
                self.lines.append((now, "< " + line))
            word = line.split(maxsplit=1)[0]
            if word == "BUFFER":
                self.buffer = int(line.split()[1])
            elif word == "CONNECTED" and self.connected_at is None:
                self.connected_at = now
            elif word == "DISCONNECTED":
                self.disconnected_at = now

    def _read_data(self) -> None:
        while True:
            try:
                chunk = self.data.recv(65536)
            except OSError:
                return
            if not chunk:
                return
            with self.lock:
                self.received += len(chunk)
                if self.expect is not None and self.mismatch_at is None:
                    want = self.expect.take(len(chunk))
                    if chunk == want:
                        self.matched += len(chunk)
                    else:
                        same = next(i for i in range(len(chunk)) if chunk[i] != want[i])
                        self.matched += same
                        self.mismatch_at = self.matched

    def wait(self, test, timeout: float) -> bool:
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            with self.lock:
                if test(self):
                    return True
            time.sleep(0.05)
        return False

    def close(self) -> None:
        for s in (self.cmd, self.data):
            with contextlib.suppress(OSError):
                s.close()


def address(text: str) -> tuple[str, int]:
    host, _, port = text.rpartition(":")
    return host or "127.0.0.1", int(port)


def trial(args) -> dict:
    a = Station("a", *address(args.a))
    b = Station("b", *address(args.b))
    calls = {"a": args.call_a, "b": args.call_b}
    sender, receiver = (a, b) if args.seed % 2 else (b, a)
    for st in (a, b):
        st.open()
        st.send(f"MYCALL {calls[st.name]}")
        st.send(f"BW{args.bw}")
        st.send("LISTEN ON" if st is receiver else "LISTEN OFF")
    time.sleep(1.0)
    stream = SplitMix64(args.seed)
    receiver.expect = SplitMix64(args.seed)

    t0 = time.monotonic()
    sender.send(f"CONNECT {calls[sender.name]} {calls[receiver.name]}")
    end = t0 + args.window
    sent = 0
    while time.monotonic() < end:
        with sender.lock:
            up = sender.connected_at is not None and sender.disconnected_at is None
            queued = sender.buffer
        if up and queued < args.keep:
            chunk = stream.take(args.chunk)
            sender.data.sendall(chunk)
            sent += len(chunk)
            with sender.lock:
                sender.buffer += len(chunk)  # until the modem's next BUFFER says otherwise
        time.sleep(0.05)
    with receiver.lock:
        matched, received, mismatch = receiver.matched, receiver.received, receiver.mismatch_at

    for st in (sender, receiver):
        if st.connected_at is not None and st.disconnected_at is None:
            st.send("DISCONNECT")
    idle = all(
        st.wait(lambda s: s.connected_at is None or s.disconnected_at is not None, 120)
        for st in (sender, receiver)
    )
    if not idle:
        for st in (sender, receiver):
            st.send("ABORT")
    for st in (a, b):
        st.send("LISTEN OFF")
        time.sleep(0.2)
        st.close()

    connect_s = None if sender.connected_at is None else sender.connected_at - t0
    return {
        "seed": args.seed,
        "sender": sender.name,
        "window_s": args.window,
        "connect_s": connect_s,
        "sent_bytes": sent,
        "received_bytes": received,
        "matched_bytes": matched,
        "first_mismatch": mismatch,
        "goodput_bpm": matched * 60.0 / args.window,
        "clean_end": idle,
        "log": {st.name: [[round(t - t0, 3), line] for t, line in st.lines] for st in (a, b)},
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--a", required=True, help="station A's command port, HOST:PORT")
    ap.add_argument("--b", required=True, help="station B's command port, HOST:PORT")
    ap.add_argument("--call-a", default="N0BNA")
    ap.add_argument("--call-b", default="N0BNB")
    ap.add_argument("--seed", type=int, required=True)
    ap.add_argument("--window", type=float, default=600.0)
    ap.add_argument(
        "--bw", type=int, default=2300, help="the mode under test: BW500, BW2300, BW2750"
    )
    ap.add_argument("--keep", type=int, default=8192, help="bytes kept queued at the sending modem")
    ap.add_argument("--chunk", type=int, default=1024)
    ap.add_argument("--out", help="write the result here as well as to standard output")
    args = ap.parse_args()
    result = trial(args)
    text = json.dumps(result, indent=1)
    if args.out:
        with open(args.out, "w", encoding="utf-8") as f:
            f.write(text + "\n")
    summary = {k: v for k, v in result.items() if k != "log"}
    print(json.dumps(summary))
    return 0


if __name__ == "__main__":
    sys.exit(main())
