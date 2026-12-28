# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2: merge the coarse pass's shard files and print each arm's predicted delivery.

    python -I summarize.py FILE.jsonl [FILE.jsonl ...]

Per 02-overhead.md §5 and §5a: bytes a frame sent B*p4/E per rung, weighted by the beta.32
baseline's rung mix, times its pooled data frames a second."""

from __future__ import annotations

import json
import sys

MIX = {"MPG": {7: 5.7, 8: 12.2, 9: 18.9, 10: 33.3, 11: 19.2, 12: 7.3},
       "MPP": {7: 7.3, 8: 14.6, 9: 19.0, 10: 33.5, 11: 17.8, 12: 4.5}}
FPS = {"MPG": 0.614, "MPP": 0.594}
STEADY = {"MPG": 2110, "MPP": 1788}


def per_frame(r: dict) -> float:
    p = [d / r["payloads"] for d in r["decoded"]]
    e = 1 + (1 - p[0]) + (1 - p[1]) + (1 - p[2])
    return r["bytes"] * p[3] / e


def main() -> None:
    rows = {}
    for f in sys.argv[1:]:
        for line in open(f):
            r = json.loads(line)
            if "error" not in r:
                rows[tuple(r["point"])] = r
    print(f"{len(rows)} points")
    arms = sorted({k[0] for k in rows})
    for prof in ("MPG", "MPP"):
        for snr in (-1.5, 0.0, 1.5, -7.0, -5.5, -4.0):
            for long in (False, True):
                for arm in arms:
                    got = {k[3]: rows[k] for k in rows
                           if k[0] == arm and k[1] == prof and k[2] == snr and k[4] == long}
                    if not got:
                        continue
                    w = {r: MIX[prof].get(r, 0) for r in got}
                    cover = sum(w.values())
                    mix = (sum(w[r] * per_frame(got[r]) for r in got) / cover * FPS[prof] * 60
                           if cover else 0)
                    best = max(got, key=lambda r: per_frame(got[r]))
                    first = " ".join(f"{r}:{got[r]['decoded'][0]}" for r in sorted(got))
                    tag = " long" if long else ""
                    print(f"{prof} {snr:+5.1f} {arm:12s}{tag:5s} mix {mix:6.0f} (cover {cover:4.1f})"
                          f"  best r{best} {per_frame(got[best]) * FPS[prof] * 60:6.0f}"
                          f"  first copies {first}")
        print(f"{prof} baseline steady {STEADY[prof]}")


if __name__ == "__main__":
    main()
