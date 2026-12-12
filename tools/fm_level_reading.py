# SPDX-License-Identifier: MIT OR Apache-2.0
"""Read Aether FM's level calibration out of session recordings (ADR-0117, Phase E).

An FM daemon writes a ``level`` event to its recording for each thing its level calibration
does: a ladder sent ahead of a call try or an acceptance (``ladder sent``), a ladder heard and
judged (``ladder heard``), Stage 1's report heard back and the level it set (``report heard``),
each Stage 2 delta heard and the level after it (``delta heard``), and the levels each
transmission's frames went at with the report or delta it told (``sent levels``).

For each sidecar this prints the station's level path and ADR-0117's criteria as they can be read
on the air: C2 (Stage 1's level within 2 dB of where Stage 2 settles), C4 (the settled level's
standard deviation under 0.5 dB) and C5 (no frame above the drive). C1 (the call connects) and C3
(a bad start costs at most 15 %) need the session's own account and a second run: the table's
``first_s`` and ``last_s`` columns give each run's span of level events for C3.

Levels are dB of the station's drive (``[radio] tx_level``); ``--drive`` turns them into dB of
full scale so runs at different drives compare, as Phase E's starts 10 dB off do.

    python tools/fm_level_reading.py recordings/*.json
    python tools/fm_level_reading.py --drive 0.079 a.json --drive 0.25 b.json   (in order)
"""

from __future__ import annotations

import argparse
import json
import math
import re
import statistics
import sys
from dataclasses import dataclass, field
from pathlib import Path

# ADR-0117 §5's thresholds
C2_DB = 2.0
C4_SD_DB = 0.5
SETTLED_LAST = 10  # the last deltas whose levels count as settled


@dataclass
class Reading:
    """What one recording says of its station's level."""

    path: Path
    stage1: float | None = None  # the level Stage 1's report set
    stage1_t: float | None = None
    deltas: list[tuple[float, float, float]] = field(default_factory=list)  # t, delta, level
    sent: list[float] = field(default_factory=list)  # every frame's level
    ladders_heard: list[tuple[float, float, float]] = field(default_factory=list)  # t, off, sndr
    ladders_sent: int = 0
    told: list[str] = field(default_factory=list)
    first_s: float | None = None
    last_s: float | None = None

    def settled(self) -> list[float]:
        return [level for _, _, level in self.deltas[-SETTLED_LAST:]]


NUMBER = r"(-?\d+(?:\.\d+)?)"


def read(path: Path) -> Reading:
    """The level events of one sidecar."""
    sidecar = json.loads(path.read_text(encoding="utf-8"))
    out = Reading(path)
    for event in sidecar.get("events", []):
        if event.get("event") != "level":
            continue
        t = float(event["t_s"])
        detail = event["detail"]
        out.first_s = t if out.first_s is None else out.first_s
        out.last_s = t
        if m := re.match(
            rf"report heard offset {NUMBER} sndr {NUMBER} mid {NUMBER} level {NUMBER}", detail
        ):
            out.stage1 = float(m.group(4))
            out.stage1_t = t
            out.deltas.clear()
        elif m := re.match(rf"delta heard {NUMBER} level {NUMBER}", detail):
            out.deltas.append((t, float(m.group(1)), float(m.group(2))))
        elif m := re.match(rf"ladder heard offset {NUMBER} sndr {NUMBER}", detail):
            out.ladders_heard.append((t, float(m.group(1)), float(m.group(2))))
        elif detail.startswith("ladder sent"):
            out.ladders_sent += 1
        elif m := re.match(r"sent(?: beacon)? levels (\S+)(.*)", detail):
            out.sent.extend(float(v) for v in m.group(1).split(","))
            if m.group(2).strip():
                out.told.append(f"{t:.1f} s:{m.group(2)}")
    return out


def verdicts(r: Reading, shift: float) -> list[str]:
    """ADR-0117's criteria as one recording can show them."""
    lines = []
    settled = r.settled()
    if r.stage1 is None:
        lines.append("C2 -: no report heard (this station's level was never calibrated)")
    elif not settled:
        lines.append(f"C2 -: Stage 1 set {r.stage1 + shift:.2f} dB, no delta heard after it")
    else:
        end = statistics.median(settled)
        gap = end - r.stage1
        mark = "pass" if abs(gap) <= C2_DB else "FAIL"
        lines.append(
            f"C2 {mark}: Stage 1 {r.stage1 + shift:.2f} dB, settled {end + shift:.2f} dB "
            f"(median of the last {len(settled)} levels), {gap:+.2f} dB"
        )
    if len(settled) >= 3:
        sd = statistics.pstdev(settled)
        mark = "pass" if sd < C4_SD_DB else "FAIL"
        lines.append(f"C4 {mark}: settled level's SD {sd:.2f} dB over {len(settled)} deltas")
    else:
        lines.append(f"C4 -: {len(settled)} deltas, too few to judge")
    if r.sent:
        top = max(r.sent)
        mark = "pass" if top <= 1e-9 else "FAIL"
        lines.append(f"C5 {mark}: loudest frame {top:+.2f} dB of the drive")
    return lines


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("sidecars", nargs="+", type=Path)
    ap.add_argument(
        "--drive",
        type=float,
        action="append",
        default=[],
        help="each sidecar's [radio] tx_level, in order: levels then read as dBFS",
    )
    ap.add_argument("--path", action="store_true", help="also list every delta and level")
    args = ap.parse_args(argv)
    if args.drive and len(args.drive) != len(args.sidecars):
        ap.error("give --drive once for every sidecar, or not at all")
    failed = False
    rows = []
    for i, path in enumerate(args.sidecars):
        r = read(path)
        shift = 0.0
        unit = "dB of the drive"
        if args.drive:
            # the drive's sine has RMS tx_level/√2: 0 dB of the drive is that, in dBFS
            shift = 20 * math.log10(args.drive[i] / math.sqrt(2))
            unit = "dBFS"
        print(f"== {path.name} (levels in {unit})")
        for t, off, sndr in r.ladders_heard:
            print(
                f"   {t:7.1f} s  heard the other's ladder: offset {off:+.2f} dB, SNDR {sndr:.2f} dB"
            )
        print(f"   ladders sent {r.ladders_sent}; told: {'; '.join(r.told[:3]) or 'nothing'}")
        if args.path:
            for t, delta, level in r.deltas:
                print(f"   {t:7.1f} s  delta {delta:+.2f}  level {level + shift:.2f}")
        for line in verdicts(r, shift):
            print("   " + line)
            failed |= "FAIL" in line
        settled = r.settled()
        rows.append(
            (
                path.name,
                None if r.stage1 is None else r.stage1 + shift,
                statistics.median(settled) + shift if settled else None,
                r.first_s,
                r.last_s,
            )
        )
    if len(rows) > 1:
        print("\nrecording | stage1 | settled | first_s | last_s")
        for name, s1, end, first, last in rows:
            fmt = lambda v: "-" if v is None else f"{v:.2f}"  # noqa: E731
            print(f"{name} | {fmt(s1)} | {fmt(end)} | {fmt(first)} | {fmt(last)}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
