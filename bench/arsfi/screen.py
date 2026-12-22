# SPDX-License-Identifier: MIT OR Apache-2.0
"""ARSFI's Appendix A screen, run on Aether HF (the *Winlink HF Modem Acceptance Standard*,
3 December 2026; ``bench/arsfi/README.md``).

    python bench/arsfi/screen.py check                 # one clean transfer each way per profile
    python bench/arsfi/screen.py speed  [--jobs 2]     # A3's speed screen, 5 trials a cell
    python bench/arsfi/screen.py weak   [--jobs 2]     # A3's weak-signal screen
    python bench/arsfi/screen.py score                 # the tables, from every trial run

Each trial is a Winlink P2P session: Pat (``pat``, on ``$PATH`` or ``$AETHER_PAT``) at each
end on its station's VARA host port, two ``aetherd`` joined by the harness's channel server, and
each direction of the channel IONOS SIM's firmware (``ion_dsp::ionos``, through
``bench/arsfi/ionos-stream``) with its noise set from ``calibration.json``. The sender's Pat
holds one message with one incompressible attachment of the screen's size; the trial's time runs
from the sender's ``connect`` to the message whole in the receiver's mailbox, in seconds of the
channel's air, and the attachment's SHA-256 is checked against what was sent. Every trial is a
fresh pair of daemons, a fresh channel seed each way, and the sender alternates.

Results go to ``bench/arsfi/runs/<set>/<trial>/`` (git-ignored: audio) with a ``trial.json``
each, and ``score`` writes ``bench/arsfi/results.csv`` and prints A3's verdicts.
"""

from __future__ import annotations

import argparse
import concurrent.futures
import contextlib
import csv
import hashlib
import json
import os
import shutil
import subprocess
import sys
import threading
import time
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / "tools"))

import session_matrix as sm  # noqa: E402

DAEMON = Path(os.environ.get("AETHER_DAEMON", ROOT / "core" / "target" / "release" / "aetherd"))
PAT = os.environ.get("AETHER_PAT") or shutil.which("pat") or str(Path.home() / "go/bin/pat")
RUNS = Path(os.environ.get("AETHER_ARSFI_RUNS", HERE / "runs"))

CALLS = {"a": "W4ODA", "b": "KK4XYZ"}
TX_LEVEL = 0.25
OFDM_MS = (TX_LEVEL / 2**0.5) ** 2
"""The mean square of Aether's OFDM frames at the harness's drive: ``tx_level / √2`` RMS."""
TONE_DB = 5.5
"""Tone frames go 5.5 dB over the OFDM average (``preamble_tables.json`` ``gain_db``)."""

SPEED_TARGET = {
    "WGN": [44_000] * 3,
    "MPG": [23_650, 31_350, 41_250],
    "MPP": [24_200, 26_400, 37_400],
}
SPEED_SNRS = [20, 25, 30]
WEAK_TARGET = 1_500
MAX_SPEED = 4.0
"""Seconds of air a second at most: Pat's own waits run on the wall clock."""


def calibration() -> dict:
    return json.loads((HERE / "calibration.json").read_text(encoding="utf-8"))


def noise_power(mode: str, snr_db: float, reference: str) -> float:
    """A2: the noise's mean square in 300–3300 Hz for ``snr_db`` against the reference mode's
    mean square after the channel's own mean gain."""
    signal = OFDM_MS * (10 ** (TONE_DB / 10) if reference == "tone" else 1.0)
    gain = 10 ** (calibration()["gain"][mode]["gain_db"] / 10)
    return signal * gain / 10 ** (snr_db / 10)


def payload(size: int, seed: int) -> bytes:
    return sm.incompressible(size, seed)


def pat_config(home: Path, who: str, host_port: int) -> Path:
    cfg = {
        "mycall": CALLS[who],
        "secure_login_password": "",
        "locator": "EM73",
        "auto_download_size_limit": -1,
        "http_addr": "127.0.0.1:0",
        "listen": [],
        "version_reporting_disabled": True,
        "varahf": {
            "addr": f"127.0.0.1:{host_port}",
            "bandwidth": 2300,
            "rig": "",
            "ptt_ctrl": False,
        },
    }
    home.mkdir(parents=True, exist_ok=True)
    path = home / "config.json"
    path.write_text(json.dumps(cfg, indent=1), encoding="utf-8")
    return path


