# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2: each fine-pass arm against W0 on the rungs both have, by the baseline's mix (§5a).

    python -I ratios.py FILE.jsonl [...]"""

from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from summarize import FPS, MIX, per_frame  # noqa: E402

rows = {}
for f in sys.argv[1:]:
    for line in open(f):
        r = json.loads(line)
        if "error" not in r and not r.get("long"):
            rows[tuple(r["point"])] = r
for prof in ("MPG", "MPP"):
    for snr in (-1.5, 0.0, 1.5):
        w0 = {k[3]: rows[k] for k in rows if k[0] == "w0" and k[1] == prof and k[2] == snr}
        for arm in sorted({k[0] for k in rows} - {"w0"}):
            a = {k[3]: rows[k] for k in rows if k[0] == arm and k[1] == prof and k[2] == snr}
            common = sorted(set(a) & set(w0))
            if not common:
                continue
            wt = {r: MIX[prof].get(r, 0) for r in common}
            num = sum(wt[r] * per_frame(a[r]) for r in common)
            den = sum(wt[r] * per_frame(w0[r]) for r in common)
            ba = max(per_frame(v) for v in a.values())
            bw = max(per_frame(v) for v in w0.values())
            print(f"{prof} {snr:+4.1f} {arm:11s} mix x{num / den:.3f} on {common}"
                  f" ({sum(wt.values()):.1f} %), {60 * FPS[prof] * num / sum(wt.values()):5.0f}"
                  f" vs {60 * FPS[prof] * den / sum(wt.values()):5.0f};  best x{ba / bw:.3f}")
