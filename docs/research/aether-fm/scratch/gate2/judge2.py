"""Gate 2 judged with the amended criteria (ADR-0115 §3, amendment of 2026-12-12).

python judge2.py [--jobs N]   prints one line per run and writes judged2.json

The four criteria, as amended:
1. SNDR within 2 dB on every judged step (15 dB under the recording's peak drive to 6 dB over),
   a spoiled step left out and counted. A step is spoiled when its SNDR, or its heard level,
   lies more than 3 dB from both neighbours on the same side, or when `analyse` could not
   measure it.
2. Drive at the peak: the 1 dB-down edges of the SNDR curve (a 3-step running median over the
   steps not spoiled) within 2 dB each. An edge past the end of the sequence agrees with
   another past the same end.
3. The response within 2 dB, both normalised by their median difference over 700-1300 Hz,
   wherever the recording is within 20 dB of its own peak and the direction's repeat recordings
   agree within 2 dB. A direction recorded once takes the bins its receiving station's other
   direction repeats; one with neither is judged on every bin.
4. The audio floor within 2 dB, the sender's sound-card noise set once a session.
"""
import json, sys
import numpy as np
import fitlib as F
from multiprocessing import Pool

# direction: (fit file, runs as (name, CNR dB, session))
DIRECTIONS = {
    'mountain to home': ('fit-A7.json', [
        ('20261211-015954Z_KK4ODA_listen', 46, 1), ('20261211-001702Z_KK4ODA_listen', 46, 1),
        ('20261211-001951Z_KK4ODA_listen', 46, 1), ('20261211-020747Z_KK4ODA_listen', 16, 1),
        ('20261211-014552Z_KK4ODA_listen', 6, 1), ('20261211-204001Z_KK4ODA_listen', 6, 2),
        ('20261211-234613Z_KK4ODA_listen', 6, 2), ('20261211-015439Z_KK4ODA_listen', -4, 1)]),
    'home to mountain': ('fit-B7.json', [
        ('20261211-012800Z_WD5EMA_listen', 45, 1), ('20261211-001423Z_WD5EMA_listen', 45, 1),
        ('20261211-231825Z_WD5EMA_listen', 45, 2)]),
    'mountain to IC-9700': ('fit-C7.json', [('20261211-235909Z_KK4ODA_listen', 45, 3)]),
    'IC-9700 to mountain': ('fit-D7.json', [('20261212-000350Z_WD5EMA_listen', 45, 3)]),
}
# repeat recordings per direction (the 0 dB runs), and whose repeats a once-recorded one takes
REPEATS = {'mountain to home': ['20261211-015954Z_KK4ODA_listen', '20261211-001702Z_KK4ODA_listen',
                                '20261211-001951Z_KK4ODA_listen'],
           'home to mountain': ['20261211-012800Z_WD5EMA_listen', '20261211-001423Z_WD5EMA_listen',
                                '20261211-231825Z_WD5EMA_listen']}
BORROWS = {'IC-9700 to mountain': 'home to mountain'}  # both received at the mountain


def normalised(hz, db):
    hz, db = np.asarray(hz), np.asarray(db)
    return db - np.median(db[(hz >= 700) & (hz <= 1300)])


def repeat_mask(direction):
    names = REPEATS.get(direction) or REPEATS.get(BORROWS.get(direction, ''))
    if not names:
        return None
    curves = [normalised(F.recorded(n)['response_hz'], F.recorded(n)['response_db']) for n in names]
    c = np.array(curves)
    return (c.max(0) - c.min(0)) <= 2.0


def spoiled(steps):
    """Indices of steps left out: unmeasured, or 3 dB off both neighbours on the same side."""
    out = set()
    for i, s in enumerate(steps):
        if s['sndr_db'] is None or s['heard_dbfs'] is None:
            out.add(i)
    for key in ('sndr_db', 'heard_dbfs'):
        v = [s[key] for s in steps]
        for i in range(1, len(v) - 1):
            if None in (v[i - 1], v[i], v[i + 1]):
                continue
            a, b = v[i] - v[i - 1], v[i] - v[i + 1]
            if (a > 3 and b > 3) or (a < -3 and b < -3):
                out.add(i)
    return out


