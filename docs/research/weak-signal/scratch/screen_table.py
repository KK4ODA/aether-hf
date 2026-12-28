# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 1's screen table from spread_frames.py's JSON lines: per point and arm, payload bytes
delivered per frame of air sent (all copies), and the share whole after one and two copies.

    python -I screen_table.py SCREEN.jsonl
"""
import collections
import json
import sys

pts = collections.defaultdict(lambda: collections.Counter())
for line in open(sys.argv[1]):
    r = json.loads(line)
    k = (r["per_tx"], r["profile"], r["rung"], r["arm"])
    c = pts[k]
    c["runs"] += 1
    c["bytes"] += r["bytes"]
    c["frames"] += r["frames_sent"]
    c["missed"] += r["missed"]
    for i, d in enumerate(r["decoded"][:3]):
        c[f"d{i}"] += d
    c["dlast"] += r["decoded"][-1]
print(f"{'N':>3} {'ch':4} {'rung':>4} {'arm':7} {'runs':>4} {'B/frame':>8} {'x plain':>8} "
      f"{'1 copy':>7} {'2':>6} {'all':>6} {'missed':>7}")
for k in sorted(pts):
    c = pts[k]
    bpf = c["dlast"] / c["frames"]
    p = pts.get((k[0], k[1], k[2], "plain"))
    ratio = bpf / (p["dlast"] / p["frames"]) if p and p["frames"] else float("nan")
    print(f"{k[0]:>3} {k[1]:4} {k[2]:>4} {k[3]:7} {c['runs']:>4} {bpf:8.1f} {ratio:8.3f} "
          f"{c['d0'] / c['bytes']:7.1%} {c['d1'] / c['bytes']:6.1%} {c['dlast'] / c['bytes']:6.1%} "
          f"{c['missed'] / c['frames']:7.1%}")

# The envelope: the link picks its rung, so each arm is judged at its own best rung against
# plain's best rung on the same channel and group size.
print()
print(f"{'N':>3} {'ch':4} {'arm':7} {'best rung':>9} {'B/frame':>8} {'x plain best':>12}")
best = {}
for (n, ch, rung, arm), c in pts.items():
    bpf = c["dlast"] / c["frames"]
    if bpf > best.get((n, ch, arm), (0, -1))[0]:
        best[(n, ch, arm)] = (bpf, rung)
for (n, ch, arm) in sorted(best):
    bpf, rung = best[(n, ch, arm)]
    p = best.get((n, ch, "plain"), (float("nan"), 0))[0]
    print(f"{n:>3} {ch:4} {arm:7} {rung:>9} {bpf:8.1f} {bpf / p:12.3f}")
