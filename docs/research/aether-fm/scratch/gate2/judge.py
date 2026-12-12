import sys, json, numpy as np, fitlib as F
name = sys.argv[1]; p = json.loads(sys.argv[2]) if sys.argv[2].startswith('{') else json.load(open(sys.argv[2]))['p']
if len(sys.argv) > 3: p.update(json.loads(sys.argv[3]))
r = F.model(name, p); rec = F.recorded(name)
e, h = F.compare(name, r)
print('SNDR err judged: max', np.abs(e).max().round(2), 'n>2dB', int((np.abs(e) > 2).sum()), 'of', len(e))
print('peak drive rec', rec['peak_level_dbfs'], 'mod', round(r.peak_level_dbfs, 2), ' peak sndr', rec['peak_sndr_db'], round(r.peak_sndr_db, 2))
print('floor rec', rec['floor_db'], 'mod', round(r.floor_db, 2), ' nocarrier rec', rec['noise_db'], 'mod', round(r.noise_db, 2))
rh = np.array(rec['response_hz']); rd = np.array(rec['response_db']); md = np.interp(rh, r.response_hz, r.response_db)
ok = rd > max(rd) - 20
for f in (200, 300, 400, 500, 700, 1000, 1500, 2000, 2500, 3000, 3300):
    i = int(np.argmin(abs(rh - f))); print(f, round(rd[i], 1), round(md[i], 1), end=' | ')
d = (md - rd)[ok]; print('\nresponse err within 20 dB (1 kHz bin): max', np.abs(d).max().round(1), 'at', rh[ok][np.argmax(np.abs(d))])
mid = (rh >= 700) & (rh <= 1300); off = float(np.median((md - rd)[mid])); d2 = (md - rd - off)[ok]
print('response err within 20 dB (700-1300 Hz median):', np.abs(d2).max().round(1), 'at', rh[ok][np.argmax(np.abs(d2))])