def edges(steps, left):
    """The 1 dB-down edges of the smoothed SNDR curve, None where past the sequence's end."""
    pts = [(s['level_dbfs'], s['sndr_db']) for i, s in enumerate(steps) if i not in left]
    lv = np.array([p[0] for p in pts]); y = np.array([p[1] for p in pts])
    sm = np.array([np.median(y[max(0, i - 1):i + 2]) for i in range(len(y))])
    k = int(np.argmax(sm)); top = sm[k] - 1.0
    lo = hi = None
    for i in range(k, 0, -1):
        if sm[i - 1] < top:
            lo = float(np.interp(top, [sm[i - 1], sm[i]], [lv[i - 1], lv[i]])); break
    for i in range(k, len(sm) - 1):
        if sm[i + 1] < top:
            hi = float(np.interp(top, [sm[i + 1], sm[i]], [lv[i + 1], lv[i]])); break
    return lo, hi, float(sm[k])


def edge_ok(a, b):
    return (a is None and b is None) or (a is not None and b is not None and abs(a - b) <= 2.0)


def judge(job):
    direction, fit, name, cnr, session = job
    p = dict(json.load(open(fit))['p']); p['cnr'] = cnr
    try:
        rec = F.recorded(name)
    except FileNotFoundError:  # `analyse` found no marker: the radio heard nothing
        rec = None
    try:
        mod = F.model(name, p)
    except BaseException:
        mod = None
    heard_rec = rec is not None and any(s['sndr_db'] is not None for s in rec['steps'])
    if mod is None or not heard_rec:
        return dict(direction=direction, run=name, cnr=cnr, session=session,
                    heard=[heard_rec, mod is not None])
    rs, ms = rec['steps'], [dict(s) for s in mod.steps]
    left = spoiled(rs)
    pk = rec['peak_level_dbfs']
    errs = []
    for i, (a, b) in enumerate(zip(rs, ms)):
        if i in left or not (pk - 15 <= a['level_dbfs'] <= pk + 6):
            continue
        if b['sndr_db'] is None:
            errs.append((a['level_dbfs'], 99.0)); continue
        errs.append((a['level_dbfs'], b['sndr_db'] - a['sndr_db']))
    bad = [(lv, round(e, 1)) for lv, e in errs if abs(e) > 2]
    rlo, rhi, rtop = edges(rs, left)
    mlo, mhi, mtop = edges(ms, spoiled(ms))
    rh = np.array(rec['response_hz']); rd = np.array(rec['response_db'])
    md = np.interp(rh, mod.response_hz, mod.response_db)
    d = normalised(rh, md) - normalised(rh, rd)
    ok = rd > rd.max() - 20
    mask = repeat_mask(direction)
    judged = ok & mask if mask is not None else ok
    worst = int(np.argmax(np.abs(np.where(judged, d, 0))))
    worst_all = int(np.argmax(np.abs(np.where(ok, d, 0))))
    return dict(direction=direction, run=name, cnr=cnr, session=session, heard=[True, True],
                steps_judged=len(errs), steps_left=sorted(rs[i]['level_dbfs'] for i in left),
                sndr_bad=bad,
                edges_rec=[rlo, rhi], edges_mod=[mlo, mhi], peak_sndr=[round(rtop, 1), round(mtop, 1)],
                edges_ok=edge_ok(rlo, mlo) and edge_ok(rhi, mhi),
                floor=[rec['floor_db'], round(mod.floor_db, 2)],
                floor_ok=abs(mod.floor_db - rec['floor_db']) <= 2,
                response=[round(float(abs(d[worst])), 1), float(rh[worst])],
                response_all=[round(float(abs(d[worst_all])), 1), float(rh[worst_all])],
                bins_judged=int(judged.sum()), bins_in_20=int(ok.sum()))


if __name__ == '__main__':
    jobs = [(dname, fit, n, c, s) for dname, (fit, runs) in DIRECTIONS.items() for n, c, s in runs]
    n = int(sys.argv[sys.argv.index('--jobs') + 1]) if '--jobs' in sys.argv else 3
    with Pool(n) as pool:
        out = pool.map(judge, jobs)
    json.dump(out, open('judged2.json', 'w'), indent=1)
    for r in out:
        print(json.dumps(r))
