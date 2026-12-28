"""Where a caller's short sessions spend their time, from its aetherd log (00-plan.md §3.3).

    python -I field_log.py LOG [LOG ...]

Per session: the program's connect request, the tries (keyings while Connecting), connected,
the disconnect (the request, or the first keying while Disconnecting), closed, and the end of
this station's closing identifier. Phases: call = request to connected; middle = connected to
the disconnect; ending = the disconnect to the identifier's release (the DISC, the other
station's DISC_ACK and identifier, this station's identifier). The other station's keying is
not in this log, so the middle is not split.
"""

from __future__ import annotations

import re
import sys
from datetime import datetime
from pathlib import Path

LINE = re.compile(r"^(\S+Z) \w+\s+(.*?)(?: \((\w+)\))?$")


def ts(s: str) -> float:
    return datetime.fromisoformat(s.replace("Z", "+00:00")).timestamp()


def sessions(lines: list[str]) -> list[dict]:
    out, cur = [], None
    for raw in lines:
        m = LINE.match(raw.rstrip())
        if not m:
            continue
        t, msg, state = ts(m[1]), m[2], m[3]
        if msg.startswith("control: connect "):
            cur = {"req": t, "tries": 0, "conn": None, "disc": None, "closed": None,
                   "id_end": None, "when": m[1], "remote": msg.split('"remote":"')[1].split('"')[0]
                   if '"remote":"' in msg else "?"}
            out.append(cur)
        elif cur is None:
            continue
        elif msg == "ptt: keyed" and state == "Connecting":
            cur["tries"] += 1
        elif msg.startswith("connected:") and cur["conn"] is None:
            cur["conn"] = t
        elif cur["conn"] and cur["disc"] is None and (
                msg.startswith("control: disconnect") or msg.startswith("control: abort")
                or (msg == "ptt: keyed" and state == "Disconnecting")
                or msg.startswith("disconnected:")):
            cur["disc"] = t
            if msg.startswith("disconnected:"):
                cur["closed"] = t
                cur["end_why"] = msg
        elif msg.startswith("disconnected:") and cur["closed"] is None:
            cur["closed"] = t
            cur["end_why"] = msg
        elif msg.startswith("ptt: released") and cur["closed"] and cur["id_end"] is None \
                and t - cur["closed"] < 30:
            cur["id_end"] = t
        elif msg.startswith("control: connect"):
            pass
    return out


def main() -> None:
    lines: list[str] = []
    for p in sys.argv[1:]:
        lines += Path(p).read_text(errors="replace").splitlines()
    lines.sort(key=lambda s: s[:24])
    seen = set()
    rows = []
    for s in sessions(lines):
        if s["req"] in seen:
            continue
        seen.add(s["req"])
        if not s["conn"] or not s["disc"]:
            print(f"{s['when']} {s['remote']}: not connected, tries {s['tries']}")
            continue
        end = s["id_end"] or s["closed"] or s["disc"]
        r = {"when": s["when"], "remote": s["remote"], "tries": s["tries"],
             "call": s["conn"] - s["req"], "middle": s["disc"] - s["conn"],
             "ending": end - s["disc"], "total": end - s["req"],
             "why": s.get("end_why", "")}
        rows.append(r)
        print(f"{r['when']} {r['remote']:9} tries {r['tries']} call {r['call']:5.1f} "
              f"middle {r['middle']:6.1f} ending {r['ending']:5.1f} total {r['total']:6.1f}  {r['why']}")
    if rows:
        tot = sum(r["total"] for r in rows)
        for k in ("call", "middle", "ending"):
            v = sorted(r[k] for r in rows)
            print(f"{k}: {sum(v) / tot:.0%} of {tot:.0f} s, median {v[len(v) // 2]:.1f} s")
        v = sorted(r["total"] for r in rows)
        print(f"sessions {len(rows)}, median total {v[len(v) // 2]:.1f} s")


if __name__ == "__main__":
    main()
