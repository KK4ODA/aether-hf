"""Gate 2 fit helpers (ADR-0115): one direction of a radio pair as an FmLinkConfig, the model run
through tools/fm_bench.py, and its steps against a recording's analysis in runs/."""
import sys, json, glob, os, time
from pathlib import Path
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]
RUNS = HERE / 'runs'
sys.path.insert(0, str(ROOT / 'tools')); sys.path.insert(0, str(ROOT / 'model'))
from dataclasses import replace
import numpy as np
import fm_bench as fb
from aether_model.fm import channel as ch

def manifest(name):
    return fb.Manifest.from_json(open(RUNS / f'{name}.manifest.json').read())

def recorded(name):
    return json.load(open(RUNS / f'{name}.result.json'))

def config(p, seed=1):
    tx = ch.TransmitterConfig(gain_db=p['tx_gain'], limiter_smoothness=p.get('tx_p'),
                              emphasis_us=p.get('tx_emph', 750.0),
                              splatter_hz=p.get('tx_lp', 3000.0),
                              highpass_hz=p.get('tx_hp', 300.0), highpass_order=int(p.get('tx_hpo', 3)), splatter_order=int(p.get('tx_lpo', 4)),
                              compressor=(ch.Compressor(threshold=10**(p['comp_thr']/20), ratio=p.get('comp_ratio', 4.0)) if 'comp_thr' in p else None))
    rx = ch.ReceiverConfig(floor_db=p.get('rx_floor'), hum_db=p.get('rx_hum'),
                           emphasis_us=p.get('rx_emph', 750.0),
                           lowpass_hz=p.get('rx_lp', 3000.0), highpass_hz=p.get('rx_hp', 300.0),
                           highpass_order=int(p.get('rx_hpo', 6)), lowpass_order=int(p.get('rx_lpo', 4)), tone_hz=p.get('rx_tone'),
                           gain_db=p['rx_gain'], squelch=(ch.SquelchConfig() if p.get('squelch', True) else None))
    sc = ch.SoundCardConfig(noise_dbfs=p.get('send_noise'))
    rc = ch.SoundCardConfig(noise_dbfs=p.get('rx_noise'))
    return ch.FmLinkConfig(sender_card=sc, transmitter=tx, path=ch.PathConfig(cnr_db=p['cnr']),
                           receiver=rx, receiver_card=rc, seed=seed)

def model(name, p, seed=1):
    m = manifest(name)
    return fb.analyse(m, fb.run_model(m, config(p, seed)))

def table(r):
    s = r.steps if hasattr(r, 'steps') else r['steps']
    return {x['level_dbfs']: (x['sndr_db'], x['heard_dbfs']) for x in s}

def compare(name, r_model, show=True):
    rec = recorded(name); tr = table(rec); tm = table(r_model)
    pk = rec['peak_level_dbfs']
    errs = []; herrs = []
    lines = []
    for lv in sorted(tr):
        a, ha = tr[lv]; b, hb = tm.get(lv, (None, None))
        judged = pk - 15 <= lv <= pk + 6
        if a is not None and b is not None:
            if judged: errs.append(b - a)
            if ha is not None and hb is not None: herrs.append(hb - ha)
        lines.append(f"{lv:6.1f} rec {a if a is None else round(a,1)!s:>6} mod {b if b is None else round(b,1)!s:>6}  heard {ha if ha is None else round(ha,1)!s:>6}/{hb if hb is None else round(hb,1)!s:>6} {'*' if judged else ''}")
    if show: print('\n'.join(lines))
    return np.array(errs), np.array(herrs)
