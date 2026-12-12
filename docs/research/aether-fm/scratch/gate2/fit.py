"""Fit one direction: python fit.py NAME KEYS... --fixed JSON --start JSON"""
import sys, json, numpy as np, fitlib as F
from scipy.optimize import minimize
name = sys.argv[1]; keys = sys.argv[2].split(','); fixed = json.loads(sys.argv[3]); start = json.loads(sys.argv[4])
out = sys.argv[5]
import os
RESP = os.environ.get('RESP') == '1'
best = [1e9, None]
def cost(v):
    p = dict(fixed); p.update(dict(zip(keys, v)))
    if 'tx_p' in p and p['tx_p'] is not None and p['tx_p'] < 0.3: return 1e6
    try:
        r = F.model(name, p)
    except Exception as e:
        return 1e6
    e, h = F.compare(name, r, show=False)
    rec = F.recorded(name)
    c = float(np.sum(np.clip(np.abs(e), 0, 10) ** 2) + 0.3 * np.sum(np.clip(np.abs(h), 0, 10) ** 2) + 4 * (r.floor_db - rec['floor_db']) ** 2)
    if RESP:
        rh = np.array(rec['response_hz']); rd = np.array(rec['response_db']); ok = rd > rd.max() - 20
        d = (np.interp(rh, r.response_hz, r.response_db) - rd)[ok]; c += float(np.sum(d ** 2) / 4 + 5 * np.abs(d).max() ** 2)
    if c < best[0]:
        best[0] = c; best[1] = p
        json.dump({'cost': c, 'p': p}, open(out, 'w'))
        print(round(c, 2), {k: round(p[k], 2) for k in keys}, flush=True)
    return c
x0 = [start[k] for k in keys]
minimize(cost, x0, method='Nelder-Mead', options={'maxfev': int(sys.argv[6]) if len(sys.argv) > 6 else 70, 'initial_simplex': None, 'xatol': 0.2, 'fatol': 0.5})
