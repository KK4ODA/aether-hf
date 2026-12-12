"""ADR-0116 §4's criteria read from ``fm_waveform_bench.py grid`` output.

    python tools/fm_waveform_judge.py static.csv --fading rayleigh-13.5.csv ... [--floor C]

The grid file holds, for each family, link, modulation and CNR, five drives around the best;
its ``-drive.csv`` sibling holds the drive scans. From them:

- the delivery envelope at each CNR: the most payload a second any rung delivers at any drive
  (a rung's payload rate times the share of its codewords decoded);
- W1: A's envelope over B's at every CNR from 9 to 30 dB, static, on each link;
- W2: each family's peak MER over the drive, through the recorded radios at the top CNR;
- W3: the drive window, the span of the drive scan over which the envelope predicted from the
  scan's SNR stays within 10 % of its best;
- W4: the CNR where each family's lowest rung reaches 10 % block error, on each fading file;
- W5: what the lowest rung delivers at CNR 8 dB (between the 7.5 and 9 dB points);
- the floor (§4.3): C's lowest rung's 10 % CNR against A's;
- the ladder (§4.4): each rung's required MER (10 % block error, pooled over the radio links)
  and the rungs a ladder keeps.
"""

from __future__ import annotations

import argparse
import csv
import math
import sys
from collections import defaultdict
from fractions import Fraction
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import fm_waveform_bench as wb
from aether_model.fm import coding as cd
from aether_model.fm import profiles as pf

Row = dict[str, str]
BLER = 0.1


def recorded(link: str) -> bool:
    """A recorded radio link, with its station cards' noise or without (``/radio``)."""
    return link.split("/")[0] in pf.RADIOS


def rows_of(path: Path) -> list[Row]:
    with path.open() as f:
        return [r for r in csv.DictReader(f) if r["mer_db"] not in ("", "nan")]


def _rung(name: str) -> cd.Rung:
    mod, rate = name.split()
    return cd.Rung(mod, Fraction(rate))


def rate_bps(family: str, link: str, rung_name: str) -> float:
    """A rung's payload a second in a long transmission."""
    params = wb.numerology(family, link)
    rung = _rung(rung_name)
    return wb.payload_bits(family, rung, params) / wb.codeword_seconds(family, params)


def rungs_in(rows: list[Row]) -> list[str]:
    return [k[3:] for k in rows[0] if k.startswith("ok ")] if rows else []


def delivered(r: Row, rung: str) -> float | None:
    v = r.get("ok " + rung, "")
    if not v:
        return None
    return int(v) / int(r["codewords"]) * rate_bps(r["family"], r["link"], rung)


def envelope(rows: list[Row]) -> dict[tuple[str, str, float], float]:
    """(family, link, CNR) to the best delivery over drive and rung."""
    out: dict[tuple[str, str, float], float] = defaultdict(float)
    for r in rows:
        key = (r["family"], r["link"], float(r["cnr"]))
        for rung in rungs_in([r]):
            d = delivered(r, rung)
            if d is not None:
                out[key] = max(out[key], d)
    return out


def best_bler(rows: list[Row], family: str, rung: str) -> dict[float, float]:
    """A rung's block error rate at each CNR, at the drive that delivers it best."""
    by: dict[float, float] = {}
    for r in rows:
        if r["family"] != family or not r.get("ok " + rung):
            continue
        b = 1 - int(r["ok " + rung]) / int(r["codewords"])
        c = float(r["cnr"])
        by[c] = min(by.get(c, 1.0), b)
    return by


def cnr_at(by: dict[float, float], target: float = BLER) -> float | None:
    """The lowest CNR from which the rate stays at or under ``target``, interpolated."""
    cs = sorted(by)
    if not cs:
        return None
    k = len(cs)
    while k > 0 and by[cs[k - 1]] <= target:
        k -= 1
    if k == len(cs):
        return None
    if k == 0:
        return cs[0]
    lo, hi = cs[k - 1], cs[k]
    blo, bhi = by[lo], by[hi]
    if blo == bhi:
        return hi
    return lo + (blo - target) / (blo - bhi) * (hi - lo)


def lowest_rung(family: str) -> str:
    return "fsk4 1/5" if family == "C" else "pi2bpsk 1/5"


def required_mer(rows: list[Row], family: str) -> dict[str, float]:
    """Each rung's required MER: the lowest 0.5 dB bin from which the pooled block error rate
    stays at or under 10 % over the next 2 dB."""
    out = {}
    fam = [r for r in rows if r["family"] == family]
    for rung in rungs_in(fam):
        bins: dict[float, list[int]] = defaultdict(lambda: [0, 0])
        for r in fam:
            if not r.get("ok " + rung):
                continue
            k = round(float(r["mer_db"]) * 2) / 2
            bins[k][0] += int(r["codewords"]) - int(r["ok " + rung])
            bins[k][1] += int(r["codewords"])
        ks = sorted(bins)
        for i, k in enumerate(ks):
            if all(bins[x][0] <= BLER * bins[x][1] for x in ks[i : i + 5]):
                out[rung] = k
                break
    return out


