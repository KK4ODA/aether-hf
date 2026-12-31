"""L3: an unanswered call's channel time, from the caller's keyings in each run's channel.json.

    python channel_time.py ARM_DIR [ARM_DIR ...]

The tries are the keyings whose frames are connect requests (the setup identifier after them is
left out). Channel time: first try's start to the end of the last try's listening (4.6 s, as in
the screen), less the pause (the gap before the last try beyond the largest gap before it).
"""
import json, re, sys
from pathlib import Path

for d in sys.argv[1:]:
    rows = {}
    for f in sorted(Path(d).glob("N-*/channel.json")):
        a = json.loads(f.read_text())
        s = a["stations"]["W4ODA"]
        tries = []
        for t, k in zip(s["transmissions"], s["keyed"]):
            if any(fr.get("kind") == "ConnectReq" for fr in t["frames"]):
                tries.append(k)
        starts = [k[0] for k in tries]
        gaps = [b - a for a, b in zip(starts, starts[1:])]
        # With two tries the gap without a pause is the engine's level-0 gap after an H try, 11.01 s
        # (call_offsets('HHHHH')[1]), as the screen's table took it.
        pause = max(0.0, gaps[-1] - max(gaps[:-1], default=11.01)) if gaps else 0.0
        u = tries[-1][1] + 4.6 - tries[0][0] - pause
        name = re.sub(r"-d\d+$", "", f.parent.name)
        rows.setdefault(name, []).append((len(tries), round(u, 1), round(tries[-1][1] - tries[0][0], 1)))
    for name, v in rows.items():
        print(f"{d.split('/')[-1]:10} {name:20} tries {sorted({x[0] for x in v})}  U {min(x[1] for x in v)}-{max(x[1] for x in v)} s"
              f"  first to last end {min(x[2] for x in v)}-{max(x[2] for x in v)} s")
