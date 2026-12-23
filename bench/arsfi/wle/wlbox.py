"""A Winlink Express copy's mailbox, read and set from its files: which messages sit in which
folder, the attachment of the one in the outbox, and the copy's state saved and put back.

Never prints or returns a header's value. ``Registry.txt`` holds one line a message: fields
separated by ``|``, the first and the last subdivided by ``\\x01``; the message id is the first
subfield of the first field, the folder the fourth of the last. Message files are
``Messages/<id>.mime``.
"""

from __future__ import annotations

import base64
import email
import email.policy
import hashlib
import subprocess
from dataclasses import dataclass
from pathlib import Path

SUB = "\x01"


def folders(registry_text: str) -> dict[str, str]:
    """Message id to folder, from the text of ``Registry.txt``."""
    out = {}
    for line in registry_text.splitlines():
        fields = line.split("|")
        if len(fields) < 7:
            continue
        mid = fields[0].split(SUB)[0]
        sub = fields[-1].split(SUB)
        if mid and len(sub) > 3:
            out[mid] = sub[3]
    return out


def mailbox(copy: Path, call: str) -> Path:
    return copy / call


def outbox(copy: Path, call: str) -> list[str]:
    """The ids of the messages in a copy's outbox."""
    registry = mailbox(copy, call) / "Data" / "Registry.txt"
    if not registry.exists():
        return []
    text = registry.read_text(encoding="utf-8", errors="replace")
    return sorted(m for m, f in folders(text).items() if f == "Outbox")


@dataclass
class Attachment:
    name: str
    size: int
    sha256: str


def attachments(mime: bytes) -> list[Attachment]:
    msg = email.message_from_bytes(mime, policy=email.policy.default)
    out = []
    for part in msg.walk():
        name = part.get_filename()
        if name:
            data = part.get_payload(decode=True) or b""
            out.append(Attachment(name, len(data), hashlib.sha256(data).hexdigest()))
    return out


def replace_attachment(mime: bytes, new: bytes) -> bytes:
    """The message with its one base64 attachment's bytes replaced by ``new``, of the same
    length, written in the same lines: the file keeps its size and every other byte.

    Raises ValueError when the message does not hold exactly one attachment of that length."""
    found = attachments(mime)
    if len(found) != 1 or found[0].size != len(new):
        raise ValueError(f"{len(found)} attachments, sizes {[a.size for a in found]}")
    lines = mime.split(b"\r\n")
    # the attachment's body is the longest run of lines that decode as base64
    best: tuple[int, int] = (0, 0)
    start = None
    for i, line in enumerate([*lines, b""]):
        is_b64 = bool(line) and all(c in BASE64 for c in line)
        if is_b64 and start is None:
            start = i
        elif not is_b64 and start is not None:
            if i - start > best[1] - best[0]:
                best = (start, i)
            start = None
    first, end = best
    if base64.b64decode(b"".join(lines[first:end])).__len__() != len(new):
        raise ValueError("the base64 run is not the attachment")
    text = base64.b64encode(new)
    widths = [len(line) for line in lines[first:end]]
    if sum(widths) != len(text):
        raise ValueError("the new encoding does not fit the old lines")
    out, at = [], 0
    for w in widths:
        out.append(text[at : at + w])
        at += w
    result = b"\r\n".join([*lines[:first], *out, *lines[end:]])
    assert len(result) == len(mime)
    return result


BASE64 = frozenset(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=")


def fresh_payload(copy: Path, call: str, data: bytes) -> Attachment:
    """Put ``data`` in place of the attachment of the one message in the outbox."""
    ids = outbox(copy, call)
    if len(ids) != 1:
        raise ValueError(f"the outbox holds {len(ids)} messages, not 1")
    path = mailbox(copy, call) / "Messages" / f"{ids[0]}.mime"
    mime = path.read_bytes()
    path.write_bytes(replace_attachment(mime, data))
    return attachments(path.read_bytes())[0]


def outbox_attachment(copy: Path, call: str) -> Attachment | None:
    ids = outbox(copy, call)
    if len(ids) != 1:
        return None
    path = mailbox(copy, call) / "Messages" / f"{ids[0]}.mime"
    if not path.exists():
        return None
    found = attachments(path.read_bytes())
    return found[0] if len(found) == 1 else None


NO_UPDATE = "Enable Autoupdate=False"
"""Under ``[Main]`` in ``RMS Express.ini``: the copy does not check for updates at start. Without
it a copy answered Remind Me Later once updated itself to 1.8.6.0 at its next start, unasked
(2026-12-22); with it, three starts that evening made no check."""


def stop_updates(copy: Path) -> bool:
    """Write ``NO_UPDATE`` into a copy's ini, keeping every other byte; True if it changed."""
    ini = copy / "RMS Express.ini"
    text = ini.read_bytes().decode("utf-8", errors="surrogateescape")
    nl = "\r\n" if "\r\n" in text else "\n"
    lines = text.split(nl)
    if NO_UPDATE in lines:
        return False
    lines = [line for line in lines if not line.startswith("Enable Autoupdate=")]
    at = lines.index("[Main]") + 1 if "[Main]" in lines else 0
    if not at:
        lines[0:0] = ["[Main]"]
        at = 1
    lines.insert(at, NO_UPDATE)
    ini.write_bytes(nl.join(lines).encode("utf-8", errors="surrogateescape"))
    return True


def updates_stopped(copy: Path) -> bool:
    text = (copy / "RMS Express.ini").read_bytes().decode("utf-8", errors="replace")
    return NO_UPDATE in text.splitlines()


def mirror(source: Path, target: Path) -> None:
    """Make ``target`` the same as ``source`` (robocopy /MIR), the logs left where they are:
    a copy's logs are its history, not its state."""
    result = subprocess.run(
        [
            "robocopy",
            str(source),
            str(target),
            "/MIR",
            "/XD",
            "Logs",
            "/XF",
            "*.log",
            "/R:2",
            "/W:1",
            "/NFL",
            "/NDL",
            "/NJH",
            "/NJS",
            "/NP",
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode >= 8:  # robocopy: 0-7 is success, 8 and up a failure
        raise OSError(f"robocopy {source} -> {target}: exit {result.returncode}")
