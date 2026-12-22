# SPDX-License-Identifier: MIT OR Apache-2.0
"""Sweep proto.run over layouts, modes, channels and SNRs; one CSV row a point, appended as
each finishes.  python sweep.py OUT.csv CHANNEL LAYOUTS [--frames N] [--snrs 15,20,...]"""
import argparse, csv, os, sys
from fractions import Fraction
sys.path.insert(0, os.path.dirname(__file__))
import proto

MODES = [(4, "2/3"), (4, "3/4"), (6, "2/3"), (6, "3/4"), (6, "5/6"), (8, "2/3"), (8, "3/4"), (8, "5/6"), (8, "7/8")]
ap = argparse.ArgumentParser()
ap.add_argument("out"); ap.add_argument("channel"); ap.add_argument("layouts")
ap.add_argument("--frames", type=int, default=30)
ap.add_argument("--snrs", default="15,17.5,20,22.5,25,27.5,30")
ap.add_argument("--modes", default=None)
ap.add_argument("--clip", type=float, default=None)
ap.add_argument("--interp", default="linear")
a = ap.parse_args()
proto.INTERP["kind"] = a.interp
tag = "" if a.interp == "linear" else "-" + a.interp
modes = MODES if a.modes is None else [MODES[int(i)] for i in a.modes.split(",")]
done = set()
if os.path.exists(a.out):
    for r in csv.DictReader(open(a.out)):
        done.add((r["layout"], r["bits"], r["rate"], float(r["snr"])))
f = open(a.out, "a", newline="")
w = None
for lay in a.layouts.split(","):
    for snr in [float(x) for x in a.snrs.split(",")]:
        for m, rate in modes:
            if (lay + tag, str(m), rate, snr) in done:
                continue
            r = proto.run(proto.LAYOUTS[lay], m, Fraction(rate), a.channel, snr, a.frames, a.clip, 7000)
            r["layout"] = lay + tag
            if w is None:
                w = csv.DictWriter(f, fieldnames=list(r))
                if f.tell() == 0:
                    w.writeheader()
            w.writerow(r); f.flush()
            print(lay, snr, m, rate, r["decoded"], r["tput_bps"], flush=True)
