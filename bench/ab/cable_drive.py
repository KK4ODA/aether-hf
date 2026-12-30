"""The modem side of one Winlink Express trial over the virtual cables (``ARSFI-COMPARISON.md``):
ARSFI's IONOS channel between the cables (``ionos_cable.py``) and two copies of one modem, VARA
HF, Aether or ARDOP Burst (whose TNC Winlink Express starts itself), until ``RUN/stop`` appears
or ``--life-s`` passes. ``bench/arsfi/wle/batch.py --modem cable-vara|cable-aether|cable-ardop``
starts it, as it starts ``drive.py`` for the harness.

    python -m uv run python bench/ab/cable_drive.py NAME WGN|MPG|MPP SNR --modem vara|aether|ardop
        [--snr none] [--seed N] [--life-s S] [--levels FILE] [--runs DIR] [--daemon PATH]

The run goes to ``RUNS/NAME``: ``channel.json`` holds what each receiver met as Appendix A2
measures it (the shape ``batch.py`` reads, ``{"ionos": {"a_to_b": ..., "b_to_a": ...}}``),
``ports.json`` appears once both modems listen, and an Aether station's log is ``a/aetherd.out``
or ``b/aetherd.out``. The noise is set from the modem's own level (``--levels``, a JSON of
``{"vara": {"a": dBFS, "b": dBFS}, "aether": {...}}`` measured with ``--snr none`` on WGN):
the method's rule, each modem measured once before its counted trials. ``--snr none`` runs the
channel with no noise, which is how that level is measured.
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import json
import os
import socket
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
BENCH = Path(os.environ.get("AETHER_AB_BENCH", r"C:\Dev\AetherBench\vara-ab"))
DAEMON = Path(os.environ.get("AETHER_DAEMON", ROOT / "core" / "target" / "release" / "aetherd"))
NO_WINDOW = getattr(subprocess, "CREATE_NO_WINDOW", 0)

CABLES = {
    "a_tx": "CABLE-A Output",
    "b_rx": "CABLE-B Input",
    "b_tx": "CABLE-C Output",
    "a_rx": "CABLE-D Input",
}
"""Station A plays into cable A and hears cable D; station B plays into cable C and hears cable
B. Every modem's copies are set to these, so only the modem changes between trials."""

HOST_PORTS = {"a": 8400, "b": 8420}
"""The TNC ports the Winlink Express copies call, the same for VARA and Aether."""
ARDOP_PORTS = {"a": 8530, "b": 8540}
"""The ARDOP TNC ports of the beta copies (``wle-a-beta``, ``wle-b-beta``). Winlink Express starts
each copy's own ARDOP_Win when its session opens, so for ARDOP this script starts no modem."""


def listening(port: int) -> bool:
    with contextlib.suppress(OSError), socket.create_connection(("127.0.0.1", port), 0.5):
        return True
    return False


