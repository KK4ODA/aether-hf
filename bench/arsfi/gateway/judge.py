# SPDX-License-Identifier: MIT OR Apache-2.0
"""Judge the ARSFI Section 4 busy-deferral runs against their pass line.

ARSFI asks that the station "defers new calls on a busy channel". In g1 and g1s the client's
program asks for a call while another station's signal holds the client's channel. This script
rebuilds that signal's on-air times from the scenario (the channel server's own source, same
seed), reads when the client's station keyed from the run's ``channel.json``, and says:

* when the program asked for the call (the scenario's ``at`` before ``host-connect``);
* every try of the call (the client's keyings before the gateway first keys) and how much of each
  fell while the other signal was on the air;
* how long the station held the call, and the quiet it called into.

Pass: no try of the call overlaps the other signal. The session's own transmissions after the
gateway answers are not new calls and are not judged here.

Usage: python bench/arsfi/gateway/judge.py RUN_DIR [RUN_DIR ...]
"""

from __future__ import annotations

import json
import sys
import tomllib
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[3] / "tools"))
sys.path.insert(0, str(HERE.parents[3] / "model"))

from channel_server import BASEBAND_RATE, extras_for  # noqa: E402

STEP_S = 0.01


def signal_on(scenario: dict, at: str, seconds: float) -> list[tuple[float, float]]:
    """The other signal's on-air spans at station ``at``, in seconds of air."""
    seed = int(scenario.get("seed", 1))
    spans: list[tuple[float, float]] = []
    for source in extras_for(scenario, at, 10.0, seed):
        if not hasattr(source, "_schedule"):
            continue  # atmospheric crashes: noise, not another station
        n = int(seconds * BASEBAND_RATE)
        env = source._schedule.envelope(0, n)  # type: ignore[attr-defined]
        gate = getattr(source, "_gate", None)
        if gate is not None:
            env = env * gate.envelope(0, n)
        step = int(STEP_S * BASEBAND_RATE)
        on = env[: n - n % step].reshape(-1, step).max(axis=1) > 0
        edges = np.flatnonzero(np.diff(np.concatenate(([0], on.astype(int), [0]))))
        spans += [(a * STEP_S, b * STEP_S) for a, b in zip(edges[::2], edges[1::2], strict=True)]
    return sorted(spans)


def overlap(a: tuple[float, float], spans: list[tuple[float, float]]) -> float:
    return sum(max(0.0, min(a[1], b) - max(a[0], s)) for s, b in spans)


def asked_at(scenario: dict) -> float:
    at = 0.0
    for step in scenario["script"]["steps"]:
        if step.startswith("at "):
            at = float(step.split()[1])
        if step == "host-connect":
            return at
    raise SystemExit("no host-connect step")


def judge(run: Path) -> bool:
    scenario = tomllib.loads((run / "scenario.toml").read_text())
    channel = json.loads((run / "channel.json").read_text())
    calls = scenario["stations"]["a"]["callsign"]
    answers = scenario["stations"]["b"]["callsign"]
    keyed_a = [tuple(k) for k in channel["stations"][calls]["keyed"]]
    keyed_b = [tuple(k) for k in channel["stations"][answers]["keyed"]]
    asked = asked_at(scenario)
    first_answer = min((k[0] for k in keyed_b if k[0] > asked), default=float("inf"))
    tries = [k for k in keyed_a if asked <= k[0] < first_answer]
    spans = signal_on(scenario, "a", max(channel["seconds"], first_answer) + 1.0)
    latency = float(channel.get("latency_s", 0.25))
    print(f"{scenario['name']}: program asked for the call at {asked:.1f} s of air")
    print(f"  other signal on the air: {len(spans)} spans, {sum(b - a for a, b in spans):.1f} s")
    ok = bool(tries)
    for k in tries:
        # the station hears the air a card's latency late; judge what radiated
        hit = overlap(k, spans)
        print(f"  try {k[0]:7.2f}-{k[1]:7.2f} s: {hit:.2f} s over the other signal")
        ok &= hit == 0.0
    if tries:
        start = tries[0][0]
        before = [b for s, b in spans if b <= start]
        inside = any(s <= start < b for s, b in spans)
        when = (
            "called while the other signal was on the air"
            if inside
            else f"called {start - max(before, default=0.0):.2f} s after the other signal stopped"
        )
        print(f"  held {start - asked:.1f} s; {when} (card latency {latency:.2f} s)")
    else:
        print("  no try of the call before the gateway keyed")
    print(f"  verdict: {'PASS' if ok else 'FAIL'}")
    return ok


def main() -> int:
    results = [judge(Path(p)) for p in sys.argv[1:]]
    return 0 if all(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
