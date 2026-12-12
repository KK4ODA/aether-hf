import sys, json, numpy as np, fitlib as F
p = json.load(open(F.HERE / 'fit-A4.json'))['p']; name = sys.argv[1]; att = float(sys.argv[2])
for off in [float(x) for x in sys.argv[3].split(',')]:
    q = dict(p, cnr=off - att)
    try:
        r = F.model(name, q)
    except BaseException as e:
        print(name[:16], att, off, 'NOT HEARD', str(e)[:60], flush=True); continue
    try:
        rec = F.recorded(name); e, h = F.compare(name, r, show=False)
        print(name[:16], att, off, 'peak', round(r.peak_sndr_db,1), 'rec', rec['peak_sndr_db'], 'drive', round(r.peak_level_dbfs,1), rec['peak_level_dbfs'], 'maxerr', np.abs(e).max().round(1), 'n>2', int((np.abs(e)>2).sum()), len(e), 'mean', e.mean().round(1), flush=True)
    except FileNotFoundError:
        print(name[:16], att, off, 'heard: peak', round(r.peak_sndr_db,1), flush=True)