def ladder(req: dict[str, float], ceiling: float, family: str, link: str) -> list[str]:
    """§4.4's ladder: from the most robust rung up, each next rung at least 1.5 dB and 10 %
    more delivery above the last kept, the top under ``ceiling``."""
    order = sorted(req, key=lambda n: (req[n], -rate_bps(family, link, n)))
    kept: list[str] = []
    for n in order:
        if req[n] >= ceiling:
            continue
        if not kept:
            kept.append(n)
            continue
        last = kept[-1]
        if req[n] - req[last] >= 1.5 and rate_bps(family, link, n) >= 1.1 * rate_bps(
            family, link, last
        ):
            kept.append(n)
    return kept


def drive_window(scan: list[Row], req: dict[str, float], family: str, link: str) -> float:
    """At the scan's top CNR: the drive span over which the envelope the scan's SNR predicts
    (the fastest rung whose required MER it meets) stays within 10 % of its best."""
    pts = [r for r in scan if r["family"] == family and r["link"] == link]
    if not pts:
        return math.nan
    top = max(float(r["cnr"]) for r in pts)
    pts = sorted((r for r in pts if float(r["cnr"]) == top), key=lambda r: float(r["drive"]))
    pred = []
    for r in pts:
        s = float(r["mer_db"]) if r["mer_db"] not in ("", "nan") else -99.0
        fits = [rate_bps(family, link, n) for n, q in req.items() if q <= s]
        pred.append((float(r["drive"]), max(fits, default=0.0)))
    best = max(p for _, p in pred)
    if best <= 0:
        return 0.0
    inside = [d for d, p in pred if p >= 0.9 * best]
    return max(inside) - min(inside)


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("static", type=Path)
    ap.add_argument("--fading", type=Path, nargs="*", default=[])
    ap.add_argument("--families", nargs=2, default=["A", "B"])
    ap.add_argument("--ceiling", type=float, default=None, help="the radios' p90 peak MER")
    a = ap.parse_args()
    fa, fb = a.families
    rows = rows_of(a.static)
    env = envelope(rows)
    links = sorted({r["link"] for r in rows})
    print("W1: A's envelope over B's, static, CNR 9-30 dB (worst CNR)")
    for lk in links:
        ratios = []
        for c in sorted({k[2] for k in env if k[1] == lk}):
            if 9 <= c <= 30 and env.get((fb, lk, c), 0) > 0:
                ratios.append((env.get((fa, lk, c), 0.0) / env[(fb, lk, c)], c))
        if ratios:
            worst = min(ratios)
            print(
                f"  {lk:22s} worst {worst[0]:.2f} at {worst[1]:g} dB  ({'pass' if worst[0] >= 0.97 else 'MISS'})"
            )
    print("W2: peak MER over the drive at the top CNR, recorded radios")
    for group, keep in (
        ("as recorded", lambda k: "/" not in k),
        ("radios alone", lambda k: k.endswith("/radio")),
    ):
        peaks: dict[str, list[float]] = defaultdict(list)
        for lk in links:
            if not (recorded(lk) and keep(lk)):
                continue
            line = []
            for f in sorted({r["family"] for r in rows}):
                pts = [r for r in rows if r["family"] == f and r["link"] == lk]
                if not pts:
                    continue
                top = max(float(r["cnr"]) for r in pts)
                p = max(float(r["mer_db"]) for r in pts if float(r["cnr"]) == top)
                peaks[f].append(p)
                line.append(f"{f} {p:.1f}")
            print(f"  {lk:22s} " + "  ".join(line))
        for f, v in sorted(peaks.items()):
            med, p90 = float(np.median(v)), float(np.quantile(v, 0.9))
            print(f"  {group}, median {f}: {med:.1f} dB, 90th percentile {p90:.1f}")
    req = {f: required_mer([r for r in rows if recorded(r["link"])] or rows, f) for f in (fa, fb)}
    scan_path = a.static.with_name(a.static.stem + "-drive.csv")
    if scan_path.exists():
        scan = list(csv.DictReader(scan_path.open()))
        print("W3: drive window at the top CNR, dB")
        for lk in links:
            wa, wbb = (drive_window(scan, req[f], f, lk) for f in (fa, fb))
            print(f"  {lk:22s} {fa} {wa:.1f}  {fb} {wbb:.1f}  ({'pass' if wa >= wbb else 'MISS'})")
    for path in a.fading:
        frows = rows_of(path)
        print(f"W4 {path.stem}: the lowest rung's 10 % CNR")
        for f in sorted({r["family"] for r in frows}):
            print(f"  {f}: {cnr_at(best_bler(frows, f, lowest_rung(f)))}")
    print("W5: the lowest rung's delivery at CNR 8 dB, static (bit/s)")
    for lk in links:
        out = []
        for f in (fa, fb):
            by = best_bler([r for r in rows if r["link"] == lk], f, lowest_rung(f))
            if 7.5 in by and 9.0 in by:
                b = by[7.5] + (by[9.0] - by[7.5]) / 3
                out.append(f"{f} {(1 - b) * rate_bps(f, lk, lowest_rung(f)):.0f}")
        if out:
            print(f"  {lk:22s} " + "  ".join(out))
    print("Ladder: required MER per rung (10 % block error, pooled radio links)")
    for f in (fa,):
        for n, q in sorted(req[f].items(), key=lambda x: x[1]):
            print(f"  {f} {n:12s} {q:5.1f} dB  {rate_bps(f, 'wide', n):6.0f} bit/s")
        if a.ceiling is not None:
            print(f"  kept under {a.ceiling} dB: {ladder(req[f], a.ceiling, f, 'wide')}")


if __name__ == "__main__":
    main()
