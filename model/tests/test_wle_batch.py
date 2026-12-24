# SPDX-License-Identifier: MIT OR Apache-2.0
"""The unattended Winlink Express trials (``bench/arsfi/wle``): the parts with no window in
them. Which trials a resumed batch still owes, what a trial's outcome is from what it saw, the
CSV, the points of ARSFI's two paths, and the mailbox's files read and changed."""

from __future__ import annotations

import base64
import hashlib
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "bench" / "arsfi" / "wle"))

import trials as tr
import wlbox


def test_the_two_paths_hold_appendix_as_points() -> None:
    a, b = tr.path_a(), tr.path_b()
    assert [p.name for p in a] == [f"{m}+{s}" for m in ("WGN", "MPG", "MPP") for s in (20, 25, 30)]
    assert all(p.size == 120_000 and p.limit_s == 600 and p.trials == 5 for p in a)
    assert [p.name for p in b] == ["MPG+0", "MPP+0"]
    assert all(p.size == 32_000 and p.limit_s == 2_400 and p.trials == 20 for p in b)
    assert tr.parse_point("mpg+25").target == 31_350
    assert tr.parse_point("MPP0").target == tr.WEAK_TARGET
    assert len(tr.points_for("AB")) == 11
    with pytest.raises(ValueError):
        tr.parse_point("WGN+10")


def test_a_trials_payload_and_seed_are_the_same_on_every_rerun() -> None:
    p = tr.parse_point("WGN+30")
    assert tr.seed(p, 1) == tr.seed(p, 1) != tr.seed(p, 2)
    assert tr.payload(p, 1) == tr.payload(p, 1)
    assert len(tr.payload(p, 1)) == 120_000
    assert tr.payload(p, 1) != tr.payload(p, 2)


@pytest.mark.parametrize(
    ("seen", "want"),
    [
        (tr.Seen(setup_error="no window"), "automation"),
        (tr.Seen(), "automation"),
        (tr.Seen(call_placed=True, setup_error="the helper stopped"), "automation"),
        (tr.Seen(call_placed=True, session_ended=True), "failed"),
        (tr.Seen(call_placed=True), "failed"),
        (tr.Seen(call_placed=True, arrived=True, verified=False, elapsed_s=200), "corrupt"),
        (tr.Seen(call_placed=True, arrived=True, verified=True, elapsed_s=601), "late"),
        (tr.Seen(call_placed=True, arrived=True, verified=True, elapsed_s=145), "delivered"),
        # a fault after the message arrived does not undo a delivery
        (
            tr.Seen(call_placed=True, arrived=True, verified=True, elapsed_s=145, setup_error="x"),
            "delivered",
        ),
    ],
)
def test_the_outcome_blames_the_script_only_until_the_call_is_out(seen, want) -> None:
    assert tr.outcome(seen)[0] == want


def test_a_resumed_batch_skips_finished_trials_and_retries_an_automation_fault_once(
    tmp_path: Path,
) -> None:
    csv = tmp_path / "results.csv"
    point = tr.Point("WGN", 30, 120_000, 600, 3)
    tr.append_row(csv, {"point": "WGN+30", "trial": 1, "attempt": 1, "outcome": "delivered"})
    tr.append_row(csv, {"point": "WGN+30", "trial": 2, "attempt": 1, "outcome": "automation"})
    rows = tr.read_rows(csv)
    assert [(t, at) for _, t, at in tr.owed([point], rows)] == [(2, 2), (3, 1)]
    tr.append_row(csv, {"point": "WGN+30", "trial": 2, "attempt": 2, "outcome": "automation"})
    tr.append_row(csv, {"point": "WGN+30", "trial": 3, "attempt": 1, "outcome": "failed"})
    rows = tr.read_rows(csv)
    assert tr.owed([point], rows) == []
    assert len(rows) == 4 and rows[0]["point"] == "WGN+30"
    line = tr.progress_line([point], rows, "T", "nothing")
    assert "3/3 trials done, 1 delivered, 1 failed, 2 automation faults" in line


def registry_line(mid: str, folder: str) -> str:
    first = "\x01".join([mid, "2026/12/22 21:00", "KK4ODA", "WD5EMA", "2", "False"])
    last = "\x01".join(["", "120", "subject", folder, "", "", "", "1", "False"])
    return "|".join([first, "False", "0", "0", "0", "False", last])


def test_the_registry_says_which_messages_sit_in_the_outbox(tmp_path: Path) -> None:
    data = tmp_path / "KK4ODA" / "Data"
    data.mkdir(parents=True)
    lines = [registry_line("AAAAAAAAAAAA", "Sent Items"), registry_line("BBBBBBBBBBBB", "Outbox")]
    (data / "Registry.txt").write_text("\r\n".join(lines), encoding="utf-8")
    assert wlbox.outbox(tmp_path, "KK4ODA") == ["BBBBBBBBBBBB"]
    assert wlbox.outbox(tmp_path, "WD5EMA") == []


def mime(attachment: bytes) -> bytes:
    body = base64.b64encode(attachment)
    lines = [body[i : i + 76] for i in range(0, len(body), 76)]
    head = [
        b"Subject: x",
        b'Content-Type: multipart/mixed; boundary="b1"',
        b"",
        b"--b1",
        b"Content-Type: text/plain",
        b"",
        b"hello there.",
        b"--b1",
        b"Content-Type: application/octet-stream",
        b"Content-Transfer-Encoding: base64",
        b'Content-Disposition: attachment; filename="p.dat"',
        b"",
    ]
    return b"\r\n".join([*head, *lines, b"--b1--", b""])


