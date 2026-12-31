"""Plan §5's lines from two arms of harness runs, paired by scenario name.

    python judge.py BASE_DIR CAND_DIR [--set G|D|P|N|W|H]

T is the matrix's `call a X s` (the `connect` step to both stations connected); a call not up
counts as its scenario's call length + 60 s, taken here as the scan's 240 s budget. Q20: share up
within 20 s. Paired mean difference with a 95 % bootstrap interval (10 000 resamples, seed 1).
"""
import json, random, re, statistics as st, sys
from pathlib import Path

def runs(d):
    out = {}
    for f in Path(d).glob("*/result.json"):
        r = json.loads(f.read_text())
        m = re.search(r"call a ([\d.]+) s", r.get("transfers") or "")
        air = json.loads((f.parent / "channel.json").read_text())
        out[r["scenario"] + f"#{r.get('seed')}"] = {
            "t": float(m.group(1)) if m else None, "inv": r.get("invariants") or "",
            "fail": r.get("failures") or "", "rf": int(r.get("rf_overlaps") or 0),
            "coll": int(r.get("collisions") or 0), "air": air, "transfers": r.get("transfers") or ""}
    return out

def boot(d, n=10000):
    rng = random.Random(1); k = len(d)
    ms = sorted(sum(d[rng.randrange(k)] for _ in range(k)) / k for _ in range(n))
    return ms[int(0.025 * n)], ms[int(0.975 * n) - 1]

def report(base, cand, keys, budget=240.0, label=""):
    tb = [base[k]["t"] if base[k]["t"] is not None else budget for k in keys]
    tc = [cand[k]["t"] if cand[k]["t"] is not None else budget for k in keys]
    q = lambda arm: sum(arm[k]["t"] is not None and arm[k]["t"] <= 20 for k in keys) / len(keys)
    up = lambda arm: sum(arm[k]["t"] is not None for k in keys)
    d = [c - b for b, c in zip(tb, tc)]
    lo, hi = boot(d)
    print(f"{label:28} n {len(keys):3}  up {up(base):3}/{up(cand):3}  median T {st.median(tb):5.1f} -> {st.median(tc):5.1f}"
          f" ({st.median(tc)/st.median(tb):.2f}x)  Q20 {q(base):4.0%} -> {q(cand):4.0%}  mean diff {st.mean(d):+5.1f} [{lo:+.1f}, {hi:+.1f}]"
          f"  rf {sum(base[k]['rf'] for k in keys)}/{sum(cand[k]['rf'] for k in keys)}"
          f"  coll {sum(base[k]['coll'] for k in keys)}/{sum(cand[k]['coll'] for k in keys)}"
          f"  inv {sum(bool(base[k]['inv']) for k in keys)}/{sum(bool(cand[k]['inv']) for k in keys)}")

def channel_time(r):
    """N: the caller's air from its first key to the end of the call, the silent pause left out
    (the longest gap between its tries, less the longest gap between the tries before it)."""
    keyed = sorted(r["air"]["stations"]["W4ODA"]["keyed"])
    m = re.search(r"until a idle ([\d.]+) s", r["transfers"])
    tries = keyed  # the identifier after the call, if any, is dropped below
    if len(tries) > 2 and tries[-1][1] - tries[-1][0] < 5.0 and tries[-1][0] - tries[-2][1] > 3:
        pass
    starts = [k[0] for k in tries]
    gaps = [b - a for a, b in zip(starts, starts[1:])]
    return keyed, gaps

def main():
    base, cand = runs(sys.argv[1]), runs(sys.argv[2])
    keys = sorted(set(base) & set(cand))
    groups = {}
    for k in keys:
        name = k.split("#")[0]
        if name.startswith("scan-"):
            g = re.sub(r"-p\d+$", "", name).replace("scan-", "G ")
            groups.setdefault("G all", []).append(k)
        elif name.startswith(("D-", "P-", "G-weak")):
            g = re.sub(r"-[po]\d+$", "", name)
        else:
            g = re.sub(r"-d\d+$", "", name) if name.startswith("N-") else name.split("-after")[0]
        groups.setdefault(g, []).append(k)
        groups.setdefault(g.split("-")[0] + " " + g.split("-")[-1] if g.startswith("G ") else g, groups[g]) if False else None
    for g in sorted(groups):
        if g.startswith("N-"):
            continue
        report(base, cand, groups[g], label=g)
    bad = [k for k in keys if cand[k]["inv"] or base[k]["inv"]]
    for k in bad:
        print("invariant:", k, "base:", base[k]["inv"], "cand:", cand[k]["inv"])

if __name__ == "__main__":
    main()
