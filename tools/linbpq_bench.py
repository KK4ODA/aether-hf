# SPDX-License-Identifier: MIT OR Apache-2.0
"""The linbpq bench: drive linbpq's VARA port against Aether with no radio.

linbpq (G8BPQ's node and BBS, GPL) talks to a modem over VARA's published TCP interface, and
interlocks the modems that share a radio by telling all but the busy one ``LISTEN OFF``
(``docs/research/linbpq/00-plan.md``). This tool is the bench's four hands, standard library
only:

* ``station PORT STEP…`` drives a daemon over its control API (``ws://127.0.0.1:PORT/v1``) and
  prints its events: the far station that calls or probes the node.
* ``node STEP…`` logs into linbpq's telnet port and types at the node: ``ATTACH 2`` and
  ``C <call>`` make it call out through Aether.
* ``othermodem PORT`` is another modem on the same radio: a VARA command port (and the data
  port above it) that answers ``OK``, logs what linbpq says, and says the lines written to its
  inject file. ``CONNECTED KG9NI-1 KK4ODA-7 2300`` there puts linbpq in a session on that port,
  which suspends the other ports of its interlock group.
* ``flrig PORT`` stands in for flrig's XML-RPC server, which linbpq's ``RIGCONTROL FLRIG``
  steps the radio through while it scans: it keeps a dial, a mode and a PTT, answers in the form
  linbpq's parser reads, and logs every call with the time to the millisecond, so a step can be
  set beside the host port's ``LISTEN`` and ``PTT`` lines. With ``--moves FILE`` it also writes
  ``move WHO HZ`` there at every change of the dial: the channel server's command file, so the
  daemon on the channel hears only the dial linbpq has put the radio on.

A station step is ``connect=CALL``, ``probe=CALL``, ``send=TEXT`` (``\\r`` for a return),
``disconnect``, ``wait=SECONDS`` or ``until=STATE,SECONDS``. A node step is ``LINE|SECONDS``: the
line to type and how long to read after it.
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import queue
import socket
import struct
import sys
import threading
import time
from collections.abc import Callable
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from control_ws import ControlSocket

Event = dict[str, object]


def stamp(t: float | None = None) -> str:
    return time.strftime("%H:%M:%S", time.localtime(t))


def stamp_ms(t: float | None = None) -> str:
    t = time.time() if t is None else t
    return f"{time.strftime('%H:%M:%S', time.localtime(t))}.{int(t * 1000) % 1000:03d}"


class Watched(ControlSocket):
    """A control connection that keeps the daemon's events as well as its answers."""

    def __init__(self, port: int) -> None:
        self.events: queue.Queue[tuple[float, Event]] = queue.Queue()
        super().__init__(port)

    def _read(self) -> None:
        # the base class's loop, which drops events; a bench wants to see them
        try:
            while not self.closed:
                b0, b1 = self._exact(2)
                opcode, n = b0 & 0x0F, b1 & 0x7F
                if n == 126:
                    (n,) = struct.unpack("!H", self._exact(2))
                elif n == 127:
                    (n,) = struct.unpack("!Q", self._exact(8))
                payload = self._exact(n)
                if opcode == 0x9:
                    self._frame(0xA, payload)
                elif opcode == 0x8:
                    break
                elif opcode == 0x1:
                    message = json.loads(payload)
                    if message.get("id") is not None:
                        with self._arrived:
                            self._answers[str(message["id"])] = message
                            self._arrived.notify_all()
                    elif "event" in message:
                        self.events.put((time.time(), message))
        except (OSError, ConnectionError, ValueError):
            pass
        finally:
            self.closed = True
            with self._arrived:
                self._arrived.notify_all()

    def watch(self, seconds: float, until: Callable[[Event], bool] | None = None) -> None:
        """Print the session's events for up to ``seconds``, or until ``until`` says stop."""
        end = time.time() + seconds
        while time.time() < end:
            try:
                t, event = self.events.get(timeout=max(0.05, end - time.time()))
            except queue.Empty:
                break
            name = event["event"]
            data = event.get("data")
            if name == "data":
                # the payload is the event's data, or its `data` field
                text = data.get("data") if isinstance(data, dict) else data
                if isinstance(text, str):
                    print(f"{stamp(t)} data {base64.b64decode(text)!r}")
            elif name == "state" and isinstance(data, dict):
                print(f"{stamp(t)} state {data.get('name')} {data.get('detail')}")
            elif name == "log" and isinstance(data, dict) and data.get("name") != "busy":
                print(f"{stamp(t)} log {data.get('name')}: {data.get('detail')}")
            elif name == "frame" and isinstance(data, dict) and data.get("decoded"):
                print(f"{stamp(t)} frame {data.get('kind')} {data.get('from')} > {data.get('to')}")
            if until is not None and until(event):
                break