def pat_env(home: Path, call: str) -> dict:
    """Pat's own folders under the trial's, and its Winlink account check settled: before a
    connect Pat asks the Winlink system whether the callsign has an account, and, for the
    bench's made-up callsigns, would stop to ask whether to activate one. The check is skipped
    for 100 days after it last passed (``DoIfElapsed``), so its state file says it just did."""
    env = dict(os.environ)
    for var, sub in (
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_DATA_HOME", "data"),
        ("XDG_STATE_HOME", "state"),
        ("XDG_CACHE_HOME", "cache"),
    ):
        (home / sub).mkdir(parents=True, exist_ok=True)
        env[var] = str(home / sub)
    state = home / "state" / "pat"
    state.mkdir(parents=True, exist_ok=True)
    stamp = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    (state / f".account-confirmed_{call}.json").write_text(json.dumps(stamp), encoding="utf-8")
    return env


def spawn(cmd: list[str], env: dict, log: Path) -> subprocess.Popen:
    """A Pat process whose prompts are answered "continue" and whose output is kept to its
    first megabyte: a prompt that reads end of file asks again for ever."""
    proc = subprocess.Popen(
        cmd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT
    )
    assert proc.stdin is not None
    with contextlib.suppress(OSError):
        proc.stdin.write(b"c\n" * 8)
        proc.stdin.flush()

    def keep() -> None:
        kept = 0
        with log.open("wb") as f:
            for chunk in iter(lambda: proc.stdout.read1(65536), b""):  # type: ignore[union-attr]
                if kept < 1 << 20:
                    f.write(chunk[: (1 << 20) - kept])
                    f.flush()
                    kept += len(chunk)

    threading.Thread(target=keep, daemon=True).start()
    return proc


def pat(home: Path, *args: str, **kw) -> list[str]:
    return [
        PAT,
        "--config",
        str(home / "config.json"),
        "--mbox",
        str(home / "mbox"),
        "--log",
        str(home / "pat.log"),
        "--event-log",
        str(home / "events.log"),
        *args,
    ]


def read_b2f(path: Path) -> list[tuple[str, bytes]]:
    """A B2F message's attachments, as (name, bytes)."""
    raw = path.read_bytes()
    head, _, rest = raw.partition(b"\r\n\r\n")
    body_len = 0
    files: list[tuple[str, int]] = []
    for line in head.split(b"\r\n"):
        key, _, value = line.decode("latin-1").partition(":")
        if key.strip().lower() == "body":
            body_len = int(value.strip())
        elif key.strip().lower() == "file":
            n, _, name = value.strip().partition(" ")
            files.append((name, int(n)))
    at = body_len + 2
    out = []
    for name, n in files:
        out.append((name, rest[at : at + n]))
        at += n + 2
    return out


def compose(
    home: Path, *, sender: str, receiver: str, subject: str, attach: Path, env: dict[str, str]
) -> None:
    """Put the trial's message in the sender's outbox; one more try if Pat fails, with its
    words kept for the trial's record when it fails again."""
    cmd = pat(home, "compose", "-r", sender, "-s", subject, "-a", str(attach), receiver)
    for attempt in (1, 2):
        done = subprocess.run(
            cmd, input=b"Appendix A trial\n", capture_output=True, timeout=60, env=env, check=False
        )
        if done.returncode == 0:
            return
        if attempt == 2:
            said = (done.stderr or done.stdout).decode(errors="replace").strip()[-400:]
            raise RuntimeError(f"pat compose failed ({done.returncode}): {said}")
        time.sleep(2)


