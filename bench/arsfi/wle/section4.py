"""ARSFI Section 4 (B2F with an isolated test RMS): Winlink Express sending and collecting mail
through the scratch RMS Relay and RMS Trimode over two ``aetherd`` and the IONOS channel.

Station a is the client (a scratch Winlink Express copy, KK4ODA in ``rmsx-a`` or WD5EMA in
``rmsx-b``), station b the gateway daemon that the scratch Trimode drives as KK4ODA-10. One
session a call:

    python -m uv run python bench/arsfi/wle/section4.py compose          # the templates, once
    python -m uv run python bench/arsfi/wle/section4.py session send  --name s1 --seed 101
    python -m uv run python bench/arsfi/wle/section4.py session receive --name r1 --seed 201

Kinds: ``send`` (WD5EMA sends one message with a 50,000 B attachment to KK4ODA), ``seed`` (the
same, not counted: mail for a later collect), ``receive`` and ``drain`` (KK4ODA collects; a drain
is not counted), ``both`` (KK4ODA collects while its own message to WD5EMA waits in its Outbox),
``cut-send`` and ``cut-receive`` (an outage of ``--cut-s`` seconds at ``--cut-at`` seconds after
the call, then the client calls again until the mail is through or ``--retry-s`` passes),
``kill-client`` and ``kill-gateway`` (Winlink Express, or the scratch Trimode, ended by its
process id at ``--cut-at`` seconds, started again, and the client calls again).

Every session gets a folder under ``bench/arsfi/runs/wle-s4`` and one row in its ``results.csv``.
``ledger.json`` there follows every message by its id: who sent it, its attachment's SHA-256, and
where it has been seen (the gateway's ``Messages`` folder, the receiver's mailbox).

Prints and records only ids, sizes, hashes, times, window titles and button names: never a
header, a message's text or an ini section.
"""

from __future__ import annotations

import argparse
import contextlib
import csv
import datetime as dt
import hashlib
import json
import os
import random
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(HERE))

import trials as tr  # noqa: E402
import wlbox  # noqa: E402
from batch import keep_awake, live_gateway, now, processes, utc  # noqa: E402
from ui import Ui, UiError  # noqa: E402
from wle import AutomationError, Copy, vara_events, wait_for  # noqa: E402

BENCH = Path(os.environ.get("AETHER_WLE_BENCH", r"C:\Dev\AetherBench\arsfi-wle"))
TRIMODE_BENCH = Path(r"C:\Dev\AetherBench\trimode")
RELAY_DIR = TRIMODE_BENCH / "RMS Relay"
TRIMODE_DIR = TRIMODE_BENCH / "RMS Trimode"
RELAY_EXE = RELAY_DIR / "RMS Relay.exe"
TRIMODE_EXE = TRIMODE_DIR / "RMS Trimode.exe"
TEMPLATES = BENCH / "auto" / "templates"
RUNS = Path(os.environ.get("AETHER_ARSFI_RUNS", HERE.parent / "runs")) / "wle-s4"
DAEMON = Path(os.environ.get("AETHER_DAEMON", ROOT / "core" / "target" / "release" / "aetherd"))
GATEWAY = "KK4ODA-10"
GATEWAY_HOST = 8340
CLIENTS = {
    "a": {"copy": BENCH / "rmsx-a", "call": "KK4ODA", "host": 8350, "base": "a-base"},
    "b": {"copy": BENCH / "rmsx-b", "call": "WD5EMA", "host": 8370, "base": "b"},
}
SIZE = 50_000
ID_CHARS = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789"
MODE, SNR = "MPG", 20
FREQUENCY = "3592.000"
BANDWIDTH = "2300"
KNOWN_PROMPTS = (
    ("Need to update propagation estimates", "No - Wait till later"),
    ("Please confirm that you want to connect", "Connect to this server"),
)
BLOCK_RULES = (
    "Aether bench: RMS Trimode (scratch) no Internet",
    "Aether bench: RMS Relay (scratch) no Internet",
)
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)
DETACHED = getattr(subprocess, "DETACHED_PROCESS", 0) | getattr(
    subprocess, "CREATE_NEW_PROCESS_GROUP", 0
)
KINDS = {
    # kind: (client, what the client holds in its Outbox, counted)
    "send": ("b", "to-a", True),
    "seed": ("b", "to-a", False),
    "receive": ("a", None, True),
    "drain": ("a", None, False),
    "drain-b": ("b", None, False),
    "both": ("a", "to-b", True),
    "cut-send": ("b", "to-a", True),
    "cut-receive": ("a", None, True),
    "kill-client": ("b", "to-a", True),
    "kill-gateway": ("a", None, True),
}
FIELDS = [
    "session",
    "kind",
    "counted",
    "valid",
    "client",
    "seed",
    "started_utc",
    "connect_utc",
    "ended_utc",
    "connect_s",
    "trimode_started_by",
    "calls",
    "outages",
    "kills",
    "cut_planned_s",
    "cut_after_s",
    "call_to_fq_s",
    "expected_ids",
    "sent_ids",
    "sent_sha_ok",
    "gateway_new_ids",
    "received_ids",
    "received_sha_ok",
    "gateway_counts",
    "inbox_counts",
    "duplicates",
    "partials",
    "sent_not_held",
    "still_waiting",
    "client_outbox_after",
    "client_sent_after",
    "fq_seen",
    "client_disconnected",
    "trimode_disconnected",
    "disconnect_client",
    "disconnect_gateway",
    "identified_client",
    "identified_gateway",
    "teardown",
    "starved_client",
    "starved_gateway",
    "capture_lost_ms_client",
    "capture_lost_ms_gateway",
    "snr_data_db",
    "snr_return_db",
    "dialogs",
    "prompts_answered",
    "verdict",
    "reason",
    "run_dir",
]


# How long a recall may go without connecting before the client calls again (s).
RECALL_CONNECT_S = 120.0


class RegistrationShown(RuntimeError):
    """Winlink Express showed its Registration window: the run ends here and nothing is closed
    or killed while the window is on screen (it is left for the operator)."""


class S4Error(RuntimeError):
    """A bench fault: the session is recorded and, if it came before the call, run again."""


