# SPDX-License-Identifier: MIT OR Apache-2.0
"""One trial of the open benchmark on the audio bench (``docs/spec/modem-benchmark.md`` §4),
or the clean-path level a point's noise is set from (§2.3).

    python bench/open/run_point.py --modem vara|aether --version V --mode 2300 --path MPG
        --point 10 --seed K [--pilot] [--window 600] [--runs DIR] [--levels FILE]
        [--call-a CALL] [--call-b CALL]
    python bench/open/run_point.py ... --level        # no noise; writes the level

The channel and the modems are ``bench/ab/cable_drive.py``'s (the virtual cables, the IONOS
channel, both stations' modems on their host ports 8400 and 8420); the trial is
``vara_driver.py``'s. Seed K gives the channel seeds 1000K + 1 and 1000K + 2 (§4.4). The trial's
folder, ``RUNS/<modem>-<mode>-<path>-<point>-s<K>``, gets ``trial.json``, ``channel.json`` and
``meta.json``, which ``views.py`` reads.

``--level`` runs the trial with no noise and records the sender's mean transmit level in
300-3300 Hz, dBFS, in ``LEVELS[modem/mode/path]``; a counted trial then sets its noise from
that level.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BENCH = Path(os.environ.get("AETHER_AB_BENCH", r"C:\Dev\AetherBench\vara-ab"))
HOST_PORTS = {"a": 8400, "b": 8420}
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--modem", choices=("vara", "aether"), required=True)
    ap.add_argument("--version", required=True, help="the modem's version, as published")
    ap.add_argument("--mode", type=int, required=True, help="bandwidth: 500, 2300 or 2750")
    ap.add_argument("--path", choices=("WGN", "MPG", "MPM", "MPP"), required=True)
    ap.add_argument("--point", type=float, help="nominal S:N, dB")
    ap.add_argument("--seed", type=int, required=True)
    ap.add_argument("--level", action="store_true", help="measure the clean-path level instead")
    ap.add_argument("--pilot", action="store_true")
    ap.add_argument("--window", type=float, default=600.0)
    ap.add_argument("--runs", type=Path, default=BENCH / "open-runs")
    ap.add_argument("--levels", type=Path, default=BENCH / "open-levels.json")
    ap.add_argument("--daemon", help="aetherd for --modem aether")
    ap.add_argument("--call-a", default="N0BNA", help="station A's callsign (MYCALL)")
    ap.add_argument("--call-b", default="N0BNB", help="station B's callsign (MYCALL)")
    args = ap.parse_args()

    key = f"{args.modem}/{args.mode}/{args.path}"
    point = "level" if args.level else f"{args.point:+g}"
    name = f"{args.modem}-{args.mode}-{args.path}-{point}-s{args.seed}"
    run = args.runs / name
    run.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, PYTHONIOENCODING="utf-8")
    snr = "none"
    if not args.level:
        levels = json.loads(args.levels.read_text(encoding="utf-8"))
        if key not in levels:
            sys.exit(f"no clean-path level for {key}: run with --level first")
        env["AETHER_AB_LEVEL_DBFS"] = f"{levels[key]:.2f}"
        snr = f"{args.point:g}"
    cmd = [
        sys.executable,
        str(ROOT / "bench" / "ab" / "cable_drive.py"),
        name,
        args.path,
        snr,
        "--modem",
        args.modem,
        "--seed",
        str(1000 * args.seed + 1),
        "--return-seed",
        str(1000 * args.seed + 2),
        "--runs",
        str(args.runs),
        "--life-s",
        str(args.window + 600),
    ]
    if args.daemon:
        cmd += ["--daemon", args.daemon]
    (run / "stop").unlink(missing_ok=True)
    (run / "ports.json").unlink(missing_ok=True)
    with (run / "drive.out").open("w", encoding="utf-8") as log:
        bench = subprocess.Popen(
            cmd, stdout=log, stderr=subprocess.STDOUT, env=env, creationflags=NO_WINDOW
        )
    try:
        began = time.monotonic()
        while not (run / "ports.json").exists():
            if bench.poll() is not None or time.monotonic() - began > 120:
                sys.exit(f"the bench did not come up: see {run / 'drive.out'}")
            time.sleep(0.5)
        time.sleep(5.0)  # the modems' first lines and the channel settle
        driver = subprocess.run(
            [
                sys.executable,
                str(HERE / "vara_driver.py"),
                "--a",
                f"127.0.0.1:{HOST_PORTS['a']}",
                "--b",
                f"127.0.0.1:{HOST_PORTS['b']}",
                "--seed",
                str(args.seed),
                "--call-a",
                args.call_a,
                "--call-b",
                args.call_b,
                "--bw",
                str(args.mode),
                "--window",
                str(args.window),
                "--out",
                str(run / "trial.json"),
            ],
            env=env,
            check=False,
            timeout=args.window + 400,
        )
        valid, reason = driver.returncode == 0, "" if driver.returncode == 0 else "driver failed"
    finally:
        (run / "stop").touch()
        try:
            bench.wait(timeout=120)
        except subprocess.TimeoutExpired:
            bench.kill()
    channel = json.loads((run / "channel.json").read_text(encoding="utf-8"))["ionos"]
    if any(channel.get("over_under", [])):
        valid, reason = False, f"bench dropped samples {channel['over_under']}"
    meta = {
        "modem": args.modem,
        "modem_version": args.version,
        "mode": args.mode,
        "path": args.path,
        "point_db": None if args.level else args.point,
        "pilot": args.pilot or args.level,
        "route": "audio",
        "valid": valid,
        "invalid_reason": reason,
        "window_s": args.window,
        "callsigns": {"a": args.call_a, "b": args.call_b},
    }
    (run / "meta.json").write_text(json.dumps(meta, indent=1) + "\n", encoding="utf-8")

    if args.level:
        trial = json.loads((run / "trial.json").read_text(encoding="utf-8"))
        sent = channel["a_to_b"] if trial["sender"] == "a" else channel["b_to_a"]
        # S:N is measured in 300-3300 Hz, so the noise is set from the mean in that band (§2.3)
        level = sent["open_benchmark"]["tx_band_mean_dbfs"]
        levels = json.loads(args.levels.read_text(encoding="utf-8")) if args.levels.exists() else {}
        levels[key] = level
        args.levels.write_text(json.dumps(levels, indent=1) + "\n", encoding="utf-8")
        print(f"{key}: clean-path level {level} dBFS")
    else:
        subprocess.run(
            [
                sys.executable,
                str(HERE / "views.py"),
                str(run),
                "--csv",
                str(args.runs / "results.csv"),
            ],
            env=env,
            check=False,
        )
    return 0 if valid else 2


if __name__ == "__main__":
    raise SystemExit(main())
