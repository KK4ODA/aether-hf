"""Appendix A3's verdict on a batch's ``results.csv``: each cell's verified deliveries and
goodput (Section 3: a failure counts zero bytes and the whole deadline), then each profile.

    python -I bench/arsfi/wle/verdict.py RESULTS.csv A|B|POINTS [--trials 5]

Exits 1 when a judged profile fails or a cell is incomplete (with ``--need-delivered``,
also when any trial was not delivered).
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import trials as tr


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("results", type=Path)
    ap.add_argument("points", help="A, B, AB or a comma list such as MPG+0,MPP+0")
    ap.add_argument("--trials", type=int, default=5, help="the trials a cell counts (A3: 5)")
    ap.add_argument(
        "--need-delivered",
        action="store_true",
        help="exit 1 unless every trial was delivered (a clean check, not a screen)",
    )
    args = ap.parse_args()
    points = tr.points_for(args.points, args.trials)
    lines = tr.screen_verdict(points, tr.read_rows(args.results), args.trials)
    print("\n".join(lines))
    bad = any(line.endswith("fails") or "incomplete" in line for line in lines)
    if args.need_delivered:
        rows = tr.read_rows(args.results)
        scores = [tr.score_point(p, rows, args.trials) for p in points]
        bad = bad or any(s.delivered < args.trials for s in scores)
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
