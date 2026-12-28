"""One scratch copy of Winlink Express, worked by window messages through ``ui.py``: start it,
answer its update prompt with Remind Me Later, open its Vara HF P2P session, read whether the
session is ready, place the call, write a message, and close it.

Only the copy started here is touched: by the full path of its program and by the process id it
was given. Window titles, button names and states are read; nothing from the mailbox is shown.
"""

from __future__ import annotations

import datetime as dt
import os
import re
import subprocess
import time
from collections.abc import Callable
from pathlib import Path

import wlbox
from ui import Ui, UiError

PROGRAM = "RMS Express.exe"
SESSION_TITLE = "Vara HF Peer-to-Peer Session"
MAIN_TITLE = "Winlink Express"
REMIND = "Remind Me Later"
VERSION = os.environ.get("AETHER_WLE_VERSION", "1.8.5.0")
"""The copies' version, held in every title; the cable bench's copies run 1.8.6.0."""
"""The scratch copies' version. A copy that shows another has updated itself: the trial stops."""
# a copy tied to a console closes with it, and one that closes during its update check may come
# back and update itself without asking (2026-12-22): start each one on its own
DETACHED = getattr(subprocess, "DETACHED_PROCESS", 0) | getattr(
    subprocess, "CREATE_NEW_PROCESS_GROUP", 0
)
BANDWIDTHS = {"500", "2300", "2750"}
MODEMS = {
    "vara": {
        "title": "Vara HF Peer-to-Peer Session",
        "item": "Vara HF P2P",
        "log": "Vara *.log",
        "bands": BANDWIDTHS,
        "band": "2300",
        "listen": "LISTEN ON",
    },
    "ardop": {
        "title": "Ardop HF Peer-to-Peer Session",
        "item": "Ardop HF P2P",
        "log": "ARDOP *.log",
        "bands": {"200", "500", "1000", "2000", "2400"},
        "band": "2400",
        "listen": "LISTEN TRUE",
    },
}
"""What differs between the session types the cable comparison drives: the session window's
title, its item in Open Session, Winlink Express's log of the TNC's commands (``Log Vara
commands`` and ``ARDOP Log`` in the ini), the bandwidth list and the line that says the TNC
listens."""


class AutomationError(RuntimeError):
    """The program did not do what the script asked: the trial is the automation's fault."""


def wait_for(what: str, test: Callable[[], object], limit_s: float, every_s: float = 0.25):
    """Poll ``test`` until it gives something true; AutomationError after ``limit_s``."""
    began = time.monotonic()
    while True:
        value = test()
        if value:
            return value
        if time.monotonic() - began > limit_s:
            raise AutomationError(f"{what}: not within {limit_s:.0f} s")
        time.sleep(every_s)