def test_a_fresh_attachment_keeps_the_message_file_the_same_size() -> None:
    old, new = bytes(range(256)) * 40, bytes(reversed(range(256))) * 40
    before = mime(old)
    after = wlbox.replace_attachment(before, new)
    assert len(after) == len(before)
    found = wlbox.attachments(after)
    assert [(a.name, a.size) for a in found] == [("p.dat", len(new))]
    assert found[0].sha256 == hashlib.sha256(new).hexdigest()
    with pytest.raises(ValueError):
        wlbox.replace_attachment(before, new[:-1])


def test_the_update_check_is_turned_off_with_every_other_byte_kept(tmp_path: Path) -> None:
    ini = tmp_path / "RMS Express.ini"
    ini.write_bytes(b"[Main]\r\nTest Autoupdate=False\r\n[Properties]\r\nX=\xe9\r\n")
    assert not wlbox.updates_stopped(tmp_path)
    assert wlbox.stop_updates(tmp_path)
    assert wlbox.updates_stopped(tmp_path)
    assert not wlbox.stop_updates(tmp_path)
    assert ini.read_bytes() == (
        b"[Main]\r\nEnable Autoupdate=False\r\nTest Autoupdate=False\r\n[Properties]\r\nX=\xe9\r\n"
    )


LOG_A = """\
2026-12-24T10:00:00.000Z info  control: connect {"remote":"WD5EMA"} (Idle)
2026-12-24T10:00:11.250Z info  connected: WD5EMA (Connected)
2026-12-24T10:03:00.000Z info  disconnected: closed (Idle)
2026-12-24T10:03:04.000Z info  identified: the closing identifier went out as KK4ODA (Idle)
"""
LOG_B = """\
2026-12-24T10:00:11.000Z info  connected: KK4ODA (Connected)
2026-12-24T10:02:58.000Z info  disconnected: peer disconnected (Idle)
2026-12-24T10:03:00.000Z info  identified: the closing identifier went out as WD5EMA (Idle)
"""


def test_section_3s_records_come_from_the_daemons_logs() -> None:
    assert tr.acquisition_s(LOG_A) == 11.25
    assert tr.acquisition_s(LOG_B) is None
    assert tr.disconnect_reason(LOG_A) == "closed"
    assert tr.disconnect_reason(LOG_B) == "peer disconnected"
    assert tr.disconnect_reason("") == ""
    assert tr.teardown(LOG_A, LOG_B, "idle", "idle") == "clean"


def test_a_teardown_is_not_clean_without_both_ends_and_identifiers() -> None:
    timed_out = LOG_B.replace("peer disconnected", "link timeout")
    said = tr.teardown(LOG_A, timed_out, "idle", "idle")
    assert said == "not clean: b ended: link timeout"
    unidentified = "\n".join(line for line in LOG_A.splitlines() if "identified" not in line)
    said = tr.teardown(unidentified, LOG_B, "idle", "connected")
    assert said == "not clean: a sent no closing identifier; b connected at the end"
    assert tr.teardown("", LOG_B, "", "idle") == (
        "not clean: a never disconnected; a sent no closing identifier"
    )


def test_the_sender_alternates_from_trial_to_trial() -> None:
    assert [tr.sender(t) for t in range(1, 6)] == ["a", "b", "a", "b", "a"]


def _row(point: str, trial: int, outcome: str, seconds: float | None = None) -> dict:
    return {
        "point": point,
        "trial": str(trial),
        "outcome": outcome,
        "seconds": "" if seconds is None else str(seconds),
    }


def test_a_weak_cell_counts_a_failure_as_the_whole_deadline() -> None:
    mpg = tr.parse_point("MPG+0", 5)
    rows = [_row("MPG+0", t, "delivered", 960) for t in range(1, 5)]
    rows += [_row("MPG+0", 5, "automation"), _row("MPG+0", 5, "failed")]
    s = tr.score_point(mpg, rows, 5)
    # four of 32,000 B over 4 x 16 + 40 minutes
    assert (s.counted, s.delivered) == (5, 4)
    assert round(s.goodput) == round(4 * 32_000 / 104)
    assert s.qualifies is False  # 1,231 B/min, under 1,500
    rows = [_row("MPG+0", t, "delivered", 600) for t in range(1, 5)] + [_row("MPG+0", 5, "failed")]
    assert tr.score_point(mpg, rows, 5).qualifies  # 4/5, 128,000 B over 80 min = 1,600


def test_a_speed_cell_needs_every_trial_delivered() -> None:
    p = tr.parse_point("WGN+30")
    rows = [_row("WGN+30", t, "delivered", 120) for t in range(1, 5)]
    assert not tr.score_point(p, rows, 5).qualifies  # four trials only
    rows.append(_row("WGN+30", 5, "late", 700))
    assert not tr.score_point(p, rows, 5).qualifies
    lines = tr.screen_verdict([p], rows)
    assert lines == ["WGN+30: 4/5 delivered, 26,667 B/min against 44,000: misses"]
