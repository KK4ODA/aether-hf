# SPDX-License-Identifier: MIT OR Apache-2.0
"""ARSFI's weak path on the modem alone: no mail program, only the link.

    python bench/arsfi/link_weak.py --out runs/arsfi-weak [--daemon PATH] [--seeds 4] [--jobs 2]
                                    [--only MPG] [--max-key-s 30] [--reference ofdm]
                                    [--back ofdm] [--snr -1.5] [--pin 9]

Path B of ARSFI's standard: 32,000 incompressible bytes at 0 dB on MPG and MPP, delivered within
40 minutes, the cell's goodput 1,500 B/min or more. Each profile is one scenario of the harness
(``tools/session_matrix.py``) on this folder's IONOS channel: a call, the bytes given to the
control API, a disconnect. The noise is set against the tone frames unless ``--reference`` says
otherwise; ``--back`` sets the answers' direction on its own, as Appendix A2 calibrates each
direction (``--reference ofdm --back ofdm`` is the weak point as ARSFI calibrates it: a clean
transfer with the noise off reads within 0.5 dB of the OFDM frames both ways).
``--pin`` holds both stations' data at one rung, an oracle for the rate controller. The time
runs from the call to the last byte delivered, in seconds of the channel's air.
``--max-key-s`` sets both stations' key-time watchdog, which bounds a transmission.
"""

from __future__ import annotations

import argparse
import csv
import re
import statistics
import subprocess
import sys
from pathlib import Path

from screen import CALLS, ROOT, TX_LEVEL, WEAK_TARGET, noise_power

SIZE = 32_000
LIMIT_S = 2_400
PROFILES = ("MPG", "MPP", "WGN")


def scenario(
    mode: str,
    seed: int,
    *,
    max_key_s: float | None = None,
    reference: str = "tone",
    snr_db: float = 0.0,
    back: str | None = None,
) -> str:
    """One profile's scenario: the noise set at ``snr_db`` against the ``reference`` frames, and
    the answers' direction against ``back`` when given (A2 calibrates each direction)."""
    key = "" if max_key_s is None else f"max_key_s = {max_key_s!r}\n"
    return (
        f'name = "arsfi-weak-{mode}"\nseed = {seed}\nbandwidth = 2300\n'
        f"seconds = {LIMIT_S + 120}\ntransfer_s = {LIMIT_S}\n"
        f'\n[path]\nionos = "{mode}"\nnoise_power = {noise_power(mode, snr_db, reference)!r}\n'
        + (
            ""
            if back is None
            else f"\n[path.b_to_a]\nnoise_power = {noise_power(mode, snr_db, back)!r}\n"
        )
        + f'\n[stations.a]\ncallsign = "{CALLS["a"]}"\ntx_level = {TX_LEVEL}\n{key}'
        f'\n[stations.b]\ncallsign = "{CALLS["b"]}"\ntx_level = {TX_LEVEL}\n{key}'
        f'\n[script]\nsteps = ["connect", "message {SIZE}", "disconnect"]\n'
        "\n[expect]\nconnected = true\ndelivered = true\n"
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
    ap.add_argument("--seeds", type=int, default=4)
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--only", choices=PROFILES, action="append")
    ap.add_argument("--max-key-s", type=float)
    ap.add_argument("--reference", choices=("tone", "ofdm"), default="tone")
    ap.add_argument("--snr", type=float, default=0.0)
    ap.add_argument("--pin", type=int)
    ap.add_argument("--back", choices=("tone", "ofdm"))
    ap.add_argument("--variant", help="only these draws, comma-separated (seed + 1000 k)")
    args = ap.parse_args()
    profiles = args.only or ["MPG", "MPP"]
    files = args.out / "scenarios"
    files.mkdir(parents=True, exist_ok=True)
    paths = []
    for mode in profiles:
        path = files / f"arsfi-weak-{mode}.toml"
        path.write_text(
            scenario(
                mode,
                400 + PROFILES.index(mode),
                max_key_s=args.max_key_s,
                reference=args.reference,
                snr_db=args.snr,
                back=args.back,
            ),
            "utf-8",
        )
        paths.append(str(path))
    results = args.out / "results.csv"
    results.unlink(missing_ok=True)
    subprocess.run(
        [sys.executable, str(ROOT / "tools/session_matrix.py"), *paths,
         "--daemon", str(args.daemon), "--seeds", str(args.seeds), "--jobs", str(args.jobs),
         "--drop-passing-audio", "--out", str(args.out), "--csv", str(results)]
        + (["--pin", str(args.pin)] if args.pin is not None else [])
        + (["--variant", args.variant] if args.variant else []),
        check=False,
    )  # fmt: skip
    with results.open(encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    for mode in profiles:
        name = f"arsfi-weak-{mode}"
        mine = [r for r in rows if r["scenario"] == name or r["scenario"].startswith(f"{name}-s")]
        times = [minutes(r["transfers"]) for r in mine]
        # Section 3's goodput: the delivered bytes over every trial's minutes, a failed one's
        # deadline included
        spent = sum(t if t is not None else LIMIT_S / 60 for t in times)
        got = SIZE * sum(t is not None for t in times)
        each = " ".join("lost" if t is None else f"{SIZE / t:,.0f}" for t in times)
        goodput = got / spent if spent else 0.0
        delivered = sum(t is not None for t in times)
        verdict = "meets" if goodput >= WEAK_TARGET and delivered >= 0.9 * len(times) else "misses"
        middle = statistics.median(t if t is not None else LIMIT_S / 60 for t in times or [0.0])
        print(
            f"{mode} 0 dB: {goodput:,.0f} B/min against {WEAK_TARGET:,} ({verdict}); "
            f"{delivered} of {len(times)} delivered; median {60 * middle:.0f} s; each {each}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
