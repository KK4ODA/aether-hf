# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2's coarse pass (02-overhead.md §4a): every point once, rows appended to a JSONL file.

    python -I coarse.py OUT.jsonl [--jobs 4] [--shard I/N]

A point already in OUT is skipped, so a stopped run resumes."""

from __future__ import annotations

import argparse
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
ARMS = ("w0", "w1", "d8", "d8x2c", "d8x2c:rate", "d12", "d12x2c", "d12x2c:rate")
A2 = (-1.5, 0.0, 1.5)
PEAK = (-7.0, -5.5, -4.0)


def points() -> list[dict]:
    out = []
    for arm in ARMS:
        for profile in ("MPG", "MPP"):
            for snr in (*A2, *PEAK):
                for rung in range(7, 13 if snr in A2 else 11):
                    out.append({"arm": arm, "profile": profile, "snr": snr, "rung": rung,
                                "long": False})
    for arm in ("d8", "d8x2c", "d12", "d12x2c"):
        for profile in ("MPG", "MPP"):
            for rung in range(7, 13):
                out.append({"arm": arm, "profile": profile, "snr": 0.0, "rung": rung,
                            "long": True})
    for n, p in enumerate(out, start=1):
        p["seed"] = n
    return out


def key(p: dict) -> tuple:
    return (p["arm"], p["profile"], p["snr"], p["rung"], p["long"])


def one(p: dict, payloads: int = 100) -> dict:
    cmd = [sys.executable, "-I", str(HERE / "ionos_frames.py"), "--rung", str(p["rung"]),
           "--profile", p["profile"], "--snr", str(p["snr"]), "--payloads", str(payloads),
           "--copies", "4", "--per-tx", "4", "--gap", "4", "--seed", str(p["seed"]),
           "--arm", p["arm"], *(["--long"] if p["long"] else [])]
    res = subprocess.run(cmd, capture_output=True, text=True, check=False)
    if res.returncode:
        return {**p, "error": res.stderr[-400:]}
    row = json.loads(res.stdout.strip().splitlines()[-1])
    return {**row, "long": p["long"], "seed": p["seed"], "point": key(p)}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--shard", default="0/1", help="I/N: run the points whose number is I mod N")
    a = ap.parse_args()
    out = Path(a.out)
    done = set()
    if out.exists():
        for line in out.read_text().splitlines():
            r = json.loads(line)
            if "error" not in r:
                done.add(tuple(r["point"]))
    i, n = (int(x) for x in a.shard.split("/"))
    todo = [p for p in points() if key(p) not in done and p["seed"] % n == i]
    print(f"{len(todo)} points to run", flush=True)
    with ThreadPoolExecutor(a.jobs) as pool, out.open("a") as f:
        for row in pool.map(one, todo):
            f.write(json.dumps(row) + "\n")
            f.flush()


if __name__ == "__main__":
    main()
