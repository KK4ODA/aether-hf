"""Compare the arms of the PENDING bench, blocks pooled.

    .venv/bin/python pending_summary.py RUNS [ARM ...]

Reads the blocks ``pending_run.py`` wrote under RUNS (``on-1``, ``off-1``, …; arms ``on`` and
``off`` unless named). Counts what each arm did with linbpq's scan: calls connected and how long
they took, the early ``PENDING`` (said when a frame that may be a call arrives) and where in
linbpq's dwell it went, what came of it, the calls Aether heard and did not answer and why, and
what the channel server saw on the air: answers on the wrong dial, a dial moved while keyed,
transmissions over each other.
"""

from __future__ import annotations

import itertools
import json
import re
import statistics
import sys
from pathlib import Path

LISTEN = re.compile(r"^(\d+\.\d+) host <- LISTEN (ON|OFF)")
EARLY = re.compile(r"^(\d+\.\d+) host \(PENDING: a frame that may be a call is arriving\)")
SAID = re.compile(r"^(\d+\.\d+) host -> (PENDING|CANCELPENDING|CONNECTED|DISCONNECTED)")
CROSSED = re.compile(r"^(\d+\.\d+) host \(CANCELPENDING: LISTEN OFF crossed")
REFUSED = re.compile(r"^(\d+\.\d+) .*listen: a call from \S+ to \S+ not answered: (.*) \(")
MOVE = re.compile(r"^(\d+\.\d+) \S+ rig\.set_vfo (\d+) \(from")


def lines(path: Path) -> list[str]:
    return path.read_text(encoding="utf-8", errors="replace").splitlines()


def short(reason: str) -> str:
    if "restarted its scan" in reason:
        return "scan restarted"
    if "stopped listening" in reason:
        return "stopped listening while it arrived"
    return reason


def block(run: Path) -> dict:
    calls = [json.loads(x) for x in lines(run / "calls.jsonl")]
    a = lines(run / "a.log")
    listen = [(float(m.group(1)), m.group(2)) for x in a if (m := LISTEN.match(x))]
    ons = [t for t, w in listen if w == "ON"]
    offs = [t for t, w in listen if w == "OFF"]
    dwell = statistics.median(b - a_ for a_, b in itertools.pairwise(ons) if b - a_ < 6)
    said = [(float(m.group(1)), m.group(2)) for x in a if (m := SAID.match(x))]
    early = [float(m.group(1)) for x in a if (m := EARLY.match(x))]
    refused = [(float(m.group(1)), short(m.group(2))) for x in a if (m := REFUSED.match(x))]
    out: dict = {
        "calls": len(calls),
        "connected": sum(1 for c in calls if c["outcome"] == "connected"),
        "early_pending": len(early),
        "early_pending_last_quarter": 0,
        "early_pending_then": {"CONNECTED": 0, "CANCELPENDING": 0},
        "crossed_by_listen_off": sum(1 for x in a if CROSSED.match(x)),
        "refused": {},
        "failed_with_refusal": {},
        "failed_with_none": 0,
        "scan_restarted_s_after_session": [],
        "post_session_pause_s": [],
        "scan_moves": sum(1 for x in lines(run / "flrig.log") if MOVE.match(x)),
        "connect_s": [c["after_s"] for c in calls if c["outcome"] == "connected"],
    }
    for t in early:
        since = max((s for s in ons if s <= t), default=None)
        if since is not None and 0.75 * dwell - 0.05 < t - since <= 2 * dwell:
            out["early_pending_last_quarter"] += 1
        after = next((w for t2, w in said if t2 > t and w in out["early_pending_then"]), None)
        if after:
            out["early_pending_then"][after] += 1
    for t, why in refused:
        out["refused"][why] = out["refused"].get(why, 0) + 1
        if why == "scan restarted":
            since = max((s for s in ons if s <= t), default=None)
            if since is not None:
                out["scan_restarted_s_after_session"].append(round(t - since, 1))
    for t, w in said:
        if w == "DISCONNECTED":
            on = next((s for s in ons if s > t), None)
            off = next((s for s in offs if on is not None and s > on), None)
            if on is not None and off is not None:
                out["post_session_pause_s"].append(round(off - on, 1))
    for c in calls:
        if c["outcome"] == "connected":
            continue
        inside = {w for t, w in refused if c["began"] <= t <= c["began"] + c["after_s"] + 1}
        for why in inside:
            out["failed_with_refusal"][why] = out["failed_with_refusal"].get(why, 0) + 1
        if not inside:
            out["failed_with_none"] += 1
    report = json.loads((run / "channel.json").read_text(encoding="utf-8"))
    out["dial_faults"] = len(report.get("dial_faults") or [])
    out["keyed_moves"] = len(report.get("keyed_moves") or [])
    out["rf_overlaps"] = len(report.get("rf_overlaps") or [])
    return out


def pooled(runs: list[Path]) -> dict:
    total: dict = {"blocks": len(runs)}
    for run in runs:
        for key, value in block(run).items():
            if isinstance(value, int):
                total[key] = total.get(key, 0) + value
            elif isinstance(value, dict):
                into = total.setdefault(key, {})
                for k, v in value.items():
                    into[k] = into.get(k, 0) + v
            else:
                total.setdefault(key, []).extend(value)
    times = total.pop("connect_s", [])
    total["connect_s_median"] = round(statistics.median(times), 1) if times else None
    total["connect_s_mean"] = round(statistics.mean(times), 1) if times else None
    pauses = total.pop("post_session_pause_s", [])
    total["post_session_pause_s"] = [min(pauses), max(pauses)] if pauses else None
    restarted = total.get("scan_restarted_s_after_session", [])
    total["scan_restarted_s_after_session"] = sorted(restarted)
    return total


def main() -> None:
    root = Path(sys.argv[1])
    for name in sys.argv[2:] or ["on", "off"]:
        runs = sorted(
            d
            for d in root.glob(f"{name}-*")
            if (d / "calls.jsonl").exists() and (d / "channel.json").exists()
        )
        print(name, json.dumps(pooled(runs), indent=1))


if __name__ == "__main__":
    main()
