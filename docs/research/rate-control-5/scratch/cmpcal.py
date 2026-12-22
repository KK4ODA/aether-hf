import json,sys,collections,math
from aether_model.link.rate import prior_probability
for path in sys.argv[1:]:
    rows=[r for r in json.load(open(path)) if not r['floor']]
    print('==',path.split('/')[-1], len(rows))
    by=collections.defaultdict(list)
    for r in rows: by[r['rung']].append(r)
    for g,rs in sorted(by.items()):
        obs=sum(r['dec'] for r in rs)/len(rs)
        snr=sorted(r['snr'] for r in rs)[len(rs)//2]
        aw=sum(prior_probability(r['snr'],r['thr'],tuple(r['pen']),0.5,1.0) for r in rs)/len(rs)
        fm=sum(prior_probability(r['snr']+1,r['thr'],tuple(r['pen']),0.5,None) for r in rs)/len(rs)
        f3=sum(prior_probability(r['snr']+3,r['thr'],tuple(r['pen']),0.5,None) for r in rs)/len(rs)
        print(f" rung {g:2} n {len(rs):4} med snr {snr:5.1f} obs {obs:.2f} awgn-1 {aw:.2f} mean+1 {fm:.2f} mean+3 {f3:.2f}")
