# SPDX-License-Identifier: MIT OR Apache-2.0
"""linbpq beside a second program on one Aether: does linbpq's scan move the radio under it?

    LINBPQ=/path/to/linbpq .venv/bin/python share_run.py RUNS ARM DAEMON CALLS

KG9NI (2026-12-04) has to stop linbpq before RadioPost can use the radio. linbpq's scan pauses
for its own calls and sessions and while it keys PTT; a call or session of another program on
the same Aether reaches linbpq only as ``BUSY ON`` and ``PTT ON``/``PTT OFF``. This bench puts a
stand-in for RadioPost on the node's Aether (a control-API connection that claims ``VE3ZZA``)
and has it call a station fixed on 3.590 MHz while linbpq scans 7.101 and 3.590 MHz.

ARM is ``scan`` (linbpq scans throughout), ``scanstop`` (before each call the node's sysop
types ``RADIO 2 SCANSTOP``, the radio is set to 3.590 MHz at flrig, and ``RADIO 2 SCANSTART``
follows the session) or ``callsign`` (the program claims linbpq's node callsign, and the answer
is kept). Each call carries 400 bytes out and 2000 back, then the program disconnects.
``calls.jsonl`` has a line a call, with the dial moves linbpq made during its session.
"""

from __future__ import annotations

import base64
import contextlib
import json
import os
import queue
import signal
import socket
import sys
import time
import urllib.request
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from pending_run import BPQ, LINBPQ, PY, REPO, STATION, start  # noqa: E402

sys.path.insert(0, str(REPO / "tools"))
from linbpq_bench import Watched, read_for  # noqa: E402

NODE = "VE3ZZA-7"
PROGRAM = "VE3ZZA"
GATEWAY = "VE3ZZB-6"
GATEWAY_HZ = 3590000
OUT_BYTES = 400
BACK_BYTES = 2000

SCENARIO = """\
name = "linbpq-share"
bandwidth = 2300
seconds = 20000
seed = 7
realtime = true

[stations.a]
callsign = "VE3ZZA-5"
dial_hz = 7101000
[stations.b]
callsign = "VE3ZZB-6"
dial_hz = 3590000

[path]
profile = "awgn"
snr_db = 10.0
"""


def node_says(lines: list[str]) -> str:
    """Log into linbpq's telnet port as its sysop and type ``lines``; what the node answered."""
    with socket.create_connection(("127.0.0.1", 8010), timeout=10) as sock:
        said = read_for(sock, 1.0)
        sock.sendall(b"test\r\n")
        said += read_for(sock, 1.0)
        sock.sendall(b"test\r\n")
        said += read_for(sock, 2.0)
        for line in lines:
            sock.sendall(line.encode() + b"\r\n")
            said += f"\n>>> {line}\n" + read_for(sock, 2.0)
        sock.sendall(b"B\r\n")
        said += read_for(sock, 0.5)
    return said


def knob(hz: int) -> None:
    """Set the radio's dial at flrig, as an operator would."""
    body = (
        '<?xml version="1.0"?><methodCall><methodName>rig.set_vfo</methodName><params>'
        f"<param><value><double>{hz}</double></value></param></params></methodCall>"
    )
    request = urllib.request.Request(
        "http://127.0.0.1:12345/RPC2", data=body.encode(), headers={"Content-Type": "text/xml"}
    )
    with urllib.request.urlopen(request, timeout=5) as answer:
        answer.read()


def moves_between(flrig_log: Path, begin: float, end: float) -> list[tuple[float, int]]:
    """The dial changes the flrig stand-in logged between two wall-clock times."""
    found = []
    for line in flrig_log.read_text(encoding="utf-8").splitlines():
        t, _, rest = line.partition(" ")
        if "rig.set_vfo" in rest and "(from" in rest:
            at = float(t)
            if begin <= at <= end:
                hz = int(rest.split("rig.set_vfo", 1)[1].split()[0])
                found.append((round(at - begin, 2), hz))
    return found


def received(link: Watched, until: float, want: int, got: int) -> tuple[int, str | None, float]:
    """Count data bytes on ``link`` until ``want`` have come, the session ends or time is up."""
    while time.time() < until and got < want:
        try:
            t, event = link.events.get(timeout=0.2)
        except queue.Empty:
            continue
        data = event.get("data")
        if event["event"] == "data":
            text = data.get("data") if isinstance(data, dict) else data
            if isinstance(text, str):
                got += len(base64.b64decode(text))
        elif event["event"] == "state" and isinstance(data, dict):
            if data.get("name") == "disconnected":
                return got, str(data.get("detail")), t
    return got, None, time.time()


def wait_state(link: Watched, names: set[str], seconds: float) -> tuple[dict | None, float]:
    end = time.time() + seconds
    while time.time() < end:
        try:
            t, event = link.events.get(timeout=max(0.05, end - time.time()))
        except queue.Empty:
            break
        data = event.get("data")
        if event["event"] == "state" and isinstance(data, dict) and data.get("name") in names:
            return data, t
    return None, time.time()


def drain(link: Watched) -> None:
    with contextlib.suppress(queue.Empty):
        while True:
            link.events.get_nowait()


