# SPDX-License-Identifier: MIT OR Apache-2.0
"""Each rung's data per second of a weak session's exchanges, from ``harq_low.csv``.

    python harq_worth.py harq_low.csv

A copy costs its frame's air and a sixth of an exchange's overhead: both stations' control
frames on the floor (a weak session's) and the two gaps, with six frames a transmission, as the
engine's controller prices an exchange (``RateController._priced``). A star marks each point's
best rung; beside each worth, the blocks whose first copy decoded.
"""

from __future__ import annotations

import csv
import sys
from collections import defaultdict
from pathlib import Path

REPO = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO / "tools"))
sys.path.insert(0, str(REPO / "model"))

from aether_model.frame.modes import WIDE  # noqa: E402
from rung_reading import controller_for  # noqa: E402


def main() -> None:
    c = controller_for(WIDE)
    over = c.control_s[True] + c.control_s[True] + c.gap_s

    def worth(r: dict[str, str]) -> float:
        m = int(r["rung"])
        per_copy = c.frame_air_s[m] + over / c.burst_frames.get(m, 1)
        return int(r["delivered"]) * c.capacity[m] / (int(r["copies"]) * per_copy)

    with Path(sys.argv[1]).open(encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    tab: dict[tuple[str, float], dict[int, tuple[float, dict[str, str]]]] = defaultdict(dict)
    for r in rows:
        tab[(r["path"], float(r["snr_3k_db"]))][int(r["rung"])] = (worth(r), r)
    rungs = sorted({int(r["rung"]) for r in rows})
    print(f"{'path':9s} {'snr':>5s} " + "".join(f"{'r' + str(m):>12s}" for m in rungs))
    for (p, s), d in sorted(tab.items()):
        best = max(d, key=lambda m: d[m][0])
        cells = []
        for m in rungs:
            if m not in d:
                cells.append(" " * 12)
                continue
            w, r = d[m]
            first = r["by_copy"].split("/")[0]
            cells.append(f"{w:6.1f}{'*' if m == best else ' '}{first:>2s}/{r['blocks']:<2s}")
        print(f"{p:9s} {s:+5.0f} " + "".join(cells))
    print("overhead", round(over, 2), "s an exchange")


if __name__ == "__main__":
    main()
