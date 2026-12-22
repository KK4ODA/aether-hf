"""One Winlink Express trial of ARSFI's Appendix A screen: two `aetherd` over the IONOS channel
(WGN at +30 dB unless another point is named, against the OFDM frames), held to the wall clock,
until ``NAME/stop`` appears or an hour passes. Winlink Express is driven by hand
(``WINLINK-EXPRESS.md``).

    python -m uv run python bench/arsfi/wle/drive.py NAME [WGN|MPG|MPP [20|25|30]]

The run goes to ``bench/arsfi/runs/wle/NAME`` (or under ``$AETHER_ARSFI_RUNS``), with
``ports.json`` once the daemons answer. Winlink Express takes a TNC port of 32000 at most, so the
daemons sit on fixed ports: KK4ODA (a) on 8350, WD5EMA (b) on 8370, control 8550 and 8551.
"""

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
LIFE_S = 60 * 60

name = sys.argv[1]
mode = sys.argv[2] if len(sys.argv) > 2 else "WGN"
snr = int(sys.argv[3]) if len(sys.argv) > 3 else 30
if mode not in screen.SPEED_TARGET or snr not in screen.SPEED_SNRS:
    sys.exit(f"no such point: {mode} {snr}")
run_dir = RUNS / name
run_dir.mkdir(parents=True, exist_ok=True)
seed = int.from_bytes(hashlib.sha256(f"wle/{mode}/{snr}/{name}".encode()).digest()[:3], "big")
noise = screen.noise_power(mode, snr, "ofdm")
scenario = (
    f'name = "arsfi-wle-{name}"\nseed = {seed}\nbandwidth = 2300\nrealtime = true\n'
    f'\n[path]\nionos = "{mode}"\nnoise_power = {noise!r}\n'
    f'\n[stations.a]\ncallsign = "KK4ODA"\nhost = true\ntx_level = {screen.TX_LEVEL}\n'
    f'\n[stations.b]\ncallsign = "WD5EMA"\nhost = true\ntx_level = {screen.TX_LEVEL}\n'
)
(run_dir / "scenario.toml").write_text(scenario, encoding="utf-8")
run = sm.Run(tomllib.loads(scenario), run_dir, run_dir / "channel.progress")
sm.reserve_ports = lambda n: [8550, 8350, 8551, 8370][: 2 * n]
try:
    sm.start(run, DAEMON, DAEMON)
    ports = {w: {"control": st.control, "host": st.host_port} for w, st in run.stations.items()}
    (run_dir / "ports.json").write_text(json.dumps(ports, indent=1), encoding="utf-8")
    began = time.monotonic()
    while not (run_dir / "stop").exists() and time.monotonic() - began < LIFE_S:
        time.sleep(0.2)
    status = {}
    for w, st in run.stations.items():
        with contextlib.suppress(Exception):
            status[w] = st.status()
    (run_dir / "status_end.json").write_text(json.dumps(status, indent=1), encoding="utf-8")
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
