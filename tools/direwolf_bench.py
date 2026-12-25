# SPDX-License-Identifier: MIT OR Apache-2.0
"""P5 of ``docs/research/aether-fm/12-packet-ports.md``: Aether FM's packet ports against Dire
Wolf, through the scenario harness's channel server.

Station a is an Aether FM daemon with its KISS and AGW ports open. Station b is Dire Wolf 1.7,
built from source and run as a program: never read for code. This script stands between Dire
Wolf and the channel server as b's sound card. What b hears goes to Dire Wolf's standard input
(``ADEVICE stdin``, 16-bit mono at 48 kHz); what Dire Wolf plays goes through an ALSA ``file``
device on a ``null`` slave into a file, which this script reads and plays on the air. Dire Wolf
keys nothing: the channel keys b while it plays audio, as a radio on VOX would.

The ``null`` device takes a frame as fast as Dire Wolf writes it, so Dire Wolf believes its
transmission over before it is on the air, and its own timers start up to a frame early. That is
a limit of this bench, not of a radio, and the results say so.

Run with ``uv run python tools/direwolf_bench.py --direwolf <direwolf> --daemon <aetherd>
--out <dir>``; it writes ``result.json`` there with the verdict of each part."""

from __future__ import annotations

import argparse
import json
import os
import socket
import struct
import subprocess
import sys
import threading
import time
import tomllib
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))

from agw_client import AgwClient
from kiss_test_client import ax25_ui, kiss_encode
from session_matrix import STATION_TOML, free_port, incompressible, schema_of

ROOT = Path(__file__).resolve().parents[1]
SCENARIO = ROOT / "bench" / "scenarios" / "fm" / "packet" / "fm-direwolf.toml"
RATE = 48_000
MSG_BLOCK, MSG_PLAY, MSG_READY, MSG_GAP, MSG_SKIP, MSG_DIAL = 1, 2, 3, 6, 7, 8


class DireWolfCard:
    """Dire Wolf's sound card on the channel server: lockstep blocks in, its audio out."""

    def __init__(self, channel: int, callsign: str, out: Path, level: float):
        self.out = out
        self.level = level
        self.at = 0
        self.played_s = 0.0
        self.sock = socket.create_connection(("127.0.0.1", channel))
        self.sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        name = callsign.encode()
        self.sock.sendall(b"AEC1" + struct.pack("<IH", RATE, len(name)) + name)
        self.stop = threading.Event()

    def read_exact(self, n: int) -> bytes:
        data = bytearray()
        while len(data) < n:
            got = self.sock.recv(n - len(data))
            if not got:
                raise ConnectionError("channel closed")
            data += got
        return bytes(data)

    def played(self) -> np.ndarray:
        """What Dire Wolf wrote since the last block, as floats at the bench's level."""
        try:
            size = self.out.stat().st_size
        except OSError:
            return np.zeros(0, dtype=np.float32)
        size -= size % 2
        if size <= self.at:
            return np.zeros(0, dtype=np.float32)
        with self.out.open("rb") as f:
            f.seek(self.at)
            raw = f.read(size - self.at)
        self.at += len(raw)
        pcm = np.frombuffer(raw, dtype="<i2").astype(np.float32)
        return pcm * (self.level / 32768.0)

    def run(self, stdin) -> None:  # type: ignore[no-untyped-def]
        try:
            self.sock.sendall(bytes([MSG_READY]))  # a station asks for its first block
            while not self.stop.is_set():
                kind = self.read_exact(1)[0]
                if kind in (MSG_GAP, MSG_SKIP, MSG_DIAL):
                    self.read_exact(8)
                    continue
                if kind != MSG_BLOCK:
                    raise ConnectionError(f"message {kind}")
                _clock, _consumed, n = struct.unpack("<QQI", self.read_exact(20))
                heard = np.frombuffer(self.read_exact(4 * n), dtype="<f4")
                pcm = np.clip(heard * 32767.0, -32768, 32767).astype("<i2")
                stdin.write(pcm.tobytes())
                stdin.flush()
                out = self.played()
                if len(out):
                    self.played_s += len(out) / RATE
                    self.sock.sendall(
                        struct.pack("<BI", MSG_PLAY, len(out)) + out.astype("<f4").tobytes()
                    )
                self.sock.sendall(bytes([MSG_READY]))
        except (ConnectionError, OSError, ValueError) as e:
            if not self.stop.is_set():
                print(f"  Dire Wolf's card stopped: {e!r}", flush=True)


def write_direwolf(run: Path, callsign: str, agw: int, kiss: int) -> Path:
    """Dire Wolf's configuration and the ALSA device its audio leaves through."""
    (run / ".asoundrc").write_text(
        'pcm.dwout {\n  type file\n  slave.pcm "null"\n'
        f'  file "{(run / "out.raw").as_posix()}"\n  format "raw"\n}}\n',
        encoding="utf-8",
    )
    conf = run / "direwolf.conf"
    conf.write_text(
        "ADEVICE stdin dwout\nARATE 48000\nACHANNELS 1\nCHANNEL 0\n"
        f"MYCALL {callsign}\nMODEM 1200\nAGWPORT {agw}\nKISSPORT {kiss}\n",
        encoding="utf-8",
    )
    return conf


