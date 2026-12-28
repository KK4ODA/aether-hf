"""Where a harness session's time goes (00-plan.md §3.2), from the channel server's account.

    python -I account.py RUNS_DIR [--csv OUT]

Each station's `transmissions` (why it keyed, its state, the frames, its session) is paired in
order with its `keyed` span. A session is every transmission carrying one session number.
Per session:

* t0: the first call try's air time less the time it waited for a clear channel;
* call: t0 to the end of the acceptance (both stations then in the session);
* ending: the start of the first DISC to the end of the session's last transmission
  (DISC, DISC_ACK, the identifiers, any repeats);
* middle: the rest, split into data (transmissions carrying a data frame), control (none) and
  gaps (nobody keyed);
* T_release: t0 to the end of the session's last transmission;
* tries: the call's tries.
"""

from __future__ import annotations

import argparse
import csv
import json
import sys
from pathlib import Path


def spans_of(station: dict) -> list[dict]:
    tx = station.get("transmissions", [])
    keyed = station.get("keyed", [])
    out = []
    for t, k in zip(tx, keyed):
        if abs(k[0] - t["air_s"]) > 0.05:
            raise ValueError(f"keyed {k} does not match transmission at {t['air_s']}")
        out.append({**t, "start": k[0], "end": k[1]})
    if len(tx) != len(keyed):
        raise ValueError(f"{len(tx)} transmissions, {len(keyed)} keyed spans")
    return out


def kinds(t: dict) -> set[str]:
    return {f.get("kind") for f in t.get("frames", [])}


def union_len(iv: list[tuple[float, float]]) -> float:
    total, cur = 0.0, None
    for a, b in sorted(iv):
        if cur is None or a > cur[1]:
            if cur:
                total += cur[1] - cur[0]
            cur = [a, b]
        else:
            cur[1] = max(cur[1], b)
    if cur:
        total += cur[1] - cur[0]
    return total


def sessions_of(run: Path) -> list[dict]:
    ch = json.loads((run / "channel.json").read_text())
    res = json.loads((run / "result.json").read_text())
    by: dict[int, list[dict]] = {}
    for name, st in ch["stations"].items():
        for t in spans_of(st):
            if t.get("session") is None:
                continue
            by.setdefault(t["session"], []).append({**t, "who": name})
    rows = []
    for sess, txs in by.items():
        txs.sort(key=lambda t: t["start"])
        tries = [t for t in txs if t["cause"] == "connect" or "ConnectReq" in kinds(t)]
        if not tries:
            continue
        t0 = tries[0]["start"] - tries[0].get("waited_s", 0.0)
        acc = [t for t in txs if "Accept" in kinds(t)]
        call_end = acc[0]["end"] if acc else None
        discs = [t for t in txs if "Disc" in kinds(t) or "DiscAck" in kinds(t)]
        end = max(t["end"] for t in txs)
        row = {
            "run": run.name, "base": res.get("base"), "seed": res.get("seed"), "session": sess,
            "pass": res.get("pass"), "tries": len(tries), "connected": call_end is not None,
            "t_release": round(end - t0, 3),
        }
        if call_end is None:
            row.update(call=round(end - t0, 3), data=0, control=0, gaps=0, ending=0,
                       ident=0, deliver=None)
            rows.append(row)
            continue
        e0 = discs[0]["start"] if discs else end
        mid = [t for t in txs if t["start"] >= call_end - 0.01 and t["end"] <= e0 + 0.01
               and "Accept" not in kinds(t)]
        data_iv = [(t["start"], t["end"]) for t in mid if "Data" in kinds(t)]
        ctl_iv = [(t["start"], t["end"]) for t in mid if "Data" not in kinds(t)]
        d, c = union_len(data_iv), union_len(ctl_iv)
        midlen = max(0.0, e0 - call_end)
        ident = sum(t["end"] - t["start"] for t in txs if t["start"] >= e0 and not t.get("frames"))
        last_data = max((b for _, b in data_iv), default=call_end)
        row.update(call=round(call_end - t0, 3), data=round(d, 3), control=round(c, 3),
                   gaps=round(max(0.0, midlen - union_len(data_iv + ctl_iv)), 3),
                   ending=round(end - e0, 3), ident=round(ident, 3),
                   deliver=round(last_data - t0, 3))
        rows.append(row)
    return rows


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("runs", type=Path)
    ap.add_argument("--csv", type=Path)
    a = ap.parse_args()
    rows = []
    for run in sorted(a.runs.iterdir()):
        if (run / "result.json").exists() and (run / "channel.json").exists():
            try:
                rows += sessions_of(run)
            except ValueError as e:
                print(f"{run.name}: {e}", file=sys.stderr)
    if a.csv and rows:
        with a.csv.open("w", newline="") as f:
            w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
            w.writeheader()
            w.writerows(rows)
    for r in rows:
        print(r)


if __name__ == "__main__":
    main()
