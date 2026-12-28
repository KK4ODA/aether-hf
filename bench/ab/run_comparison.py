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
import json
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
CLIENTS = {
    "vara": ("wle-a", "wle-b", "templates", "1.8.6.0"),
    "aether": ("wle-a", "wle-b", "templates", "1.8.6.0"),
    "ardop": ("wle-a-beta", "wle-b-beta", "templates-beta", "1.8.6.13"),
}
"""Each modem's Winlink Express copies, templates and version: ARDOP Burst ships only in the beta
(the method's ARDOP line), so its copies are the two beta copies."""


CALIBRATED = {"ardop"}
"""Modems whose level is found again at every point (the method's amendment of 2026-12-27):
ARDOP's mean power moves with the mode it sends, so the level run on WGN without noise does
not hold at a point with noise."""


def calibrate(modem: str, point: tr.Point, args, env: dict, common: list[str]) -> Path | None:
    """One uncounted trial at ``point`` with the noise from the level run (batch
    ``calib-<modem>``, never counted), then a levels file for that point: both stations at the
    mean square the sender's data frames arrived at (A sends trial 1). None if it failed."""
    run = subprocess.run(
        [
            sys.executable,
            str(ROOT / "bench" / "arsfi" / "wle" / "batch.py"),
            "run",
            point.name,
            "--trials",
            "1",
            "--modem",
            f"cable-{modem}",
            "--batch",
            f"calib-{modem}",
            "--stop-on-fault",
            *common,
        ],
        env=env,
        check=False,
    )
    channel = args.runs / f"calib-{modem}" / f"{point.name}-1-1" / "channel.json"
    if run.returncode == 3 or not channel.exists():
        return None
    data = json.loads(channel.read_text(encoding="utf-8"))["ionos"]["a_to_b"]
    if data.get("signal_dbfs") is None:
        return None
    gain_db = json.loads((ROOT / "bench" / "arsfi" / "calibration.json").read_text())["gain"]
    # the receiver's measured signal includes the profile's mean gain: take it back out, as
    # the level run (WGN, gain 0) gives the level at the cable
    level = float(data["signal_dbfs"]) - float(gain_db[point.mode]["gain_db"])
    levels = json.loads((BENCH / "levels.json").read_text(encoding="utf-8"))
    levels[modem] = {"a": level, "b": level, "from": f"{channel}, data frames"}
    out = args.runs / f"calib-{modem}" / f"levels-{point.name}.json"
    out.write_text(json.dumps(levels, indent=1), encoding="utf-8")
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--modems", default="vara,aether")
    ap.add_argument("--points", default="A,B", help="A (speed), B (weak), or a comma list")
    ap.add_argument("--trials", type=int, default=5)
    ap.add_argument("--daemon", type=Path, default=BETA26, help="Aether's daemon")
    ap.add_argument("--runs", type=Path, default=BENCH / "runs")
    ap.add_argument(
        "--calibrate",
        default=",".join(sorted(CALIBRATED)),
        help="modems whose noise is calibrated at every point (the 04:15Z rule)",
    )
    ap.add_argument(
        "--suffix",
        default="",
        help="appended to the counted batch's name, so a rerun under another rule is kept apart",
    )
    args = ap.parse_args()
    calibrated = set(filter(None, args.calibrate.split(",")))
    modems = args.modems.split(",")
    points: list[tr.Point] = []
    for spec in args.points.split(","):
        points += tr.points_for(spec, args.trials)
    stop = args.runs / "STOP"
    log = args.runs / "count.log"
    common = [
        "--runs", str(args.runs),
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
            copy_a, copy_b, templates, version = CLIENTS[modem]
            env = dict(os.environ, AETHER_WLE_VERSION=version, PYTHONIOENCODING="utf-8")
            with log.open("a", encoding="utf-8") as f:
                f.write(f"{stamp} {point.name} {modem}\n")
            clients = [
                "--copy-a", str(BENCH / copy_a),
                "--copy-b", str(BENCH / copy_b),
                "--templates", str(BENCH / templates),
            ]  # fmt: skip
            if modem in calibrated:
                levels = calibrate(modem, point, args, env, clients + common)
                if levels is None:
                    with log.open("a", encoding="utf-8") as f:
                        f.write(f"{stamp} stopped: calibration failed at {point.name} {modem}\n")
                    return 3
                env["AETHER_AB_LEVELS"] = str(levels)
                if stop.exists():
                    # the batch checks its stop file only after a trial: do not start one
                    return 0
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
                    f"count-{modem}{args.suffix}",
                    "--stop-on-fault",
                    "--copy-a",
                    str(BENCH / copy_a),
                    "--copy-b",
                    str(BENCH / copy_b),
                    "--templates",
                    str(BENCH / templates),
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
