import csv, sys
from collections import defaultdict
from fractions import Fraction
sys.path.insert(0,'/home/user/aether-hf/model')
from aether_model.fm import waveform as wf
P = wf.SCFDE_VOICE
def rate(g):
    mod, r = g.split(); m = {'pi2bpsk':1,'qpsk':2,'psk8':3,'qam16':4,'qam64':6,'qam256':8}[mod]
    return ((int(P.data*m*Fraction(r))-24)//8)*8/P.block_s
LADDER = ['pi2bpsk 1/5','qpsk 1/2','qpsk 2/3','qam16 1/2','qam16 3/4','qam16 5/6','qam64 3/4','qam64 5/6','qam256 3/4','qam256 5/6']
P8 = ['psk8 1/2','psk8 2/3','psk8 3/4','psk8 5/6']
links = sys.argv[2].split(',')
ok = defaultdict(lambda: defaultdict(int))
for fn in ('full.csv', sys.argv[1]):
    for r in csv.DictReader(open(fn)):
        if r['link'] not in links: continue
        for k, v in r.items():
            if k and k.startswith('ok ') and v not in ('', None):
                key = (r['link'], float(r['cnr'])); ok[k[3:]][key] = max(ok[k[3:]][key], int(v))
def env(rungs, key):
    return max(((rate(g)*ok[g].get(key,0)/40, g) for g in rungs), default=(0,None))
passes = {}
for link in links:
    cnrs = sorted({k[1] for g in ok for k in ok[g] if k[0]==link})
    print('\n==', link); best = (0, None, None)
    for c in cnrs:
        b = env(LADDER,(link,c)); w = env(LADDER+P8,(link,c)); x = w[0]/max(b[0],1e-9)
        print(f'  {c:5.1f}  ladder {b[0]:6.0f} {b[1]:11}  +8PSK {w[0]:6.0f} {w[1]:11} x{x:.3f}')
        if x > best[0]: best = (x, c, w[1])
    passes[link] = best
    for g in LADDER+P8:
        pt = None
        for c in sorted(cnrs, reverse=True):
            if ok[g].get((link,c),0) >= 36: pt = c
            else: break
        print(f'    10% {g:11} {pt}')
print('\nS1 best gain per direction:', passes)
print('directions >= x1.10:', sum(1 for v in passes.values() if v[0] >= 1.10))
