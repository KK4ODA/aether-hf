"""Unattended Winlink Express trials of ARSFI's Appendix A screen: the two scratch copies of
Winlink Express driven by window messages, over two `aetherd` and the IONOS channel
(``drive.py``), one trial after another, resumable, one CSV row a trial.

    python -m uv run python bench/arsfi/wle/batch.py run A            # Path A, 45 trials
    python -m uv run python bench/arsfi/wle/batch.py run B            # Path B, 40 trials
    python -m uv run python bench/arsfi/wle/batch.py run WGN+30 --trials 2
    python -m uv run python bench/arsfi/wle/batch.py compose 32000    # a template, once
    python -m uv run python bench/arsfi/wle/batch.py compose 32000 --sender b
    python -m uv run python bench/arsfi/wle/batch.py check-ui         # no daemon, a stand-in

A trial: put both copies back from their templates, give the sender's one outbox message a
fresh attachment drawn from the trial's seed, start the daemons and the channel, start both
copies, open their Vara HF P2P sessions, check they are ready and hold the right callsigns,
press Start on the sender, watch the receiver's mailbox for the message and check its
attachment's SHA-256, wait for both closing identifiers, close the copies, stop the daemons
and write the row. ``WINLINK-EXPRESS.md`` says how to run it and what each outcome means.

Prints and records only sizes, hashes, times, titles and button names: never a header, an ini
section or a mailbox's text.
"""

from __future__ import annotations

import argparse
import contextlib
import ctypes
import datetime as dt
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE))

import trials as tr  # noqa: E402
import wlbox  # noqa: E402
from ui import Ui, UiError  # noqa: E402
from wle import AutomationError, Copy, vara_events, wait_for  # noqa: E402

BENCH = Path(os.environ.get("AETHER_WLE_BENCH", r"C:\Dev\AetherBench\arsfi-wle"))
RUNS = Path(os.environ.get("AETHER_ARSFI_RUNS", HERE.parent / "runs")) / "wle-auto"
DAEMON = Path(os.environ.get("AETHER_DAEMON", ROOT / "core" / "target" / "release" / "aetherd"))
LIVE = ("radiopost-gateway-app", "aether-hf")
"""The live gateway's programs: while they run, no daemon starts here (its audio would pay)."""
LIVE_DAEMON = re.compile(r"\\AppData\\Local\\Aether HF\\aetherd\.exe$", re.IGNORECASE)
END_WAIT_S = 120
"""After the message, how long to wait for both closing identifiers."""
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def utc(t: dt.datetime | None) -> str:
    return t.strftime("%Y-%m-%dT%H:%M:%S.%fZ")[:-4] + "Z" if t else ""


def now() -> dt.datetime:
    return dt.datetime.now(dt.UTC)


def keep_awake() -> None:
    """Keep the PC from sleeping while this process runs; the screen may still turn off and
    lock, which window messages do not mind."""
    if sys.platform == "win32":
        es_continuous, es_system_required = 0x80000000, 0x00000001
        ctypes.windll.kernel32.SetThreadExecutionState(es_continuous | es_system_required)


def processes() -> list[dict]:
    """Every process with its id, name and program path (Windows)."""
    script = (
        "Get-CimInstance Win32_Process | Select-Object ProcessId,Name,ExecutablePath,"
        "CommandLine | ConvertTo-Json -Compress"
    )
    out = subprocess.run(
        ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", script],
        capture_output=True,
        text=True,
        check=True,
        creationflags=NO_WINDOW,
    ).stdout
    value = json.loads(out or "[]")
    return value if isinstance(value, list) else [value]


def live_gateway(procs: list[dict]) -> list[str]:
    found = []
    for p in procs:
        name = (p.get("Name") or "").lower()
        path = p.get("ExecutablePath") or ""
        if any(name.startswith(n) for n in LIVE) or LIVE_DAEMON.search(path):
            found.append(f"{p['Name']} ({p['ProcessId']})")
    return found


def copies_running(procs: list[dict], folders: list[Path]) -> list[dict]:
    roots = [str(f.resolve()).lower() for f in folders]
    return [
        p
        for p in procs
        if (p.get("ExecutablePath") or "").lower().startswith(tuple(roots))
        and (p.get("Name") or "").lower() == "rms express.exe"
    ]


