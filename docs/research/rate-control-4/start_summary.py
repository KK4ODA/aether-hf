# SPDX-License-Identifier: MIT OR Apache-2.0
"""The start review's measure: how long each run's opening took to cross, and at which rungs.

    .venv/bin/python -I docs/research/rate-control-4/start_summary.py RUNS [RUNS_B] [--csv OUT]

RUNS is a ``session_matrix.py --out`` folder. For each run: the scenario and its seed, whether it
connected, the first message step's air time (the opening, K1's measure), the reply's, and the
caller's opening as it went: the rung of each block's first copy and how many copies the blocks
took. With a second folder, the runs are paired by scenario and seed and the paired ratio of the
opening's time is printed with each scenario's median (``00-brief.md`` §5).
"""

from __future__ import annotations

import argparse
import csv
import json
import re
import statistics
import sys
from collections import Counter
from pathlib import Path

MESSAGE = re.compile(r"message (\d+) B ([\d.]+) s")
REPLY = re.compile(r"reply (\d+) B ([\d.]+) s")


def opening_frames(run: Path) -> tuple[list[int], int]:
    """The rungs of the caller's first data blocks' first copies, and the copies of those blocks."""
    sidecars = sorted((run / "a" / "recordings").glob("*.json"))
    if not sidecars:
        return [], 0
    data = json.loads(sidecars[0].read_text(encoding="utf-8"))
    sent = [f for f in data.get("sent", []) if f.get("kind") == "data" and "seq" in f]
    if not sent:
        return [], 0
    first_t = sent[0]["t_s"]
    first = [f for f in sent if f["t_s"] == first_t]
    blocks = {f["seq"] for f in first}
    rungs = [f["mode"] for f in first]
    copies = sum(1 for f in sent if f["seq"] in blocks)
    return rungs, copies


def read(runs: Path) -> dict[tuple[str, int], dict]:
    out = {}
    for result in sorted(runs.glob("*/result.json")):
        r = json.loads(result.read_text(encoding="utf-8"))
        base = r.get("base") or re.sub(r"-s\d+$", "", r["scenario"])
        transfers = r.get("transfers") or ""
        m = MESSAGE.search(transfers)
        p = REPLY.search(transfers)
        rungs, copies = opening_frames(result.parent)
        out[(base, int(r["seed"]))] = {
            "scenario": base,
            "seed": int(r["seed"]),
            "connected": "call a" in transfers and "call a lost" not in transfers,
            "opening_s": float(m.group(2)) if m else None,
            "reply_s": float(p.group(2)) if p else None,
            "opening_rungs": str(Counter(rungs).most_common(1)[0][0]) if rungs else "",
            "opening_blocks": len(rungs),
            "opening_copies": copies,
            "air_s": r.get("air_s"),
            "rf_overlaps": r.get("rf_overlaps"),
        }
    return out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("runs", type=Path)
    ap.add_argument("other", type=Path, nargs="?")
    ap.add_argument("--csv", type=Path)
    args = ap.parse_args()
    a = read(args.runs)
    rows = list(a.values())
    for row in rows:
        print(
            f"{row['scenario']:28s} s{row['seed']:<6d} connected={row['connected']!s:5s} "
            f"opening={row['opening_s']!s:>6s} s rung {row['opening_rungs']:>2s} "
            f"{row['opening_blocks']} blocks {row['opening_copies']} copies  "
            f"reply={row['reply_s']!s:>6s} s  air={row['air_s']}"
        )
    if args.csv:
        with args.csv.open("w", newline="", encoding="utf-8") as out:
            w = csv.DictWriter(out, fieldnames=list(rows[0]))
            w.writeheader()
            w.writerows(rows)
    if args.other is None:
        return
    b = read(args.other)
    by_scenario: dict[str, list[float]] = {}
    for key, row in a.items():
        other = b.get(key)
        if other and row["opening_s"] and other["opening_s"]:
            by_scenario.setdefault(key[0], []).append(other["opening_s"] / row["opening_s"])
    print()
    for name, ratios in sorted(by_scenario.items()):
        print(f"{name:28s} median {statistics.median(ratios):.2f} over {len(ratios)} pairs")
    every = [r for ratios in by_scenario.values() for r in ratios]
    if every:
        print(f"{'all':28s} median {statistics.median(every):.2f} over {len(every)} pairs")


if __name__ == "__main__":
    sys.exit(main())
