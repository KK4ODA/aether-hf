import csv, re, sys, statistics as st, collections
def load(p):
    rows={}
    try:
        for r in csv.DictReader(open(p)):
            rows[(r['base'], r['seed'])]=r
    except FileNotFoundError: pass
    return rows
def metric(r):
    # largest transfer's seconds, else file_bps
    tr=r.get('transfers') or ''
    best=None
    for m in re.finditer(r'(\w+) (\d+) B ([\d.]+) s', tr):
        b=int(m.group(2)); s=float(m.group(3))
        if best is None or b>best[0]: best=(b,s)
    return best
for kind in sys.argv[1:]:
    A=load(f'/home/user/runs/base-{kind}.csv'); B=load(f'/home/user/runs/{__import__("os").environ.get("ARM","cand")}-{kind}.csv')
    by=collections.defaultdict(list)
    for k in sorted(set(A)&set(B)): by[k[0]].append(k)
    print(f"== {kind}: scenario | n | pass base/cand | median metric base, cand, paired ratio | air base, cand | rf overlaps")
    for sc,ks in by.items():
        pa=sum(A[k]['pass']=='True' for k in ks); pb=sum(B[k]['pass']=='True' for k in ks)
        ratios=[]; ma=[]; mb=[]; ra=[]; rb=[]
        for k in ks:
            a=metric(A[k]); b=metric(B[k])
            if a and b and a[0]==b[0]: ratios.append(b[1]/a[1]); ma.append(a[1]); mb.append(b[1])
            if A[k]['file_bps'] not in ('','None'): ra.append(float(A[k]['file_bps']))
            if B[k]['file_bps'] not in ('','None'): rb.append(float(B[k]['file_bps']))
        air=lambda R:st.median(float(R[k]['air_s']) for k in ks)
        ov=sum(int(A[k]['rf_overlaps'] or 0) for k in ks), sum(int(B[k]['rf_overlaps'] or 0) for k in ks)
        s=f"{sc:36} {len(ks):2} {pa}/{pb} "
        if ratios: s+=f"t {st.median(ma):6.1f} {st.median(mb):6.1f} x{st.median(ratios):.3f} [{min(ratios):.2f}-{max(ratios):.2f}] "
        if ra and rb: s+=f"file_bps {st.median(ra):.0f} {st.median(rb):.0f} "
        s+=f"air {air(A):.0f} {air(B):.0f} ov {ov}"
        print(s)
