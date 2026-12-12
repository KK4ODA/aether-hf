from pathlib import Path
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]
RUNS = HERE / 'runs'
import sys,json,glob,os
sys.path.insert(0,str(ROOT/'tools')); sys.path.insert(0,str(ROOT/'model'))
import numpy as np
from scipy import signal
import fm_bench as fb
FS=48000
def bandp(x,lo,hi):
    f,p=signal.welch(x,fs=FS,nperseg=8192)
    s=(f>=lo)&(f<=hi); return 10*np.log10(np.sum(p[s])*(f[1]-f[0])+1e-30)
for mf in sorted(glob.glob(str(RUNS)+'/*.manifest.json')):
    n=os.path.basename(mf)[:-14]
    if not os.path.exists(f'{RUNS}/{n}.result.json'): continue
    m=fb.Manifest.from_json(open(mf).read())
    w=glob.glob(f'{ROOT}/field/inbox/fmlv/*/recordings/{n}.wav')[0]
    heard=fb._read_wav(w); x=fb.rebuild(m)
    lag0=fb._first_delay(m,heard); pieces=fb._track(x,heard,lag0); slope=fb._clock(pieces)
    al=fb._aligned(heard,len(x),pieces,slope)
    seg=lambda s: al[round(s.start_s*FS):round(s.end_s*FS)]
    fl=seg(m.floor); no=seg(m.noise)
    # peak step
    r=json.load(open(f'{RUNS}/{n}.result.json'))
    best=max((s for s in r['steps'] if s['sndr_db'] is not None),key=lambda s:s['sndr_db'])
    st=[s for s in m.steps if s.level_dbfs==best['level_dbfs']][0]
    pk=al[round((st.start_s+0.5)*FS):round(st.end_s*FS)]
    # hum: 60Hz harmonics share in floor
    f,p=signal.welch(fl,fs=FS,nperseg=48000)
    hum=sum(p[(f>60*k-2)&(f<60*k+2)].sum() for k in range(1,50)); tot=p[(f>20)&(f<3000)].sum()
    print(f"{n[:22]} inband(450-2850): floor {bandp(fl,450,2850):6.1f} nocar {bandp(no,450,2850):6.1f} peakstep {bandp(pk,450,2850):6.1f}  | <300 floor {bandp(fl,20,300):6.1f}  hum share {10*np.log10(hum/tot):5.1f} dB")
