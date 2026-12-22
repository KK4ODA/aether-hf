import sys, math, json, glob, collections
from pathlib import Path
sys.path.insert(0,'/home/user/aether-hf/tools')
import rung_reading as rr, two_sides
from aether_model.link.rate import prior_probability
rows=[]
pairs=[l.split() for l in sys.argv[1:]]
for a,b in pairs:
    master, slave = rr.load_side(Path(a)), rr.load_side(Path(b))
    if rr.role_of(master.doc)=="slave": master,slave=slave,master
    reading = rr.read_session(Path(a), Path(b))
    for d in reading.directions:
        if not any(tx.data for tx in d.txs): continue
        sender, receiver = (master, slave) if d.role=="master" else (slave, master)
        if sender.air.params.bandwidth != rr.WIDE.params.bandwidth if hasattr(rr,'WIDE') else False: pass
        state={'snr':None,'off':{}}
        def watch(tx, ctl, state=state, d=d):
            if state['snr'] is not None:
                for f in tx.data:
                    if f.copy==1 and not f.measure:
                        rows.append(dict(s=d.sender, rung=f.rung, floor=f.floor, snr=state['snr'],
                            off=state['off'].get(f.floor,0.0), det=f.detected, dec=f.decoded,
                            own=f.snr, thr=ctl.thresholds[f.rung], pen=ctl.penalties.get(f.rung,())))
            state['snr']=ctl.snr_db; state['off']=dict(ctl._family)
        rr.replay_sender(sender, receiver, d.txs, d.blocks, watch=watch)
json.dump(rows, open('/home/user/scratch/calib2.json','w'))
print(len(rows))