def state_is(name: str) -> Callable[[Event], bool]:
    def reached(event: Event) -> bool:
        data = event.get("data")
        return event["event"] == "state" and isinstance(data, dict) and data.get("name") == name

    return reached


def run_station(port: int, steps: list[str]) -> None:
    link = Watched(port)
    try:
        for step in steps:
            verb, _, arg = step.partition("=")
            if verb in ("connect", "probe"):
                print(verb, link.request(verb, {"remote": arg}))
            elif verb == "send":
                data = base64.b64encode(arg.replace("\\r", "\r").encode()).decode()
                print("send", link.request("send", {"data": data}))
            elif verb == "disconnect":
                print("disconnect", link.request("disconnect"))
            elif verb == "wait":
                link.watch(float(arg))
            elif verb == "until":
                name, _, seconds = arg.partition(",")
                link.watch(float(seconds or 120), until=state_is(name))
            else:
                raise SystemExit(f"unknown station step {step!r}")
    finally:
        link.close()


def read_for(sock: socket.socket, seconds: float) -> str:
    """What the node says within ``seconds``, its telnet negotiation left out."""
    end = time.time() + seconds
    got = b""
    while time.time() < end:
        sock.settimeout(max(0.05, end - time.time()))
        try:
            chunk = sock.recv(4096)
        except TimeoutError:
            break
        if not chunk:
            break
        got += chunk
    out = bytearray()
    i = 0
    while i < len(got):
        if got[i] == 0xFF and i + 2 < len(got):
            i += 3
            continue
        out.append(got[i])
        i += 1
    return out.decode(errors="replace")


def run_node(address: str, user: str, password: str, steps: list[str]) -> None:
    host, _, port = address.rpartition(":")
    with socket.create_connection((host, int(port)), timeout=10) as sock:
        print(read_for(sock, 1.0), end="")
        sock.sendall(user.encode() + b"\r\n")
        print(read_for(sock, 1.0), end="")
        sock.sendall(password.encode() + b"\r\n")
        print(read_for(sock, 2.0), end="")
        for step in steps:
            line, _, wait = step.partition("|")
            print(f"\n>>> {line}  [{stamp()}]")
            if line:
                sock.sendall(line.encode() + b"\r\n")
            print(read_for(sock, float(wait or 2)), end="", flush=True)


def serve_data(port: int) -> None:
    server = socket.create_server(("127.0.0.1", port), reuse_port=False)
    while True:
        conn, _ = server.accept()
        print(f"{stamp()} data port opened", flush=True)
        with conn:
            while conn.recv(4096):
                pass


def run_othermodem(port: int, inject: Path) -> None:
    threading.Thread(target=serve_data, args=(port + 1,), daemon=True).start()
    server = socket.create_server(("127.0.0.1", port))
    while True:
        conn, _ = server.accept()
        conn.settimeout(0.2)
        print(f"{stamp()} command port opened", flush=True)
        pending = b""
        with conn:
            while True:
                try:
                    got = conn.recv(4096)
                    if not got:
                        break
                    pending += got
                    while b"\r" in pending:
                        line, pending = pending.split(b"\r", 1)
                        text = line.decode(errors="replace").strip()
                        if text:
                            print(f"{stamp()} <- {text}", flush=True)
                            conn.sendall(b"OK\r")
                except TimeoutError:
                    pass
                if inject.exists():
                    lines = [line.strip() for line in inject.read_text().splitlines()]
                    inject.unlink()
                    for text in filter(None, lines):
                        print(f"{stamp()} -> {text}", flush=True)
                        conn.sendall(text.encode() + b"\r")
        print(f"{stamp()} command port closed", flush=True)


class Rig:
    """What the flrig stand-in holds: the dial in hertz, the mode, the bandwidth and the PTT."""

    def __init__(self, dial_hz: int) -> None:
        self.dial_hz = dial_hz
        self.mode = "USB"
        self.bandwidth = 3000
        self.ptt = 0

    def call(self, method: str, value: str) -> str:
        """Do one method and say its result as the XML of a ``<value>``'s contents.

        linbpq reads a reply holding ``<i4>`` or an empty value as the answer to a set, an
        ``<array>`` as the bandwidth, a number as the dial in hertz, and other text as the mode.
        """
        if method == "rig.set_vfo":
            self.dial_hz = round(float(value))
            return ""
        if method == "rig.set_mode":
            self.mode = value
            return ""
        if method == "rig.set_bandwidth":
            self.bandwidth = int(float(value or 0))
            return ""
        if method == "rig.set_ptt":
            self.ptt = int(float(value or 0))
            return ""
        if method == "rig.set_power":
            return ""
        if method == "rig.get_vfo":
            return str(self.dial_hz)
        if method == "rig.get_mode":
            return self.mode
        if method == "rig.get_bw":
            return f"<array><data><value>{self.bandwidth}</value><value></value></data></array>"
        if method == "rig.get_ptt":
            return f"<i4>{self.ptt}</i4>"
        return ""


