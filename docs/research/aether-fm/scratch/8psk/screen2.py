"""Second pass: every modulation at the pass-line points, skipping rows already in full.csv."""
import sys, csv, time, gzip
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
sys.path.insert(0, '/tmp/psk8')
import screen
from screen import task, REPO
if __name__ == '__main__':
    mods = sys.argv[1].split(','); links = sys.argv[2].split(','); out = Path(sys.argv[3])
    have = set()
    for fn in ('full.csv', str(out)):
        p = Path('/tmp/psk8') / fn if '/' not in fn else Path(fn)
        if p.exists():
            for r in csv.DictReader(open(p)):
                have.add((r['link'], float(r['cnr']), float(r['drive']), float(r['offset']), r['modulation']))
    seen = []
    for r in csv.DictReader(gzip.open(REPO/'bench/baselines/fm_waveform_static.csv.gz','rt')):
        if r['family'] != 'A' or r['link'] not in links or float(r['cnr']) < 9: continue
        k = (r['link'], float(r['cnr']), float(r['drive']), float(r['offset']))
        if k not in seen: seen.append(k)
    jobs = [k + (m,) for l in links for k in seen if k[0] == l for m in mods if k + (m,) not in have]
    print(len(jobs), 'jobs', flush=True)
    rates = {'pi2bpsk':('1/5','1/4','1/3','1/2'),'qpsk':('1/3','1/2','2/3','3/4','5/6'),'qam16':('1/2','2/3','3/4','5/6'),
             'qam64':('2/3','3/4','5/6'),'qam256':('3/4','5/6','7/8'),'psk8':('1/2','2/3','3/4','5/6')}
    keys = ['link','cnr','drive','offset','modulation','snr_db','mer_db','mi'] + [f'ok {m} {r}' for m in rates for r in rates[m]]
    new = not out.exists()
    with out.open('a', newline='') as f, ProcessPoolExecutor(4) as ex:
        w = csv.DictWriter(f, keys, extrasaction='ignore')
        if new: w.writeheader()
        for r in ex.map(task, jobs, chunksize=1):
            w.writerow(r); f.flush()
