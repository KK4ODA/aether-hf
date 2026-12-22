# SPDX-License-Identifier: MIT OR Apache-2.0
"""Project ARSFI Path A bytes a minute from sweep.py CSVs: python project.py FILE...

CALL (s) and OVER (s an exchange) are fitted to the beta.22 Winlink Express run at WGN +30."""
import csv,collections,sys
T={"awgn":{20:44000,25:44000,30:44000},"good":{20:23650,25:31350,30:41250},"poor":{20:24200,25:26400,30:37400}}
CALL,OVER,F=11.0,2.75,1.054
for f in sys.argv[1:]:
    rows=list(csv.DictReader(open(f)))
    by=collections.defaultdict(list)
    for r in rows: by[(r["layout"],r["channel"],float(r["snr"]))].append(r)
    print(f)
    for k in sorted(by,key=lambda k:(k[1],k[2])):
        rs=by[k]; best=max(rs,key=lambda r:int(r["tput_bps"]))
        n=int(rs[0]["frames"])
        orc=sum(max(int(r["raw_bps"])*int(r["per_frame"][i]) for r in rs) for i in range(n))/n
        line=f"  {k[1]} {k[2]:>4} fixed {best['tput_bps']:>5} ({best['bits']}b {best['rate']} {best['decoded']}/{n}) oracle {orc:5.0f}"
        t=T[k[1]].get(int(k[2])) if k[2]==int(k[2]) else None
        for m in (6,12,18):
            eff=m*F/(m*F+OVER)
            bpm=[120000/((120000*8/(x*eff))+CALL)*60 for x in (float(best["tput_bps"]),orc)]
            line+=f" | {m}f {bpm[0]:6.0f}/{bpm[1]:6.0f}"
        if t: line+=f" | target {t}"
        print(line)
