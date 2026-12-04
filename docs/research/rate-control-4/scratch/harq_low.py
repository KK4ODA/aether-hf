# SPDX-License-Identifier: MIT OR Apache-2.0
"""Each rung's delivery with HARQ at low SNR, 2300 Hz (the start review, Gate 0).

    PYTHONHASHSEED=0 python harq_low.py RUNGS PATHS SNRS BLOCKS JOBS OUT.csv
    PYTHONHASHSEED=0 python harq_low.py 0,1,2,3,4,5,7 awgn,good,moderate,poor,nvis,5@1 \
        -12,-9,-6,-3,0 16 4 harq_low.csv

``tools/bench_echo.py``'s ``run_harq`` for the points given (each block sent until it decodes
or four times, at the engine's RVs, every copy through its own fade), its rows appended as they
finish. ``bench/baselines/echo_harq.csv`` has 10 and 20 dB only.
"""

from __future__ import annotations

import csv
import sys
import time
from multiprocessing import Pool
from pathlib import Path

REPO = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(REPO / "tools"))
sys.path.insert(0, str(REPO / "model"))

import bench_echo as B  # noqa: E402


def main() -> None:
    rungs = [int(r) for r in sys.argv[1].split(",")]
    paths = sys.argv[2].split(",")
    snrs = [float(s) for s in sys.argv[3].split(",")]
    blocks, jobs_n, dest = int(sys.argv[4]), int(sys.argv[5]), Path(sys.argv[6])
    jobs = [
        (2300, r, p, s, blocks, 7_000_003 + 7919 * i)
        for i, (r, p, s) in enumerate((r, p, s) for s in snrs for p in paths for r in rungs)
    ]
    new = not dest.exists()
    t0 = time.time()
    with dest.open("a", newline="", encoding="utf-8") as fh, Pool(jobs_n) as pool:
        w = None
        for row in pool.imap_unordered(B.run_harq, jobs):
            if w is None:
                w = csv.DictWriter(fh, fieldnames=list(row), lineterminator="\n")
                if new:
                    w.writeheader()
            w.writerow(row)
            fh.flush()
            print(
                row["frame"],
                row["path"],
                row["snr_3k_db"],
                f"{row['delivered']}/{row['blocks']}",
                row["copies"],
                row["by_copy"],
                f"[{time.time() - t0:.0f}s]",
                flush=True,
            )


if __name__ == "__main__":
    main()
