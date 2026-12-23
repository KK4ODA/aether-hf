"""The bookkeeping of the unattended trials, with no window and no process in it: the points of
ARSFI's two paths, each trial's seed, the outcome of a trial from what was seen, the CSV of
results and which trials a resumed batch still owes.
"""

from __future__ import annotations

import csv
import hashlib
from dataclasses import dataclass
from pathlib import Path

SPEED_TARGET = {
    "WGN": [44_000] * 3,
    "MPG": [23_650, 31_350, 41_250],
    "MPP": [24_200, 26_400, 37_400],
}
"""A3's goodput targets, B/min, at +20, +25 and +30 dB (``screen.py``'s copy)."""
SPEED_SNRS = [20, 25, 30]
WEAK_TARGET = 1_500


@dataclass(frozen=True)
class Point:
    mode: str
    snr: int
    size: int
    limit_s: float
    trials: int

    @property
    def name(self) -> str:
        return f"{self.mode}{self.snr:+d}"

    @property
    def target(self) -> int:
        if self.snr == 0:
            return WEAK_TARGET
        return SPEED_TARGET[self.mode][SPEED_SNRS.index(self.snr)]


def path_a(trials: int = 5) -> list[Point]:
    """The speed screen: 120,000 B within 10 minutes at +20, +25 and +30 dB on each profile."""
    return [Point(m, s, 120_000, 600, trials) for m in SPEED_TARGET for s in SPEED_SNRS]


def path_b(trials: int = 20) -> list[Point]:
    """The weak screen: 32,000 B within 40 minutes at 0 dB on MPG and MPP."""
    return [Point(m, 0, 32_000, 2_400, trials) for m in ("MPG", "MPP")]


def parse_point(text: str, trials: int | None = None) -> Point:
    """``WGN+30`` and the like; the size and the limit follow from the S:N."""
    text = text.strip().upper()
    for mode in SPEED_TARGET:
        if text.startswith(mode):
            snr = int(text[len(mode) :] or "30")
            if snr == 0:
                return Point(mode, 0, 32_000, 2_400, trials or 20)
            if snr not in SPEED_SNRS:
                break
            return Point(mode, snr, 120_000, 600, trials or 5)
    raise ValueError(f"no such point: {text!r} (WGN, MPG or MPP, then +20, +25, +30 or 0)")


def points_for(spec: str, trials: int | None = None) -> list[Point]:
    """``A``, ``B``, ``AB`` or a comma list of points."""
    if spec.upper() in ("A", "B", "AB"):
        out = []
        if "A" in spec.upper():
            out += path_a(trials or 5)
        if "B" in spec.upper():
            out += path_b(trials or 20)
        return out
    return [parse_point(p, trials) for p in spec.split(",") if p.strip()]


def seed(point: Point, trial: int) -> int:
    """The channel's and the payload's seed for one trial: the same on every rerun."""
    key = f"wle-auto/{point.name}/{trial}".encode()
    return int.from_bytes(hashlib.sha256(key).digest()[:3], "big")


def payload(point: Point, trial: int) -> bytes:
    """Incompressible bytes of the point's size, drawn from the trial's seed."""
    out = bytearray()
    counter = 0
    while len(out) < point.size:
        out += hashlib.sha256(f"{seed(point, trial)}/{counter}".encode()).digest()
        counter += 1
    return bytes(out[: point.size])


# ---- outcomes ----------------------------------------------------------------------------
COUNTED = ("delivered", "late", "corrupt", "failed")
"""Outcomes the modem answers for: they count, and are never run again."""
AUTOMATION = "automation"
"""The script or a program did not do its part: recorded with its reason, run once more."""
RETRIES = 1


@dataclass
class Seen:
    """What one trial saw, as plain facts."""

    setup_error: str | None = None
    call_placed: bool = False
    arrived: bool = False
    verified: bool = False
    elapsed_s: float | None = None
    session_ended: bool = False
    limit_s: float = 600


def outcome(seen: Seen) -> tuple[str, str]:
    """(outcome, reason). A setup or window fault before the call is the automation's; once
    the call is out, anything short of the whole attachment in time is the modem's."""
    if not seen.call_placed:
        return AUTOMATION, seen.setup_error or "no call placed"
    if seen.setup_error and not seen.arrived:
        # the call went out, then the script broke: nothing can be said of the modem
        return AUTOMATION, seen.setup_error
    if not seen.arrived:
        why = "the session ended without the message" if seen.session_ended else "no message"
        return "failed", f"{why} within {seen.limit_s:.0f} s"
    if not seen.verified:
        return "corrupt", "the attachment arrived but its SHA-256 differs"
    if seen.elapsed_s is None or seen.elapsed_s > seen.limit_s:
        return "late", f"arrived after {seen.elapsed_s or 0:.1f} s, over {seen.limit_s:.0f} s"
    return "delivered", ""


# ---- the CSV ----------------------------------------------------------------------------
FIELDS = [
    "point",
    "trial",
    "attempt",
    "seed",
    "size",
    "limit_s",
    "started_utc",
    "connect_utc",
    "arrival_utc",
    "seconds",
    "b_per_min",
    "sha256",
    "sha256_verdict",
    "snr_data_db",
    "snr_return_db",
    "clipping_a",
    "clipping_b",
    "overlap_s",
    "collisions",
    "outcome",
    "reason",
    "run_dir",
]


def read_rows(path: Path) -> list[dict]:
    if not path.exists():
        return []
    with path.open(newline="", encoding="utf-8") as f:
        return list(csv.DictReader(f))


def append_row(path: Path, row: dict) -> None:
    new = not path.exists() or path.stat().st_size == 0
    with path.open("a", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=FIELDS, extrasaction="ignore")
        if new:
            writer.writeheader()
        writer.writerow({k: row.get(k, "") for k in FIELDS})


def owed(points: list[Point], rows: list[dict]) -> list[tuple[Point, int, int]]:
    """(point, trial, attempt) for every trial a batch still has to run, in order. A trial is
    done once it has a counted row, or once its automation faults have used the retry."""
    out = []
    for point in points:
        for trial in range(1, point.trials + 1):
            mine = [r for r in rows if r["point"] == point.name and int(r["trial"]) == trial]
            if any(r["outcome"] in COUNTED for r in mine):
                continue
            faults = sum(1 for r in mine if r["outcome"] == AUTOMATION)
            if faults > RETRIES:
                continue
            out.append((point, trial, faults + 1))
    return out


def progress_line(points: list[Point], rows: list[dict], now: str, doing: str) -> str:
    total = sum(p.trials for p in points)
    left = len(owed(points, rows))
    counted = [r for r in rows if r["outcome"] in COUNTED]
    good = sum(1 for r in counted if r["outcome"] == "delivered")
    faults = sum(1 for r in rows if r["outcome"] == AUTOMATION)
    return (
        f"{now} {total - left}/{total} trials done, {good} delivered, "
        f"{len(counted) - good} failed, {faults} automation faults; now {doing}"
    )
