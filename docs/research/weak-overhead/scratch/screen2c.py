# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2c's model screen (02-overhead.md §13): §12's points and seeds, with every frame's
reading, rows appended to a JSONL file.

    python -I screen2c.py OUT.jsonl [--jobs 4]

W0 is §12's rows (its frames are not read); three W0 points run again for line 7. A point
already in OUT is skipped, so a stopped run resumes."""

from __future__ import annotations

import argparse
import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import screen2b as S  # noqa: E402

ARMS = ("c6x2c", "d12x2c", "c4m")
AGAIN = (("MPP", 0.0, 9), ("flutter", 10.0, 11), ("poor", 5.0, 8))
"""Line 7: W0 points run again, to repeat §12's rows exactly."""


def points() -> list[dict]:
    out, seen = [], set()
    for p in S.points():
        if p.get("check"):
            out.append(p)
            continue
        cell = (p["profile"], p["snr"], p["rung"], p["seed"])
        if cell in seen:
            continue
        seen.add(cell)
        for arm in ARMS:
            out.append({**p, "arm": arm})
        if (p["profile"], p["snr"], p["rung"]) in AGAIN:
            out.append({**p, "arm": "w0"})
    return out


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args()
    done = set()
    if Path(a.out).exists():
        for line in open(a.out):
            r = json.loads(line)
            if "error" not in r:
                done.add(tuple(r["point"]))
    todo = [p for p in points() if S.key(p) not in done]
    todo.sort(key=lambda p: not p.get("check", False))
    print(f"{len(todo)} points to run", flush=True)
    with ThreadPoolExecutor(a.jobs) as pool, open(a.out, "a") as f:
        for row in pool.map(S.one, todo):
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(row.get("point"), row.get("decoded", row.get("error")), flush=True)


if __name__ == "__main__":
    main()
