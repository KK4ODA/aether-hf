# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2b's model screen (02-overhead.md §12): every point once, rows appended to a JSONL file.

    python -I screen2b.py OUT.jsonl [--jobs 4]

The arms of a point share its seed. A point already in OUT is skipped, so a stopped run resumes."""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
FIXED = ("w0", "c8x2c", "c6x2c")


def points() -> list[dict]:
    cells = []  # (profile, snr, cfo, rungs, arms)
    for prof in ("MPG", "MPP"):
        cells.append((prof, 0.0, 0.0, range(7, 13), FIXED))
        cells.append((prof, -5.5, 0.0, range(7, 11), FIXED))
    for snr in (5.0, 10.0, 15.0):
        cells.append(("flutter", snr, 25.0, range(7, 13), (*FIXED, "d12x2c")))
    for prof in ("poor", "moderate"):
        for snr in (0.0, 5.0):
            cells.append((prof, snr, 0.0, range(7, 13), FIXED))
    cells.append(("high-moderate", 10.0, 0.0, range(7, 13), FIXED))
    out, seed = [], 200000
    for prof, snr, cfo, rungs, arms in cells:
        for rung in rungs:
            seed += 1
            for arm in arms:
                out.append({"arm": arm, "profile": prof, "snr": snr, "cfo": cfo, "rung": rung,
                            "seed": seed})
    # the off check: §4a's coarse D12x2c point
    out.append({"arm": "d12x2c", "profile": "MPG", "snr": 0.0, "cfo": 0.0, "rung": 9,
                "seed": 369, "check": True})
    return out


def key(p: dict) -> tuple:
    return (p["arm"], p["profile"], p["snr"], p["rung"], p["seed"])


def one(p: dict) -> dict:
    cmd = [sys.executable, "-I", str(HERE / "ionos_frames.py"), "--rung", str(p["rung"]),
           "--profile", p["profile"], "--snr", str(p["snr"]), "--payloads", "100",
           "--copies", "4", "--per-tx", "4", "--gap", "4", "--seed", str(p["seed"]),
           "--arm", p["arm"], "--cfo", str(p["cfo"])]
    res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if res.returncode:
        return {**p, "error": res.stderr[-400:], "point": key(p)}
    row = json.loads(res.stdout.strip().splitlines()[-1])
    return {**row, "check": p.get("check", False), "point": key(p)}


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
    todo = [p for p in points() if key(p) not in done]
    # the off check first, then the rest
    todo.sort(key=lambda p: not p.get("check", False))
    print(f"{len(todo)} points to run", flush=True)
    with ThreadPoolExecutor(a.jobs) as pool, open(a.out, "a") as f:
        for row in pool.map(one, todo):
            f.write(json.dumps(row) + "\n")
            f.flush()
            print(row.get("point"), row.get("decoded", row.get("error", ""))[:200]
                  if isinstance(row.get("decoded"), str) else row.get("decoded", row.get("error")),
                  flush=True)


if __name__ == "__main__":
    main()
