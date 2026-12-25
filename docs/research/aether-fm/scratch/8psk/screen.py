"""Screen: 8-PSK rungs on Aether FM's waveform bench (scratch; see docs/research/aether-fm/12-8psk.md)."""
import math, sys, csv, time
from fractions import Fraction
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import numpy as np
REPO = Path('/home/user/aether-hf')
sys.path.insert(0, str(REPO / 'model')); sys.path.insert(0, str(REPO / 'tools'))
from aether_model.fm import coding as cd

def _patch():
    cd.BITS['psk8'] = 3
    orig = cd._points
    def pts(name):
        if name == 'psk8':
            k = np.arange(8); g = k ^ (k >> 1)
            out = np.empty(8, dtype=np.complex128); out[g] = np.exp(2j*np.pi*k/8); return out
        return orig(name)
    cd._points = pts
    cd.constellation.cache_clear()
    cd.CANDIDATE_RUNGS = cd.CANDIDATE_RUNGS + tuple(cd.Rung('psk8', Fraction(r)) for r in ('1/2','2/3','3/4','5/6'))
_patch()
import fm_waveform_bench as wb
wb.cd = cd

def task(args):
    link, cnr, drive, offset, mod = args
    _patch(); wb.cd = cd
    r = wb.run(wb.Point('A', link, cnr, drive, mod, codewords=40, seed=1))
    r['offset'] = offset
    return r

if __name__ == '__main__':
    import csv as _c, gzip
    mods = sys.argv[1].split(',')
    links = sys.argv[2].split(',') if len(sys.argv) > 2 and sys.argv[2] else None
    seen = []
    for r in _c.DictReader(gzip.open(REPO/'bench/baselines/fm_waveform_static.csv.gz','rt')):
        if r['family'] != 'A' or (links and r['link'] not in links): continue
        k = (r['link'], float(r['cnr']), float(r['drive']), float(r['offset']))
        if k not in seen: seen.append(k)
    lim = int(sys.argv[3]) if len(sys.argv) > 3 and sys.argv[3] else None
    jobs = [k + (m,) for k in seen for m in mods]
    if lim: jobs = jobs[:lim]
    out = Path(sys.argv[4] if len(sys.argv) > 4 else '/tmp/psk8/out.csv')
    jobs = [j for j in jobs if j[1] >= 9.0]
    t = time.time(); n = 0
    keys = ['link','cnr','drive','offset','modulation','snr_db','mer_db','mi'] + [f'ok {m} {r}' for m in ('psk8','qam16') for r in ('1/2','2/3','3/4','5/6')]
    with out.open('w', newline='') as f, ProcessPoolExecutor(4) as ex:
        w = csv.DictWriter(f, keys, extrasaction='ignore'); w.writeheader()
        for r in ex.map(task, jobs, chunksize=1):
            w.writerow(r); f.flush(); n += 1
    print(n, 'rows', round(time.time()-t,1), 's')
