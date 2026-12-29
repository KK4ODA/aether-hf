"""Study 2 §9 judge: arm runs paired by seed against a baseline trials.csv (R1)."""
import csv, json, re, sys, pathlib, statistics
arm, base = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
b = {}
for r in csv.DictReader(open(base / "trials.csv")):
    b[(r["profile"], int(r["seed"]))] = (r["delivered"] == "True", float(r["seconds"]))
for prof in ("MPG", "MPP"):
    rows = []
    for f in sorted(arm.glob(f"arsfi-weak-{prof}*/result.json")):
        d = json.load(open(f))
        t = d.get("transfers") or ""
        call = re.search(r"call \w+ ([\d.]+) s", t)
        msg = re.search(r"message 32000 B ([\d.]+) s", t)
        ok = bool(d.get("pass")) and msg is not None
        sec = (float(call.group(1)) if call else 0) + (float(msg.group(1)) if msg else float("nan"))
        rows.append((d["seed"], ok, sec, d.get("rf_overlaps")))
    if not rows:
        continue
    pairs = [(s, sec, b[(prof, s)][1]) for s, ok, sec, _ in rows if (prof, s) in b]
    n = len(rows)
    deliv = sum(ok for _, ok, _, _ in rows)
    over = sum(int(o or 0) for *_, o in rows)
    arm_gp = 32000 * len(pairs) / sum(p[1] for p in pairs) * 60
    base_gp = 32000 * len(pairs) / sum(p[2] for p in pairs) * 60
    ratios = [p[2] / p[1] for p in pairs]
    print(f"{prof}: {n} trials, {deliv} delivered, overlaps {over}; aggregate {arm_gp:,.0f} vs {base_gp:,.0f} B/min = x{arm_gp/base_gp:.3f}; "
          f"per-draw ratio median x{statistics.median(ratios):.3f} min x{min(ratios):.3f} max x{max(ratios):.3f}")
