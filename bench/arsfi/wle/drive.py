"""The modem side of one Winlink Express trial of ARSFI's Appendix A screen: two `aetherd` over
the IONOS channel, held to the wall clock, until ``RUN/stop`` appears or ``--life-s`` passes.
Winlink Express itself is driven by ``batch.py`` (unattended) or by hand (``WINLINK-EXPRESS.md``).
A file ``outage`` written in the run's folder, holding a number of seconds, cuts the channel both
ways for that long (ARSFI Section 4's interruption); each cut is logged in ``outages.log``.

    python -m uv run python bench/arsfi/wle/drive.py NAME [WGN|MPG|MPP [0|20|25|30]]
        [--seed N] [--life-s S] [--ports A_CONTROL,A_HOST,B_CONTROL,B_HOST] [--runs DIR]

The run goes to ``bench/arsfi/runs/wle/NAME`` (or under ``$AETHER_ARSFI_RUNS``, or ``--runs``),
with ``ports.json`` once the daemons answer. Winlink Express takes a TNC port of 32000 at most,
so the daemons sit on fixed ports: by default KK4ODA (a) on 8350, WD5EMA (b) on 8370, control
8550 and 8551; a second pair of copies would take other ports here and in their ini files.

Appendix A2 calibrates before scoring: at each receive input, the mean square of the
modem's active transmit audio with the noise off and the fading averaged, then the noise held
fixed for the trial. Measured that way (``bench/arsfi/weak/RESULTS.md``, six seeds of a clean
400 kB transfer on MPG and MPP), both directions read within 0.5 dB of Aether's OFDM frames, so
each direction's noise is set against them. The S:N a trial's channel report gives is its own
mix of OFDM and the 5.5 dB louder tone frames under that fixed noise, not A2's calibration.
"""

import argparse
import contextlib
import hashlib
import json
import os
import subprocess
import sys
import time
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(HERE.parent))
import screen  # noqa: E402

import session_matrix as sm  # noqa: E402

RUNS = Path(os.environ.get("AETHER_ARSFI_RUNS", HERE.parent / "runs")) / "wle"
DAEMON = Path(os.environ.get("AETHER_DAEMON", ROOT / "core" / "target" / "release" / "aetherd"))
SNRS = [0, *screen.SPEED_SNRS]


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("name")
    ap.add_argument("mode", nargs="?", default="WGN", choices=sorted(screen.SPEED_TARGET))
    ap.add_argument("snr", nargs="?", type=int, default=30, choices=SNRS)
    ap.add_argument("--seed", type=int, help="the channel's seed (default: from the name)")
    ap.add_argument("--life-s", type=float, default=3600, help="stop after this long at most")
    ap.add_argument("--ports", default="8550,8350,8551,8370")
    ap.add_argument("--calls", default="KK4ODA,WD5EMA")
    ap.add_argument("--runs", type=Path, default=RUNS)
    args = ap.parse_args()
    ports = [int(p) for p in args.ports.split(",")]
    calls = args.calls.split(",")
    if len(ports) != 4 or len(calls) != 2:
        sys.exit("--ports takes four numbers and --calls two callsigns")
    mode, snr = args.mode, args.snr
    run_dir = args.runs / args.name
    run_dir.mkdir(parents=True, exist_ok=True)
    key = f"wle/{mode}/{snr}/{args.name}".encode()
    seed = (
        args.seed
        if args.seed is not None
        else int.from_bytes(hashlib.sha256(key).digest()[:3], "big")
    )
    noise = screen.noise_power(mode, snr, "ofdm")
    back = screen.noise_power(mode, snr, "ofdm")
    scenario = (
        f'name = "arsfi-wle-{args.name}"\nseed = {seed}\nbandwidth = 2300\nrealtime = true\n'
        f'\n[path]\nionos = "{mode}"\nnoise_power = {noise!r}\n'
        f"\n[path.b_to_a]\nnoise_power = {back!r}\n"
        f'\n[stations.a]\ncallsign = "{calls[0]}"\nhost = true\ntx_level = {screen.TX_LEVEL}\n'
        f'\n[stations.b]\ncallsign = "{calls[1]}"\nhost = true\ntx_level = {screen.TX_LEVEL}\n'
    )
    (run_dir / "scenario.toml").write_text(scenario, encoding="utf-8")
    run = sm.Run(tomllib.loads(scenario), run_dir, run_dir / "channel.progress")
    sm.reserve_ports = lambda n: ports[: 2 * n]
    try:
        sm.start(run, DAEMON, DAEMON)
        found = {w: {"control": st.control, "host": st.host_port} for w, st in run.stations.items()}
        (run_dir / "ports.json").write_text(json.dumps(found, indent=1), encoding="utf-8")
        began = time.monotonic()
        outages = 0
        while not (run_dir / "stop").exists() and time.monotonic() - began < args.life_s:
            # Section 4's interruptions: a file ``outage`` holding seconds cuts the path both
            # ways for that long (the channel server's ``outage S``); it is consumed when read
            cut = run_dir / "outage"
            if cut.exists():
                with contextlib.suppress(OSError, ValueError):
                    seconds = float(cut.read_text(encoding="utf-8").strip())
                    cut.unlink()
                    outages += 1
                    run.command(f"outage {seconds:g}")
                    stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
                    with (run_dir / "outages.log").open("a", encoding="utf-8") as f:
                        f.write(f"{stamp} outage {seconds:g} s (number {outages})\n")
            time.sleep(0.2)
        status, diagnostics = {}, {}
        for w, st in run.stations.items():
            with contextlib.suppress(Exception):
                status[w] = st.status()
            # A2's buffer underruns and lost capture, as each daemon counted them
            with contextlib.suppress(Exception):
                diagnostics[w] = sm.call(st.control, "diagnostics")["result"].get("audio", {})
        (run_dir / "status_end.json").write_text(json.dumps(status, indent=1), encoding="utf-8")
        (run_dir / "audio_end.json").write_text(json.dumps(diagnostics, indent=1), encoding="utf-8")
    finally:
        for st in run.stations.values():
            st.process.terminate()
        if run.channel:
            try:
                run.channel.wait(timeout=60)
            except subprocess.TimeoutExpired:
                run.channel.kill()
        for st in run.stations.values():
            with contextlib.suppress(subprocess.TimeoutExpired):
                st.process.wait(timeout=30)
    print("done", run.notes + run.faults)


if __name__ == "__main__":
    main()
