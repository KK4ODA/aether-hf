# SPDX-License-Identifier: MIT OR Apache-2.0
"""Judge one study-3 arm against study 1's beta.32 trials, paired by seed (03-reply.md §9).

The ratio is pooled goodput: sum of the baseline's seconds over the arm's, over trials both
delivered (both deliver the same 32 000 bytes). Usage: judge.py ARM_DIR [BASELINE_TRIALS_CSV]"""
import csv, json, glob, re, sys, statistics

arm = sys.argv[1]
base_csv = sys.argv[2] if len(sys.argv) > 2 else \
    "/mnt/project-files/weak-signal/baseline-beta32/trials.csv"
base = {(r["profile"], r["seed"]): (r["delivered"] == "True", float(r["seconds"]))
        for r in csv.DictReader(open(base_csv))}
rows = {}
for f in glob.glob(f"{arm}/*/result.json"):
    j = json.load(open(f))
    m = re.search(r"call a ([\d.]+) s; message 32000 B ([\d.]+) s", j.get("transfers") or "")
    rows[(j["base"].split("-")[-1], str(j["seed"]))] = (
        bool(m), float(m[1]) + float(m[2]) if m else None, j.get("rf_overlaps") or 0)
for ch in ("MPG", "MPP"):
    keys = sorted(k for k in rows if k[0] == ch)
    both = [k for k in keys if rows[k][0] and base[k][0]]
    ratio = sum(base[k][1] for k in both) / sum(rows[k][1] for k in both) if both else 0
    per = [base[k][1] / rows[k][1] for k in both]
    bpm = 32000 * len(both) / sum(rows[k][1] for k in both) * 60 if both else 0
    print(f"{ch}: {sum(rows[k][0] for k in keys)}/{len(keys)} delivered, overlaps "
          f"{sum(rows[k][2] for k in keys)}, pooled ratio x{ratio:.3f} ({bpm:,.0f} B/min), "
          f"per-draw median x{statistics.median(per):.3f}, range x{min(per):.2f}-x{max(per):.2f}")