# ---- small helpers ---------------------------------------------------------------------


def set_ini(path: Path, section: str, values: dict[str, str]) -> None:
    """Set keys in one section of an ini, adding the ones missing at the section's end, keeping
    every other byte and the line ends."""
    text = path.read_bytes().decode("utf-8", errors="surrogateescape")
    nl = "\r\n" if "\r\n" in text else "\n"
    lines = text.split(nl)
    start = next((i for i, x in enumerate(lines) if x == f"[{section}]"), None)
    if start is None:
        lines += [f"[{section}]"]
        start = len(lines) - 1
    end = next((i for i in range(start + 1, len(lines)) if lines[i].startswith("[")), len(lines))
    left = dict(values)
    for i in range(start + 1, end):
        key = lines[i].split("=", 1)[0]
        if "=" in lines[i] and key in left:
            lines[i] = f"{key}={left.pop(key)}"
    insert = end
    while insert > start + 1 and lines[insert - 1] == "":
        insert -= 1
    lines[insert:insert] = [f"{k}={v}" for k, v in left.items()]
    path.write_bytes(nl.join(lines).encode("utf-8", errors="surrogateescape"))


def block_rules_on() -> list[str]:
    """The outbound block rules for the scratch Relay and Trimode that are not enabled."""
    script = (
        "Get-NetFirewallRule | Where-Object { $_.Direction -eq 'Outbound' -and $_.Action -eq "
        "'Block' } | Select-Object DisplayName,Enabled | ConvertTo-Json -Compress"
    )
    out = subprocess.run(
        ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", script],
        capture_output=True,
        text=True,
        check=True,
        creationflags=NO_WINDOW,
    ).stdout
    rules = json.loads(out or "[]")
    rules = rules if isinstance(rules, list) else [rules]
    enabled = {r["DisplayName"] for r in rules if str(r.get("Enabled")) in ("1", "True", "true")}
    return [r for r in BLOCK_RULES if r not in enabled]


def running(procs: list[dict], exe: Path) -> list[int]:
    want = str(exe).lower()
    return [p["ProcessId"] for p in procs if (p.get("ExecutablePath") or "").lower() == want]


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def mime_ids(folder: Path) -> set[str]:
    return {p.stem for p in folder.glob("*.mime")}


def registry(copy: Path, call: str) -> dict[str, str]:
    reg = copy / call / "Data" / "Registry.txt"
    if not reg.exists():
        return {}
    return wlbox.folders(reg.read_text(encoding="utf-8", errors="replace"))


def attachment_hashes(path: Path) -> list[tuple[int, str]]:
    """(size, SHA-256) of each attachment of a message file, or [] when it does not parse."""
    with contextlib.suppress(Exception):
        return [(a.size, a.sha256) for a in wlbox.attachments(path.read_bytes())]
    return []


def renumber(copy: Path, call: str, old: str, new: str) -> str:
    """Give the Outbox message ``old`` the id ``new`` (same length) everywhere the copy keeps
    it: its message file and backup (renamed, the id replaced inside), the registry, the list
    of ids seen and the destinations list. The dated backups under Data are left alone."""
    if len(old) != len(new):
        raise S4Error("a new message id must have the old one's length")
    box = copy / call
    for rel in ("Data/Registry.txt", "Data/Mids Seen.txt", "Data/Destinations.txt"):
        p = box / rel
        if p.exists():
            data = p.read_bytes()
            if old.encode() in data:
                p.write_bytes(data.replace(old.encode(), new.encode()))
    for folder in ("Messages", "MessagesBackup"):
        p = box / folder / f"{old}.mime"
        if p.exists():
            data = p.read_bytes().replace(old.encode(), new.encode())
            (box / folder / f"{new}.mime").write_bytes(data)
            p.unlink()
    if wlbox.outbox(copy, call) != [new]:
        raise S4Error("the renumbered message is not alone in the Outbox")
    return new


def count_id(folder: Path, mid: str) -> int:
    """How many message files in ``folder`` hold the id ``mid`` (under any file name)."""
    want = mid.encode()
    n = 0
    for p in folder.glob("*.mime"):
        with contextlib.suppress(OSError):
            if p.stem == mid or want in p.read_bytes():
                n += 1
    return n


def kill(pid: int) -> None:
    subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], check=False, capture_output=True)


def close_gently(pid: int, limit_s: float = 40) -> str:
    """Ask a program to close (WM_CLOSE through taskkill without /F); end it if it will not."""
    subprocess.run(["taskkill", "/PID", str(pid)], check=False, capture_output=True)
    began = time.monotonic()
    while time.monotonic() - began < limit_s:
        if pid not in {p["ProcessId"] for p in processes()}:
            return "closed"
        time.sleep(1)
    kill(pid)
    return "ended"


# ---- the bench -------------------------------------------------------------------------