def trial(spec: tuple[str, str, float, int, float, int], out: Path) -> dict:
    """One trial: a fresh pair, a fresh seed, the sender by ``index``."""
    kind, mode, snr, size, limit_s, index = spec
    sender, receiver = ("a", "b") if index % 2 == 0 else ("b", "a")
    name_key = f"{kind}/{mode}/{snr}/{index}".encode()
    seed = int.from_bytes(hashlib.sha256(name_key).digest()[:3], "big")
    reference = "ofdm" if kind == "speed" else "tone"
    noise = noise_power(mode, snr, reference)
    name = f"{mode}-{snr:+.0f}-{index}"
    run_dir = out / name
    shutil.rmtree(run_dir, ignore_errors=True)
    run_dir.mkdir(parents=True)
    scenario = (
        f'name = "arsfi-{kind}-{name}"\nseed = {seed}\nbandwidth = 2300\nmax_speed = {MAX_SPEED}\n'
        f'\n[path]\nionos = "{mode}"\nnoise_power = {noise!r}\n'
        f'\n[stations.a]\ncallsign = "{CALLS["a"]}"\nhost = true\ntx_level = {TX_LEVEL}\n'
        f'\n[stations.b]\ncallsign = "{CALLS["b"]}"\nhost = true\ntx_level = {TX_LEVEL}\n'
    )
    (run_dir / "scenario.toml").write_text(scenario, encoding="utf-8")
    run = sm.Run(tomllib.loads(scenario), run_dir, run_dir / "channel.progress")
    data = payload(size, seed)
    digest = hashlib.sha256(data).hexdigest()
    result: dict = {
        "set": kind,
        "profile": mode,
        "snr_db": snr,
        "index": index,
        "direction": f"{sender}_to_{receiver}",
        "size": size,
        "seed": seed,
        "sha256": digest,
        "limit_s": limit_s,
        "reference": reference,
        "noise_power": noise,
        "delivered": False,
        "verified": False,
        "elapsed_s": None,
    }
    procs: list[subprocess.Popen] = []
    try:
        sm.start(run, DAEMON, DAEMON)
        homes = {w: run_dir / f"pat-{w}" for w in "ab"}
        for w, st in run.stations.items():
            pat_config(homes[w], w, st.host_port)
        attach = run_dir / "payload.bin"
        attach.write_bytes(data)
        envs = {w: pat_env(homes[w], CALLS[w]) for w in "ab"}
        compose(
            homes[sender],
            sender=CALLS[sender],
            receiver=CALLS[receiver],
            subject=f"ARSFI {name}",
            attach=attach,
            env=envs[sender],
        )
        listener = spawn(
            pat(homes[receiver], "--listen", "varahf", "http", "--addr", "127.0.0.1:0"),
            envs[receiver],
            run_dir / f"pat-{receiver}.out",
        )
        procs.append(listener)
        run.wait("listener", lambda: False, 5, note=False)
        inbox = homes[receiver] / "mbox" / CALLS[receiver] / "in"
        began = run.air_s()
        caller = spawn(
            pat(homes[sender], "connect", f"varahf:///{CALLS[receiver]}?bw=2300"),
            envs[sender],
            run_dir / f"pat-{sender}.out",
        )
        procs.append(caller)
        got = run.wait("delivery", lambda: any(inbox.glob("*.b2f")), limit_s)
        if got:
            result["elapsed_s"] = round(run.air_s() - began, 1)
            msg = next(inbox.glob("*.b2f"))
            # the file can be read before the last write lands: give it a moment
            for _ in range(20):
                files = read_b2f(msg)
                if files and hashlib.sha256(files[0][1]).hexdigest() == digest:
                    break
                time.sleep(0.25)
            result["delivered"] = True
            result["verified"] = bool(files) and hashlib.sha256(files[0][1]).hexdigest() == digest
        # the session's end, for the record
        run.wait("end", lambda: caller.poll() is not None, 120, note=False)
    except Exception as error:
        result["fault"] = f"{type(error).__name__}: {error}"
    finally:
        for p in procs:
            if p.poll() is None:
                p.terminate()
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
        for p in procs:
            with contextlib.suppress(subprocess.TimeoutExpired):
                p.wait(timeout=10)
    with contextlib.suppress(OSError, ValueError):
        report = json.loads((run_dir / "channel.json").read_text(encoding="utf-8"))
        result["measured"] = report.get("ionos", {})
        result["rf_overlaps"] = len(report.get("rf_overlaps", []))
    if result["elapsed_s"]:
        result["bytes_per_min"] = round(size / result["elapsed_s"] * 60)
    result["notes"] = run.notes + run.faults
    (run_dir / "trial.json").write_text(json.dumps(result, indent=1), encoding="utf-8")
    # the audio is the bulk: keep it only for a trial that failed
    if result["verified"]:
        for wav in run_dir.glob("*/recordings/*.wav"):
            wav.unlink()
    return result


def plan(kind: str) -> list[tuple]:
    if kind == "check":
        return [("check", m, 30, 20_000, 600, i) for m in ("WGN", "MPG", "MPP") for i in (0, 1)]
    if kind == "speed":
        return [
            ("speed", m, s, 120_000, 600, i)
            for i in range(5)
            for m in ("WGN", "MPG", "MPP")
            for s in SPEED_SNRS
        ]
    if kind == "weak":
        return [("weak", m, 0, 32_000, 2_400, i) for i in range(5) for m in ("MPG", "MPP", "WGN")]
    raise SystemExit(f"unknown set {kind}")


def summary_line(r: dict) -> str:
    m = r.get("measured", {})
    snrs = " ".join(f"{k} {v.get('snr_db')}" for k, v in sorted(m.items()))
    rate = r.get("bytes_per_min", "-")
    ok = "ok" if r["verified"] else ("bad hash" if r["delivered"] else "lost")
    return (
        f"{r['set']} {r['profile']} {r['snr_db']:+.0f} #{r['index']} {r['direction']}: "
        f"{ok} {r['elapsed_s']} s {rate} B/min | measured {snrs}"
    )


