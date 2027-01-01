# SPDX-License-Identifier: MIT OR Apache-2.0
"""The open benchmark's trial on the lockstep harness, for two builds of Aether
(``docs/spec/modem-benchmark.md`` §4.7, §5.1; ``docs/research/weak-signal/02-overhead.md`` §15).

    python bench/open/lockstep.py level --arm C --daemon PATH --out DIR [--layout d12,reply]
    python bench/open/lockstep.py point --arm C --daemon PATH --out DIR --path MPG --snr 0 \
        --seeds 1-5 [--calls W4ODA/KK4XYZ] [--jobs 4]
    python bench/open/lockstep.py table DIR [DIR ...]

A trial is §4's: the call at time 0 from the seed's sender (A for odd seeds, B for even), more
bytes queued than any build sends, and the bytes the other station was handed in order by 600 s
of the channel's air. The paths are the harness's IONOS paths with the method's seeds (forward
1000k + 1, return 1000k + 2: the scenario's seed is 100k). A point's noise is set from the arm's
clean-path level on that path (``level``), the sender's mean in 300-3300 Hz, and held fixed
(§2.3, D16); each row carries the S:N its sender met and ``x_same`` (§2.4) from the channel's
transmit statistics. Rows are marked ``lockstep``.
"""

from __future__ import annotations

import argparse
import csv
import json
import os
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))

from views import x_same  # noqa: E402

PATHS = ("WGN", "MPG", "MPM", "MPP")
WINDOW_S = 600
QUEUED = 900_000
TX_LEVEL = 0.25


def gain_db(path: str) -> float:
    cal = json.loads((ROOT / "bench/arsfi/calibration.json").read_text(encoding="utf-8"))
    return float(cal["gain"][path]["gain_db"])


def scenario(
    path: str,
    k: int,
    calls: tuple[str, str],
    noise: float | None,
    *,
    bw: int,
    max_mode: int | None = None,
) -> str:
    sender = "a" if k % 2 else "b"
    connect = "connect" if sender == "a" else "connect from=b"
    noise_line = "" if noise is None else f"noise_power = {noise!r}\n"
    mm = "" if max_mode is None else f"max_mode = {max_mode}\n"
    return (
        f'name = "open-{bw}-{path}"\nseed = {100 * k}\nbandwidth = {bw}\n'
        f"seconds = {WINDOW_S + 400}\n"
        f'\n[path]\nionos = "{path}"\n{noise_line}'
        f'\n[stations.a]\ncallsign = "{calls[0]}"\ntx_level = {TX_LEVEL}\n{mm}'
        f'\n[stations.b]\ncallsign = "{calls[1]}"\ntx_level = {TX_LEVEL}\n{mm}'
        f'\n[script]\nsteps = ["{connect}", "window {sender} {WINDOW_S} {QUEUED}", "abort"]\n'
        "\n[expect]\nconnected = true\n"
    )


def run(files: list[Path], args: argparse.Namespace, out: Path) -> None:
    env = dict(os.environ)
    env.pop("AETHER_LAYOUT", None)
    if args.layout:
        env["AETHER_LAYOUT"] = args.layout
    subprocess.run(
        [sys.executable, str(ROOT / "tools/session_matrix.py"), *map(str, files),
         "--daemon", str(args.daemon), "--seeds", "1", "--jobs", str(args.jobs),
         "--drop-passing-audio", "--out", str(out), "--csv", str(out / "results.csv")],
        env=env, check=False,
    )  # fmt: skip


def trial_row(run_dir: Path, arm: str, path: str, point: float | None, *, k: int, calls) -> dict:
    sender = "a" if k % 2 else "b"
    row = {"route": "lockstep", "arm": arm, "path": path, "point_db": point, "seed": k,
           "sender": sender, "calls": "/".join(calls), "valid": False}  # fmt: skip
    ch_file = run_dir / "channel.json"
    res_file = run_dir / "result.json"
    if not ch_file.exists():
        row["why"] = "no channel.json"
        return row
    ch = json.loads(ch_file.read_text(encoding="utf-8"))
    d = ch["ionos"]["a_to_b" if sender == "a" else "b_to_a"]
    stats = d["open_benchmark"]
    row["tx_band_mean_dbfs"] = stats["tx_band_mean_dbfs"]
    row["tx_mean_dbfs"] = stats["tx_mean_dbfs"]
    row["papr999_db"] = stats.get("papr999_db")
    row["transmissions"] = len(stats["transmissions"])
    row["snr_db"] = d.get("snr_db")
    if row["snr_db"] is not None and stats["transmissions"]:
        xs, binds = x_same(row["snr_db"], stats)
        row["x_same_db"], row["binds"] = round(xs, 2), binds
    row["rf_overlaps"] = len(ch.get("rf_overlaps", []))
    transfers = ""
    if res_file.exists():
        res = json.loads(res_file.read_text(encoding="utf-8"))
        raw = res.get("transfers", "")
        transfers = " | ".join(raw) if isinstance(raw, list) else str(raw)
    m = re.search(r"window (\d+) B ([\d.]+) s", transfers)
    c = re.search(r"call [ab] ([\d.]+) s", transfers)
    row["connect_s"] = float(c[1]) if c else None
    if m:
        row["bytes"] = int(m[1])
        row["window_s"] = float(m[2])
        row["goodput_bpm"] = round(int(m[1]) * 60 / WINDOW_S, 1)
        row["valid"] = True
    else:
        row["bytes"], row["goodput_bpm"] = 0, 0.0
        row["valid"] = c is None  # a call that never connected is a zero, still a trial
        row["why"] = transfers or "no transfers"
    return row