class Session:
    def __init__(self, args: argparse.Namespace) -> None:
        self.args = args
        self.kind = args.kind
        client, self.holds, self.counted = KINDS[args.kind]
        self.side = client
        self.client = CLIENTS[client]
        self.other = CLIENTS["a" if client == "b" else "b"]
        self.call = self.client["call"]
        self.copy: Path = self.client["copy"]
        self.out = args.runs
        self.out.mkdir(parents=True, exist_ok=True)
        self.run_dir = self.out / args.name
        if self.run_dir.exists() and any(self.run_dir.iterdir()):
            raise SystemExit(f"{self.run_dir} exists: give a fresh --name")
        self.run_dir.mkdir(parents=True, exist_ok=True)
        self.ledger_path = self.out / "ledger.json"
        self.ledger = json.loads(self.ledger_path.read_text()) if self.ledger_path.exists() else {}
        self.log_path = self.run_dir / "session.log"
        self.row: dict = {
            "session": args.name,
            "kind": args.kind,
            "counted": self.counted,
            "client": self.call,
            "seed": args.seed,
            "run_dir": str(self.run_dir),
        }
        self.dialogs_seen: list[str] = []
        self.answered: list[str] = []
        self.drive: subprocess.Popen | None = None
        self.relay_pid = 0
        self.ui: Ui | None = None
        self.c: Copy | None = None
        self.call_placed = False
        self.connect_at: dt.datetime | None = None
        self.registration_shown = False
        self.invalid_reason = ""

    def note(self, text: str) -> None:
        line = f"{utc(now())} {self.args.name}: {text}"
        print(line, flush=True)
        with self.log_path.open("a", encoding="utf-8") as f:
            f.write(line + "\n")

    def save_ledger(self) -> None:
        self.ledger_path.write_text(json.dumps(self.ledger, indent=1), encoding="utf-8")

    # ---- before the call ---------------------------------------------------------------
    def preflight(self) -> None:
        procs = processes()
        live = live_gateway(procs)
        if live:
            raise S4Error("the live gateway is running: " + ", ".join(live))
        busy = [
            f"{p['Name']} ({p['ProcessId']})"
            for p in procs
            if (p.get("Name") or "").lower()
            in ("aetherd.exe", "rms relay.exe", "rms trimode.exe", "rms express.exe", "varac.exe")
        ]
        if busy:
            raise S4Error("already running: " + ", ".join(busy))
        off = block_rules_on()
        if off:
            raise S4Error("outbound block rule missing or off: " + "; ".join(off))

    def prepare_copy(self) -> None:
        """The client's copy from its Section 4 template, its session set for Vara HF Winlink to
        the gateway, a fresh attachment when it sends."""
        template = TEMPLATES / (f"s4-{self.side}-send" if self.holds else f"s4-{self.side}")
        if not (template / "RMS Express.exe").exists():
            raise S4Error(f"no template at {template}: run compose")
        wlbox.mirror(template, self.copy)
        if not wlbox.updates_stopped(self.copy):
            raise S4Error(f"{self.copy} does not hold {wlbox.NO_UPDATE}")
        set_ini(
            self.copy / "RMS Express.ini",
            self.call,
            {
                "Mode": "Vara HF Winlink",
                "Vara WL2K Remote Callsign": GATEWAY,
                "Vara WL2K Center Frequency": FREQUENCY,
                "Vara WL2K Bandwidth": BANDWIDTH,
            },
        )
        held = wlbox.outbox(self.copy, self.call)
        self.row["client_outbox_before"] = len(held)
        if self.holds:
            if len(held) != 1:
                raise S4Error(f"the client's Outbox holds {len(held)} messages, not 1")
            data = random.Random(self.args.seed).randbytes(SIZE)
            found = wlbox.fresh_payload(self.copy, self.call, data)
            if found.size != SIZE:
                raise S4Error(f"the attachment is {found.size} B, not {SIZE}")
            # every template message has the same id, and the gateway refuses an id it holds
            # (B2F's duplicate check): give this one an id of its own, drawn from the seed
            mid = renumber(self.copy, self.call, held[0], self.fresh_id())
            to = self.other["call"] if self.holds == "to-b" else CLIENTS["a"]["call"]
            # the payload as a file of its own: every check of this message is against it
            payloads = self.out / "payloads"
            payloads.mkdir(exist_ok=True)
            (payloads / f"{mid}.dat").write_bytes(data)
            self.ledger[mid] = {
                "from": self.call,
                "to": to,
                "sha256": found.sha256,
                "size": found.size,
                "session": self.args.name,
                "seen": [],
            }
            self.save_ledger()
            self.sent_ids = [mid]
            self.note(f"Outbox holds {mid}, attachment {found.size} B, to {to}")
        else:
            if held:
                raise S4Error(f"the client's Outbox holds {len(held)} messages, not 0")
            self.sent_ids = []

    def fresh_id(self) -> str:
        rng = random.Random(f"s4-mid-{self.args.seed}")
        taken = set(self.ledger) | mime_ids(RELAY_DIR / "Messages")
        while True:
            mid = "".join(rng.choice(ID_CHARS) for _ in range(12))
            if mid not in taken:
                return mid

    def start_drive(self) -> None:
        cmd = [
            sys.executable,
            str(HERE / "drive.py"),
            self.args.name,
            MODE,
            str(SNR),
            "--seed",
            str(self.args.seed),
            "--life-s",
            str(self.args.life_s),
            "--ports",
            f"8550,{self.client['host']},8551,{GATEWAY_HOST}",
            "--calls",
            f"{self.call},{GATEWAY}",
            "--runs",
            str(self.out),
        ]
        env = dict(os.environ, AETHER_DAEMON=str(self.args.daemon))
        with (self.run_dir / "drive.out").open("w") as log:
            self.drive = subprocess.Popen(
                cmd,
                stdout=log,
                stderr=subprocess.STDOUT,
                stdin=subprocess.DEVNULL,
                env=env,
                creationflags=NO_WINDOW,
            )
        wait_for(
            "the daemons",
            lambda: self.drive.poll() is not None or (self.run_dir / "ports.json").exists(),
            120,
            0.5,
        )
        if self.drive.poll() is not None:
            raise S4Error(f"drive.py exited ({self.drive.returncode}) before the daemons ran")
        self.note(f"daemons up: {self.call} on {self.client['host']}, {GATEWAY} on {GATEWAY_HOST}")

    def gateway_log(self) -> str:
        text = ""
        for name in ("aetherd.out", "aetherd.err", "stderr.log"):
            p = self.run_dir / "b" / name
            if p.exists():
                text += p.read_text(encoding="utf-8", errors="replace")
        return text

    def start_relay(self) -> None:
        proc = subprocess.Popen(
            [str(RELAY_EXE)],
            cwd=RELAY_DIR,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            creationflags=DETACHED,
            close_fds=True,
        )
        self.relay_pid = proc.pid
        self.note(f"scratch Relay started as process {proc.pid}")
        # the scratch Relay in its post-office mode did not start Trimode on 2026-11-07 nor on
        # 2026-12-25: give it the time it would take, then start Trimode by its full path
        try:
            wait_for("Relay to start the scratch Trimode", self.trimode_pids, 75, 2)
            self.trimode_by = "Relay"
        except AutomationError:
            subprocess.Popen(
                [str(TRIMODE_EXE)], cwd=TRIMODE_DIR, creationflags=DETACHED, close_fds=True
            )
            self.trimode_by = "full path"
            self.note("Relay did not start Trimode in 75 s: the scratch Trimode started by path")
        self.row["trimode_started_by"] = self.trimode_by
        wait_for(
            "the scratch Trimode to attach to the gateway daemon as KK4ODA-10",
            lambda: f"MYCALL {GATEWAY}" in self.gateway_log() and "LISTEN ON" in self.gateway_log(),
            self.args.gateway_wait_s,
            1,
        )
        self.note("scratch Trimode attached: MYCALL and LISTEN ON at the gateway daemon")

    def trimode_pids(self) -> list[int]:
        return running(processes(), TRIMODE_EXE)

    def start_client(self) -> None:
        assert self.ui
        self.c = Copy(self.ui, self.copy, self.call, self.note)
        self.c.start()
        self.marks = self.c.log_marks()
        self.open_session()
        wait_for(f"{self.call} ready", self.c.start_available, 30, 0.5)
        # a Winlink session asks to update its propagation estimates (from the Internet, which
        # the bench has none of): answered "No - Wait till later", as an operator offline would
        for _ in range(10):
            if self.answer_known():
                break
            time.sleep(0.5)
        left = self.c.unexpected()
        if any("Registration" in str(t) for t in left or []):
            self.registration_shown = True
            raise RegistrationShown(f"{self.call} shows {left}: stopping, as asked")
        if left:
            raise S4Error(f"{self.call} shows {left}")
        text = self.c.log_since(self.marks)
        if f"MYCALL {self.call}" not in text or "LISTEN ON" not in text:
            raise S4Error(f"{self.call} did not set up its modem")
        self.set_remote()

    def open_session(self) -> None:
        c = self.c
        assert c and self.ui
        menu = wait_for("the main menu", lambda: c._strip(c.main, "Open Session:"), 20)
        top = [i["name"] for i in self.ui.items(menu) if i["depth"] == 0]
        if "Vara HF Winlink" not in top:
            raise S4Error(f"the session chosen is not Vara HF Winlink: {top}")
        if not self.ui.press(menu, "Open Session:"):
            raise S4Error("Open Session: not pressed")

        def window() -> int:
            for w in c.windows():
                t = (w.get("text") or "").strip()
                if t.startswith("Vara HF") and "Session" in t and not w["owner"]:
                    return w["hwnd"]
            return 0

        c.session = wait_for(f"{self.call} session window", window, 30)
        title = self.ui.text(c.session).strip()
        if "Peer-to-Peer" in title or not title.endswith(self.call):
            raise S4Error(f"the session window is not Winlink for {self.call}: {title!r}")
        self.note(f"session window open, {title!r}")

    def set_remote(self) -> None:
        c = self.c
        assert c and self.ui
        remote, band = c.fields()
        if self.ui.text(remote) != GATEWAY and not self.ui.settext(remote, GATEWAY):
            raise S4Error("the remote callsign did not take")
        if (self.ui.text(band) or "") != BANDWIDTH and self.ui.select(band, BANDWIDTH) < 0:
            raise S4Error(f"no bandwidth {BANDWIDTH}")
        if self.ui.text(remote) != GATEWAY or self.ui.text(band) != BANDWIDTH:
            raise S4Error("the session window does not hold the call asked")

    # ---- the call ----------------------------------------------------------------------
    def place_call(self) -> dt.datetime:
        c = self.c
        assert c
        marks = c.log_marks()
        c.press_start()
        wait_for(
            "the call",
            lambda: f"CONNECT {self.call} {GATEWAY}" in c.log_since(marks),
            30,
            0.5,
        )
        self.call_marks = marks
        self.calls = getattr(self, "calls", 0) + 1
        at = now()
        if self.connect_at is None:
            self.connect_at = at
        return at

    def answer_known(self) -> bool:
        """Answer the two prompts an operator answers on this bench: the propagation update
        (No - Wait till later: there is no Internet) and the radio-only hub warning (Connect to
        this server: the hub is the gateway under test). True if one was open."""
        c = self.c
        if not c or not c.alive():
            return False
        answered = False
        with contextlib.suppress(AutomationError, UiError):
            for d in c.dialogs():
                title = (d.get("text") or "").strip()
                name = next((n for t, n in KNOWN_PROMPTS if title.startswith(t)), None)
                if name:
                    b = c.button(d["hwnd"], name)
                    if b:
                        self.ui.click(b)
                        # the time after the call, so the time a prompt held the session shows
                        # apart from the modem's (negative: before the call)
                        after = (
                            f"{(now() - self.connect_at).total_seconds():+.1f} s"
                            if self.connect_at
                            else "before the call"
                        )
                        self.note(f"{self.call}: {title!r} answered {name} ({after})")
                        self.answered.append(f"{name} at {after}")
                        answered = True
                        gone = d["hwnd"]
                        with contextlib.suppress(AutomationError):
                            wait_for(
                                "the prompt to close", lambda h=gone: not self.ui.exists(h), 10
                            )
        return answered

    def watch_dialogs(self) -> None:
        """Note each dialog the copy opens (title and button names only); press none but the
        propagation prompt's No."""
        c = self.c
        if not c or not c.alive():
            return
        self.answer_known()
        with contextlib.suppress(AutomationError, UiError):
            for d in c.dialogs():
                title = (d.get("text") or "").strip()
                if title == "Autoupdate":
                    continue
                buttons = [
                    (k["text"] or "").replace("&", "")
                    for k in self.ui.kids(d["hwnd"])
                    if k["cls"].upper().endswith("BUTTON")
                ]
                entry = f"{title} [{', '.join(buttons)}]"
                if entry not in self.dialogs_seen:
                    self.dialogs_seen.append(entry)
                    self.note(f"dialog open on {self.call}: {entry}")
                if "Registration" in title:
                    self.registration_shown = True
                    raise RegistrationShown(f"{self.call} shows {title!r}: stopping, as asked")

    def connected_since(self, marks: dict[str, int]) -> bool:
        assert self.c
        events = [m for _, m in vara_events(self.c.log_since(marks))]
        return any(
            m.startswith("In:") and "CONNECTED" in m and "DISCONNECTED" not in m for m in events
        )

    def disconnected_since(self, marks: dict[str, int]) -> bool:
        assert self.c
        events = [m for _, m in vara_events(self.c.log_since(marks))]
        return any("DISCONNECTED" in m for m in events if m.startswith("In:"))

    def session_over(self, limit_s: float) -> bool:
        """Wait for the client's DISCONNECTED (or the limit); True if it came."""
        began = time.monotonic()
        while time.monotonic() - began < limit_s:
            self.watch_dialogs()
            if not (self.c and self.c.alive()):
                return True
            if self.disconnected_since(self.call_marks):
                return True
            time.sleep(1)
        return False

    def mail_through(self) -> bool:
        """The mail this session is about has crossed: what it sends is at the gateway and
        what it collects is in its inbox."""
        if self.sent_ids:
            held = mime_ids(RELAY_DIR / "Messages")
            if not all(m in held for m in self.sent_ids):
                return False
        inbox = mime_ids(self.copy / self.call / "Messages")
        return all(m in inbox for m in getattr(self, "expected", set()))

    def payload_sha(self, mid: str) -> str:
        """The SHA-256 of the payload file the driver wrote for ``mid``, or '' if none."""
        p = self.out / "payloads" / f"{mid}.dat"
        return sha(p.read_bytes()) if p.exists() else ""

    def outbox_whole(self, mid: str, want: str) -> bool:
        p = self.copy / self.call / "Messages" / f"{mid}.mime"
        return p.exists() and bool(want) and (SIZE, want) in attachment_hashes(p)

    def call_to_fq(self) -> str:
        """Seconds from the first call to the first FQ after it (the program log's whole
        seconds, so to about a second)."""
        if not self.connect_at:
            return ""
        times = self.fq_seen().split()
        if not times:
            return ""
        day = self.connect_at.date()
        for t in times:
            hh, mm, ss = (int(x) for x in t.split(":"))
            at = dt.datetime(day.year, day.month, day.day, hh, mm, ss, tzinfo=dt.UTC)
            if at < self.connect_at - dt.timedelta(hours=12):
                at += dt.timedelta(days=1)
            secs = (at - self.connect_at).total_seconds()
            if secs > -2:
                return f"{secs:.0f}"
        return ""

    # ---- the session as a whole ---------------------------------------------------------
    def run(self) -> dict:
        keep_awake()
        self.row["started_utc"] = utc(now())
        connect = None
        try:
            self.preflight()
            self.prepare_copy()
            self.relay_before = mime_ids(RELAY_DIR / "Messages")
            self.inbox_before = mime_ids(self.copy / self.call / "Messages")
            # the mail waiting for this client: messages of this test addressed to it, held
            # once at the gateway, not yet collected
            self.expected = {
                m
                for m, e in self.ledger.items()
                if e["to"] == self.call
                and f"inbox:{self.call}" not in e.get("seen", [])
                and count_id(RELAY_DIR / "Messages", m) == 1
            }
            if self.expected:
                self.note(f"waiting for {self.call}: {' '.join(sorted(self.expected))}")
            self.start_drive()
            self.start_relay()
            self.ui = Ui()
            self.start_client()
            connect = self.place_call()
            self.call_placed = True
            self.row["connect_utc"] = utc(connect)
            self.note(f"call placed {utc(connect)}")
            self.events(connect)
        except (S4Error, RegistrationShown, AutomationError, UiError, OSError, ValueError) as error:
            self.row["reason"] = f"{type(error).__name__}: {error}"
            self.note(self.row["reason"])
        finally:
            self.finish()
        self.row["valid"] = self.call_placed
        self.judge()
        if connect:
            acquired = tr.acquisition_s(self.client_log())
            self.row["connect_s"] = "" if acquired is None else f"{acquired:.2f}"
        append(self.out / "results.csv", self.row)
        return self.row

    def client_log(self) -> str:
        p = self.run_dir / "a" / "aetherd.out"
        return p.read_text(encoding="utf-8", errors="replace") if p.exists() else ""

    def events(self, connect: dt.datetime) -> None:
        """The session after the call: interruptions by kind, calls again until the mail is
        through or the retry time passes, then the closing identifiers."""
        kind = self.kind
        self.outages = self.kills = 0
        if kind in ("cut-send", "cut-receive", "kill-client", "kill-gateway"):
            at = self.args.cut_at
            self.row["cut_planned_s"] = f"{at:.1f}"
            while (now() - connect).total_seconds() < at:
                self.watch_dialogs()
                if self.disconnected_since(self.call_marks):
                    break
                time.sleep(0.2)
            # a fast draw that reached FQ before the cut tests nothing: invalid, run again
            if self.fq_seen() or self.disconnected_since(self.call_marks):
                self.invalid_reason = "transfer ended before the cut"
                self.note(self.invalid_reason)
                self.session_over(self.args.limit_s)
                self.wait_identifiers()
                return
            self.row["cut_after_s"] = f"{(now() - connect).total_seconds():.1f}"
            self.interrupt(kind)
            deadline = connect + dt.timedelta(seconds=self.args.retry_s)
            recalled = False
            while now() < deadline:
                left = max(1.0, (deadline - now()).total_seconds())
                # a recall that has not connected within RECALL_CONNECT_S is made again, up to
                # the limit: the method says the client calls again until delivered or 20 min,
                # and a call Winlink Express itself cancels (its busy-channel check, k7-2)
                # brings no DISCONNECTED to wait for
                ended = self.session_over(min(left, RECALL_CONNECT_S) if recalled else left)
                if self.mail_through() and self.c and self.c.alive():
                    # through: let this session end by itself before judging
                    self.session_over(max(1.0, (deadline - now()).total_seconds()))
                    break
                if now() >= deadline:
                    break
                if recalled and not ended and self.connected_since(self.try_marks):
                    # the recall connected: wait for that session to end
                    self.session_over(max(1.0, (deadline - now()).total_seconds()))
                    continue
                self.recall()
                recalled = True
            if not self.mail_through():
                self.note(f"the mail is not through {self.args.retry_s:.0f} s after the call")
        else:
            ended = self.session_over(self.args.limit_s)
            if not ended:
                self.note(f"no DISCONNECTED at the client within {self.args.limit_s:.0f} s")
        self.wait_identifiers()

    def interrupt(self, kind: str) -> None:
        if kind.startswith("cut"):
            (self.run_dir / "outage").write_text(f"{self.args.cut_s:g}", encoding="utf-8")
            self.outages += 1
            self.note(f"outage of {self.args.cut_s:g} s asked")
        elif kind == "kill-client":
            assert self.c
            pid = self.c.pid
            kill(pid)
            self.kills += 1
            self.note(f"Winlink Express process {pid} ended")
        elif kind == "kill-gateway":
            pids = self.trimode_pids()
            for pid in pids:
                kill(pid)
            self.kills += 1
            self.note(f"scratch Trimode process {pids} ended")

    def recall(self) -> None:
        """Call again: a killed client is started again (its mailbox as it was left), a killed
        Trimode is waited for or started by its full path."""
        if self.kind == "kill-gateway" and not self.trimode_pids():
            try:
                wait_for("Relay to start Trimode again", self.trimode_pids, 120, 2)
                self.note("Relay started the scratch Trimode again")
            except AutomationError:
                subprocess.Popen(
                    [str(TRIMODE_EXE)], cwd=TRIMODE_DIR, creationflags=DETACHED, close_fds=True
                )
                self.note("the scratch Trimode started by its full path")
            marks = len(self.gateway_log())
            wait_for(
                "the scratch Trimode to attach again",
                lambda: f"MYCALL {GATEWAY}" in self.gateway_log()[marks:],
                self.args.gateway_wait_s,
                1,
            )
        if not (self.c and self.c.alive()):
            self.note(f"starting {self.call} again")
            self.start_client()
        time.sleep(self.args.recall_wait_s)
        self.watch_dialogs()
        assert self.c
        self.try_marks = self.c.log_marks()
        try:
            self.place_call()
            self.note(f"called again ({self.calls})")
        except AutomationError as error:
            self.call_marks = self.try_marks
            self.note(f"calling again: {error}")
            time.sleep(10)

    def wait_identifiers(self) -> None:
        began = time.monotonic()
        while time.monotonic() - began < 120:
            done = 0
            for who in ("a", "b"):
                p = self.run_dir / who / "aetherd.out"
                if p.exists() and "identified:" in p.read_text(encoding="utf-8", errors="replace"):
                    done += 1
            if done == 2:
                return
            time.sleep(1)
        self.note("the closing identifiers did not both come within 120 s")

    def finish(self) -> None:
        self.row["ended_utc"] = utc(now())
        # whatever ended the session, look for the window before closing anything
        if self.c and not self.registration_shown:
            with contextlib.suppress(Exception):
                if self.c.alive() and any(
                    "Registration" in (d.get("text") or "") for d in self.c.dialogs()
                ):
                    self.registration_shown = True
        if self.registration_shown:
            if not self.call_placed:
                self.invalid_reason = "registration window before the call"
            # kill nothing while the Registration window is on screen: leave it all as it is
            self.note(
                "Registration window on screen: nothing closed or killed, left for the operator"
            )
            return
        if self.c:
            try:
                self.note(f"{self.call}: {self.c.close()}")
            except Exception as error:
                self.note(f"{self.call}: close: {error}")
            with contextlib.suppress(OSError):
                logs = self.c._logs("Vara *.log")
                if logs:
                    (self.run_dir / f"vara-{self.call}.log").write_bytes(
                        logs[-1].read_bytes()[-400_000:]
                    )
        if self.ui:
            self.ui.stop()
        for pid in self.trimode_pids():
            self.note(f"scratch Trimode {pid}: {close_gently(pid)}")
        if self.relay_pid:
            self.note(f"scratch Relay {self.relay_pid}: {close_gently(self.relay_pid)}")
        for pid in running(processes(), RELAY_EXE) + self.trimode_pids():
            kill(pid)
            self.note(f"left process {pid} ended")
        with contextlib.suppress(OSError):
            logs = sorted((TRIMODE_DIR / "Logs").glob("*Vara*.log"))
            if logs:
                (self.run_dir / "trimode-vara.log").write_bytes(logs[-1].read_bytes()[-400_000:])
        if self.drive:
            (self.run_dir / "stop").write_text("", encoding="utf-8")
            try:
                self.drive.wait(timeout=150)
            except subprocess.TimeoutExpired:
                kill(self.drive.pid)
                self.note("drive.py would not stop; its process tree was ended")

    # ---- the checks ----------------------------------------------------------------------
    def judge(self) -> None:
        r = self.row
        r["outages"] = getattr(self, "outages", 0)
        r["kills"] = getattr(self, "kills", 0)
        r["calls"] = getattr(self, "calls", 0)
        r["dialogs"] = "; ".join(self.dialogs_seen)
        r["prompts_answered"] = "; ".join(self.answered)
        problems: list[str] = []
        relay = RELAY_DIR / "Messages"
        inbox_dir = self.copy / self.call / "Messages"
        relay_now = mime_ids(relay)
        r["gateway_new_ids"] = " ".join(
            sorted(relay_now - getattr(self, "relay_before", relay_now))
        )
        folders = registry(self.copy, self.call)
        r["client_outbox_after"] = sum(1 for f in folders.values() if f == "Outbox")
        r["client_sent_after"] = sum(1 for f in folders.values() if f.startswith("Sent"))
        # every check is on raw facts: each id counted in the gateway's store and the inbox
        # (any file holding it, under any name), and each attachment's SHA-256 against the
        # payload file the driver wrote for that message
        sent = list(getattr(self, "sent_ids", []))
        expected = sorted(getattr(self, "expected", set()))
        received = sorted(mime_ids(inbox_dir) - getattr(self, "inbox_before", set()))
        gw_counts, in_counts = {}, {}
        sent_ok, sent_not_held, partial, dup, still = [], [], [], [], []
        whole_or_waiting = True
        for mid in sent:
            n = count_id(relay, mid)
            gw_counts[mid] = n
            want = self.payload_sha(mid)
            folder = folders.get(mid, "")
            if n > 1:
                dup.append(f"{mid} x{n} at the gateway")
            elif n == 1:
                got = attachment_hashes(relay / f"{mid}.mime")
                ok = bool(want) and (SIZE, want) in got
                sent_ok.append(ok)
                if not ok:
                    partial.append(f"{mid} at the gateway")
            elif folder.startswith("Sent"):
                sent_not_held.append(mid)
                whole_or_waiting = False
            elif folder == "Outbox" and self.outbox_whole(mid, want):
                still.append(f"{mid} in the Outbox")
            else:
                whole_or_waiting = False
        for mid in sorted(set(expected) | set(received)):
            n = count_id(inbox_dir, mid)
            in_counts[mid] = n
            want = self.payload_sha(mid)
            if n > 1:
                dup.append(f"{mid} x{n} in the Inbox")
            elif n == 1:
                got = attachment_hashes(inbox_dir / f"{mid}.mime")
                if not want:
                    self.note(f"collected {mid}: no payload file for it")
                elif (SIZE, want) not in got:
                    partial.append(f"{mid} in the Inbox")
                elif mid in self.ledger:
                    seen = self.ledger[mid].setdefault("seen", [])
                    if f"inbox:{self.call}" not in seen:
                        seen.append(f"inbox:{self.call}")
            elif mid in expected:
                if count_id(relay, mid) == 1:
                    still.append(f"{mid} at the gateway")
                else:
                    whole_or_waiting = False
        for mid in sent:
            if mid in self.ledger and gw_counts.get(mid) == 1:
                seen = self.ledger[mid].setdefault("seen", [])
                if "gateway" not in seen:
                    seen.append("gateway")
        self.save_ledger()
        r["sent_ids"] = " ".join(sent)
        r["sent_sha_ok"] = "" if not sent_ok else all(sent_ok)
        r["sent_not_held"] = " ".join(sent_not_held)
        r["expected_ids"] = " ".join(expected)
        r["received_ids"] = " ".join(received)
        r["received_sha_ok"] = (
            ""
            if not in_counts
            else not any("Inbox" in p for p in partial)
            and all(in_counts.get(m) == 1 for m in expected)
        )
        r["gateway_counts"] = " ".join(f"{m}:{n}" for m, n in gw_counts.items())
        r["inbox_counts"] = " ".join(f"{m}:{n}" for m, n in in_counts.items())
        r["partials"] = " ".join(partial)
        r["duplicates"] = " ".join(dup)
        r["still_waiting"] = " ".join(still)
        problems += [f"partial {m}" for m in partial]
        problems += [f"duplicate {m}" for m in dup]
        problems += [f"marked sent, not held: {m}" for m in sent_not_held]
        # the end of the session, as each side saw it
        log_a = self.client_log()
        log_b = self.gateway_log()
        r["disconnect_client"] = tr.disconnect_reason(log_a)
        r["disconnect_gateway"] = tr.disconnect_reason(log_b)
        r["identified_client"] = any(e == "identified" for _, e, _ in tr.events(log_a))
        r["identified_gateway"] = any(e == "identified" for _, e, _ in tr.events(log_b))
        status = {}
        with contextlib.suppress(OSError, ValueError):
            status = json.loads((self.run_dir / "status_end.json").read_text())
        if log_a or log_b:
            r["teardown"] = tr.teardown(
                log_a,
                log_b,
                str(status.get("a", {}).get("state", "")),
                str(status.get("b", {}).get("state", "")),
            )
        vara_c = self.run_dir / f"vara-{self.call}.log"
        text_c = vara_c.read_text(encoding="utf-8", errors="replace") if vara_c.exists() else ""
        r["client_disconnected"] = "DISCONNECTED" in text_c
        tv = self.run_dir / "trimode-vara.log"
        text_t = tv.read_text(encoding="utf-8", errors="replace") if tv.exists() else ""
        r["trimode_disconnected"] = "DISCONNECTED" in text_t
        r["fq_seen"] = self.fq_seen()
        r["call_to_fq_s"] = self.call_to_fq()
        with contextlib.suppress(OSError, ValueError):
            audio = json.loads((self.run_dir / "audio_end.json").read_text())
            r["starved_client"] = audio.get("a", {}).get("starved_samples", "")
            r["starved_gateway"] = audio.get("b", {}).get("starved_samples", "")
            r["capture_lost_ms_client"] = audio.get("a", {}).get("capture_skipped_ms", "")
            r["capture_lost_ms_gateway"] = audio.get("b", {}).get("capture_skipped_ms", "")
        with contextlib.suppress(OSError, ValueError):
            ionos = json.loads((self.run_dir / "channel.json").read_text()).get("ionos", {})
            # the data's way: gateway to client when the client only collects
            data_way, back = ("b_to_a", "a_to_b") if not sent else ("a_to_b", "b_to_a")
            r["snr_data_db"] = ionos.get(data_way, {}).get("snr_db", "")
            r["snr_return_db"] = ionos.get(back, {}).get("snr_db", "")
        through = (
            all(gw_counts.get(m) == 1 for m in sent)
            and all(in_counts.get(m) == 1 for m in expected)
            and not partial
        )
        if not self.call_placed or self.invalid_reason:
            r["valid"] = False
            r["verdict"] = "invalid"
            if self.invalid_reason:
                r["reason"] = self.invalid_reason
        elif problems:
            r["verdict"] = "FAIL"
            r["reason"] = "; ".join(problems + ([r.get("reason")] if r.get("reason") else []))
        elif through:
            r["verdict"] = "delivered"
        elif whole_or_waiting:
            r["verdict"] = "not delivered, no loss"
        else:
            r["verdict"] = "not delivered"

    def fq_seen(self) -> str:
        """The times (UTC) of the B2F FQ lines in the client's program log since the first
        call ("... Vara HF WL2K FQ"); only the time and the bare token are read."""
        start = self.row.get("connect_utc", "")
        if not start:
            return ""
        since = dt.datetime.fromisoformat(start.rstrip("Z")).replace(tzinfo=dt.UTC)
        since -= dt.timedelta(seconds=2)
        found = []
        for p in sorted((self.copy / self.call / "Logs").glob("RMS Express *.log")):
            with contextlib.suppress(OSError):
                for line in p.read_text(encoding="utf-8", errors="replace").splitlines():
                    if not line.rstrip().endswith(" FQ"):
                        continue
                    with contextlib.suppress(ValueError):
                        t = dt.datetime.strptime(line[:19], "%Y/%m/%d %H:%M:%S")
                        if t.replace(tzinfo=dt.UTC) >= since:
                            found.append(line[11:19])
        return " ".join(found)