def link_account(trial_dir: Path, direction: str) -> dict:
    """What the receiving daemon's recording says of the link: the bytes it handed its Pat
    (the message, B2F's own lines included) and its frames. A trial that ran out of time keeps
    this, so its rate can still be read."""
    receiver = "b" if direction == "a_to_b" else "a"
    account: dict = {}
    for sidecar in sorted((trial_dir / receiver / "recordings").glob("*.json")):
        counters = json.loads(sidecar.read_text(encoding="utf-8")).get("counters", {})
        for key in ("bytes_delivered", "frames_received", "frames_failed", "transmissions"):
            account[key] = account.get(key, 0) + counters.get(key, 0)
    return account


def aggregate(cell: list[dict]) -> int:
    """Section 3's goodput: verified attachment bytes over all the cell's minutes.

    A failed attempt counts no bytes and the whole deadline.
    """
    minutes = sum((r["elapsed_s"] if r["verified"] else r["limit_s"]) / 60 for r in cell)
    sent = sum(r["size"] for r in cell if r["verified"])
    return round(sent / minutes) if minutes else 0


def score() -> int:
    rows = []
    for path in sorted(RUNS.glob("*/*/trial.json")):
        r = json.loads(path.read_text())
        account = link_account(path.parent, r["direction"])
        r.update(account)
        minutes = (r["elapsed_s"] if r.get("verified") else r["limit_s"]) / 60
        r["link_bytes_per_min"] = round(account.get("bytes_delivered", 0) / minutes)
        rows.append(r)
    fields = [
        "set",
        "profile",
        "snr_db",
        "index",
        "direction",
        "size",
        "seed",
        "sha256",
        "elapsed_s",
        "bytes_per_min",
        "delivered",
        "verified",
        "snr_a_to_b",
        "snr_b_to_a",
        "rf_overlaps",
        "bytes_delivered",
        "link_bytes_per_min",
        "frames_received",
        "frames_failed",
    ]
    with (HERE / "results.csv").open("w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=fields, extrasaction="ignore")
        w.writeheader()
        for r in rows:
            m = r.get("measured", {})
            r["snr_a_to_b"] = m.get("a_to_b", {}).get("snr_db")
            r["snr_b_to_a"] = m.get("b_to_a", {}).get("snr_db")
            w.writerow(r)
    speed = [r for r in rows if r["set"] == "speed"]
    if speed:
        print("Speed screen (120,000 B in 10 min; B/min, median of verified trials)")
        for mode in ("WGN", "MPG", "MPP"):
            met = 0
            for snr, target in zip(SPEED_SNRS, SPEED_TARGET[mode], strict=True):
                cell = [r for r in speed if r["profile"] == mode and r["snr_db"] == snr]
                ok = [r for r in cell if r["verified"]]
                rates = sorted(r["bytes_per_min"] for r in ok)
                agg = aggregate(cell)
                passes = len(ok) == 5 and len(cell) == 5 and agg >= target
                met += passes
                med = rates[len(rates) // 2] if rates else 0
                moved = sorted(r["link_bytes_per_min"] for r in cell)
                print(f"    link delivered (B2F included), B/min: {moved}")
                print(
                    f"  {mode} +{snr}: {len(ok)}/{len(cell)} verified, median {med}, "
                    f"aggregate {agg}, target {target} ({agg / target:.0%}) "
                    f"{'PASS' if passes else 'miss'}"
                )
            print(f"  {mode}: {met} of 3 points {'PASS' if met >= 2 else 'FAIL'}")
    weak = [r for r in rows if r["set"] == "weak"]
    if weak:
        print("Weak-signal screen (32,000 B in 40 min at 0 dB)")
        for mode in ("MPG", "MPP", "WGN"):
            cell = [r for r in weak if r["profile"] == mode]
            ok = [r for r in cell if r["verified"]]
            rates = sorted(r["bytes_per_min"] for r in ok)
            agg = aggregate(cell)
            passes = len(ok) >= 4 and agg >= WEAK_TARGET
            verdict = "record only" if mode == "WGN" else ("PASS" if passes else "FAIL")
            print(
                f"  {mode} 0 dB: {len(ok)}/{len(cell)} delivered, aggregate {agg} B/min "
                f"(target {WEAK_TARGET}), rates {rates} {verdict}"
            )
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("set", choices=["check", "speed", "weak", "score"])
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--only", help="profile, e.g. MPG")
    ap.add_argument("--limit", type=int, help="run at most this many trials")
    args = ap.parse_args()
    if args.set == "score":
        return score()
    out = RUNS / args.set
    out.mkdir(parents=True, exist_ok=True)
    trials = [t for t in plan(args.set) if not args.only or t[1] == args.only]
    trials = [t for t in trials if not (out / f"{t[1]}-{t[2]:+.0f}-{t[5]}" / "trial.json").exists()]
    trials = trials[: args.limit] if args.limit else trials
    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        for r in pool.map(lambda t: trial(t, out), trials):
            print(summary_line(r), flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
