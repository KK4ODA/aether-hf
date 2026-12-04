"""One block of the PENDING bench: real linbpq scanning two dials, a caller calling its node.

    LINBPQ=/path/to/linbpq .venv/bin/python pending_run.py RUNS ARM DAEMON CALLS SEED

RUNS is the folder that collects the blocks (``RUNS/ARM`` is this one), DAEMON the aetherd to run
at both stations. ``pending_summary.py RUNS`` compares the arms; ``00-plan.md``, "The early
PENDING near a step", has the result and how the two daemons were built.

The channel server joins the two daemons only while their radios sit on one dial; the flrig
stand-in tells it of every move linbpq makes (`move a HZ`). Station a is the node's Aether
(linbpq attached, `[host] scans = true`), station b the caller, fixed on 7.101 MHz. Each call
starts after a random wait, so its tries meet linbpq's scan at every phase.
"""

from __future__ import annotations

import contextlib
import json
import os
import queue
import random
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

REPO = Path(__file__).resolve().parents[4]
PY = str(REPO / ".venv/bin/python")
LINBPQ = Path(os.environ.get("LINBPQ", "linbpq"))
sys.path.insert(0, str(REPO / "tools"))
from linbpq_bench import Watched  # noqa: E402

NODE = "VE3ZZA-7"
SCENARIO = """\
name = "linbpq-pending"
bandwidth = 2300
seconds = 20000
seed = {seed}
realtime = true

[stations.a]
callsign = "VE3ZZA-5"
dial_hz = 7101000
[stations.b]
callsign = "VE3ZZB-6"
dial_hz = 7101000

[path]
profile = "awgn"
snr_db = 15.0
"""

STATION = """\
schema_version = 16
callsign = "{callsign}"

[audio]
sample_rate = 48000
tx_level = 0.25

[ptt]
kind = "none"

[radio]
bandwidth = 2300
wait_for_clear = true
call_tries = 2
cw_id = false

[host]
enabled = {host}
bind = "127.0.0.1:{host_port}"
trace = true
scans = {scans}

[control]
enabled = true
bind = "127.0.0.1:{control}"

[update]
check = false

[record]
auto = false
send_to_project = false
"""

BPQ = """\
SIMPLE
NODECALL=VE3ZZA-7
NODEALIAS=BENCH
LOCATOR=FN03
IDINTERVAL=0
BTINTERVAL=0

PORT
 PORTNUM=1
 ID=Telnet
 DRIVER=TELNET
 CONFIG
  LOGGING=1
  CMS=0
  TCPPORT=8010
  HTTPPORT=8080
  MAXSESSIONS=10
  USER=test,test,VE3ZZA,,SYSOP
ENDPORT

PORT
 PORTNUM=2
 ID=Aether via VARA port
 DRIVER=VARA
 INTERLOCK=1
 CONFIG
 ADDR 127.0.0.1 8300 PTT FLRIG
 BW2300
 RIGCONTROL
 FLRIG 127.0.0.1:12345
 5,7.101,USB,VW
 5,3.590,USB,VW
 ****
ENDPORT

APPLICATION 1,BBS,,VE3ZZA-8,BBS,255
"""


def stamped(process: subprocess.Popen, path: Path) -> threading.Thread:
    """Copy a process's output to a file, each line with the wall clock to the millisecond."""

    def copy() -> None:
        with path.open("w", encoding="utf-8") as out:
            assert process.stdout is not None
            for raw in process.stdout:
                t = time.time()
                out.write(f"{t:.3f} {raw.decode(errors='replace').rstrip()}\n")
                out.flush()

    thread = threading.Thread(target=copy, daemon=True)
    thread.start()
    return thread


def start(args: list[str], cwd: Path, log: Path) -> subprocess.Popen:
    process = subprocess.Popen(
        args, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True
    )
    stamped(process, log)
    return process


def wait_state(link: Watched, names: set[str], seconds: float) -> tuple[str | None, float]:
    end = time.time() + seconds
    while time.time() < end:
        try:
            t, event = link.events.get(timeout=max(0.05, end - time.time()))
        except queue.Empty:
            break
        data = event.get("data")
        if event["event"] == "state" and isinstance(data, dict) and data.get("name") in names:
            return str(data.get("name")), t
    return None, time.time()


def main() -> None:
    runs, arm = Path(sys.argv[1]).resolve(), sys.argv[2]
    daemon, calls, seed = Path(sys.argv[3]).resolve(), int(sys.argv[4]), int(sys.argv[5])
    run = runs / arm
    run.mkdir(parents=True, exist_ok=True)
    rng = random.Random(seed)
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(143))
    commands = run / "commands.txt"
    commands.write_text("", encoding="utf-8")
    (run / "scenario.toml").write_text(SCENARIO.format(seed=seed), encoding="utf-8")
    procs: list[subprocess.Popen] = []
    try:
        server = start(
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
        procs.append(server)
        for _ in range(100):
            if (run / "port.txt").exists() and (run / "port.txt").read_text().strip():
                break
            time.sleep(0.1)
        channel = f"127.0.0.1:{(run / 'port.txt').read_text().strip()}"
        for who, callsign, host, control in (
            ("a", "VE3ZZA-5", "true", 8515),
            ("b", "VE3ZZB-6", "false", 8516),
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
        node = Watched(8515)
        for _ in range(60):
            claims = node.request("status").get("result", {}).get("claims") or []
            if any(NODE in c.get("callsigns", []) for c in claims):
                break
            time.sleep(1)
        else:
            raise SystemExit("linbpq never claimed the node's callsign")
        node.close()
        # let the scan run a few steps so the beat is known
        time.sleep(25)
        caller = Watched(8516)
        out = (run / "calls.jsonl").open("a", encoding="utf-8")
        for i in range(calls):
            time.sleep(rng.uniform(2.0, 12.0))
            began = time.time()
            answer = caller.request("connect", {"remote": NODE})
            tries = answer.get("result", {}).get("tries")
            state, at = wait_state(caller, {"connected", "disconnected"}, 180)
            record = {
                "call": i,
                "began": round(began, 3),
                "tries": tries,
                "outcome": state,
                "after_s": round(at - began, 2),
                "answer": answer.get("error"),
            }
            if state == "connected":
                time.sleep(3)
                caller.request("disconnect")
                state, at = wait_state(caller, {"disconnected"}, 120)
                record["ended_after_s"] = round(at - began, 2)
                record["ended"] = state
            out.write(json.dumps(record) + "\n")
            out.flush()
            print(json.dumps(record), flush=True)
            time.sleep(4)
        caller.close()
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