class Bench:
    def __init__(self, args: argparse.Namespace) -> None:
        self.args = args
        self.copy_a, self.copy_b = args.copy_a, args.copy_b
        self.call_a, self.call_b = args.calls.split(",")
        self.ports = args.ports
        self.templates = args.templates
        self.out = args.runs / args.batch
        self.out.mkdir(parents=True, exist_ok=True)
        self.csv = self.out / "results.csv"
        self.state = self.out / "state.json"
        self.log_path = self.out / "batch.log"
        self.modem = getattr(args, "modem", "harness")
        self.cable = self.modem.startswith("cable-")
        self.tnc = "ardop" if self.modem == "cable-ardop" else "vara"
        """The session type the copies open: Ardop HF P2P for ARDOP, Vara HF P2P otherwise."""

    def note(self, text: str) -> None:
        line = f"{utc(now())} {text}"
        print(line, flush=True)
        with self.log_path.open("a", encoding="utf-8") as f:
            f.write(line + "\n")

    def save_state(self, **kw) -> None:
        self.state.write_text(json.dumps(kw, indent=1), encoding="utf-8")

    # ---- what must be true before a trial -----------------------------------------------
    def preflight(self, with_daemons: bool) -> None:
        procs = processes()
        mine = json.loads(self.state.read_text()) if self.state.exists() else {}
        theirs = []
        for p in copies_running(procs, [self.copy_a, self.copy_b]):
            if p["ProcessId"] in mine.get("copies", []):
                # left by this batch when it was stopped: ours to end
                subprocess.run(["taskkill", "/PID", str(p["ProcessId"]), "/F"], check=False)
                self.note(f"ended copy {p['ProcessId']} left by the interrupted batch")
            else:
                theirs.append(p["ProcessId"])
        if theirs:
            raise SystemExit(
                f"a scratch copy this batch did not start is running (process {theirs}): "
                "close it, or let it be, and start the batch again"
            )
        drive = mine.get("drive")
        if drive:
            for p in procs:
                if p["ProcessId"] == drive and "drive.py" in (p.get("CommandLine") or ""):
                    subprocess.run(["taskkill", "/PID", str(drive), "/T", "/F"], check=False)
                    self.note(f"ended drive.py {drive} left by the interrupted batch")
        if with_daemons:
            self.check_live(procs)
        self.save_state()

    def check_live(self, procs: list[dict] | None = None) -> None:
        if self.args.allow_live:
            return
        live = live_gateway(procs if procs is not None else processes())
        if live:
            raise SystemExit(
                "the live gateway is running (" + ", ".join(live) + "): no daemon "
                "starts while it does. Stop it, or pass --allow-live."
            )

    def roles(self, sender: str) -> tuple[Path, str, Path, str]:
        """(sender's copy, its callsign, receiver's copy, its callsign) for ``a`` or ``b``."""
        a, b = (self.copy_a, self.call_a), (self.copy_b, self.call_b)
        (sc, scall), (rc, rcall) = (a, b) if sender == "a" else (b, a)
        return sc, scall, rc, rcall

    def restore(self, size: int, sender: str = "a") -> wlbox.Attachment:
        """Both copies back to their templates: the sender's holding one message with an
        attachment of ``size`` bytes (``a-SIZE`` or ``b-SIZE``), the receiver's with an empty
        outbox (``b`` or ``a-base``). The sender's outbox is checked."""
        if sender == "a":
            sources = (self.args.template_a or self.templates / f"a-{size}", self.templates / "b")
        else:
            sources = (self.templates / "a-base", self.templates / f"b-{size}")
        for source, target in zip(sources, (self.copy_a, self.copy_b), strict=True):
            if not (source / "RMS Express.exe").exists():
                raise AutomationError(f"no template at {source}")
            wlbox.mirror(source, target)
            if not wlbox.updates_stopped(target):
                raise AutomationError(f"{target} does not hold {wlbox.NO_UPDATE}")
        sc, scall, rc, rcall = self.roles(sender)
        held = wlbox.outbox(sc, scall)
        if len(held) != 1:
            raise AutomationError(f"the sender's outbox holds {len(held)} messages, not 1")
        found = wlbox.outbox_attachment(sc, scall)
        if not found or found.size != size:
            raise AutomationError(f"the outbox message's attachment is not {size} B")
        if wlbox.outbox(rc, rcall):
            raise AutomationError("the receiver's outbox is not empty")
        return found

    # ---- one trial -----------------------------------------------------------------------
    def trial(self, point: tr.Point, trial: int, attempt: int) -> dict:
        seed = tr.seed(point, trial)
        sender = tr.sender(trial)
        sc, scall, rc, rcall = self.roles(sender)
        name = f"{point.name}-{trial}-{attempt}"
        run_dir = self.out / name
        run_dir.mkdir(parents=True, exist_ok=True)
        row: dict = {
            "point": point.name,
            "trial": trial,
            "attempt": attempt,
            "seed": seed,
            "size": point.size,
            "limit_s": point.limit_s,
            "sender": scall,
            "started_utc": utc(now()),
            "run_dir": str(run_dir),
        }
        seen = tr.Seen(limit_s=point.limit_s)
        ui = drive = None
        a = b = None
        connect = arrival = None
        try:
            self.restore(point.size, sender)
            data = (
                tr.payload(tr.Point("WGN", 30, point.size, 600, 1), 0)
                if self.cable
                else tr.payload(point, trial)
            )
            attached = wlbox.fresh_payload(sc, scall, data)
            row["sha256"] = attached.sha256
            self.note(
                f"{name}: {scall} sends, outbox holds 1 message, attachment {attached.size} B"
            )
            self.check_live()
            drive = self.start_drive(point, name, seed)
            ui = Ui()
            a = Copy(ui, self.copy_a, self.call_a, self.note, self.tnc)
            b = Copy(ui, self.copy_b, self.call_b, self.note, self.tnc)
            b.start()
            a.start()
            self.save_state(copies=[a.pid, b.pid], drive=drive.pid)
            marks_a, marks_b = a.log_marks(), b.log_marks()
            b.open_session()
            a.open_session()
            for c in (b, a):
                wait_for(f"{c.call} ready", lambda c=c: c.start_available(), 30, 0.5)
                left = c.unexpected()
                if left:
                    raise AutomationError(f"{c.call} shows {left}")
            for c, m in ((b, marks_b), (a, marks_a)):
                text = c.log_since(m)
                if f"MYCALL {c.call}" not in text or c.modem["listen"] not in text:
                    raise AutomationError(f"{c.call} did not set up its modem")
            s, marks_s = (a, marks_a) if sender == "a" else (b, marks_b)
            s.set_remote(rcall)
            inbox = rc / rcall / "Messages"
            before = {p.name for p in inbox.glob("*.mime")}
            s.press_start()
            pressed = now()
            # ARDOP's copies have held a call for longer than 20 s after Start (2026-12-28);
            # the trial's time runs from the call, so a late call costs the trial nothing
            wait_for(
                "the call",
                lambda: self.called(s.log_since(marks_s), scall, rcall),
                90 if self.tnc == "ardop" else 20,
                0.5,
            )
            late = (now() - pressed).total_seconds()
            if late > 20:
                self.note(f"{name}: the call went out {late:.0f} s after Start")
            seen.call_placed = True
            connect = self.connect_time(run_dir, sender) or now()
            row["connect_utc"] = utc(connect)
            self.note(f"{name}: call placed {utc(connect)}")
            arrival, verified, got = self.watch(
                inbox,
                before,
                connect=connect,
                limit_s=point.limit_s,
                sender=s,
                marks=marks_s,
                attached=wlbox.outbox_attachment(sc, scall),
                seen=seen,
            )
            if arrival:
                seen.arrived, seen.verified = True, verified
                seen.elapsed_s = (arrival - connect).total_seconds()
                row["arrival_utc"] = utc(arrival)
                row["sha256_verdict"] = "match" if verified else f"differs ({got})"
                self.note(
                    f"{name}: arrived after {seen.elapsed_s:.1f} s, SHA-256 {row['sha256_verdict']}"
                )
                self.wait_end(run_dir)
            for c in (a, b):
                c.check_version()
        except (AutomationError, UiError, OSError, ValueError) as error:
            seen.setup_error = f"{type(error).__name__}: {error}"
            self.note(f"{name}: {seen.setup_error}")
        finally:
            for c in (a, b):
                if c:
                    try:
                        c.close()
                    except Exception as error:
                        self.note(f"{c.call}: close: {error}")
            for c in (a, b):
                if c:
                    self.keep_logs(c, run_dir)
            self.end_tncs()
            if ui:
                ui.stop()
            if drive:
                self.stop_drive(drive, run_dir)
            self.save_state()
        row["outcome"], row["reason"] = tr.outcome(seen)
        if seen.elapsed_s is not None:
            row["seconds"] = f"{seen.elapsed_s:.1f}"
            if seen.verified:
                row["b_per_min"] = f"{point.size / seen.elapsed_s * 60:.0f}"
        row.update(self.figures(run_dir, sender))
        return row

    def start_drive(self, point: tr.Point, name: str, seed: int) -> subprocess.Popen:
        run_dir = self.out / name
        for stale in ("ports.json", "stop"):
            (run_dir / stale).unlink(missing_ok=True)
        if self.cable:
            # the comparison over the virtual cables (bench/ab/ARSFI-COMPARISON.md)
            cmd = [
                sys.executable,
                str(ROOT / "bench" / "ab" / "cable_drive.py"),
                name,
                point.mode,
                str(point.snr) if self.args.snr is None else self.args.snr,
                "--modem",
                self.modem.removeprefix("cable-"),
                "--seed",
                str(seed),
                "--life-s",
                str(point.limit_s + 900),
                "--runs",
                str(self.out),
                "--daemon",
                str(self.args.daemon),
            ]
        else:
            cmd = self.harness_cmd(point, name, seed)
        env = dict(os.environ, AETHER_DAEMON=str(self.args.daemon))
        with (run_dir / "drive.out").open("w") as log:
            drive = subprocess.Popen(
                cmd,
                stdout=log,
                stderr=subprocess.STDOUT,
                stdin=subprocess.DEVNULL,
                env=env,
                creationflags=NO_WINDOW,
            )
        self.save_state(drive=drive.pid)
        wait_for(
            "the modems",
            lambda: drive.poll() is not None or (run_dir / "ports.json").exists(),
            120,
            0.5,
        )
        if drive.poll() is not None:
            raise AutomationError(f"the drive exited ({drive.returncode}) before the modems ran")
        return drive

    def harness_cmd(self, point: tr.Point, name: str, seed: int) -> list[str]:
        return [
            sys.executable,
            str(HERE / "drive.py"),
            name,
            point.mode,
            str(point.snr),
            "--seed",
            str(seed),
            "--life-s",
            str(point.limit_s + 900),
            "--ports",
            self.ports,
            "--calls",
            f"{self.call_a},{self.call_b}",
            "--runs",
            str(self.out),
        ]

    def stop_drive(self, drive: subprocess.Popen, run_dir: Path) -> None:
        (run_dir / "stop").write_text("", encoding="utf-8")
        try:
            drive.wait(timeout=150)
        except subprocess.TimeoutExpired:
            subprocess.run(["taskkill", "/PID", str(drive.pid), "/T", "/F"], check=False)
            self.note("drive.py would not stop; its process tree was ended")

    def called(self, text: str, scall: str, rcall: str) -> bool:
        """The sender's TNC log shows the call: VARA's ``CONNECT A B``, ARDOP's ``ARQCALL B n``
        or ``BURSTCALL B n`` going out."""
        if self.tnc == "ardop":
            return (
                re.search(rf"Out: (ARQ|BURST)CALL {re.escape(rcall)}(\s|$)", text, re.M) is not None
            )
        return f"CONNECT {scall} {rcall}" in text

    def connect_time(self, run_dir: Path, sender: str = "a") -> dt.datetime | None:
        """The sender's daemon's time for the program's CONNECT, to the millisecond. None in
        the cable comparison: there the call's time is when the sender's own VARA log shows it,
        the same clock for VARA, Aether and ARDOP."""
        if self.cable:
            return None
        log = run_dir / sender / "aetherd.out"
        for _ in range(20):
            if log.exists():
                for raw in log.read_text(encoding="utf-8", errors="replace").splitlines():
                    if "control: connect {" in raw:
                        stamp = raw.split("Z", 1)[0]
                        return dt.datetime.fromisoformat(stamp).replace(tzinfo=dt.UTC)
            time.sleep(0.25)
        return None

    def watch(self, inbox, before, *, connect, limit_s, sender, marks, attached, seen):
        """(arrival time, verified, the SHA-256 found) once a new message is whole, or
        (None, False, "") when the limit passes or the session ends first."""
        want = attached
        deadline = connect + dt.timedelta(seconds=limit_s + 30)
        while now() < deadline:
            new = [p for p in inbox.glob("*.mime") if p.name not in before]
            if new:
                arrival = now()
                got = ""
                for _ in range(50):
                    with contextlib.suppress(Exception):
                        found = wlbox.attachments(new[0].read_bytes())
                        if found:
                            got = found[0].sha256
                            if want and got == want.sha256:
                                return arrival, True, got
                    time.sleep(0.2)
                return arrival, False, got[:16]
            events = [m for _, m in vara_events(sender.log_since(marks))]
            if any("DISCONNECTED" in m for m in events if m.startswith("In:")):
                seen.session_ended = True
                # the receiver may still be writing it: one more look
                time.sleep(3)
                if any(p.name not in before for p in inbox.glob("*.mime")):
                    continue
                return None, False, ""
            time.sleep(0.2)
        return None, False, ""

    def wait_end(self, run_dir: Path) -> None:
        """Both stations' closing identifiers, or END_WAIT_S. VARA writes no Aether log: its
        trial ends when the session does, or after a minute."""
        began = time.monotonic()
        if self.modem in ("cable-vara", "cable-ardop"):
            time.sleep(min(60, END_WAIT_S))
            return
        while time.monotonic() - began < END_WAIT_S:
            done = 0
            for who in ("a", "b"):
                log = run_dir / who / "aetherd.out"
                if log.exists() and "identified:" in log.read_text(
                    encoding="utf-8", errors="replace"
                ):
                    done += 1
            if done == 2:
                return
            time.sleep(1)
        self.note("the closing identifiers did not both come within the wait")

    def end_tncs(self) -> None:
        """An ARDOP_Win left by a copy that was ended holds its ports into the next trial: end
        any whose program is in one of this batch's copies (each copy runs its own)."""
        if self.tnc != "ardop":
            return
        roots = tuple(str(f.resolve()).lower() for f in (self.copy_a, self.copy_b))
        for p in processes():
            path = (p.get("ExecutablePath") or "").lower()
            if path.startswith(roots) and (p.get("Name") or "").lower() == "ardop_win.exe":
                subprocess.run(["taskkill", "/PID", str(p["ProcessId"]), "/F"], check=False)
                self.note(f"ended ARDOP_Win {p['ProcessId']} left by a copy")

    def keep_logs(self, c: Copy, run_dir: Path) -> None:
        """The VARA command log lines of this trial, beside the daemons' logs."""
        with contextlib.suppress(OSError):
            logs = c._logs(c.modem["log"])
            if logs:
                (run_dir / f"{self.tnc}-{c.call}.log").write_bytes(logs[-1].read_bytes()[-200_000:])

    def figures(self, run_dir: Path, sender: str = "a") -> dict:
        out: dict = {}
        data_way, return_way = ("a_to_b", "b_to_a") if sender == "a" else ("b_to_a", "a_to_b")
        with contextlib.suppress(OSError, ValueError, KeyError):
            channel = json.loads((run_dir / "channel.json").read_text())
            ionos = channel.get("ionos", {})
            out["snr_data_db"] = ionos.get(data_way, {}).get("snr_db", "")
            out["snr_return_db"] = ionos.get(return_way, {}).get("snr_db", "")
            overlap = channel.get("overlap_s", {})
            out["overlap_s"] = overlap.get("radiated", "") if isinstance(overlap, dict) else overlap
            out["collisions"] = len(channel.get("collisions", []))
        status: dict = {}
        with contextlib.suppress(OSError, ValueError, KeyError):
            status = json.loads((run_dir / "status_end.json").read_text())
            for who in ("a", "b"):
                clip = status.get(who, {}).get("metrics", {}).get("clipping") or {}
                out[f"clipping_{who}"] = clip.get("share", "")
        with contextlib.suppress(OSError, ValueError, KeyError):
            audio = json.loads((run_dir / "audio_end.json").read_text())
            for who in ("a", "b"):
                out[f"starved_{who}"] = audio.get(who, {}).get("starved_samples", "")
                out[f"capture_lost_ms_{who}"] = audio.get(who, {}).get("capture_skipped_ms", "")
        logs = {}
        for who in ("a", "b"):
            log = run_dir / who / "aetherd.out"
            logs[who] = log.read_text(encoding="utf-8", errors="replace") if log.exists() else ""
            out[f"disconnect_{who}"] = tr.disconnect_reason(logs[who])
        acquired = tr.acquisition_s(logs[sender])
        out["acquisition_s"] = "" if acquired is None else f"{acquired:.2f}"
        if logs["a"] or logs["b"]:
            out["teardown"] = tr.teardown(
                logs["a"],
                logs["b"],
                str(status.get("a", {}).get("state", "")),
                str(status.get("b", {}).get("state", "")),
            )
        return out

    # ---- the batch -------------------------------------------------------------------------
    def run(self, points: list[tr.Point]) -> int:
        keep_awake()
        meta = {
            "daemon": str(self.args.daemon),
            "points": [p.name for p in points],
            "copies": [str(self.copy_a), str(self.copy_b)],
            "ports": self.ports,
        }
        (self.out / "batch.json").write_text(json.dumps(meta, indent=1), encoding="utf-8")
        progress = self.out / "progress.txt"
        while True:
            rows = tr.read_rows(self.csv)
            todo = tr.owed(points, rows, self.args.retries)
            if not todo:
                progress.write_text(tr.progress_line(points, rows, utc(now()), "finished") + "\n")
                self.note("batch finished")
                return 0
            point, trial, attempt = todo[0]
            doing = f"{point.name} trial {trial} attempt {attempt}"
            progress.write_text(tr.progress_line(points, rows, utc(now()), doing) + "\n")
            self.preflight(with_daemons=False)
            self.note(f"start {doing}")
            row = self.trial(point, trial, attempt)
            tr.append_row(self.csv, row)
            self.note(f"{doing}: {row['outcome']} {row.get('seconds', '')} s {row['reason']}")
            if self.args.stop_on_fault and row["outcome"] == tr.AUTOMATION:
                self.note("an automation fault: the batch stops (--stop-on-fault)")
                return 3
            mine = json.loads(self.state.read_text()) if self.state.exists() else {}
            stray = [
                p["ProcessId"]
                for p in copies_running(processes(), [self.copy_a, self.copy_b])
                if p["ProcessId"] not in mine.get("copies", [])
            ]
            if stray:
                self.note(
                    f"a scratch copy this batch did not start is running ({stray}): "
                    "the batch stops and leaves it open"
                )
                return 2
            if self.args.stop_file and self.args.stop_file.exists():
                self.note("stop file found: the batch stops after this trial")
                return 0