class Copy:
    def __init__(
        self, ui: Ui, folder: Path, call: str, note: Callable[[str], None], modem: str = "vara"
    ) -> None:
        self.ui, self.folder, self.call, self.note = ui, folder, call, note
        self.modem = MODEMS[modem]
        self.process: subprocess.Popen | None = None
        self.main = 0
        self.session = 0

    # ---- the program -------------------------------------------------------------------
    @property
    def pid(self) -> int:
        return self.process.pid if self.process else 0

    def start(self) -> None:
        exe = self.folder / PROGRAM
        self.update_marks = self._marks("RMS Express Autoupdate *.log")
        if not exe.exists():
            raise AutomationError(f"no program at {exe}")
        if not wlbox.updates_stopped(self.folder):
            raise AutomationError(f"{self.call}: its ini does not hold {wlbox.NO_UPDATE}")
        self.process = subprocess.Popen(
            [str(exe)],
            cwd=self.folder,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            creationflags=DETACHED,
            close_fds=True,
        )
        self.note(f"{self.call}: started {exe} as process {self.pid}")
        self.main = wait_for(f"{self.call} main window", self._main_window, 90, 0.5)
        title = self.ui.text(self.main).strip()
        if VERSION not in title:
            raise AutomationError(f"{self.call} runs another version: {title!r}")
        # the update prompt counts down 60 s and then installs: answer it first. The check
        # starts about 10 s after the window, so watch for 20 s.
        self.answer_prompts(settle_s=20)
        self.check_not_updated()

    def check_not_updated(self) -> None:
        text = self._since("RMS Express Autoupdate *.log", self.update_marks)
        if "Updating to version" in text or "successfully deployed" in text:
            raise AutomationError(f"{self.call} updated itself; its folder is restored next trial")

    def check_version(self) -> None:
        """The main window still shows the version it started with, from this process."""
        if not self.alive():
            raise AutomationError(f"{self.call} exited during the trial")
        title = self.ui.text(self.main).strip() if self.ui.exists(self.main) else ""
        if VERSION not in title:
            raise AutomationError(f"{self.call} no longer shows {VERSION}: {title!r}")
        self.check_not_updated()

    def alive(self) -> bool:
        return bool(self.process and self.process.poll() is None)

    def windows(self) -> list[dict]:
        if not self.alive():
            raise AutomationError(f"{self.call}: the program exited")
        return self.ui.windows(self.pid)

    def _main_window(self) -> int:
        for w in self.windows():
            title = (w.get("text") or "").strip()
            if "already running" in title:
                raise AutomationError(f"{self.call}: another copy of this program is running")
            # "Winlink Express 1.8.5.0 - KK4ODA", then " - 9 unread in Inbox" when there are
            if (
                re.match(rf"{MAIN_TITLE} \S+ - {re.escape(self.call)}( |$)", title)
                and not w["owner"]
            ):
                return w["hwnd"]
        return 0

    def dialogs(self) -> list[dict]:
        """Message boxes and small forms owned by the copy's windows."""
        return [w for w in self.windows() if w["owner"]]

    def button(self, dialog: int, name: str) -> int:
        for k in self.ui.kids(dialog):
            if k["cls"].upper().endswith("BUTTON") and (k["text"] or "").strip() == name:
                return k["hwnd"]
        return 0

    def answer_prompts(self, settle_s: float = 0.0) -> None:
        """Answer the update prompt with Remind Me Later, never Update Now; stop on any other
        dialog, which the script did not expect."""
        until = time.monotonic() + settle_s
        while True:
            for d in self.dialogs():
                title = (d.get("text") or "").strip()
                if title == "Autoupdate":
                    remind = self.button(d["hwnd"], REMIND)
                    if not remind:
                        raise AutomationError("update prompt without Remind Me Later")
                    self.ui.click(remind)
                    self.note(f"{self.call}: update prompt answered {REMIND}")
                    gone = d["hwnd"]
                    wait_for("update prompt to close", lambda h=gone: not self.ui.exists(h), 10)
            if time.monotonic() >= until:
                return
            time.sleep(0.5)

    def unexpected(self) -> list[str]:
        """Titles of dialogs open now (the update prompt answered first)."""
        self.answer_prompts()
        return [(d.get("text") or "").strip() for d in self.dialogs()]

    # ---- the session window ------------------------------------------------------------
    def _session_window(self) -> int:
        for w in self.windows():
            if (w.get("text") or "").strip().startswith(self.modem["title"]):
                return w["hwnd"]
        return 0

    def _strip(self, hwnd: int, holding: str) -> int:
        """The menu or tool strip under ``hwnd`` that holds an item named ``holding``."""
        for k in self.ui.kids(hwnd):
            if k["cls"] != "Window" or k["parent"] != hwnd:
                continue
            if any(i["name"] == holding for i in self.ui.items(k["hwnd"])):
                return k["hwnd"]
        return 0

    def open_session(self) -> None:
        if self._session_window():
            self.session = self._session_window()
            return
        menu = wait_for("the main menu", lambda: self._strip(self.main, "Open Session:"), 20)
        items = {i["name"] for i in self.ui.items(menu)}
        if self.modem["item"] not in items:
            raise AutomationError(f"the session chosen is not {self.modem['item']}")
        if not self.ui.press(menu, "Open Session:"):
            raise AutomationError("Open Session: not pressed")
        self.session = wait_for(f"{self.call} session window", self._session_window, 30)
        # a window just made can still be untitled: wait for its title, then judge it
        wait_for("the session window's title", lambda: self.ui.text(self.session).strip(), 10)
        title = self.ui.text(self.session)
        if not title.strip().endswith(self.call):
            raise AutomationError(f"session window holds another callsign: {title!r}")
        self.note(f"{self.call}: session window open, {title.strip()!r}")

    def session_menu(self) -> int:
        return wait_for("the session menu", lambda: self._strip(self.session, "Start"), 20)

    def start_available(self) -> bool:
        menu = self.session_menu()
        return any(i["name"] == "Start" and not i["unavailable"] for i in self.ui.items(menu))

    def fields(self) -> tuple[int, int]:
        """The session window's remote callsign box and bandwidth list."""
        kids = self.ui.kids(self.session)
        band = next(
            (
                k
                for k in kids
                if k["cls"] == "COMBOBOX" and (k["text"] or "") in self.modem["bands"]
            ),
            None,
        )
        if not band:
            raise AutomationError("no bandwidth list in the session window")
        boxes = [k for k in kids if k["cls"] == "EDIT" and k["parent"] == band["parent"]]
        if not boxes:
            raise AutomationError("no callsign box in the session window")
        # the remote callsign is the panel's first box, top left
        remote = min(boxes, key=lambda k: (k["y"], k["x"]))
        return remote["hwnd"], band["hwnd"]

    def set_remote(self, call: str, bandwidth: str | None = None) -> None:
        bandwidth = bandwidth or self.modem["band"]
        remote, band = self.fields()
        if not self.ui.settext(remote, call):
            raise AutomationError("the remote callsign did not take")
        if (self.ui.text(band) or "") != bandwidth and self.ui.select(band, bandwidth) < 0:
            raise AutomationError(f"no bandwidth {bandwidth}")
        if self.ui.text(remote) != call or self.ui.text(band) != bandwidth:
            raise AutomationError("the session window does not hold the call asked")

    def press_start(self) -> None:
        if not self.ui.press(self.session_menu(), "Start"):
            raise AutomationError("Start not pressed")
        self.note(f"{self.call}: Start pressed")

    # ---- a new message (for making a template) ----------------------------------------
    def compose(self, to: str, subject: str, body: str, attachment: Path) -> None:
        """Write one Peer-to-Peer message with one attachment through the program's own form
        and post it to the outbox."""
        tools = wait_for("the tool strip", lambda: self._strip(self.main, "New message"), 20)
        self.ui.press(tools, "New message")
        editor = wait_for("the message form", lambda: self._titled("Enter a new message"), 20)
        kids = self.ui.kids(editor)

        def labelled(label: str) -> int:
            mark = next(k for k in kids if (k["text"] or "").replace("&", "") == label)
            boxes = [k for k in kids if k["cls"] == "EDIT" and abs(k["y"] - mark["y"]) < 8]
            return min(boxes, key=lambda k: abs(k["x"] - mark["x"]))["hwnd"]

        send_as = next(k for k in kids if k["cls"] == "COMBOBOX" and k["text"] == "Winlink Message")
        body_box = max((k for k in kids if k["cls"] == "EDIT"), key=lambda k: k["h"])
        for box, text in ((labelled("To:"), to), (labelled("Subject:"), subject)):
            if not self.ui.settext(box, text):
                raise AutomationError("a field of the message form did not take")
        self.ui.settext(body_box["hwnd"], body)
        if self.ui.select(send_as["hwnd"], "Peer-to-Peer Message") < 0:
            raise AutomationError("no Peer-to-Peer Message in Send as")
        attach = next(k for k in kids if (k["text"] or "").replace("&", "") == "Attach:")
        self.ui.click(attach["hwnd"])
        form = wait_for("the attachments form", lambda: self._titled("Attachments"), 20)
        strip = wait_for("its menu", lambda: self._strip(form, "Add"), 10)
        self.ui.press(strip, "Add")
        dialog = wait_for("the file dialog", lambda: self._titled("Select An Attachment"), 20)
        name_box = self._file_name_box(dialog)
        self.ui.settext(name_box, str(attachment))
        self.ui.click(self.button(dialog, "&Open"))
        wait_for("the file dialog to close", lambda: not self.ui.exists(dialog), 20)
        self.ui.press(strip, "Finished")
        wait_for(
            "the attachment",
            lambda: (
                attachment.name in (self.ui.text(attach["hwnd"]) or "")
                or any(attachment.name in (k["text"] or "") for k in self.ui.kids(editor))
            ),
            20,
        )
        menu = self._strip(editor, "Post to Outbox")
        self.ui.press(menu, "Post to Outbox")
        wait_for("the form to close", lambda: not self.ui.exists(editor), 20)
        self.note(f"{self.call}: message with {attachment.stat().st_size} B posted to the outbox")

    def _titled(self, title: str) -> int:
        for w in self.windows():
            if (w.get("text") or "").strip() == title:
                return w["hwnd"]
        return 0

    def _file_name_box(self, dialog: int) -> int:
        """The common file dialog's File name box: the Edit inside the ComboBoxEx32."""
        kids = self.ui.kids(dialog)
        combos = {k["hwnd"] for k in kids if k["cls"] == "ComboBoxEx32"}
        inner = {k["hwnd"] for k in kids if k["cls"] == "ComboBox" and k["parent"] in combos}
        label = next(k for k in kids if (k["text"] or "").replace("&", "") == "File name:")
        edits = [k for k in kids if k["cls"] == "Edit" and k["parent"] in inner]
        return min(edits, key=lambda k: abs(k["y"] - label["y"]))["hwnd"]

    # ---- the TNC command log -----------------------------------------------------------
    def _logs(self, pattern: str) -> list[Path]:
        return sorted((self.folder / self.call / "Logs").glob(pattern))

    def _marks(self, pattern: str) -> dict[str, int]:
        return {p.name: p.stat().st_size for p in self._logs(pattern)}

    def _since(self, pattern: str, marks: dict[str, int]) -> str:
        out = []
        for p in self._logs(pattern):
            with p.open("rb") as f:
                f.seek(marks.get(p.name, 0))
                out.append(f.read().decode("utf-8", errors="replace"))
        return "".join(out)

    def log_marks(self) -> dict[str, int]:
        return self._marks(self.modem["log"])

    def log_since(self, marks: dict[str, int]) -> str:
        return self._since(self.modem["log"], marks)

    # ---- closing -----------------------------------------------------------------------
    def close(self, limit_s: float = 60) -> str:
        """Close the session window and the program the way a person would; kill only the
        process started here, and only if it will not close."""
        if not self.alive():
            return "already closed"
        try:
            if self.session and self.ui.exists(self.session):
                self.ui.close(self.session)
                time.sleep(2)
                self._confirm_leaving()
            if self.main and self.ui.exists(self.main):
                self.ui.close(self.main)
            began = time.monotonic()
            while self.alive() and time.monotonic() - began < limit_s:
                self._confirm_leaving()
                time.sleep(0.5)
        except UiError as error:
            self.note(f"{self.call}: closing: {error}")
        if self.alive():
            assert self.process
            self.process.kill()
            self.process.wait(timeout=30)
            self.note(f"{self.call}: would not close in {limit_s:.0f} s; process {self.pid} ended")
            return "killed"
        return "closed"

    def _confirm_leaving(self) -> None:
        if not self.alive():
            return
        for d in self.dialogs():
            title = d.get("text") or ""
            if title in ("Messages in Outbox", "Autoupdate"):
                name = "OK" if title != "Autoupdate" else REMIND
                b = self.button(d["hwnd"], name)
                if b:
                    self.ui.click(b)
                    self.note(f"{self.call}: {title!r} answered {name}")


VARA_LINE = re.compile(r"^(\d{4}/\d\d/\d\d \d\d:\d\d:\d\d) (.*)$")


def vara_events(text: str) -> list[tuple[dt.datetime, str]]:
    """(UTC time, line) for each line of a VARA command log."""
    out = []
    for raw in text.splitlines():
        if m := VARA_LINE.match(raw.strip()):
            t = dt.datetime.strptime(m.group(1), "%Y/%m/%d %H:%M:%S").replace(tzinfo=dt.UTC)
            out.append((t, m.group(2)))
    return out
