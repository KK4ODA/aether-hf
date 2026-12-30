# SPDX-License-Identifier: MIT OR Apache-2.0
"""The open benchmark's numbers from one trial's records (``docs/spec/modem-benchmark.md`` §2.4,
§2.5, §5): the receiver view's S:N, the same-radio view's ``x_same`` and the CSV row.

    python bench/open/views.py TRIAL_DIR [TRIAL_DIR ...] [--csv results.csv]

A trial's folder holds the driver's ``trial.json`` and the channel's ``channel.json`` (its
``--report``), with ``meta.json`` naming the modem, its version, the mode, the path, the
nominal point and whether it is a pilot. Rows are appended to the CSV, one a trial.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
from pathlib import Path

METHOD = "draft 0.3"
CONTINUOUS_UNDER_PEP_DB = 3.0

COLUMNS = [
    "method",
    "route",
    "pilot",
    "modem",
    "modem_version",
    "mode",
    "path",
    "point_db",
    "seed",
    "sender",
    "valid",
    "invalid_reason",
    "connect_s",
    "bytes",
    "goodput_bpm",
    "snr_db",
    "x_same_db",
    "binds",
    "transmissions",
    "papr999_db",
    "papr9999_db",
    "tx_mean_dbfs",
    "dropped_samples",
]


def x_same(
    snr_db: float, stats: dict, under_db: float = CONTINUOUS_UNDER_PEP_DB
) -> tuple[float, str]:
    """§2.4: the S:N the trial would have had as PEP over noise through a radio held to its PEP
    and, for the mean of a transmission, ``under_db`` under it, one drive gain for the trial.

    Work in dB with PEP = 0: a transmission k allows a gain of min(-peak_k, -under - mean_k);
    the trial's gain g is the least of those. Then x_same = snr + (0 - (g + mean_trial)).
    Returns x_same and which limit bound ("peak" or "continuous")."""
    best = math.inf
    binds = ""
    for t in stats["transmissions"]:
        by_peak = -t["peak999_dbfs"]
        by_mean = -under_db - t["mean_dbfs"]
        g = min(by_peak, by_mean)
        if g < best:
            best = g
            binds = "peak" if by_peak <= by_mean else "continuous"
    return snr_db - (best + stats["tx_mean_dbfs"]), binds


def row(trial_dir: Path) -> dict:
    t = json.loads((trial_dir / "trial.json").read_text(encoding="utf-8"))
    ch = json.loads((trial_dir / "channel.json").read_text(encoding="utf-8"))
    ch = ch.get("ionos", ch)  # cable_drive.py wraps the channel's report
    meta = json.loads((trial_dir / "meta.json").read_text(encoding="utf-8"))
    direction = ch["a_to_b"] if t["sender"] == "a" else ch["b_to_a"]
    stats = direction["open_benchmark"]
    snr = direction.get("snr_db")
    xs, binds = (None, "")
    if snr is not None and stats["transmissions"]:
        xs, binds = x_same(snr, stats)
    over_under = ch.get("over_under", [])
    return {
        "method": METHOD,
        "route": meta.get("route", "audio"),
        "pilot": int(bool(meta.get("pilot"))),
        "modem": meta["modem"],
        "modem_version": meta["modem_version"],
        "mode": meta["mode"],
        "path": meta["path"],
        "point_db": meta["point_db"],
        "seed": t["seed"],
        "sender": t["sender"],
        "valid": int(meta.get("valid", True)),
        "invalid_reason": meta.get("invalid_reason", ""),
        "connect_s": "" if t["connect_s"] is None else round(t["connect_s"], 2),
        "bytes": t["matched_bytes"],
        "goodput_bpm": round(t["goodput_bpm"], 1),
        "snr_db": "" if snr is None else snr,
        "x_same_db": "" if xs is None else round(xs, 2),
        "binds": binds,
        "transmissions": len(stats["transmissions"]),
        "papr999_db": stats.get("papr999_db", ""),
        "papr9999_db": stats.get("papr9999_db", ""),
        "tx_mean_dbfs": stats.get("tx_mean_dbfs", ""),
        "dropped_samples": sum(over_under) if over_under else "",
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("trials", nargs="+", type=Path)
    ap.add_argument("--csv", type=Path)
    args = ap.parse_args()
    rows = [row(d) for d in args.trials]
    if args.csv:
        new = not args.csv.exists()
        with args.csv.open("a", newline="", encoding="utf-8") as f:
            w = csv.DictWriter(f, fieldnames=COLUMNS)
            if new:
                w.writeheader()
            w.writerows(rows)
    for r in rows:
        print(json.dumps(r))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
