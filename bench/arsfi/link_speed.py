# SPDX-License-Identifier: MIT OR Apache-2.0
"""ARSFI's speed points on the modem alone: no mail program, only the link.

    python bench/arsfi/link_speed.py --out runs/arsfi-link [--daemon PATH] [--seeds 3] [--jobs 2]
                                     [--only MPG]

Each of A3's nine points (WGN, MPG and MPP at +20, +25 and +30 dB) is one scenario of the harness
(``tools/session_matrix.py``) on this folder's IONOS channel, its noise set from
``calibration.json`` as ``screen.py`` sets it: a call, 120,000 incompressible bytes given to the
control API, a disconnect. The time runs from the call to the last byte delivered, in seconds of
the channel's air. It is the quick reading of a build's speed; the screen of record is Winlink
Express's (``WINLINK-EXPRESS.md``), whose exchange adds a few seconds.
"""

from __future__ import annotations

import argparse
import csv
import re
import statistics
import subprocess
import sys
from pathlib import Path

from screen import CALLS, ROOT, SPEED_SNRS, SPEED_TARGET, TX_LEVEL, noise_power

SIZE = 120_000
LIMIT_S = 600


def scenario(mode: str, snr: int, seed: int) -> str:
    return (
        f'name = "arsfi-link-{mode}-{snr}"\nseed = {seed}\nbandwidth = 2300\n'
        f"seconds = {LIMIT_S + 120}\ntransfer_s = {LIMIT_S}\n"
        f'\n[path]\nionos = "{mode}"\nnoise_power = {noise_power(mode, snr, "ofdm")!r}\n'
        f'\n[stations.a]\ncallsign = "{CALLS["a"]}"\ntx_level = {TX_LEVEL}\n'
        f'\n[stations.b]\ncallsign = "{CALLS["b"]}"\ntx_level = {TX_LEVEL}\n'
        f'\n[script]\nsteps = ["connect", "message {SIZE}", "disconnect"]\n'
        "\n[expect]\nconnected = true\ndelivered = true\nclean_end = true\nidle = true\n"
    )


def minutes(transfers: str) -> float | None:
    """From the call to the last byte, or ``None`` when it was not delivered."""
    call = re.search(r"call a ([\d.]+) s", transfers)
    sent = re.search(rf"message {SIZE} B ([\d.]+) s", transfers)
    return (float(call[1]) + float(sent[1])) / 60 if call and sent else None


def main() -> int:
    ap = argparse.ArgumentParser(description=(__doc__ or "").splitlines()[0])
    ap.add_argument("--out", type=Path, required=True)
    ap.add_argument("--daemon", type=Path, default=ROOT / "core/target/release/aetherd")
    ap.add_argument("--seeds", type=int, default=3)
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--only", choices=sorted(SPEED_TARGET))
    args = ap.parse_args()
    files = args.out / "scenarios"
    files.mkdir(parents=True, exist_ok=True)
    points = [
        (mode, snr, target)
        for mode, targets in SPEED_TARGET.items()
        for snr, target in zip(SPEED_SNRS, targets, strict=True)
        if args.only in (None, mode)
    ]
    paths = []
    for i, (mode, snr, _) in enumerate(points):
        path = files / f"arsfi-link-{mode}-{snr}.toml"
        path.write_text(scenario(mode, snr, 300 + i), encoding="utf-8")
        paths.append(str(path))
    results = args.out / "results.csv"
    results.unlink(missing_ok=True)
    subprocess.run(
        [sys.executable, str(ROOT / "tools/session_matrix.py"), *paths,
         "--daemon", str(args.daemon), "--seeds", str(args.seeds), "--jobs", str(args.jobs),
         "--drop-passing-audio", "--out", str(args.out), "--csv", str(results)],
        check=False,
    )  # fmt: skip
    with results.open(encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    for mode, snr, target in points:
        name = f"arsfi-link-{mode}-{snr}"
        mine = [r for r in rows if r["scenario"] == name or r["scenario"].startswith(f"{name}-s")]
        times = [minutes(r["transfers"]) for r in mine]
        # Section 3's goodput: the delivered bytes over every trial's minutes, a failed one's
        # deadline included
        spent = sum(t if t is not None else LIMIT_S / 60 for t in times)
        got = SIZE * sum(t is not None for t in times)
        each = " ".join("lost" if t is None else f"{SIZE / t:,.0f}" for t in times)
        goodput = got / spent if spent else 0.0
        verdict = "meets" if goodput >= target and None not in times else "misses"
        middle = statistics.median(t if t is not None else LIMIT_S / 60 for t in times or [0.0])
        print(
            f"{mode} +{snr}: {goodput:,.0f} B/min against {target:,} ({verdict}); "
            f"median {60 * middle:.0f} s; each {each}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
