# SPDX-License-Identifier: MIT OR Apache-2.0
"""99 % occupied bandwidth and peak-to-average of the stag8 256-QAM frame, by clip target."""
import sys; sys.path.insert(0,'.')
import numpy as np, proto
from fractions import Fraction
from scipy.signal import welch
q=proto.Qam(8); L=proto.LAYOUTS["stag8"]; c=proto.Coder(L,8,Fraction("7/8"))
for clip in (None,7,8,9):
    x=np.concatenate([proto.transmit(L,q.map(c.encode(np.random.default_rng(i))[1]),clip) for i in range(12)])
    f,p=welch(x,8000,nperseg=2048,return_onesided=False); o=np.argsort(f); f,p=f[o],p[o]; cs=np.cumsum(p)/p.sum()
    a=np.abs(x)**2
    print("clip",clip,"99% OBW",round(f[np.searchsorted(cs,.995)]-f[np.searchsorted(cs,.005)]),"Hz  PAPR 99.9%",round(10*np.log10(np.quantile(a,.999)/a.mean()),1),"max",round(10*np.log10(a.max()/a.mean()),1))
