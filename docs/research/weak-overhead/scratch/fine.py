# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2's fine pass (02-overhead.md §4, §4b): 400 fresh frames on each deciding rung, as four runs of 100.

    python -I fine.py POINTS.json OUT.jsonl [--jobs 4] [--shard I/N]

POINTS.json is the list written by pick.py; seeds start at 100001. A point already in OUT is
skipped."""

from __future__ import annotations

import argparse
import json
import sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import coarse


PIECES = 4  # 400 payloads as four runs of 100: one run of 400 does not fit in memory at 4 jobs


def point(p: dict) -> dict:
    """Run one fine point as PIECES runs of 100 payloads, seeds p.seed*PIECES + j, and add them."""
    rows = [coarse.one({**p, "seed": p["seed"] * PIECES + j}) for j in range(PIECES)]
    bad = [r for r in rows if "error" in r]
    if bad:
        return {**p, "error": bad[0]["error"]}
    row = dict(rows[0])
    for k in ("payloads", "named", "named_right", "seconds"):
        row[k] = sum(r[k] for r in rows)
    row["decoded"] = [sum(r["decoded"][c] for r in rows) for c in range(len(rows[0]["decoded"]))]
    row["seed"] = p["seed"]
    row["piece_seeds"] = [r["seed"] for r in rows]
    return row


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("points")
    ap.add_argument("out")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--shard", default="0/1")
    a = ap.parse_args()
    pts = json.loads(Path(a.points).read_text())
    out = Path(a.out)
    done = set()
    if out.exists():
        for line in out.read_text().splitlines():
            r = json.loads(line)
            if "error" not in r:
                done.add(tuple(r["point"]))
    i, n = (int(x) for x in a.shard.split("/"))
    todo = [p for p in pts if coarse.key(p) not in done and p["seed"] % n == i]
    print(f"{len(todo)} points to run", flush=True)
    with ThreadPoolExecutor(a.jobs) as pool, out.open("a") as f:
        for row in pool.map(point, todo):
            f.write(json.dumps(row) + "\n")
            f.flush()


if __name__ == "__main__":
    main()
