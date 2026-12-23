"""The Python side of ``ui.ps1``: one Windows PowerShell for the whole trial, asked one request
a line. Windows only."""

from __future__ import annotations

import json
import subprocess
import threading
from pathlib import Path

HERE = Path(__file__).resolve().parent
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)


class UiError(RuntimeError):
    """The helper failed or gave no answer in time: an automation fault, not a modem one."""


class Ui:
    def __init__(self) -> None:
        self.proc = subprocess.Popen(
            [
                "powershell.exe",
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
                str(HERE / "ui.ps1"),
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            creationflags=NO_WINDOW,
        )
        self.lock = threading.Lock()
        if self.call("ping", timeout=60) != "pong":
            raise UiError("the window helper did not start")

    def call(self, op: str, *args: object, timeout: float = 20.0):
        line = "\t".join([op, *(str(a) for a in args)])
        if "\n" in line:
            raise ValueError("a request is one line")
        with self.lock:
            assert self.proc.stdin and self.proc.stdout
            self.proc.stdin.write(line + "\n")
            self.proc.stdin.flush()
            answer: list[str] = []
            reader = threading.Thread(target=lambda: answer.append(self.proc.stdout.readline()))
            reader.daemon = True
            reader.start()
            reader.join(timeout)
            if not answer or not answer[0]:
                raise UiError(f"no answer to {op} within {timeout:.0f} s")
        value = json.loads(answer[0])
        if isinstance(value, dict) and "error" in value:
            raise UiError(f"{op}: {value['error']}")
        return value

    def windows(self, pid: int) -> list[dict]:
        return self.call("windows", pid)

    def kids(self, hwnd: int) -> list[dict]:
        return self.call("kids", hwnd)

    def items(self, hwnd: int) -> list[dict]:
        return self.call("items", hwnd)

    def press(self, hwnd: int, name: str) -> bool:
        return bool(self.call("press", hwnd, name))

    def settext(self, hwnd: int, text: str) -> bool:
        return bool(self.call("settext", hwnd, text))

    def select(self, hwnd: int, text: str) -> int:
        return int(self.call("select", hwnd, text))

    def click(self, hwnd: int) -> None:
        self.call("click", hwnd)

    def close(self, hwnd: int) -> None:
        self.call("close", hwnd)

    def exists(self, hwnd: int) -> bool:
        return bool(self.call("exists", hwnd))

    def text(self, hwnd: int) -> str:
        return str(self.call("text", hwnd))

    def stop(self) -> None:
        try:
            if self.proc.stdin:
                self.proc.stdin.write("quit\n")
                self.proc.stdin.flush()
            self.proc.wait(timeout=10)
        except (OSError, subprocess.TimeoutExpired):
            self.proc.kill()