def check_ui(bench: Bench, size: int) -> int:
    """The window side with no daemon: a stand-in host port on each copy's port, both copies
    started and their sessions opened, the call placed, everything closed."""
    bench.preflight(with_daemons=False)
    ports = bench.ports.split(",")
    standin = subprocess.Popen(
        [sys.executable, "-I", str(HERE / "standin.py"), ports[1], ports[3]],
        creationflags=NO_WINDOW,
    )
    ui = Ui()
    a = Copy(ui, bench.copy_a, bench.call_a, bench.note)
    b = Copy(ui, bench.copy_b, bench.call_b, bench.note)
    verdict = 1
    try:
        attached = bench.restore(size)
        bench.note(f"outbox holds 1 message, attachment {attached.size} B")
        b.start()
        a.start()
        bench.save_state(copies=[a.pid, b.pid])
        marks = a.log_marks()
        b.open_session()
        a.open_session()
        for c in (b, a):
            wait_for(f"{c.call} ready", c.start_available, 30, 0.5)
        a.set_remote(bench.call_b)
        a.press_start()
        wait_for(
            "the call",
            lambda: f"CONNECT {bench.call_a} {bench.call_b}" in a.log_since(marks),
            20,
            0.5,
        )
        bench.note("check-ui: both copies ready, the call placed")
        verdict = 0
    except (AutomationError, UiError, OSError) as error:
        bench.note(f"check-ui: {type(error).__name__}: {error}")
    finally:
        for c in (a, b):
            bench.note(f"{c.call}: {c.close()}")
        ui.stop()
        standin.kill()
        bench.save_state()
    return verdict