def between(text: str, start: str, end: str) -> str:
    """The text between the first ``start`` and the ``end`` after it, or nothing."""
    at = text.find(start)
    if at < 0:
        return ""
    at += len(start)
    stop = text.find(end, at)
    return text[at:stop] if stop >= 0 else ""


def serve_flrig_client(
    conn: socket.socket, rig: Rig, lock: threading.Lock, moves: tuple[Path, str] | None = None
) -> None:
    """Answer one connection's requests in turn: linbpq keeps a connection open for all of them.

    ``moves`` is the channel server's command file and the station whose radio this is: a change
    of the dial is written there as ``move WHO HZ`` before the answer goes back, as a radio has
    moved by the time it answers its CAT.
    """
    pending = b""
    with conn:
        while True:
            while b"\r\n\r\n" not in pending:
                got = conn.recv(4096)
                if not got:
                    return
                pending += got
            head, _, pending = pending.partition(b"\r\n\r\n")
            length = 0
            for line in head.decode(errors="replace").split("\r\n"):
                name, _, number = line.partition(":")
                if name.strip().lower() == "content-length":
                    length = int(number.strip() or 0)
            while len(pending) < length:
                got = conn.recv(4096)
                if not got:
                    return
                pending += got
            body, pending = pending[:length].decode(errors="replace"), pending[length:]
            method = between(body, "<methodName>", "</methodName>").strip()
            raw = between(body, "<value>", "</value>")
            value = between(raw, ">", "<") if raw.startswith("<") else raw
            with lock:
                before = rig.dial_hz
                result = rig.call(method, value.strip())
                moved = f" (from {before})" if rig.dial_hz != before else ""
                if moved and moves is not None:
                    with moves[0].open("a", encoding="utf-8") as out:
                        out.write(f"move {moves[1]} {rig.dial_hz}\n")
            if not method.startswith("rig.get_"):
                print(f"{stamp_ms()} {method} {value.strip()}{moved}", flush=True)
            reply = (
                '<?xml version="1.0"?>\r\n<methodResponse><params><param>\r\n'
                f"\t<value>{result}</value>\r\n</param></params></methodResponse>\r\n"
            )
            data = reply.encode()
            conn.sendall(
                b"HTTP/1.1 200 OK\r\nServer: XMLRPC++ 0.8\r\nContent-Type: text/xml\r\n"
                + f"Content-length: {len(data)}\r\n\r\n".encode()
                + data
            )


def run_flrig(port: int, dial_hz: int, moves: tuple[Path, str] | None = None) -> None:
    rig, lock = Rig(dial_hz), threading.Lock()
    server = socket.create_server(("127.0.0.1", port))
    print(f"{stamp_ms()} flrig stand-in on {port}, dial {dial_hz}", flush=True)
    while True:
        conn, _ = server.accept()
        threading.Thread(
            target=serve_flrig_client, args=(conn, rig, lock, moves), daemon=True
        ).start()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = parser.add_subparsers(dest="what", required=True)
    station = sub.add_parser("station", help="drive a daemon over its control API")
    station.add_argument("port", type=int)
    station.add_argument("steps", nargs="*")
    node = sub.add_parser("node", help="type at linbpq's node over telnet")
    node.add_argument("--address", default="127.0.0.1:8010")
    node.add_argument("--user", default="test")
    node.add_argument("--password", default="test")
    node.add_argument("steps", nargs="*")
    other = sub.add_parser("othermodem", help="another modem on linbpq's interlock group")
    other.add_argument("port", type=int, nargs="?", default=8400)
    other.add_argument("--inject", type=Path, default=Path(os.getcwd()) / "inject.txt")
    flrig = sub.add_parser("flrig", help="flrig's XML-RPC server, for linbpq's RIGCONTROL")
    flrig.add_argument("port", type=int, nargs="?", default=12345)
    flrig.add_argument("--dial", type=int, default=7_101_000, help="the dial at start, Hz")
    flrig.add_argument(
        "--moves", type=Path, help="a channel server's command file, told of every move"
    )
    flrig.add_argument("--who", default="a", help="the channel server's name for this radio")
    args = parser.parse_args()
    if args.what == "flrig":
        run_flrig(args.port, args.dial, (args.moves, args.who) if args.moves else None)
    elif args.what == "station":
        run_station(args.port, args.steps)
    elif args.what == "node":
        run_node(args.address, args.user, args.password, args.steps)
    else:
        run_othermodem(args.port, args.inject)


if __name__ == "__main__":
    main()
