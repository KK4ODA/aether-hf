from pathlib import Path
HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]
RUNS = HERE / 'runs'
import json,glob,os,datetime as dt,sys
root=str(ROOT / 'field/inbox/fmlv')
def t(p): return dt.datetime.strptime(os.path.basename(p)[:16],'%Y%m%d-%H%M%SZ')
listens=sorted(glob.glob(root+'/*/recordings/*_listen.json'))
sends=sorted(glob.glob(root+'/*/recordings/*_send-voice.json'))
for l in listens:
    best=min(sends,key=lambda s:abs((t(s)-t(l)).total_seconds()))
    d=(t(best)-t(l)).total_seconds()
    if abs(d)>60: print('NOPAIR',l); continue
    sj=json.load(open(best)); m=sj['manifest']
    name=os.path.basename(l)[:-5]
    json.dump(m,open(fstr(RUNS)+'/{name}.manifest.json','w'))
    print(name, os.path.basename(best), d, sj.get('level_db'), sj.get('radio'))
