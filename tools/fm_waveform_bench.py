"""Step 10.2c's waveform bench (ADR-0116 §4): block errors of every candidate rung against CNR
and drive, through the FM channel model and the recorded radios' profiles.

    python tools/fm_waveform_bench.py drive --family A --link wide --out drive.csv
    python tools/fm_waveform_bench.py curves --family A --link wide --out curves.csv
    python tools/fm_waveform_bench.py point --family B --link d710-ftm6000 --cnr 18 --drive -14

A run is one transmission: a preamble and ``codewords`` blocks of random bits at one
modulation, played at one drive (the audio's RMS in dBFS) through one link at one CNR. Random
bits serve every code rate at once (:meth:`Codeword.decode_scrambled`). A rate the received
LLRs cannot carry (their mutual information under the rate less 0.1) is counted as failing
without running the decoder.

``drive`` measures the receiver's SNR (from its pilots, no decoding) at each drive, which
finds the best drive and the window; ``curves`` measures block errors at the best drive for
every CNR; both write CSV rows. Families: A (SC-FDE), B (CP-OFDM, 40 Hz), B' (CP-OFDM, 10 Hz,
informative), C (4-CPFSK, the floor).
"""

from __future__ import annotations

import argparse
import csv
import math
import sys
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, replace
from fractions import Fraction
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))

from aether_model.fm import coding as cd
from aether_model.fm import profiles as pf
from aether_model.fm import waveform as wf
from aether_model.fm.channel import FS, FmLink, PathConfig

LEAD_S = 0.30
"""Silence with the key held before the transmission's audio (the radio's key-up, the
squelch)."""
TAIL_S = 0.15

FSK_RATES = (Fraction(1, 5), Fraction(1, 3), Fraction(1, 2), Fraction(2, 3))


def numerology(family: str, link: str) -> object:
    """The candidate's parameters for a profile: the voice numerology on the wide profile and
    the recorded radios, the narrow one on the narrow profile, the flat one on the flat port."""
    kind = "flat" if link == "flat" else "narrow" if link == "narrow" else "voice"
    if family.startswith("A"):
        a = {"voice": wf.SCFDE_VOICE, "narrow": wf.SCFDE_NARROW, "flat": wf.SCFDE_FLAT}[kind]
        # §4.4's variants: "A-n256" a 256-symbol block, "A-g16" a 16-symbol guard, "A-r2400"
        # 2 400 Bd, "-c1740" a centre of 1 740 Hz (12-experimental-waveforms.md §2)
        for part in family.split("-")[1:]:
            field_name = {"n": "n", "g": "guard", "r": "rate", "c": "centre_hz"}[part[0]]
            value = float(part[1:]) if part[0] in "rc" else int(part[1:])
            a = replace(a, **{field_name: value})
        return a
    if family == "B":
        return {"voice": wf.OFDM_VOICE, "narrow": wf.OFDM_NARROW, "flat": wf.OFDM_FLAT}[kind]
    if family == "B'":
        base = {"voice": wf.OFDM_VOICE, "narrow": wf.OFDM_NARROW, "flat": wf.OFDM_FLAT}[kind]
        return replace(base, spacing=10.0, pilot_every=8)
    if family == "C":
        return wf.FSK_VOICE
    raise ValueError(family)


@dataclass(frozen=True)
class Point:
    family: str
    link: str
    cnr: float
    drive: float
    modulation: str
    codewords: int = 40
    seed: int = 1
    fading: str = "none"
    doppler: float = 0.0
    k_db: float | None = None
    clock_ppm: float = 0.0
    params: object | None = None
    """The candidate's parameters, when not :func:`numerology`'s."""
    decode: bool = True
    rx_gain_db: float = 0.0
    """The receiving computer's volume, above what the profile has (ADR-0117 C6's clipping)."""


def _codeword_symbols(family: str, params: object) -> int:
    if family.startswith("A"):
        assert isinstance(params, wf.ScFdeParams)
        return params.data
    if family in ("B", "B'"):
        assert isinstance(params, wf.OfdmParams)
        nd = len(params.data_index)
        return nd * math.ceil(480 / nd)
    return 240


