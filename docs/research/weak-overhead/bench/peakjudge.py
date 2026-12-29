"""Equal-peak paired judge: arm dir vs study 3's off-peak results.csv (pass >= 0.97 aggregate)."""
import csv, json, re, sys, pathlib
arm = pathlib.Path(sys.argv[1]); base = sys.argv[2]
def secs(t):
    c = re.search(r"call \w+ ([\d.]+) s", t or ""); m = re.search(r"message 32000 B ([\d.]+) s", t or "")
    return (float(c.group(1)) if c else 0) + float(m.group(1)) if m else None
b = {}
for r in csv.DictReader(open(base)):
    b[(r["base"], int(r["seed"]))] = secs(r["transfers"])
for prof in ("MPG", "MPP"):
    rows = [json.load(open(f)) for f in arm.glob(f"arsfi-weak-{prof}*/result.json")]
    pairs = [(secs(d["transfers"]), b.get((d["base"], d["seed"]))) for d in rows]
    pairs = [p for p in pairs if p[0] and p[1]]
    if not rows: continue
    over = sum(int(d.get("rf_overlaps") or 0) for d in rows)
    a = 32000*60*len(pairs)/sum(p[0] for p in pairs); o = 32000*60*len(pairs)/sum(p[1] for p in pairs)
    print(f"{prof}: {len(rows)} trials, {len(pairs)} delivered+paired, overlaps {over}; {a:,.0f} vs {o:,.0f} B/min = x{a/o:.3f}")
