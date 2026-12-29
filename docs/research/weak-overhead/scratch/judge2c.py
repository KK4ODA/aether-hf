# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2c's judge (02-overhead.md §13): the seven pass lines for A2 and A3.

    python -I judge2c.py SCREEN2C.jsonl SCREEN2B.jsonl"""

from __future__ import annotations

import json
import sys
from collections import defaultdict
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from summarize import FPS, MIX, per_frame  # noqa: E402

PER_TX = 4


def load(path):
    out = {}
    for line in open(path):
        r = json.loads(line)
        if "error" not in r:
            out[(r["arm"], r["profile"], r["snr"], r["rung"], r.get("check", False))] = r
    return out


new, old = load(sys.argv[1]), load(sys.argv[2])
rows = dict(old)
for k, v in new.items():
    if k[0] != "w0":  # W0 is §12's rows; its reruns are line 7's
        rows[k] = v


def transmissions(r):
    """Each first-copy transmission's reading: the largest pick and window of its frames."""
    tx = defaultdict(lambda: [0.0, 0.0])
    for c, i, dop, ms in r.get("readings", []):
        if c == 0:
            t = tx[i // PER_TX]
            t[0], t[1] = max(t[0], dop), max(t[1], ms)
    return [tx[k] for k in sorted(tx)]


def first_reading(r):
    t = transmissions(r) if r else []
    return t[0] if t else None


def choose(rule, reading):
    if reading is None:
        return "w0"
    dop, ms = reading
    if dop <= 3.0:
        return "d12x2c"
    if rule == "a3" and ms <= 0.8:
        return "c6x2c"
    return "w0"


picks = defaultdict(lambda: defaultdict(int))


def cell(arm, prof, snr):
    out = {}
    for k, v in rows.items():
        if k[:3] == (prof, snr)[:0] + (k[0], prof, snr) and k[0] == arm and not k[4]:
            out[k[3]] = v
    if arm in ("a2", "a3"):
        for k, v in rows.items():
            if k[0] == "c4m" and k[1:3] == (prof, snr) and not k[4]:
                use = choose(arm, first_reading(v))
                picks[(arm, prof, snr)][use] += 1
                got = rows.get((use, prof, snr, k[3], False))
                if got:
                    out[k[3]] = got
    return out


def best(c):
    if not c:
        return None, 0.0
    r = max(c, key=lambda r: per_frame(c[r]))
    return r, per_frame(c[r])


def p1(r):
    return r["decoded"][0] / r["payloads"]


ARMS = ("a2", "a3")
verdict = {a: [] for a in ARMS}
print("1 weak, A2 0 dB, delivery by the baseline's mix (B/min)")
for prof in ("MPG", "MPP"):
    w0 = cell("w0", prof, 0.0)
    for arm in ("w0", "d12x2c", "c6x2c", *ARMS):
        c = cell(arm, prof, 0.0)
        common = sorted(set(c) & set(w0))
        wt = {r: MIX[prof].get(r, 0) for r in common}
        cov = sum(wt.values()) or 1
        mix = sum(wt[r] * per_frame(c[r]) for r in common) / cov * FPS[prof] * 60
        mix0 = sum(wt[r] * per_frame(w0[r]) for r in common) / cov * FPS[prof] * 60
        line = f"   {prof} {arm:7s} {mix:6.0f}  x{mix / max(mix0, 1e-9):.3f}  rungs {len(common)}"
        if arm in ARMS:
            ok = mix >= 1.10 * mix0 and len(common) == 6
            verdict[arm].append(("1", prof, ok))
            line += f"  picks {dict(picks[(arm, prof, 0.0)])}  {'PASS' if ok else 'FAIL'}"
        print(line)


def judged(line, label, prof, snr, bound, p1_rule=False, floor_rule=False):
    w0 = cell("w0", prof, snr)
    rb0, b0 = best(w0)
    for arm in ARMS:
        c = cell(arm, prof, snr)
        if len(c) < len(w0) or not w0:
            print(f"   {label} {arm} incomplete")
            verdict[arm].append((line, label, False))
            continue
        rb, b = best(c)
        floor = floor_rule and b0 < 0.1 * w0[rb0]["bytes"] and b < 0.1 * c[rb]["bytes"]
        worst = [r for r in w0 if p1_rule and p1(w0[r]) >= 0.5 and p1(c[r]) < p1(w0[r]) - 0.10]
        ok = (b >= bound * b0 or floor) and not worst
        verdict[arm].append((line, label, ok))
        print(f"   {label:12s} {arm} r{rb} {b:6.1f} vs w0 r{rb0} {b0:6.1f} x{b / max(b0, 1e-9):.3f}"
              f"  picks {dict(picks[(arm, prof, snr)])}  {'PASS' if ok else 'FAIL'}")


print("2 equal peak -5.5 dB, best rung bytes a frame")
for prof in ("MPG", "MPP"):
    judged("2", f"{prof} -5.5", prof, -5.5, 0.97, floor_rule=True)
print("3 flutter, best rung bytes a frame (x0.97) and p1")
for snr in (5.0, 10.0, 15.0):
    judged("3", f"flutter +{snr:.0f}", "flutter", snr, 0.97, p1_rule=True)
print("4 ITU Poor and Moderate")
for prof in ("poor", "moderate"):
    for snr in (0.0, 5.0):
        judged("4", f"{prof} {snr:+.0f}", prof, snr, 0.97)
print("5 high-moderate +10 dB")
judged("5", "high-mod +10", "high-moderate", 10.0, 0.97)

print("6 the reading, per first-copy transmission of each layout's own frames")


def share(arm, cells, test):
    n = hit = 0
    for k, v in rows.items():
        if k[0] == arm and (k[1], k[2]) in cells and not k[4]:
            for t in transmissions(v):
                n += 1
                hit += bool(test(t))
    return hit, n


fast = {("flutter", s) for s in (5.0, 10.0, 15.0)} | {("high-moderate", 10.0)}
slow = {(p, s) for p in ("MPG", "MPP") for s in (0.0, -5.5)} | {
    (p, s) for p in ("poor", "moderate") for s in (0.0, 5.0)}
checks = [
    ("D12x2c leaves fast paths (pick > 3 Hz)", "d12x2c", fast, lambda t: t[0] > 3.0, 0.95),
    ("C6x2c leaves high-moderate (window > 0.8 ms)", "c6x2c", {("high-moderate", 10.0)},
     lambda t: t[1] > 0.8, 0.95),
    ("D12x2c stays on slow paths (pick <= 3 Hz)", "d12x2c", slow, lambda t: t[0] <= 3.0, 0.90),
]
ok6 = {"a2": True, "a3": True}
for label, arm, cells, test, bound in checks:
    hit, n = share(arm, cells, test)
    ok = n > 0 and hit / n >= bound
    for a in ARMS:
        if a == "a2" and arm == "c6x2c":
            continue
        ok6[a] &= ok
    print(f"   {label}: {hit}/{n} = {hit / max(n, 1):.3f} (bound {bound})  {'PASS' if ok else 'FAIL'}")
for prof, snr in sorted(fast | slow):
    hit, n = share("d12x2c", {(prof, snr)}, lambda t: t[0] > 3.0)
    print(f"      d12x2c {prof} {snr:+.1f}: {hit}/{n} read fast")
for a in ARMS:
    verdict[a].append(("6", "reading", ok6[a]))

print("7 the reading changes no decode")
chk = new.get(("d12x2c", "MPG", 0.0, 9, True))
ok7 = bool(chk) and chk["decoded"] == [59, 95, 98, 98]
print(f"   off check {chk and chk['decoded']}")
diff = []
for k, v in new.items():
    if k[4]:
        continue
    o = old.get(k)
    if o is not None and o["decoded"] != v["decoded"]:
        diff.append((k, o["decoded"], v["decoded"]))
same = sum(1 for k in new if not k[4] and k in old)
print(f"   rows also in §12's screen: {same}, differing: {len(diff)} {diff[:5]}")
ok7 = ok7 and not diff and same >= 3
for a in ARMS:
    verdict[a].append(("7", "no decode changed", ok7))

print("verdicts")
for arm, v in verdict.items():
    fails = [x for x in v if not x[2]]
    print(f"   {arm}: {len(v)} lines judged, {len(fails)} failed {fails}")
