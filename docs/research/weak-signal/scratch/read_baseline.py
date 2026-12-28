# SPDX-License-Identifier: MIT OR Apache-2.0
"""Read a link_weak.py run folder: goodput, exchange times, frames a transmission, rung use.

    python -I read_baseline.py RUNS_DIR [--csv OUT.csv] [--json OUT.json]

For each trial (a folder with result.json) the sender's sidecar (the station that sent data)
gives its data transmissions: when each went, how many data frames it held and at which rung;
the receiver's sidecar gives each data frame it filed (decoded or not). A frame sent and never
filed was not detected. The exchange time is the time from one data transmission's start to the
next one's. Goodput is ARSFI's: 32,000 bytes over the minutes from the call to the last byte,
a failed trial counted as 0 bytes over 40 minutes.
"""

from __future__ import annotations

import argparse
import collections
import csv
import json
import re
import statistics
import sys
from pathlib import Path

SIZE = 32_000
LIMIT_S = 2_400


def sidecar(folder: Path) -> dict:
    files = sorted((folder / "recordings").glob("*.json"))
    return json.loads(files[0].read_text()) if files else {}


def trial(run: Path) -> dict:
    res = json.loads((run / "result.json").read_text())
    m = re.search(r"call a ([\d.]+) s; message (\d+) B ([\d.]+) s", res.get("transfers", ""))
    if m and int(m.group(2)) >= SIZE:
        seconds = float(m.group(1)) + float(m.group(3))
        delivered = True
    else:
        seconds, delivered = float(LIMIT_S), False
    sides = {s: sidecar(run / s) for s in ("a", "b")}
    sender = max(sides, key=lambda s: sum(f["kind"] == "data" for f in sides[s].get("sent", [])))
    other = "b" if sender == "a" else "a"
    tx: dict[float, list[dict]] = collections.OrderedDict()
    for f in sides[sender].get("sent", []):
        if f["kind"] == "data":
            tx.setdefault(f["t_s"], []).append(f)
    starts = list(tx)
    exch = [b - a for a, b in zip(starts, starts[1:]) if b - a < 120]
    per_tx = [len(v) for v in tx.values()]
    sent_by = collections.Counter(f["mode"] for v in tx.values() for f in v)
    filed = [f for f in sides[other].get("frames", []) if f["kind"] == "data"]
    dec_by = collections.Counter(f["mode"] for f in filed if f["decoded"])
    filed_by = collections.Counter(f["mode"] for f in filed)
    first = collections.Counter(f["mode"] for f in filed if f["decoded"] and f.get("rv") == 0
                                and not f.get("combined"))
    return {
        "trial": run.name, "profile": res["scenario"].split("-")[2], "seed": res.get("seed"),
        "delivered": delivered, "seconds": round(seconds, 1),
        "goodput_bpm": round(SIZE / (seconds / 60) if delivered else 0.0, 1),
        "transmissions": len(tx), "frames_per_tx_median": statistics.median(per_tx) if per_tx else 0,
        "exchange_s_median": round(statistics.median(exch), 2) if exch else None,
        "rf_overlaps": res.get("rf_overlaps"),
        "sent_by_mode": dict(sorted(sent_by.items())),
        "filed_by_mode": dict(sorted(filed_by.items())),
        "decoded_by_mode": dict(sorted(dec_by.items())),
        "first_copy_decoded_by_mode": dict(sorted(first.items())),
    }


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("runs", type=Path)
    ap.add_argument("--csv", type=Path)
    ap.add_argument("--json", type=Path)
    args = ap.parse_args()
    rows = [trial(r.parent) for r in sorted(args.runs.glob("*/result.json"))]
    if args.json:
        args.json.write_text(json.dumps(rows, indent=1))
    if args.csv:
        with args.csv.open("w", newline="") as f:
            w = csv.DictWriter(f, fieldnames=list(rows[0]))
            w.writeheader()
            for r in rows:
                w.writerow({k: json.dumps(v) if isinstance(v, dict) else v for k, v in r.items()})
    for prof in sorted({r["profile"] for r in rows}):
        rs = [r for r in rows if r["profile"] == prof]
        spent = sum(r["seconds"] for r in rs) / 60
        got = sum(SIZE for r in rs if r["delivered"])
        sent = collections.Counter()
        dec = collections.Counter()
        filed = collections.Counter()
        for r in rs:
            sent.update(r["sent_by_mode"])
            dec.update(r["decoded_by_mode"])
            filed.update(r["filed_by_mode"])
        total = sum(sent.values())
        print(f"{prof}: {len(rs)} trials, {sum(r['delivered'] for r in rs)} delivered, "
              f"aggregate {got / spent:,.0f} B/min, per-trial median "
              f"{statistics.median(r['goodput_bpm'] for r in rs):,.0f}; exchange median "
              f"{statistics.median(r['exchange_s_median'] for r in rs if r['exchange_s_median']):.1f} s; "
              f"frames a transmission median "
              f"{statistics.median(r['frames_per_tx_median'] for r in rs)}")
        for mode in sorted(sent, key=int):
            print(f"  rung {mode}: {sent[mode] / total:5.1%} of data frames sent, "
                  f"{filed[mode] / sent[mode]:5.1%} filed, {dec[mode] / sent[mode]:5.1%} decoded")
    return 0


if __name__ == "__main__":
    sys.exit(main())
