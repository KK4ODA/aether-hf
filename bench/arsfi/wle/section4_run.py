"""Run one kind of ARSFI Section 4's 35 sessions (``section4.py``), five counted sessions with
their uncounted seed sends, a session run again when it is invalid (up to three times), and
stop at the first FAIL. Prints one line a session and the kind's summary.

    python -m uv run python bench/arsfi/wle/section4_run.py send
    python -m uv run python bench/arsfi/wle/section4_run.py receive      # each after 2 seeds
    python -m uv run python bench/arsfi/wle/section4_run.py timing T5    # 0.40 x kind 1's median
    python -m uv run python bench/arsfi/wle/section4_run.py cut-send --cut-at 52.4

Kinds and their seeds: ``send`` none, ``receive`` 2, ``both`` 1, ``cut-send`` none,
``cut-receive`` 2, ``kill-client`` none, ``kill-gateway`` 2. ``drain`` and ``drain-b`` run once.
"""

from __future__ import annotations

import argparse
import csv
import os
import statistics
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import section4 as s4  # noqa: E402

SEEDS = {
    "send": 0,
    "receive": 2,
    "both": 1,
    "cut-send": 0,
    "cut-receive": 2,
    "kill-client": 0,
    "kill-gateway": 2,
}
NUMBER = {
    "send": 1,
    "receive": 2,
    "both": 3,
    "cut-send": 5,
    "cut-receive": 6,
    "kill-client": 7,
    "kill-gateway": 8,
}
TRIES = 3


def rows(runs: Path) -> list[dict]:
    p = runs / "results.csv"
    if not p.exists():
        return []
    with p.open(newline="", encoding="utf-8") as f:
        return list(csv.DictReader(f))


def session(kind: str, name: str, seed: int, args: argparse.Namespace) -> dict:
    cmd = [
        sys.executable,
        str(HERE / "section4.py"),
        "session",
        kind,
        "--name",
        name,
        "--seed",
        str(seed),
        "--daemon",
        str(args.daemon),
        "--runs",
        str(args.runs),
    ]
    if args.cut_at is not None:
        cmd += ["--cut-at", f"{args.cut_at:.1f}"]
    subprocess.run(cmd, check=False, env=dict(os.environ, AETHER_DAEMON=str(args.daemon)))
    found = [r for r in rows(args.runs) if r["session"] == name]
    if not found:
        raise SystemExit(f"{name}: no row written")
    r = found[-1]
    print(
        f"ROW {name} {kind} {r['verdict']} call-to-FQ {r.get('call_to_fq_s') or '-'} s "
        f"{r.get('reason') or ''}",
        flush=True,
    )
    return r


def one(kind: str, name: str, base_seed: int, args: argparse.Namespace) -> dict:
    """A session, run again while it is invalid (a fresh name and seed each time)."""
    for attempt in range(1, TRIES + 1):
        r = session(kind, f"{name}-a{attempt}", base_seed + attempt, args)
        if "registration window" in (r.get("reason") or "").lower() or "Registration" in (
            r.get("reason") or ""
        ):
            raise SystemExit(
                f"Registration window in {name}-a{attempt}: the run ends here, nothing retried "
                "and nothing closed; it is left on screen for the operator"
            )
        if r["verdict"] == "FAIL":
            raise SystemExit(f"FAIL in {name}-a{attempt}: stopping, as asked")
        if r["verdict"] != "invalid":
            return r
    raise SystemExit(f"{name}: invalid {TRIES} times; stopping")


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("kind", choices=[*SEEDS, "drain", "drain-b", "timing"])
    ap.add_argument("which", nargs="?", help="for timing: T5 or T6")
    ap.add_argument("--cut-at", type=float)
    ap.add_argument("--runs", type=Path, default=s4.RUNS)
    ap.add_argument("--daemon", type=Path, default=s4.DAEMON)
    ap.add_argument("--first", type=int, default=1, help="the first counted session's number")
    args = ap.parse_args()
    if args.kind == "timing":
        kind = {"T5": "send", "T6": "receive"}[args.which]
        times = [
            float(r["call_to_fq_s"])
            for r in rows(args.runs)
            if r["kind"] == kind and r["verdict"] == "delivered" and r["session"].startswith("k")
        ]
        if len(times) != 5:
            raise SystemExit(f"{args.which}: {len(times)} counted {kind} times, not 5")
        t = 0.40 * statistics.median(times)
        s4.append(
            args.runs / "results.csv",
            {
                "session": args.which,
                "kind": "timing",
                "counted": False,
                "cut_planned_s": f"{t:.1f}",
                "reason": f"0.40 x median of kind {NUMBER[kind]} call-to-FQ "
                f"{sorted(times)} = {statistics.median(times):.0f} s",
            },
        )
        print(f"{args.which} = {t:.1f} s (0.40 x median {statistics.median(times):.0f} s)")
        return 0
    if args.kind in ("drain", "drain-b"):
        one(args.kind, f"k-{args.kind}", 90000 + (1 if args.kind == "drain-b" else 0) * 100, args)
        return 0
    n = NUMBER[args.kind]
    done = []
    for i in range(args.first, 6):
        base = n * 10000 + i * 100
        for j in range(SEEDS[args.kind]):
            one("seed", f"k{n}-{i}-seed{j + 1}", base + 50 + j * 10, args)
        done.append(one(args.kind, f"k{n}-{i}", base, args))
    print(
        f"KIND {n} {args.kind}: "
        + "; ".join(f"{r['session']} {r['verdict']} {r.get('call_to_fq_s') or '-'} s" for r in done)
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
