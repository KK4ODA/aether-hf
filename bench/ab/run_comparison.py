"""The counted trials of ``ARSFI-COMPARISON.md``, point by point, the modems taking turns first.

    python -m uv run python bench/ab/run_comparison.py [--modems vara,aether] [--points A,B]
        [--trials 5] [--daemon PATH]

Each point runs five trials on one modem, then five on the next; the modem that goes first
moves on by one at every point. Every modem's trials go to its own batch,
``RUNS/count-<modem>``, through ``bench/arsfi/wle/batch.py --modem cable-<modem>``, so a stopped
run picks up where it was: ``batch.py`` skips the trials its CSV already holds. A file
``RUNS/STOP`` ends the run after the trial during which it appears.
"""

from __future__ import annotations

import argparse
import datetime as dt
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "bench" / "arsfi" / "wle"))
import trials as tr  # noqa: E402

BENCH = Path(os.environ.get("AETHER_AB_BENCH", r"C:\Dev\AetherBench\vara-ab"))
BETA26 = BENCH / "aetherd-beta26" / "aetherd-0.3.0-beta.26-x86_64-pc-windows-msvc" / "aetherd.exe"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--modems", default="vara,aether")
    ap.add_argument("--points", default="A,B", help="A (speed), B (weak), or a comma list")
    ap.add_argument("--trials", type=int, default=5)
    ap.add_argument("--daemon", type=Path, default=BETA26, help="Aether's daemon")
    ap.add_argument("--runs", type=Path, default=BENCH / "runs")
    args = ap.parse_args()
    modems = args.modems.split(",")
    points: list[tr.Point] = []
    for spec in args.points.split(","):
        points += tr.points_for(spec, args.trials)
    stop = args.runs / "STOP"
    log = args.runs / "count.log"
    env = dict(os.environ, AETHER_WLE_VERSION="1.8.6.0", PYTHONIOENCODING="utf-8")
    common = [
        "--runs", str(args.runs),
        "--copy-a", str(BENCH / "wle-a"),
        "--copy-b", str(BENCH / "wle-b"),
        "--templates", str(BENCH / "templates"),
        "--ports", "8615,8400,8616,8420",
        "--stop-file", str(stop),
        "--daemon", str(args.daemon),
    ]  # fmt: skip
    for i, point in enumerate(points):
        order = modems[i % len(modems) :] + modems[: i % len(modems)]
        for modem in order:
            if stop.exists():
                return 0
            stamp = dt.datetime.now(dt.UTC).strftime("%Y-%m-%dT%H:%M:%SZ")
            with log.open("a", encoding="utf-8") as f:
                f.write(f"{stamp} {point.name} {modem}\n")
            done = subprocess.run(
                [
                    sys.executable,
                    str(ROOT / "bench" / "arsfi" / "wle" / "batch.py"),
                    "run",
                    point.name,
                    "--trials",
                    str(args.trials),
                    "--modem",
                    f"cable-{modem}",
                    "--batch",
                    f"count-{modem}",
                    "--stop-on-fault",
                    *common,
                ],
                env=env,
                check=False,
            )
            if done.returncode == 3:
                # an automation fault is not a trial: stop, so it is looked at before more run
                with log.open("a", encoding="utf-8") as f:
                    f.write(f"{stamp} stopped: an automation fault in {point.name} {modem}\n")
                return 3
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