def write_aether(run: Path, binary: Path, callsign: str, control: int, agw: int, kiss: int) -> Path:
    schema = schema_of(binary)
    record = (run / "recordings").resolve()
    record.mkdir(parents=True, exist_ok=True)
    config = run / "station.toml"
    config.write_text(
        STATION_TOML.format(
            schema=min(schema, 16),
            turnaround="\nturnaround_ms = 0",
            host_scans="\nscans = false",
            call_tries="\ncall_tries = 2",
            identify_by='\nidentify_by = "data"',
            cw_id_interval="",
            callsign=callsign,
            tx_level=0.25,
            bandwidth=2300,
            wait_for_clear="true",
            answer_gap_ms=0,
            max_mode=19,
            control=control,
            record=record.as_posix(),
            cw_id="false",
            max_key="",
            host="false",
            host_port=free_port(),
            ptt="none",
            operator="",
        )
        + f'\n[agw]\nenabled = true\nbind = "127.0.0.1:{agw}"\ntrace = false\n'
        + f'\n[kiss]\nenabled = true\nbind = "127.0.0.1:{kiss}"\n',
        encoding="utf-8",
    )
    return config


def wait(what: str, done, seconds: float) -> bool:  # type: ignore[no-untyped-def]
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if done():
            return True
        time.sleep(0.1)
    print(f"  timed out: {what}", flush=True)
    return False


def ui_both_ways(a_kiss: int, a_log: Path, b_kiss: int, b_log: Path, a: str, b: str, n: int):  # type: ignore[no-untyped-def]
    """``n`` UI frames from each side, 10 s apart; how many the other heard."""
    sent_a = socket.create_connection(("127.0.0.1", a_kiss))
    sent_b = socket.create_connection(("127.0.0.1", b_kiss))
    for i in range(n):
        sent_a.sendall(kiss_encode(ax25_ui(a, "BEACON", f"P5 A {i:03d}".encode())))
        time.sleep(5)
        sent_b.sendall(kiss_encode(ax25_ui(b, "BEACON", f"P5 B {i:03d}".encode())))
        time.sleep(5)
    sent_a.close()
    sent_b.close()

    def heard() -> tuple[int, int]:
        b_text = b_log.read_text(encoding="utf-8", errors="replace")
        a_text = a_log.read_text(encoding="utf-8", errors="replace")
        # Dire Wolf logs a frame it decoded as "[0.2] W4ODA>BEACON:..."; its own as "[0L] N0DW>..."
        at_b = sum(1 for i in range(n) if f"{a}>BEACON:P5 A {i:03d}" in b_text)
        return at_b, a_text.count(f"packet: heard {b}>BEACON")

    wait("the last frames heard", lambda: min(heard()) >= n, 30)
    heard_at_b, heard_at_a = heard()
    return heard_at_b, heard_at_a