def codeword_seconds(family: str, params: object) -> float:
    """Air a codeword takes in a long transmission (its share of pilots, UW and prefixes)."""
    if family.startswith("A"):
        assert isinstance(params, wf.ScFdeParams)
        return params.block_s
    if family in ("B", "B'"):
        assert isinstance(params, wf.OfdmParams)
        return _codeword_symbols(family, params) / len(params.data_index) * params.symbol_s
    assert isinstance(params, wf.FskParams)
    return 240 / params.rate


def rungs_of(family: str, modulation: str) -> list[cd.Rung]:
    if family == "C":
        return [cd.Rung("fsk4", r) for r in FSK_RATES]
    return [r for r in cd.CANDIDATE_RUNGS + cd.EXPERIMENTAL_RUNGS if r.modulation == modulation]


def payload_bits(family: str, rung: cd.Rung, params: object) -> int:
    n = _codeword_symbols(family, params)
    bits = n * (2 if family == "C" else rung.bits_per_symbol)
    raw = int(bits * rung.rate)
    return ((raw - 24) // 8) * 8


def _mer(got: np.ndarray, sent: np.ndarray) -> float:
    """The symbols' error against what was sent, in dB under the sent power: the median
    block's, so one block a click spoiled does not set it."""
    e = np.abs(got - sent) ** 2
    return float(-10 * math.log10(max(float(np.median(e)) / math.log(2), 1e-12)))


def _mutual_information(llr: np.ndarray, sent: np.ndarray) -> float:
    s = llr * (1.0 - 2.0 * sent)
    return float(1.0 - np.mean(np.logaddexp(0.0, -s)) / math.log(2))


def run(point: Point) -> dict[str, object]:
    with np.errstate(all="ignore"):
        return _run(point)


def _run(point: Point) -> dict[str, object]:
    params = point.params if point.params is not None else numerology(point.family, point.link)
    rng = np.random.default_rng(
        [point.seed, int(point.cnr * 10) + 1000, int(point.drive * 10) + 1000]
    )
    n_sym = _codeword_symbols(point.family, params)
    cfg = pf.link(point.link, point.cnr, seed=point.seed)
    if point.fading != "none":
        cfg = pf.with_path(
            cfg, PathConfig(fading="rician", doppler_hz=point.doppler, rician_k_db=point.k_db)
        )
    if point.rx_gain_db:
        card = cfg.receiver_card
        cfg = replace(cfg, receiver_card=replace(card, volume_db=card.volume_db + point.rx_gain_db))
    if point.clock_ppm:
        cfg = replace(cfg, sender_card=replace(cfg.sender_card, clock_ppm=point.clock_ppm))
    m = 2 if point.family == "C" else cd.BITS[point.modulation]
    sent = rng.integers(0, 2, (point.codewords, n_sym * m)).astype(np.uint8)
    if point.family.startswith("A"):
        assert isinstance(params, wf.ScFdeParams)
        sc = wf.ScFde(params)
        con = cd.constellation(point.modulation)
        blocks = [con.map(b) for b in sent]
        audio = sc.audio(blocks)
    elif point.family in ("B", "B'"):
        assert isinstance(params, wf.OfdmParams)
        con = cd.constellation(point.modulation)
        clip = params.clip_db
        if clip is not None:
            # ADR-0004: the clip target by the constellation; a real signal's peaks stand 3 dB
            # above a complex envelope's
            clip = (7.0 if m >= 4 else 5.0) + 3.0
        params = replace(params, clip_db=clip)
        of = wf.CpOfdm(params)
        data = np.concatenate([con.map(b) for b in sent])
        audio = of.audio(data)
    else:
        assert isinstance(params, wf.FskParams)
        fs = wf.Cpfsk4(params)
        audio = fs.audio(sent.reshape(-1))
    lead = int(LEAD_S * FS)
    x = np.concatenate(
        [np.zeros(lead), audio * 10 ** (point.drive / 20), np.zeros(int(TAIL_S * FS))]
    )
    raw = FmLink(cfg).process(x, keyed=True)
    heard = wf.blank_clicks(raw)
    body = raw[lead : lead + len(audio)]
    level = 10 * math.log10(max(float(np.mean(body**2)), 1e-20))
    peak = float(np.max(np.abs(body))) if len(body) else 0.0
    out: dict[str, object] = {
        "family": point.family,
        "link": point.link,
        "cnr": point.cnr,
        "drive": point.drive,
        "modulation": point.modulation,
        "codewords": point.codewords,
        "seed": point.seed,
        "fading": point.fading,
        "doppler": point.doppler,
        "k_db": point.k_db,
        "clock_ppm": point.clock_ppm,
        "heard_dbfs": round(level, 2),
        "heard_peak": round(peak, 4),
        "heard_clip": float(f"{float(np.mean(np.abs(body) >= 0.99)) if len(body) else 0.0:.3g}"),
        "sent_peak_db": round(20 * math.log10(float(np.max(np.abs(audio)))), 2),
    }
    try:
        if point.family.startswith("A"):
            r = sc.receive(heard, lead, point.codewords)
            if r is None:
                raise ValueError("the channel estimate carries nothing")
            llr = np.stack(
                [
                    con.llr(s, con.track_noise(s, nv))
                    for s, nv in zip(r.symbols, r.noise_var, strict=True)
                ]
            )
            snr = r.snr_db
            mer = _mer(np.concatenate(r.symbols), np.concatenate(blocks))
            out["mer_blocks"] = " ".join(
                f"{_mer(a, b):.2f}" for a, b in zip(r.symbols, blocks, strict=True)
            )
        elif point.family in ("B", "B'"):
            nd = len(params.data_index)
            r = of.receive(heard, lead, point.codewords * n_sym // nd)
            s_all = np.concatenate(r.symbols)
            nv_all = np.concatenate(r.noise_var)
            # each codeword was mapped on its own (π/2-BPSK's rotation starts again with it)
            llr = np.stack(
                [
                    con.llr(cs, con.track_noise(cs, nv_all[i * n_sym : (i + 1) * n_sym]))
                    for i in range(point.codewords)
                    for cs in [s_all[i * n_sym : (i + 1) * n_sym]]
                ]
            )
            snr = r.snr_db
            mer = _mer(s_all, data)
        else:
            flat, snr = fs.receive(heard, lead, point.codewords * n_sym)
            llr = flat.reshape(point.codewords, -1)
            mer = snr
        ok_rx = True
    except Exception:
        llr = np.zeros((point.codewords, n_sym * m))
        snr = float("nan")
        mer = float("nan")
        ok_rx = False
    llr = np.clip(np.nan_to_num(llr, nan=0.0, posinf=50.0, neginf=-50.0), -50.0, 50.0)
    if not np.isfinite(snr):
        ok_rx = False
    mi = _mutual_information(llr, sent)
    # what the receiver itself made of the symbols: the symbol error against the sent
    out["snr_db"] = round(snr, 2)
    out["mer_db"] = round(mer, 2)
    out["mi"] = round(mi, 4)
    out["found"] = ok_rx
    for rung in rungs_of(point.family, point.modulation):
        key = f"ok {rung.name}"
        if not point.decode:
            continue
        if mi < float(rung.rate) - 0.1 or not ok_rx:
            out[key] = 0
            continue
        if point.family == "C":
            cw = cd.Codeword(cd.Rung("qpsk", rung.rate), n_sym)
        else:
            cw = cd.Codeword(rung, n_sym)
        out[key] = int(cw.decode_scrambled(llr, sent).sum())
    return out


def _measured_snr(family: str, link: str, cnr: float, drive: float, seed: int) -> float:
    r = run(
        Point(
            family,
            link,
            cnr,
            drive,
            "qpsk" if family != "C" else "fsk4",
            codewords=8,
            seed=seed,
            decode=False,
        )
    )
    return float(r["snr_db"])  # type: ignore[arg-type]


MODULATIONS = ("pi2bpsk", "qpsk", "qam16", "qam64", "qam256")
CNRS = tuple(np.round(np.arange(33.0, 2.9, -1.5), 1))
SCAN_CNRS = (33.0, 24.0, 15.0, 9.0)
SCAN_DRIVES = tuple(np.arange(-57.0, 0.1, 1.5))
OFFSETS = (-3.0, -1.5, 0.0, 1.5, 3.0)


def _scan_task(
    args: tuple[str, str, float, str, float, float | None, float, str],
) -> list[dict[str, object]]:
    family, link, cnr, fading, doppler, k_db, ppm, mod = args
    return [
        run(
            Point(
                family,
                link,
                cnr,
                float(d),
                mod,
                codewords=6,
                decode=False,
                fading=fading,
                doppler=doppler,
                k_db=k_db,
                clock_ppm=ppm,
            )
        )
        for d in SCAN_DRIVES
    ]


def best_drives(rows: list[dict[str, object]]) -> dict[float, float]:
    """The drive whose symbols' error is least, at each scanned CNR (the MER smoothed over
    three neighbouring drives)."""
    out: dict[float, float] = {}
    by: dict[float, list[tuple[float, float]]] = {}
    for r in rows:
        v = float(r["mer_db"])  # type: ignore[arg-type]
        by.setdefault(float(r["cnr"]), []).append((float(r["drive"]), v if v == v else -99.0))  # type: ignore[arg-type]
    for cnr, pts in by.items():
        pts.sort()
        d = np.array([p[0] for p in pts])
        m = np.array([p[1] for p in pts])
        sm = np.convolve(np.pad(m, 1, mode="edge"), np.ones(3) / 3, mode="valid")
        out[cnr] = float(d[int(np.argmax(sm))])
    return out


def drive_at(best: dict[float, float], cnr: float) -> float:
    keys = sorted(best)
    return best[min(keys, key=lambda k: abs(k - cnr))]


def _curve_task(
    args: tuple[
        str,
        str,
        str,
        dict[float, float],
        int,
        str,
        float,
        float | None,
        float,
        tuple[float, ...],
        tuple[float, ...],
    ],
) -> list[dict[str, object]]:
    family, link, mod, best, codewords, fading, doppler, k_db, ppm, cnrs, offsets = args
    rows: list[dict[str, object]] = []
    for cnr in cnrs:
        got = []
        for off in offsets:
            r = run(
                Point(
                    family,
                    link,
                    float(cnr),
                    drive_at(best, cnr) + off,
                    mod,
                    codewords,
                    fading=fading,
                    doppler=doppler,
                    k_db=k_db,
                    clock_ppm=ppm,
                )
            )
            r["offset"] = off
            rows.append(r)
            got.append(sum(int(v) for k, v in r.items() if k.startswith("ok ")))  # type: ignore[call-overload]
        if cnr != cnrs[0] and max(got) == 0:
            break
        if cnr == cnrs[0] and max(got) == 0:
            break
    return rows


def _write(path: Path, rows: list[dict[str, object]]) -> None:
    keys: list[str] = []
    for r in rows:
        for k in r:
            if k not in keys:
                keys.append(k)
    new = not path.exists()
    if not new:
        with path.open() as fh:
            have = next(csv.reader(fh), [])
        if have != keys:
            old = list(csv.DictReader(path.open()))
            rows = old + rows
            for r in old:
                for k in r:
                    if k not in keys:
                        keys.append(k)
            new = True
    with path.open("w" if new else "a", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=keys)
        if new:
            w.writeheader()
        w.writerows(rows)


def grid(
    families: list[str],
    links: list[str],
    out: Path,
    workers: int,
    codewords: int,
    fading: str = "none",
    doppler: float = 0.0,
    k_db: float | None = None,
    ppm: float = 0.0,
    modulations: tuple[str, ...] = MODULATIONS,
    cnrs: tuple[float, ...] = CNRS,
    scan_each: bool = False,
) -> None:
    """Drive scans, then block errors: each (family, link, modulation) from the top CNR down
    until nothing decodes at any drive. The drive is QPSK's best (FSK4's for C), or with
    `scan_each` each modulation's own."""

    def scanned(f: str, m: str) -> str:
        if f == "C":
            return "fsk4"
        return m if scan_each else "qpsk"

    scans = list(
        dict.fromkeys(
            (f, lk, c, fading, doppler, k_db, ppm, scanned(f, m))
            for f in families
            for lk in links
            for m in modulations
            for c in SCAN_CNRS
        )
    )
    scan_out = out.with_name(out.stem + "-drive.csv")
    best: dict[tuple[str, str, str], dict[float, float]] = {}
    with ProcessPoolExecutor(workers) as ex:
        allrows: list[dict[str, object]] = []
        for rows in ex.map(_scan_task, scans):
            allrows += rows
        _write(scan_out, allrows)
        for f in families:
            for lk in links:
                for sm in sorted({scanned(f, m) for m in modulations}):
                    best[(f, lk, sm)] = best_drives(
                        [
                            r
                            for r in allrows
                            if r["family"] == f and r["link"] == lk and r["modulation"] == sm
                        ]
                    )
                    print(f, lk, sm, best[(f, lk, sm)], flush=True)
        tasks = []
        for f in families:
            for lk in links:
                for m in ("fsk4",) if f == "C" else modulations:
                    tasks.append(
                        (
                            f,
                            lk,
                            m,
                            best[(f, lk, scanned(f, m))],
                            codewords,
                            fading,
                            doppler,
                            k_db,
                            ppm,
                            cnrs,
                            OFFSETS,
                        )
                    )
        futures = [ex.submit(_curve_task, t) for t in tasks]
        from concurrent.futures import as_completed

        for fu in as_completed(futures):
            rows = fu.result()
            _write(out, rows)
            if rows:
                print(
                    "done",
                    rows[0]["family"],
                    rows[0]["link"],
                    rows[0]["modulation"],
                    len(rows),
                    flush=True,
                )


def main() -> None:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sub = ap.add_subparsers(dest="cmd", required=True)
    pt = sub.add_parser("point")
    for p in (pt,):
        p.add_argument("--family", required=True)
        p.add_argument("--link", required=True)
        p.add_argument("--cnr", type=float, required=True)
        p.add_argument("--drive", type=float, required=True)
        p.add_argument("--modulation", default="qpsk")
        p.add_argument("--codewords", type=int, default=40)
        p.add_argument("--fading", default="none")
        p.add_argument("--doppler", type=float, default=0.0)
        p.add_argument("--ppm", type=float, default=0.0)
    g = sub.add_parser("grid")
    g.add_argument("--family", nargs="+", default=["A", "B", "B'"])
    g.add_argument("--link", nargs="+", default=["wide"])
    g.add_argument("--out", type=Path, required=True)
    g.add_argument("--workers", type=int, default=4)
    g.add_argument("--codewords", type=int, default=40)
    g.add_argument("--fading", default="none")
    g.add_argument("--doppler", type=float, default=0.0)
    g.add_argument("--k-db", type=float, default=None)
    g.add_argument("--ppm", type=float, default=0.0)
    g.add_argument("--modulation", nargs="+", default=list(MODULATIONS))
    g.add_argument(
        "--scan-each", action="store_true", help="scan the drive with each modulation, not QPSK"
    )
    a = ap.parse_args()
    if a.cmd == "grid":
        grid(
            a.family,
            a.link,
            a.out,
            a.workers,
            a.codewords,
            a.fading,
            a.doppler,
            a.k_db,
            a.ppm,
            tuple(a.modulation),
            scan_each=a.scan_each,
        )
        return
    if a.cmd == "point":
        print(
            run(
                Point(
                    a.family,
                    a.link,
                    a.cnr,
                    a.drive,
                    a.modulation,
                    a.codewords,
                    fading=a.fading,
                    doppler=a.doppler,
                    clock_ppm=a.ppm,
                )
            )
        )


if __name__ == "__main__":
    main()
