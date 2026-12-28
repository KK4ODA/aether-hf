# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2: choose the fine pass's arms and rungs from the coarse pass (02-overhead.md §4b).

    python -I pick.py OUT_POINTS.json COARSE.jsonl [COARSE.jsonl ...]"""

from __future__ import annotations

import json
import sys
sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
import sys

import summarize as S

BASE_RUNGS = (8, 9, 10, 11)  # W0's rungs with 10 % or more of the baseline's data frames


def mix(rows: dict, arm: str, prof: str, snr: float) -> float:
    got = {k[3]: rows[k] for k in rows if k[:3] == (arm, prof, snr) and not k[4]}
    w = {r: S.MIX[prof].get(r, 0) for r in got}
    return sum(w[r] * S.per_frame(got[r]) for r in got) / sum(w.values())


def main() -> None:
    out, files = sys.argv[1], sys.argv[2:]
    rows = {}
    for f in files:
        for line in open(f):
            r = json.loads(line)
            if "error" not in r:
                rows[tuple(r["point"])] = r
    arms = sorted({k[0] for k in rows} - {"w0"})
    score = {}
    for arm in arms:
        ratios = [mix(rows, arm, p, 0.0) / mix(rows, "w0", p, 0.0) for p in ("MPG", "MPP")]
        score[arm] = min(ratios)
        print(f"{arm:12s} MPG x{ratios[0]:.3f} MPP x{ratios[1]:.3f}")
    carried = ["w0"] + [a for a in sorted(arms, key=lambda a: -score[a]) if score[a] >= 1.10][:3]
    print("carried:", carried)
    pts = []
    for arm in carried:
        for prof in ("MPG", "MPP"):
            got = {k[3]: rows[k] for k in rows if k[:3] == (arm, prof, 0.0) and not k[4]}
            best = max(got, key=lambda r: S.per_frame(got[r]))
            want = sorted({best - 1, best, best + 1, *BASE_RUNGS} & set(range(7, 13)),
                          key=lambda r: (abs(r - best), r))[:5]
            for snr in (-1.5, 0.0, 1.5):
                for rung in sorted(want):
                    pts.append({"arm": arm, "profile": prof, "snr": snr, "rung": rung,
                                "long": False})
            peak = {k[3]: rows[k] for k in rows if k[:3] == (arm, prof, -5.5) and not k[4]}
            for rung in sorted(r for r in peak if peak[r]["decoded"][0] >= 10)[:3]:
                pts.append({"arm": arm, "profile": prof, "snr": -5.5, "rung": rung,
                            "long": False})
    for n, p in enumerate(pts, start=100001):
        p["seed"] = n
    json.dump(pts, open(out, "w"), indent=0)
    print(len(pts), "points")


if __name__ == "__main__":
    main()