def find_run(out: Path, name: str) -> Path | None:
    hits = sorted(p for p in out.iterdir() if p.is_dir() and p.name.startswith(name))
    return hits[-1] if hits else None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("what", choices=("level", "point", "table"))
    ap.add_argument("dirs", nargs="*", type=Path)
    ap.add_argument("--arm")
    ap.add_argument("--daemon", type=Path)
    ap.add_argument("--layout", default="")
    ap.add_argument("--out", type=Path)
    ap.add_argument("--path", choices=PATHS, action="append")
    ap.add_argument("--snr", type=float, action="append")
    ap.add_argument("--seeds", default="1-5")
    ap.add_argument("--calls", default="W4ODA/KK4XYZ")
    ap.add_argument("--bw", type=int, default=2300)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--max-mode", type=int, default=None)
    args = ap.parse_args()
    calls = tuple(args.calls.split("/"))
    lo, _, hi = args.seeds.partition("-")
    seeds = list(range(int(lo), int(hi or lo) + 1))

    if args.what == "table":
        rows = []
        for d in args.dirs:
            rows += [json.loads(line) for line in (d / "rows.jsonl").read_text().splitlines()]
        cols = sorted({k for r in rows for k in r})
        w = csv.DictWriter(sys.stdout, fieldnames=cols)
        w.writeheader()
        w.writerows(rows)
        return 0

    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    levels_file = out / "levels.json"
    levels = json.loads(levels_file.read_text()) if levels_file.exists() else {}
    paths = args.path or list(PATHS)
    jobs = []  # (file, path, point, k)
    scen = out / "scenarios"
    scen.mkdir(exist_ok=True)
    for path in paths:
        if args.what == "level":
            k = 1
            f = scen / f"level-{args.bw}-{path}.toml"
            text = scenario(path, k, calls, None, bw=args.bw).replace(
                f'name = "open-{args.bw}-{path}"', f'name = "level-{args.bw}-{path}"'
            )
            f.write_text(text, encoding="utf-8")
            jobs.append((f, path, None, k))
            continue
        key = f"{args.bw}/{path}"
        if key not in levels:
            sys.exit(f"no clean-path level for {key} in {levels_file}: run level first")
        for snr in args.snr or []:
            noise = 10.0 ** ((levels[key] + gain_db(path) - snr) / 10.0)
            for k in seeds:
                tag = f"{args.calls.replace('/', '-')}"
                f = scen / f"open-{args.bw}-{path}-{snr:+g}-k{k}-{tag}.toml"
                text = scenario(path, k, calls, noise, bw=args.bw, max_mode=args.max_mode).replace(
                    f'name = "open-{args.bw}-{path}"',
                    f'name = "open-{args.bw}-{path}-{snr:+g}-k{k}-{tag}"',
                )
                f.write_text(text, encoding="utf-8")
                jobs.append((f, path, snr, k))
    run([j[0] for j in jobs], args, out)
    with (out / "rows.jsonl").open("a", encoding="utf-8") as rf:
        for f, path, point, k in jobs:
            name = f.stem
            d = find_run(out, name)
            row = trial_row(d, args.arm, path, point, k=k, calls=calls) if d else {
                "arm": args.arm, "path": path, "point_db": point, "seed": k, "valid": False,
                "why": "no run"}  # fmt: skip
            row["bw"] = args.bw
            row["run"] = name
            if args.what == "level":
                levels[f"{args.bw}/{path}"] = row.get("tx_band_mean_dbfs")
            rf.write(json.dumps(row) + "\n")
            print(json.dumps(row))
    if args.what == "level":
        levels_file.write_text(json.dumps(levels, indent=1) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
