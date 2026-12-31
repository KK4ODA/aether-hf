"""02-overhead.md §15's lines 1-4 and 8 from the lockstep rows (receiver and same-radio views)."""
import json, math, statistics as st, sys, glob, collections
def load(paths):
    out = []
    for p in paths:
        for l in open(p):
            r = json.loads(l)
            if r.get('point_db') is None or r.get('bw', 2300) != 2300: continue
            out.append(r)
    return out
C = load(sys.argv[1].split(',')); B = load(sys.argv[2].split(','))
def key(r): return (r['path'], r['point_db'], r['calls'])
def dedup(rows):  # the latest row of a (point, seed, calls) wins: reruns replace earlier runs
    d = {}
    for r in rows: d[key(r) + (r['seed'],)] = r
    return d
dc, db = dedup(C), dedup(B)
pts = collections.defaultdict(lambda: {'C': [], 'B': []})
for k, r in dc.items(): pts[k[:3]]['C'].append(r)
for k, r in db.items(): pts[k[:3]]['B'].append(r)
med = lambda rs, f: st.median(r[f] for r in rs)
main = 'W4ODA/KK4XYZ'
print('path point  C_med  B_med  ratio  C_snr B_snr  C_xs  B_xs  ovC ovB  n')
fails = []
curve = collections.defaultdict(dict)
for (p, d, c), v in sorted(pts.items(), key=lambda x: (x[0][2] != main, x[0][0], x[0][1])):
    if len(v['C']) < 5 or len(v['B']) < 5: print('incomplete', p, d, c, len(v['C']), len(v['B'])); continue
    mc, mb = med(v['C'], 'goodput_bpm'), med(v['B'], 'goodput_bpm')
    rt = mc / mb if mb else float('nan')
    ovc = sum(r.get('rf_overlaps') or 0 for r in v['C']); ovb = sum(r.get('rf_overlaps') or 0 for r in v['B'])
    print(f"{p} {d:+5.0f} {mc:7.0f} {mb:7.0f} {rt:6.3f} {med(v['C'],'snr_db'):5.2f} {med(v['B'],'snr_db'):5.2f} "
          f"{med(v['C'],'x_same_db'):5.2f} {med(v['B'],'x_same_db'):5.2f} {ovc:3d} {ovb:3d} {c if c != main else ''}")
    if c == main:
        curve[p][d] = (med(v['C'], 'x_same_db'), mc, med(v['B'], 'x_same_db'), mb)
        if p == 'WGN' and d >= 20: pass
        elif mb >= 1000 and rt < 0.95: fails.append(f'line 2 {p} {d:+.0f} x{rt:.3f}')
    if ovc or ovb: fails.append(f'line 8 {p} {d:+.0f} {c}: overlaps C {ovc} B {ovb}')
for p in ('MPG', 'MPP'):
    v = pts[(p, 0.0, main)]; r = med(v['C'], 'goodput_bpm') / med(v['B'], 'goodput_bpm')
    print(f'line 1 {p} 0 dB x{r:.3f}', 'pass' if r >= 1.10 else 'FAIL')
for d in (20.0, 25.0, 30.0):
    cs = [r['goodput_bpm'] for (p, dd, c), v in pts.items() if p == 'WGN' and dd == d for r in v['C']]
    bs = [r['goodput_bpm'] for (p, dd, c), v in pts.items() if p == 'WGN' and dd == d for r in v['B']]
    r = st.median(cs) / st.median(bs)
    print(f'line 4 WGN {d:+.0f} pooled over {len(cs)//5} pairs ({len(cs)}/{len(bs)} trials) x{r:.3f}', 'pass' if r >= 0.97 else 'FAIL')
    if r < 0.97: fails.append(f'line 4 WGN {d:+.0f}')
# line 3: arm C's curve read at beta.40's x_same, log-linear between C's points
for p, c in curve.items():
    xs = sorted((v[0], v[1]) for v in c.values())
    for d, (_, _, xb, gb) in sorted(c.items()):
        lo = [x for x in xs if x[0] <= xb]; hi = [x for x in xs if x[0] >= xb]
        if not lo or not hi: print(f'line 3 {p} {d:+.0f} beta.40 x_same {xb:.2f} outside C curve'); continue
        (x0, g0), (x1, g1) = lo[-1], hi[0]
        g = g0 if x1 == x0 else math.exp(math.log(max(g0,1)) + (math.log(max(g1,1)) - math.log(max(g0,1))) * (xb - x0) / (x1 - x0))
        r = g / gb
        judged = g >= 1000 and gb >= 1000
        print(f'line 3 {p} {d:+.0f} at x_same {xb:.2f}: C {g:.0f} B {gb:.0f} x{r:.3f}', '' if not judged else ('pass' if r >= 0.95 else 'FAIL'))
        if judged and r < 0.95: fails.append(f'line 3 {p} {d:+.0f} x{r:.3f}')
print('FAILS:', fails or 'none')