def append(path: Path, row: dict) -> None:
    new = not path.exists() or path.stat().st_size == 0
    with path.open("a", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=FIELDS, extrasaction="ignore")
        if new:
            w.writeheader()
        w.writerow({k: row.get(k, "") for k in FIELDS})


# ---- the templates --------------------------------------------------------------------


class Composer(Copy):
    def compose_winlink(self, to: str, subject: str, body: str, attachment: Path) -> None:
        """One Winlink message (the form's default, not Peer-to-Peer) with one attachment,
        posted to the Outbox through the program's own form."""
        ui = self.ui
        tools = wait_for("the tool strip", lambda: self._strip(self.main, "New message"), 20)
        ui.press(tools, "New message")
        editor = wait_for("the message form", lambda: self._titled("Enter a new message"), 20)
        kids = ui.kids(editor)

        def labelled(label: str) -> int:
            mark = next(k for k in kids if (k["text"] or "").replace("&", "") == label)
            boxes = [k for k in kids if k["cls"] == "EDIT" and abs(k["y"] - mark["y"]) < 8]
            return min(boxes, key=lambda k: abs(k["x"] - mark["x"]))["hwnd"]

        send_as = next(k for k in kids if k["cls"] == "COMBOBOX" and k["text"] == "Winlink Message")
        body_box = max((k for k in kids if k["cls"] == "EDIT"), key=lambda k: k["h"])
        for box, text in ((labelled("To:"), to), (labelled("Subject:"), subject)):
            if not ui.settext(box, text):
                raise AutomationError("a field of the message form did not take")
        ui.settext(body_box["hwnd"], body)
        if ui.text(send_as["hwnd"]) != "Winlink Message":
            raise AutomationError("Send as is not Winlink Message")
        attach = next(k for k in kids if (k["text"] or "").replace("&", "") == "Attach:")
        ui.click(attach["hwnd"])
        form = wait_for("the attachments form", lambda: self._titled("Attachments"), 20)
        strip = wait_for("its menu", lambda: self._strip(form, "Add"), 10)
        ui.press(strip, "Add")
        dialog = wait_for("the file dialog", lambda: self._titled("Select An Attachment"), 20)
        ui.settext(self._file_name_box(dialog), str(attachment))
        ui.click(self.button(dialog, "&Open"))
        wait_for("the file dialog to close", lambda: not ui.exists(dialog), 20)
        ui.press(strip, "Finished")
        wait_for(
            "the attachment",
            lambda: (
                attachment.name in (ui.text(attach["hwnd"]) or "")
                or any(attachment.name in (k["text"] or "") for k in ui.kids(editor))
            ),
            20,
        )
        ui.press(self._strip(editor, "Post to Outbox"), "Post to Outbox")
        wait_for("the form to close", lambda: not ui.exists(editor), 20)
        self.note(f"{self.call}: Winlink message with {attachment.stat().st_size} B posted")