def compose(bench: Bench, size: int, sender: str = "a") -> int:
    """Make the template ``a-<size>`` (or ``b-<size>``): the sender's copy back to its empty
    template (``a-base`` or ``b``), one Peer-to-Peer message to the other copy with one
    attachment of ``size`` bytes written by the program's own form, saved."""
    bench.preflight(with_daemons=False)
    sc, scall, _, rcall = bench.roles(sender)
    wlbox.mirror(bench.templates / ("a-base" if sender == "a" else "b"), sc)
    payload = bench.templates / f"payload-{size}.dat"
    payload.write_bytes(tr.payload(tr.Point("WGN", 30, size, 600, 1), 0))
    ui = Ui()
    c = Copy(ui, sc, scall, bench.note)
    try:
        c.start()
        bench.save_state(copies=[c.pid])
        c.compose(rcall, f"ARSFI trial {size} B", "ARSFI Appendix A trial payload.", payload)
    finally:
        bench.note(f"{c.call}: {c.close()}")
        ui.stop()
        bench.save_state()
    held = wlbox.outbox(sc, scall)
    found = wlbox.outbox_attachment(sc, scall)
    if len(held) != 1 or not found or found.size != size:
        bench.note(f"compose: the outbox holds {len(held)} messages; template not saved")
        return 1
    wlbox.mirror(sc, bench.templates / f"{sender}-{size}")
    bench.note(f"template {sender}-{size} saved: 1 message, attachment {found.size} B")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    run = sub.add_parser("run", help="run a batch of trials")
    run.add_argument("points", help="A, B, AB or a comma list such as WGN+30,MPG+20")
    run.add_argument("--trials", type=int, help="trials a point (A: 5, B: 20)")
    run.add_argument("--stop-file", type=Path, help="stop after the trial during which it appears")
    run.add_argument("--allow-live", action="store_true", help="run beside the live gateway")
    run.add_argument("--template-a", type=Path, help="the sender's template (a test of the check)")
    run.add_argument(
        "--stop-on-fault", action="store_true", help="stop at the first automation fault"
    )
    run.add_argument(
        "--retries",
        type=int,
        default=tr.RETRIES,
        help="tries again after an automation fault (a fault is not a trial)",
    )
    comp = sub.add_parser("compose", help="make the sender's template for one payload size")
    comp.add_argument("size", type=int)
    comp.add_argument("--sender", choices=("a", "b"), default="a", help="whose template")
    check = sub.add_parser("check-ui", help="the window side against a stand-in, no daemon")
    check.add_argument("--size", type=int, default=120_000)
    check.add_argument("--template-a", type=Path)
    for p in (run, comp, check):
        p.add_argument("--batch", default="default", help="the batch's folder under --runs")
        p.add_argument("--runs", type=Path, default=RUNS)
        p.add_argument("--copy-a", type=Path, default=BENCH / "rmsx-a")
        p.add_argument("--copy-b", type=Path, default=BENCH / "rmsx-b")
        p.add_argument("--templates", type=Path, default=BENCH / "auto" / "templates")
        p.add_argument("--calls", default="KK4ODA,WD5EMA")
        p.add_argument(
            "--ports",
            default="8550,8350,8551,8370",
            help="a's control and host port, then b's (as in the copies' ini)",
        )
        p.add_argument("--daemon", type=Path, default=DAEMON)
        p.add_argument(
            "--modem",
            choices=("harness", "cable-aether", "cable-vara", "cable-ardop"),
            default="harness",
            help="the harness's two daemons, or a modem over the virtual cables",
        )
        p.add_argument("--snr", help="cable: override the point's S:N ('none': the level run)")
        p.set_defaults(
            allow_live=False,
            stop_file=None,
            template_a=None,
            stop_on_fault=False,
            retries=tr.RETRIES,
        )
    args = ap.parse_args()
    bench = Bench(args)
    if args.command == "check-ui":
        return check_ui(bench, args.size)
    if args.command == "compose":
        return compose(bench, args.size, args.sender)
    return bench.run(tr.points_for(args.points, args.trials))


if __name__ == "__main__":
    raise SystemExit(main())
