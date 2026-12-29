"""Paired no-loss judge: study 2 run against study 3's switch-off runs (beta.32).
usage: nolossjudge.py PART NEW.csv OLD.csv"""
import csv, re, sys, statistics, collections
part, new, old = sys.argv[1:4]
def rows(p):
    out = {}
    for r in csv.DictReader(open(p)):
        out[(r['base'], r['seed'])] = r
    return out
N, O = rows(new), rows(old)
keys = sorted(set(N) & set(O))
print(f"{part}: {len(N)} new runs, {len(O)} reference runs, {len(keys)} paired")
fails = [k for k in keys if N[k]['pass'] != 'True']
ofails = [k for k in keys if O[k]['pass'] != 'True']
ov = sum(int(N[k]['rf_overlaps'] or 0) for k in keys)
oov = sum(int(O[k]['rf_overlaps'] or 0) for k in keys)
print(f"  passed {len(keys)-len(fails)}/{len(keys)} (reference {len(keys)-len(ofails)}/{len(keys)}); radiated overlaps {ov} (reference {oov})")
for k in fails: print("   new fail:", k, N[k]['why'][:120])
def msg_time(r):
    t = 0.0; b = 0
    for m in re.finditer(r'(call \w+|message (\d+) B) ([\d.]+) s', r['transfers']):
        t += float(m.group(3))
        if m.group(2): b += int(m.group(2))
    return b, t
if part == 'speed':
    by = collections.defaultdict(lambda: [0, 0.0, 0, 0.0])
    for k in keys:
        if N[k]['pass'] != 'True' or O[k]['pass'] != 'True': continue
        bn, tn = msg_time(N[k]); bo, to = msg_time(O[k])
        a = by[k[0]]; a[0] += bn; a[1] += tn; a[2] += bo; a[3] += to
    tot = [0, 0.0, 0, 0.0]
    for base, a in sorted(by.items()):
        rn, ro = a[0]/a[1]*60, a[2]/a[3]*60
        print(f"  {base}: {rn:,.0f} vs {ro:,.0f} B/min = x{rn/ro:.3f}")
        for i in range(4): tot[i] += a[i]
    print(f"  pooled: x{(tot[0]/tot[1])/(tot[2]/tot[3]):.3f}")
else:
    rat = [float(N[k]['air_s'])/float(O[k]['air_s']) for k in keys
           if N[k]['pass'] == 'True' and O[k]['pass'] == 'True']
    print(f"  air ratio new/old: median x{statistics.median(rat):.3f}, mean x{statistics.mean(rat):.3f}, n {len(rat)}")
    per = collections.defaultdict(list)
    for k in keys:
        if N[k]['pass'] == 'True' and O[k]['pass'] == 'True':
            per[k[0]].append(float(N[k]['air_s'])/float(O[k]['air_s']))
    for b, v in sorted(per.items()):
        print(f"   {b}: median x{statistics.median(v):.3f} ({len(v)})")
