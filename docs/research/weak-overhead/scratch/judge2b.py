# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2b's judge (02-overhead.md §12): the five pass lines from screen2b.py's rows.

    python -I judge2b.py SCREEN.jsonl"""

from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from summarize import FPS, MIX, per_frame  # noqa: E402

rows = {}
for line in open(sys.argv[1]):
    r = json.loads(line)
    if "error" not in r:
        rows[(r["arm"], r["profile"], r["snr"], r["rung"], r.get("check", False))] = r


def cell(arm, prof, snr):
    return {k[3]: v for k, v in rows.items() if k[:3] == (arm, prof, snr) and not k[4]}


def best(c):
    if not c:
        return None, 0.0
    r = max(c, key=lambda r: per_frame(c[r]))
    return r, per_frame(c[r])


def p1(r):
    return r["decoded"][0] / r["payloads"]


verdict = {"c8x2c": [], "c6x2c": [], "d12x2c": []}
chk = rows.get(("d12x2c", "MPG", 0.0, 9, True))
ok5 = bool(chk) and chk["decoded"] == [59, 95, 98, 98]
print(f"5 off check: {chk and chk['decoded']} {'PASS' if ok5 else 'FAIL'}")
print("1 weak, A2 0 dB, delivery by the baseline's mix (B/min) and p1 by rung")
for prof in ("MPG", "MPP"):
    w0 = cell("w0", prof, 0.0)
    for arm in ("w0", "c8x2c", "c6x2c"):
        c = cell(arm, prof, 0.0)
        common = sorted(set(c) & set(w0))
        if not common:
            continue
        wt = {r: MIX[prof].get(r, 0) for r in common}
        cov = sum(wt.values())
        mix = sum(wt[r] * per_frame(c[r]) for r in common) / cov * FPS[prof] * 60
        mix0 = sum(wt[r] * per_frame(w0[r]) for r in common) / cov * FPS[prof] * 60
        ratio = mix / mix0
        first = " ".join(f"{r}:{c[r]['decoded'][0]}" for r in common)
        line = f"   {prof} {arm:7s} {mix:6.0f}  x{ratio:.3f}  rungs {len(common)}  p1 {first}"
        if arm != "w0":
            ok = ratio >= 1.10 and len(common) == 6
            verdict[arm].append(("1", prof, ok))
            line += "  " + ("PASS" if ok else "FAIL" if len(common) == 6 else "(incomplete)")
        print(line)
print("2 equal peak -5.5 dB, best rung bytes a frame")
for prof in ("MPG", "MPP"):
    rb0, b0 = best(cell("w0", prof, -5.5))
    for arm in ("c8x2c", "c6x2c"):
        c = cell(arm, prof, -5.5)
        if len(c) < 4:
            print(f"   {prof} {arm} incomplete")
            continue
        rb, b = best(c)
        pay0 = cell("w0", prof, -5.5)[rb0]["bytes"] if rb0 else 1
        floor = b0 < 0.1 * pay0 and b < 0.1 * c[rb]["bytes"]
        ok = b >= 0.97 * b0 or floor
        verdict[arm].append(("2", prof, ok))
        print(f"   {prof} {arm:7s} r{rb} {b:6.1f} vs w0 r{rb0} {b0:6.1f}  x{b / max(b0, 1e-9):.3f}"
              f"{'  both under a tenth' if floor else ''}  {'PASS' if ok else 'FAIL'}")
print("3 flutter, best rung bytes a frame, p1 where w0 p1 >= 50 %")
for snr in (5.0, 10.0, 15.0):
    w0 = cell("w0", "flutter", snr)
    rb0, b0 = best(w0)
    for arm in ("c8x2c", "c6x2c", "d12x2c"):
        c = cell(arm, "flutter", snr)
        if len(c) < 6 or len(w0) < 6:
            print(f"   +{snr:.0f} {arm} incomplete")
            continue
        rb, b = best(c)
        worst = [r for r in w0 if p1(w0[r]) >= 0.5 and p1(c[r]) < p1(w0[r]) - 0.10]
        ok = b >= 0.90 * b0 and not worst
        verdict[arm].append(("3", f"+{snr:.0f}", ok))
        firsts = " ".join(f"{r}:{c[r]['decoded'][0]}/{w0[r]['decoded'][0]}" for r in sorted(c))
        print(f"   +{snr:.0f} {arm:7s} r{rb} {b:6.1f} vs w0 r{rb0} {b0:6.1f} x{b / max(b0, 1e-9):.3f}"
              f"  p1 arm/w0 {firsts}  {'PASS' if ok else 'FAIL'}")
print("4 ITU Poor and Moderate, best rung bytes a frame")
for prof in ("poor", "moderate"):
    for snr in (0.0, 5.0):
        w0 = cell("w0", prof, snr)
        rb0, b0 = best(w0)
        for arm in ("c8x2c", "c6x2c"):
            c = cell(arm, prof, snr)
            if len(c) < 6 or len(w0) < 6:
                print(f"   {prof} {snr:+.0f} {arm} incomplete")
                continue
            rb, b = best(c)
            ok = b >= 0.97 * b0
            verdict[arm].append(("4", f"{prof}{snr:+.0f}", ok))
            firsts = " ".join(f"{r}:{c[r]['decoded'][0]}/{w0[r]['decoded'][0]}" for r in sorted(c))
            print(f"   {prof} {snr:+.0f} {arm:7s} r{rb} {b:6.1f} vs w0 r{rb0} {b0:6.1f}"
                  f" x{b / max(b0, 1e-9):.3f}  p1 {firsts}  {'PASS' if ok else 'FAIL'}")
print("report only: high-moderate +10 dB (3 ms, 10 Hz)")
w0 = cell("w0", "high-moderate", 10.0)
rb0, b0 = best(w0)
for arm in ("c8x2c", "c6x2c"):
    c = cell(arm, "high-moderate", 10.0)
    if c and w0:
        rb, b = best(c)
        firsts = " ".join(f"{r}:{c[r]['decoded'][0]}/{w0.get(r, {'decoded': ['-']})['decoded'][0]}"
                          for r in sorted(c))
        print(f"   {arm:7s} r{rb} {b:6.1f} vs w0 r{rb0} {b0:6.1f} x{b / max(b0, 1e-9):.3f}  p1 {firsts}")
print("verdicts")
for arm, v in verdict.items():
    fails = [x for x in v if not x[2]]
    print(f"   {arm}: {len(v)} lines judged, {len(fails)} failed {fails}")