def compose(args: argparse.Namespace) -> int:
    """The Section 4 templates from each copy's empty template: ``s4-a`` and ``s4-b`` (empty
    Outbox), ``s4-b-send`` (WD5EMA, one Winlink message to KK4ODA with a 50,000 B .dat) and
    ``s4-a-send`` (KK4ODA, one to WD5EMA)."""
    payload = TEMPLATES / f"payload-{SIZE}.dat"
    payload.write_bytes(random.Random(SIZE).randbytes(SIZE))
    for side in ("a", "b"):
        cl, other = CLIENTS[side], CLIENTS["b" if side == "a" else "a"]
        wlbox.mirror(TEMPLATES / cl["base"], cl["copy"])
        set_ini(cl["copy"] / "RMS Express.ini", cl["call"], {"Mode": "Vara HF Winlink"})
        if wlbox.outbox(cl["copy"], cl["call"]):
            print(f"{cl['call']}: its empty template holds mail; stopping")
            return 1
        wlbox.mirror(cl["copy"], TEMPLATES / f"s4-{side}")
        ui = Ui()
        c = Composer(ui, cl["copy"], cl["call"], print)
        try:
            c.start()
            c.compose_winlink(
                other["call"], f"ARSFI Section 4 {SIZE} B", "ARSFI Section 4 test message.", payload
            )
        finally:
            print(f"{c.call}: {c.close()}")
            ui.stop()
        held = wlbox.outbox(cl["copy"], cl["call"])
        found = wlbox.outbox_attachment(cl["copy"], cl["call"])
        if len(held) != 1 or not found or found.size != SIZE:
            print(f"{cl['call']}: the Outbox holds {len(held)} messages; template not saved")
            return 1
        wlbox.mirror(cl["copy"], TEMPLATES / f"s4-{side}-send")
        print(f"template s4-{side}-send saved: 1 message, attachment {found.size} B")
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    sub.add_parser("compose", help="make the Section 4 templates")
    s = sub.add_parser("session", help="one session")
    s.add_argument("kind", choices=sorted(KINDS))
    s.add_argument("--name", required=True)
    s.add_argument("--seed", type=int, required=True)
    s.add_argument("--limit-s", type=float, default=1500, help="a clean session's limit")
    s.add_argument("--life-s", type=float, default=3600, help="drive.py's limit")
    s.add_argument("--cut-at", type=float, default=60, help="seconds after the call")
    s.add_argument("--cut-s", type=float, default=120)
    s.add_argument("--retry-s", type=float, default=1200, help="from the first call")
    s.add_argument("--recall-wait-s", type=float, default=15)
    s.add_argument("--gateway-wait-s", type=float, default=240)
    s.add_argument("--runs", type=Path, default=RUNS)
    s.add_argument("--daemon", type=Path, default=DAEMON)
    args = ap.parse_args()
    if args.command == "compose":
        return compose(args)
    row = Session(args).run()
    print(json.dumps({k: row.get(k, "") for k in ("session", "kind", "verdict", "reason")}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
