import sys; sys.path.insert(0,'tools')
import c1_replay as c
import rung_reading as rr
orig = rr.replay_sender
def patched(sender, receiver, txs, blocks, watch=None):
    def w(tx, ctl):
        if watch: watch(tx, ctl)
        if tx.data:
            v = {m: round(ctl.value(m),1) for m in ctl.modes if 3 <= m <= 10}
            pr = {m: round(ctl._prior_p(m, ctl.snr_db),2) for m in (5,6,7,9)} if ctl.snr_db is not None else {}
            print(f"t={tx.key:6.1f} choice={ctl.modes[ctl._index]} try={ctl._probing} snr={ctl.snr_db and round(ctl.snr_db,2)} ofs={round(ctl._family.get(False,0),2)} fl={round(ctl._family.get(True,0),2)} wait5={round(ctl._since_probe.get(5,0),1)}/{round(ctl._wait_s(5),1)} vals={v} p={pr}")
    return orig(sender, receiver, txs, blocks, watch=w)
rr.replay_sender = patched
sys.argv = ['c1_replay', *sys.argv[1:]]
c.main()