def one_call(i: int, arm: str, program: Watched, gateway: Watched, run: Path) -> dict:
    record: dict = {"call": i, "arm": arm}
    if arm == "scanstop":
        record["node_before"] = node_says(["RADIO 2 SCANSTOP"])
        time.sleep(1)
        knob(GATEWAY_HZ)
        time.sleep(2)
    drain(program)
    drain(gateway)
    began = time.time()
    answer = program.request("connect", {"remote": GATEWAY, "tries": 6})
    record["connect"] = answer.get("result") or answer.get("error")
    state, at = wait_state(program, {"connected", "disconnected"}, 200)
    record["outcome"] = state and state.get("name")
    record["connect_s"] = round(at - began, 2)
    if record["outcome"] == "connected":
        up = at
        data = base64.b64encode(bytes(range(256)) * (OUT_BYTES // 256) + b"x" * (OUT_BYTES % 256))
        record["sent"] = program.request("send", {"data": data.decode()}).get("ok")
        reply = os.urandom(BACK_BYTES)
        record["replied"] = gateway.request("send", {"data": base64.b64encode(reply).decode()}).get(
            "ok"
        )
        got, ended, t_end = received(program, up + 240, BACK_BYTES, 0)
        record["program_got"] = got
        record["got_all_s"] = round(t_end - up, 2) if got >= BACK_BYTES else None
        if ended is None:
            program.request("disconnect")
            state, t_end = wait_state(program, {"disconnected"}, 150)
            ended = state and state.get("detail")
        record["ended"] = ended
        record["session_s"] = round(t_end - up, 2)
        record["moves"] = moves_between(run / "flrig.log", up, t_end)
    if arm == "scanstop":
        record["node_after"] = node_says(["RADIO 2 SCANSTART"])
    return record


def main() -> None:
    runs, arm = Path(sys.argv[1]).resolve(), sys.argv[2]
    daemon, calls = Path(sys.argv[3]).resolve(), int(sys.argv[4])
    run = runs / arm
    run.mkdir(parents=True, exist_ok=True)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    commands = run / "commands.txt"
    commands.write_text("", encoding="utf-8")
    (run / "scenario.toml").write_text(SCENARIO, encoding="utf-8")
    procs = []
    try:
        procs.append(
            start(
                [
                    PY,
                    str(REPO / "tools/channel_server.py"),
                    "--scenario",
                    str(run / "scenario.toml"),
                    "--port",
                    "0",
                    "--port-file",
                    str(run / "port.txt"),
                    "--report",
                    str(run / "channel.json"),
                    "--command-file",
                    str(commands),
                ],
                REPO,
                run / "channel.log",
            )
        )
        for _ in range(100):
            if (run / "port.txt").exists() and (run / "port.txt").read_text().strip():
                break
            time.sleep(0.1)
        channel = f"127.0.0.1:{(run / 'port.txt').read_text().strip()}"
        for who, callsign, host, control in (
            ("a", "VE3ZZA-5", "true", 8515),
            ("b", GATEWAY, "false", 8516),
        ):
            d = run / who
            d.mkdir(exist_ok=True)
            (d / "station.toml").write_text(
                STATION.format(
                    callsign=callsign,
                    host=host,
                    host_port=8300 if who == "a" else 8310,
                    scans="true" if who == "a" else "false",
                    control=control,
                ),
                encoding="utf-8",
            )
            procs.append(
                start(
                    [str(daemon), "--config", str(d / "station.toml"), "--channel", channel],
                    d,
                    run / f"{who}.log",
                )
            )
        time.sleep(3)
        procs.append(
            start(
                [
                    PY,
                    str(REPO / "tools/linbpq_bench.py"),
                    "flrig",
                    "12345",
                    "--dial",
                    "7101000",
                    "--moves",
                    str(commands),
                    "--who",
                    "a",
                ],
                REPO,
                run / "flrig.log",
            )
        )
        bpq = run / "bpq"
        bpq.mkdir(exist_ok=True)
        (bpq / "bpq32.cfg").write_text(BPQ, encoding="utf-8")
        procs.append(start([str(LINBPQ)], bpq, run / "linbpq.log"))
        program = Watched(8515)
        for _ in range(60):
            claims = program.request("status").get("result", {}).get("claims") or []
            if any(NODE in c.get("callsigns", []) for c in claims):
                break
            time.sleep(1)
        else:
            raise SystemExit("linbpq never claimed the node's callsign")
        time.sleep(25)
        out = (run / "calls.jsonl").open("a", encoding="utf-8")
        program.request("hello", {"app": "RadioPost stand-in"})
        if arm == "callsign":
            for wanted in ([NODE], ["VE3ZZA-8"], [PROGRAM]):
                answer = program.request("claim", {"callsigns": wanted})
                line = {"claim": wanted, "answer": answer.get("result") or answer.get("error")}
                out.write(json.dumps(line) + "\n")
                print(json.dumps(line), flush=True)
            return
        print(json.dumps(program.request("claim", {"callsigns": [PROGRAM]})), flush=True)
        gateway = Watched(8516)
        for i in range(calls):
            record = one_call(i, arm, program, gateway, run)
            out.write(json.dumps(record) + "\n")
            out.flush()
            print(json.dumps(record), flush=True)
            time.sleep(8)
        gateway.close()
        program.close()
    finally:
        for p in reversed(procs):
            with contextlib.suppress(ProcessLookupError):
                p.send_signal(signal.SIGTERM)
        time.sleep(4)
        for p in procs:
            if p.poll() is None:
                p.kill()


if __name__ == "__main__":
    main()
