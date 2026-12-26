# SPDX-License-Identifier: MIT OR Apache-2.0
"""Judge channel-access runs against the review's lines (docs/research/channel-access/00-brief.md).

Each run is one scenario through ``tools/session_matrix.py``. The scenario names the station
that starts something (``[access] caller``, default ``a``) and, when it calls someone, the
station called (``[access] called``, default ``b``, or ``[access] called_callsign`` for a station
that is not on the air, as ``call WHO REMOTE`` calls). The other signal is everything else the
caller hears: the QRM sources at the caller, rebuilt from their own source and seed as the
channel server ran them, and the keyings of any station that is neither caller nor called (a
third Aether session).

For each run it reports:

* ``asked``: when the program asked (the ``at`` before the first ``host-connect`` or
  ``connect``);
* the caller's tries: its keyings from ``asked`` until the called station first keys;
* ``intrusion_s``: how much of the tries was on the air while the other signal was;
* ``delay_s``: from ``asked`` to the first try;
* ``under_way``: whether the other signal was on the air in the ``UNDER_WAY_S`` before
  ``asked``, the premise of a trial on an exchange already under way (brief §3, amended
  2026-12-25 before the second full count);
* ``quiet_before_s``: how long the other signal had been off when the first try began (from
  the run's start if it had not been on yet);
* ``into_pause``: ``quiet_before_s`` is ``PAUSE_S`` or more. Such a try is listed apart and not
  counted as an intrusion (Facundo's decision, 2026-12-26: a channel quiet 8 s is free);
* ``too_early``: a try began within ``EARLY_S`` of the start of the other signal it overlaps:
  the radio delivers audio 0.25 s late and keying takes more, so the station decided before any
  of that signal reached it. Such a try is listed apart and its overlap not counted (Facundo's
  decision, 2026-12-26);
* ``release_s``: when the first try came after the other signal had stopped for good (no span
  of it starts before the try's end), the time from the last span's end to the try.

Usage: python bench/channel-access/judge.py [--csv OUT] RUN_DIR [RUN_DIR ...]
"""

from __future__ import annotations

import argparse
import csv
import json
import sys
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve()
sys.path.insert(0, str(HERE.parents[1] / "arsfi" / "gateway"))

from judge import overlap, signal_on  # noqa: E402

# An exchange is under way when the caller is asked if the other signal was on the air within
# this many seconds before: longer than any gap inside an exchange the scenarios model (a
# data burst's turnaround and an unheard acknowledgement, under 3 s), shorter than the pause
# one exchange in twenty ends with (10-60 s).
UNDER_WAY_S = 5.0

# A try begun after the other signal had been off this long went into a free channel: no
# listener can tell a pause this long from an exchange that has ended (brief §3).
PAUSE_S = 8.0
EARLY_S = 0.5


def asked_at(scenario: dict) -> float:
    at = 0.0
    for step in scenario["script"]["steps"]:
        if step.startswith("at "):
            at = float(step.split()[1])
        if step == "host-connect" or step.startswith(("connect", "call ")):
            return at
    raise SystemExit(f"{scenario['name']}: no host-connect, connect or call step")


def judge(run: Path) -> dict:
    scenario = tomllib.loads((run / "scenario.toml").read_text())
    channel = json.loads((run / "channel.json").read_text())
    access = scenario.get("access", {})
    caller_key = access.get("caller", "a")
    called_key = access.get("called", "b")
    stations = scenario["stations"]
    caller = stations[caller_key]["callsign"]
    # a station called that is not on the air (``call WHO REMOTE``) never answers
    called = access.get("called_callsign") or stations[called_key]["callsign"]
    keyed = {name: [tuple(k) for k in st["keyed"]] for name, st in channel["stations"].items()}
    asked = asked_at(scenario)
    first_answer = min((k[0] for k in keyed.get(called, []) if k[0] > asked), default=float("inf"))
    tries = [k for k in keyed[caller] if asked <= k[0] < first_answer]
    horizon = max(channel["seconds"], min(first_answer, channel["seconds"])) + 1.0
    spans = signal_on(scenario, caller_key, horizon)
    for name, ks in keyed.items():
        if name not in (caller, called):
            spans += ks
    spans.sort()
    intrusion = sum(overlap(k, spans) for k in tries)
    # a try begun within EARLY_S of the other signal's start went before any of that signal
    # could reach the station (Facundo's decision, 2026-12-26: listed apart, not counted)
    early = [k for k in tries if any(a <= k[0] < b and k[0] - a < EARLY_S for a, b in spans)]
    counted_intrusion = sum(overlap(k, spans) for k in tries if k not in early)
    first = tries[0][0] if tries else None
    before = [b for a, b in spans if a < first] if first is not None else []
    quiet_before = None
    if first is not None and not any(a < first < b for a, b in spans):
        quiet_before = first - max(before, default=0.0)
    release = None
    if first is not None and spans and all(b <= first for _, b in spans):
        release = first - max(b for _, b in spans)
    return {
        "scenario": scenario["name"],
        "seed": scenario.get("seed"),
        "asked": asked,
        "first_try": first,
        "delay_s": None if first is None else round(first - asked, 2),
        "tries": len(tries),
        "intrusion_s": round(intrusion, 2),
        "intruded": intrusion > 0.0,
        "under_way": overlap((asked - UNDER_WAY_S, asked), spans) > 0.0,
        "quiet_before_s": None if quiet_before is None else round(quiet_before, 2),
        "into_pause": quiet_before is not None and quiet_before >= PAUSE_S,
        "too_early": bool(early),
        "counted": counted_intrusion > 0.0
        and not (quiet_before is not None and quiet_before >= PAUSE_S),
        "release_s": None if release is None else round(release, 2),
        "other_on_s": round(sum(b - a for a, b in spans), 1),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--csv")
    parser.add_argument("runs", nargs="+")
    args = parser.parse_args()
    rows = [judge(Path(p)) for p in args.runs]
    for r in rows:
        print(
            f"{r['scenario']:44} s{r['seed']}: delay {r['delay_s']} s, {r['tries']} tries, "
            f"intrusion {r['intrusion_s']} s, release {r['release_s']}, "
            f"quiet before {r['quiet_before_s']}"
            + (", counted" if r["counted"] else "")
            + (", too early" if r["too_early"] else "")
            + ("" if r["under_way"] else ", not under way")
        )
    if args.csv:
        with open(args.csv, "w", newline="") as f:
            w = csv.DictWriter(f, fieldnames=list(rows[0]))
            w.writeheader()
            w.writerows(rows)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
