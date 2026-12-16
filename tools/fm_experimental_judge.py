# SPDX-License-Identifier: MIT OR Apache-2.0
"""The experimental waveforms' criteria (docs/research/aether-fm/12-experimental-waveforms.md §4)
read from ``fm_waveform_bench.py grid --scan-each`` output.

    python tools/fm_experimental_judge.py k.csv --rate r.csv

``k.csv`` holds family A at 2 000 Bd with the shipped modulations and the experimental ones;
``r.csv`` the 2 400 Bd families. Each has its ``-drive.csv`` sibling, the drive scans.

- L0 is the shipped ladder at 2 000 Bd, L_K the APSK ladder, L_R L0's rungs at 2 400 Bd;
- E1: the candidate's envelope over L0's, averaged over CNR 12 to 24 dB, at least 1.05 on two of
  the four directions as recorded or on three of the four radios alone;
- E2: the candidate's envelope at least 0.97 of L0's at every CNR from 9 to 30 dB on every link;
- E3: on each radio alone, each APSK's drive window at least its QAM's and its peak MER no more
  than 0.5 dB under it (8-PSK against 16-QAM);
- P: 8-PSK 3/4 enters if it passes E3 and widens the window by 3 dB on two radios alone.
"""

from __future__ import annotations

import argparse
import csv
import sys
from collections import defaultdict
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import fm_waveform_judge as wj
from aether_model.fm import coding as cd

Row = dict[str, str]

L0 = tuple(r.name for r in cd.LADDER)
SWAPS = {
    "qam16 3/4": "apsk16 3/4",
    "qam16 5/6": "apsk16 5/6",
    "qam64 3/4": "apsk64 3/4",
    "qam64 5/6": "apsk64 5/6",
}
L_K = (*(SWAPS.get(n, n) for n in L0), "apsk32 3/4", "apsk32 5/6")
PAIRS = {"apsk16": "qam16", "apsk32": "qam64", "apsk64": "qam64", "psk8": "qam16"}
"""Each experimental constellation and the QAM E3 holds it to: of its order, or for 32-APSK
the next QAM up, whose window the APSK must at least keep."""

GAIN, NO_HARM, MER_SLACK, P_WIDER = 1.05, 0.97, 0.5, 3.0


def envelope(rows: list[Row], ladder: tuple[str, ...]) -> dict[tuple[str, float], float]:
    """(link, CNR) to the most any of the ladder's rungs delivers at any drive."""
    out: dict[tuple[str, float], float] = defaultdict(float)
    for r in rows:
        key = (r["link"], float(r["cnr"]))
        for rung in wj.rungs_in([r]):
            if rung in ladder:
                d = wj.delivered(r, rung)
                if d is not None:
                    out[key] = max(out[key], d)
    return out


def ratios(
    cand: dict[tuple[str, float], float], base: dict[tuple[str, float], float], link: str
) -> dict[float, float]:
    out = {}
    for (lk, c), b in base.items():
        if lk == link and b > 0:
            out[c] = cand.get((lk, c), 0.0) / b
    return out


def e1_e2(name: str, cand: dict, base: dict, links: list[str]) -> tuple[bool, bool, float]:
    print(f"{name}: envelope over L0's")
    gains: dict[str, float] = {}
    harm_ok = True
    for lk in links:
        rs = ratios(cand, base, lk)
        mid = [v for c, v in rs.items() if 12 <= c <= 24]
        span = {c: v for c, v in rs.items() if 9 <= c <= 30}
        mean = float(np.mean(mid)) if mid else float("nan")
        worst = min(span.items(), key=lambda x: x[1]) if span else (float("nan"), float("nan"))
        gains[lk] = mean
        ok = worst[1] >= NO_HARM
        harm_ok &= ok
        print(
            f"  {lk:22s} mean 12-24 dB {mean:5.3f}  worst 9-30 dB {worst[1]:5.3f} at {worst[0]:g}"
            f" ({'ok' if ok else 'MISS'})"
        )
    rec = [v for k, v in gains.items() if wj.recorded(k) and "/" not in k]
    alone = [v for k, v in gains.items() if k.endswith("/radio")]
    e1 = sum(v >= GAIN for v in rec) >= 2 or sum(v >= GAIN for v in alone) >= 3
    pooled = float(np.mean(rec + alone)) if rec + alone else float("nan")
    print(
        f"  E1 {'pass' if e1 else 'MISS'} ({sum(v >= GAIN for v in rec)} of 4 as recorded,"
        f" {sum(v >= GAIN for v in alone)} of 4 alone at >= {GAIN});"
        f" E2 {'pass' if harm_ok else 'MISS'}; mean over the eight {pooled:.3f}"
    )
    return e1, harm_ok, pooled


def window_and_peak(rows: list[Row], scan: list[Row], mod: str, link: str) -> tuple[float, float]:
    """The drive window (W3) and the peak MER over drive at the scan's top CNR, one
    modulation's own scan and its own rungs' required MER."""
    req = {
        n: v
        for n, v in wj.required_mer([r for r in rows if wj.recorded(r["link"])], "A").items()
        if n.split()[0] == mod
    }
    pts = [r for r in scan if r["modulation"] == mod]
    w = wj.drive_window(pts, req, "A", link)
    mine = [r for r in pts if r["link"] == link and r["mer_db"] not in ("", "nan")]
    top = max(float(r["cnr"]) for r in mine)
    peak = max(float(r["mer_db"]) for r in mine if float(r["cnr"]) == top)
    return w, peak


def e3(rows: list[Row], scan: list[Row], links: list[str]) -> dict[str, tuple[bool, int]]:
    print("E3: drive window and peak MER at the top CNR, radios alone (own scan)")
    out = {}
    for mod, qam in PAIRS.items():
        ok, wider = True, 0
        for lk in (k for k in links if k.endswith("/radio")):
            wa, pa = window_and_peak(rows, scan, mod, lk)
            wq, pq = window_and_peak(rows, scan, qam, lk)
            good = wa >= wq and pa >= pq - MER_SLACK
            ok &= good
            wider += wa - wq >= P_WIDER
            print(
                f"  {mod:7s} vs {qam:6s} {lk:22s} window {wa:4.1f} vs {wq:4.1f} dB,"
                f" peak MER {pa:5.1f} vs {pq:5.1f} dB ({'ok' if good else 'MISS'})"
            )
        out[mod] = (ok, wider)
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("k", type=Path)
    ap.add_argument("--rate", type=Path)
    a = ap.parse_args()
    rows = wj.rows_of(a.k)
    scan = list(csv.DictReader(a.k.with_name(a.k.stem + "-drive.csv").open()))
    links = sorted({r["link"] for r in rows})
    base = envelope(rows, L0)
    k1, k2, _ = e1_e2("L_K (APSK)", envelope(rows, L_K), base, links)
    lim = e3(rows, scan, links)
    k3 = all(lim[m][0] for m in ("apsk16", "apsk32", "apsk64"))
    print(f"K enters: {k1 and k2 and k3} (E1 {k1}, E2 {k2}, E3 {k3})")
    p_ok, p_wider = lim["psk8"]
    print(f"P (8-PSK 3/4) enters: {p_ok and p_wider >= 2} (E3 {p_ok}, wider on {p_wider} radios)")
    if a.rate:
        rrows = wj.rows_of(a.rate)
        for fam in sorted({r["family"] for r in rrows}):
            fr = [r for r in rrows if r["family"] == fam]
            cand = envelope(fr, L0)
            rlinks = sorted({r["link"] for r in fr})
            e1_e2(f"L_R {fam}", cand, base, rlinks)


if __name__ == "__main__":
    main()