def start_modems(modem: str, run_dir: Path, daemon: Path) -> list[subprocess.Popen]:
    procs = []
    if modem == "ardop":
        return procs
    for who in ("a", "b"):
        if modem == "vara":
            folder = BENCH / f"vara-{who}"
            procs.append(subprocess.Popen([str(folder / "VARA.exe")], cwd=folder))
        else:
            out = run_dir / who
            out.mkdir(parents=True, exist_ok=True)
            log = (out / "aetherd.out").open("w", encoding="utf-8")
            config = BENCH / "aether" / f"aether-{who}.toml"
            procs.append(
                subprocess.Popen(
                    [str(daemon), "--config", str(config)],
                    cwd=config.parent,
                    stdout=log,
                    stderr=subprocess.STDOUT,
                    stdin=subprocess.DEVNULL,
                    creationflags=NO_WINDOW,
                )
            )
    return procs


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("name")
    ap.add_argument("mode", choices=("WGN", "MPG", "MPM", "MPP"))
    ap.add_argument("snr", help="dB, or 'none' for no noise (the level measurement)")
    ap.add_argument("--modem", choices=("vara", "aether", "ardop"), required=True)
    ap.add_argument("--seed", type=int)
    ap.add_argument("--return-seed", type=int, help="B to A's seed (the open benchmark's 1000k+2)")
    ap.add_argument("--life-s", type=float, default=3600)
    ap.add_argument(
        "--levels",
        type=Path,
        default=Path(os.environ.get("AETHER_AB_LEVELS", BENCH / "levels.json")),
        help="the modems' levels (AETHER_AB_LEVELS: a point's calibration, for ARDOP)",
    )
    ap.add_argument("--runs", type=Path, default=BENCH / "runs")
    ap.add_argument("--daemon", type=Path, default=DAEMON)
    args = ap.parse_args()
    run_dir = args.runs / args.name
    run_dir.mkdir(parents=True, exist_ok=True)
    for stale in ("ports.json", "stop", "channel.json"):
        (run_dir / stale).unlink(missing_ok=True)
    seed = args.seed
    if seed is None:
        key = f"cable/{args.modem}/{args.mode}/{args.snr}/{args.name}".encode()
        seed = int.from_bytes(hashlib.sha256(key).digest()[:3], "big")

    channel_args = ["--profile", args.mode, "--seed", str(seed)]
    if args.return_seed is not None:
        channel_args += ["--return-seed", str(args.return_seed)]
    if args.snr != "none":
        levels = json.loads(args.levels.read_text(encoding="utf-8"))[args.modem]
        # one noise for both directions, set from the louder station's level would favour
        # neither; the two stations of one modem run the same drive, so their mean is used
        level = (float(levels["a"]) + float(levels["b"])) / 2.0
        if os.environ.get("AETHER_AB_LEVEL_DBFS"):
            level = float(os.environ["AETHER_AB_LEVEL_DBFS"])  # the open benchmark's own level
        channel_args += ["--snr", args.snr, "--signal-dbfs", f"{level:.2f}"]
    channel_args += ["--duration", "0", "--report", str(run_dir / "ionos.json")]
    channel_args += ["--stop-file", str(run_dir / "stop")]
    for k, v in CABLES.items():
        channel_args += [f"--{k.replace('_', '-')}", v]
    env = dict(os.environ, PYTHONIOENCODING="utf-8")
    with (run_dir / "channel.out").open("w", encoding="utf-8") as log:
        channel = subprocess.Popen(
            [sys.executable, str(HERE / "ionos_cable.py"), *channel_args],
            stdout=log,
            stderr=subprocess.STDOUT,
            stdin=subprocess.DEVNULL,
            env=env,
            creationflags=NO_WINDOW,
        )
    modems = start_modems(args.modem, run_dir, args.daemon)
    began = time.monotonic()
    try:
        while args.modem != "ardop" and not all(listening(p) for p in HOST_PORTS.values()):
            if time.monotonic() - began > 90 or channel.poll() is not None:
                print("the modems or the channel did not come up", flush=True)
                return 1
            time.sleep(0.5)
        ports = ARDOP_PORTS if args.modem == "ardop" else HOST_PORTS
        found = {w: {"host": p} for w, p in ports.items()}
        (run_dir / "ports.json").write_text(json.dumps(found, indent=1), encoding="utf-8")
        while not (run_dir / "stop").exists() and time.monotonic() - began < args.life_s:
            time.sleep(0.2)
    finally:
        if args.modem == "aether":
            for port in (8615, 8616):
                with contextlib.suppress(Exception):
                    subprocess.run(
                        [
                            "curl",
                            "-s",
                            "-X",
                            "POST",
                            f"http://127.0.0.1:{port}/v1/shutdown",
                            "-H",
                            "Content-Type: application/json",
                            "-d",
                            "{}",
                        ],
                        timeout=10,
                        check=False,
                        capture_output=True,
                    )
        for p in modems:
            if args.modem == "vara":
                p.terminate()
            try:
                p.wait(timeout=30)
            except subprocess.TimeoutExpired:
                p.kill()
        # the channel ends, and writes its report, on the stop file
        (run_dir / "stop").touch()
        try:
            channel.wait(timeout=30)
        except subprocess.TimeoutExpired:
            channel.kill()
        report = run_dir / "ionos.json"
        if report.exists():
            measured = json.loads(report.read_text(encoding="utf-8"))
            (run_dir / "channel.json").write_text(
                json.dumps({"ionos": measured, "seed": seed}, indent=1), encoding="utf-8"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
