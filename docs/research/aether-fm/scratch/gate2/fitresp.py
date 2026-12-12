import sys, json, numpy as np, fitlib as F
from scipy.optimize import minimize
name, base, keys, start, out = sys.argv[1], sys.argv[2], sys.argv[3].split(','), json.loads(sys.argv[4]), sys.argv[5]
p0 = json.load(open(base))['p']; rec = F.recorded(name)
rh = np.array(rec['response_hz']); rd = np.array(rec['response_db']); ok = rd > rd.max() - 20
best = [1e9]
def cost(v):
    p = dict(p0); p.update(dict(zip(keys, v)))
    r = F.model(name, p); md = np.interp(rh, r.response_hz, r.response_db)
    d = (md - rd)[ok]; c = float(np.sum(d ** 2) + 20 * np.abs(d).max() ** 2)
    if c < best[0]:
        best[0] = c; json.dump({'cost': c, 'max': float(np.abs(d).max()), 'p': p}, open(out, 'w'))
        print(round(c, 1), round(float(np.abs(d).max()), 2), dict(zip(keys, np.round(v, 0))), flush=True)
    return c
minimize(cost, [start[k] for k in keys], method='Nelder-Mead', options={'maxfev': 40, 'xatol': 5, 'fatol': 1})