def session(caller_port: int, called_port: int, me: str, other: str, n: int) -> dict:
    """An AGW program at ``caller_port`` calls one at ``called_port``, ``n`` bytes each way."""
    there, back = incompressible(n, 0xA6), incompressible(n, 0xB7)
    caller, called = AgwClient(caller_port), AgwClient(called_port)
    got = {"caller": bytearray(), "called": bytearray()}
    seen: dict[str, set[str]] = {"caller": set(), "called": set()}

    def read() -> None:
        for who, program in (("caller", caller), ("called", called)):
            for f in program.take():
                if f.kind == "D":
                    got[who] += f.data
                elif f.kind in "CdX":
                    seen[who].add(f.kind)

    began = time.monotonic()
    out = {"bytes": n, "ok": False}
    try:
        caller.register(me)
        called.register(other)
        if not wait(
            "registered", lambda: (read(), "X" in seen["caller"] and "X" in seen["called"])[1], 10
        ):
            return out
        caller.connect(me, other)
        if not wait(
            "connected", lambda: (read(), "C" in seen["caller"] and "C" in seen["called"])[1], 120
        ):
            return out
        up = time.monotonic()
        caller.send(me, other, there)
        called.send(other, me, back)
        budget = max(120.0, 2 * n * 8 / 1200 * 5)
        moved = wait(
            "data both ways",
            lambda: (read(), len(got["caller"]) >= n and len(got["called"]) >= n)[1],
            budget,
        )
        carried = time.monotonic()
        caller.disconnect(me, other)
        ended = wait(
            "end heard", lambda: (read(), "d" in seen["caller"] and "d" in seen["called"])[1], 120
        )
        identical = bytes(got["called"]) == there and bytes(got["caller"]) == back
        out.update(
            ok=bool(moved and identical and ended),
            up_s=round(up - began, 1),
            carried_s=round(carried - up, 1),
            caller_got=len(got["caller"]),
            called_got=len(got["called"]),
            identical=identical,
            end_heard=ended,
        )
        return out
    finally:
        caller.close()
        called.close()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--direwolf", type=Path, required=True)
    ap.add_argument("--daemon", type=Path, required=True)
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--scenario", type=Path, default=SCENARIO)
    ap.add_argument("--bytes", type=int, default=10_000)
    ap.add_argument("--frames", type=int, default=5)
    ap.add_argument("--level", type=float, default=0.25, help="Dire Wolf's peak on the air")
    args = ap.parse_args()
    scenario = tomllib.loads(args.scenario.read_text(encoding="utf-8"))
    st = scenario["stations"]
    a_call, b_call = st["a"]["callsign"], st["b"]["callsign"]
    out = args.out.resolve()
    (out / "a").mkdir(parents=True, exist_ok=True)
    (out / "b").mkdir(parents=True, exist_ok=True)
    port_file, progress = out / "channel.port", out / "progress"
    server = subprocess.Popen(
        [
            sys.executable, str(ROOT / "tools" / "channel_server.py"),
            "--scenario", str(args.scenario), "--port-file", str(port_file),
            "--report", str(out / "channel.json"), "--progress-file", str(progress),
        ],
        stdout=(out / "channel.out").open("wb"), stderr=subprocess.STDOUT,
    )  # fmt: skip
    wait("channel server", port_file.exists, 30)
    channel = int(port_file.read_text().strip())
    a_control, a_agw, a_kiss = free_port(), free_port(), free_port()
    b_agw, b_kiss = low_port(), low_port()
    config = write_aether(out / "a", args.daemon, a_call, a_control, a_agw, a_kiss)
    daemon = subprocess.Popen(
        [str(args.daemon), "--config", str(config), "--channel", f"127.0.0.1:{channel}", "--air", "fm"],
        stdout=(out / "a" / "aetherd.out").open("wb"), stderr=subprocess.STDOUT,
    )  # fmt: skip
    conf = write_direwolf(out / "b", b_call, b_agw, b_kiss)
    env = dict(os.environ, HOME=str(out / "b"))
    dw_log = out / "b" / "direwolf.out"
    dw = subprocess.Popen(
        ["stdbuf", "-oL", str(args.direwolf), "-c", str(conf), "-t", "0"],
        stdin=subprocess.PIPE, stdout=dw_log.open("wb"), stderr=subprocess.STDOUT,
        cwd=out / "b", env=env,
    )  # fmt: skip
    card = DireWolfCard(channel, b_call, out / "b" / "out.raw", args.level)
    threading.Thread(target=card.run, args=(dw.stdin,), daemon=True).start()
    result: dict = {"direwolf": str(args.direwolf), "daemon": str(args.daemon)}
    try:
        wait(
            "Dire Wolf's AGW port",
            lambda: "port " + str(b_agw) in dw_log.read_text(errors="replace"),
            20,
        )
        wait("Aether's AGW port", lambda: _listening(a_agw), 20)
        time.sleep(5)
        at_b, at_a = ui_both_ways(
            a_kiss, out / "a" / "aetherd.out", b_kiss, dw_log, a_call, b_call, args.frames
        )
        result["ui"] = {
            "sent_each_way": args.frames,
            "heard_at_direwolf": at_b,
            "heard_at_aether": at_a,
        }
        print(f"UI frames: Dire Wolf heard {at_b}, Aether heard {at_a}", flush=True)
        if not args.bytes:  # a check of the bench alone: no sessions, no verdict
            return 0
        result["aether_calls"] = session(a_agw, b_agw, a_call, b_call, args.bytes)
        print(f"Aether calls Dire Wolf: {result['aether_calls']}", flush=True)
        time.sleep(10)
        result["direwolf_calls"] = session(b_agw, a_agw, b_call, a_call, args.bytes)
        print(f"Dire Wolf calls Aether: {result['direwolf_calls']}", flush=True)
        result["direwolf_played_s"] = round(card.played_s, 1)
        result["pass"] = (
            at_b >= args.frames
            and at_a >= args.frames
            and result["aether_calls"]["ok"]
            and result["direwolf_calls"]["ok"]
        )
    finally:
        card.stop.set()
        for proc in (dw, daemon, server):
            proc.terminate()
        for proc in (dw, daemon, server):
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()
        report = out / "channel.json"
        if report.exists():
            for call, acct in json.loads(report.read_text()).get("stations", {}).items():
                dropped = float(acct.get("stall_dropped_s") or 0.0)
                if dropped:
                    result.setdefault("invalid", []).append(f"{call} dropped {dropped} s of audio")
        (out / "result.json").write_text(json.dumps(result, indent=1), encoding="utf-8")
    print(json.dumps(result), flush=True)
    return 0 if result.get("pass") and not result.get("invalid") else 1


def low_port() -> int:
    """A free port Dire Wolf takes: it refuses any above 49151."""
    import random

    while True:
        port = random.randint(20000, 49151)
        with socket.socket() as s:
            try:
                s.bind(("127.0.0.1", port))
                return port
            except OSError:
                continue


def _listening(port: int) -> bool:
    try:
        socket.create_connection(("127.0.0.1", port), timeout=0.5).close()
        return True
    except OSError:
        return False


if __name__ == "__main__":
    raise SystemExit(main())
