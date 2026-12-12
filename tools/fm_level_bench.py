"""ADR-0117 §5's calibration grid: Stage 1's ladder and Stage 2's probe on the FM model.

    python tools/fm_level_bench.py bank --out bank.csv
    python tools/fm_level_bench.py judge --bank bank.csv --out calib.md

``bank`` measures, through the FM channel model, what the far station hears at each drive:
the symbols' error block by block (the SNDR a frame meets), the received level and peak, on
the three profiles and every recorded radio, at CNR 12, 18, 24 and 30 dB, static and Rician
(K 6 dB, 13.5 Hz). It also measures the receive-clipping scenario of C6 (the receiving
computer's volume 12 dB up).

``judge`` runs the calls and sessions on that bank. A frame's SNDR is drawn from the bank's
blocks at its drive; whether it decodes, from each rung's block errors against the block's SNDR
with Gaussian noise (a logistic per rung, cached beside the bank). Both directions calibrate independently, each from its
own start error (−15 to +15 dB in 3 dB steps), 50 seeds a cell. It prints C1 to C8 and the
ablations C8 asks for.

The level error is the distance to the plateau: the drives whose mean SNDR is within 0.5 dB
of the best. On a peaked curve that is the peak; on a flat one, the whole flat top.
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import sys
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field, replace
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import fm_waveform_bench as wb
from aether_model.fm import coding as cd
from aether_model.fm import level as lv
from aether_model.fm import waveform as wf

LINKS = (
    "wide",
    "narrow",
    "flat",
    "ftm6000-d710",
    "d710-ftm6000",
    "ftm6000-ic9700",
    "ic9700-ftm6000",
)
REVERSE = {
    "ftm6000-d710": "d710-ftm6000",
    "d710-ftm6000": "ftm6000-d710",
    "ftm6000-ic9700": "ic9700-ftm6000",
    "ic9700-ftm6000": "ftm6000-ic9700",
}
CNRS = (12.0, 18.0, 24.0, 30.0)
FADINGS = ("none", "rician")
DRIVES = tuple(np.arange(-51.0, 0.1, 1.5))
ERRORS = tuple(np.arange(-15.0, 15.1, 3.0))
SEEDS = 50
RX_CLIP_DB = 12.0

SEGMENT_S = 0.25
RESENDS = 2
"""A ladder step's length (§2.2)."""
FRAMES = 6
"""Data frames in a transmission."""
EXCHANGES = 50
SESSION_BITS = 30_000 * 8
"""C3's session: 30 kB."""
OVERHEAD_S = 0.08 + 0.256 + 0.6 + 2 * 0.4
"""A transmission's preamble and header, the answer, and two turnarounds."""
TRY_EVERY = 8
"""The rate controller tries the rung above every this many exchanges."""
MARGIN_DB = 1.0
INTERFERENCE = 0.1
"""C6/C8's interference: the share of exchanges in which two frames meet a burst 10 dB down."""
AGC_SCATTER_DB = 0.3


# ---------------------------------------------------------------------------------- the bank


def _bank_task(args: tuple[str, float, str, int, float]) -> list[dict[str, object]]:
    link, cnr, fading, seed, rx_gain = args
    rows = []
    for d in DRIVES:
        p = wb.Point(
            "A",
            link,
            cnr,
            float(d),
            "qpsk",
            codewords=12,
            seed=seed,
            decode=False,
            fading=fading,
            doppler=13.5 if fading != "none" else 0.0,
            k_db=6.0 if fading != "none" else None,
            rx_gain_db=rx_gain,
        )
        r = wb.run(p)
        r["rx_gain_db"] = rx_gain
        rows.append(r)
    return rows


def bank(out: Path, workers: int, seeds: int) -> None:
    tasks = [
        (lk, c, f, s, 0.0)
        for lk in LINKS
        for c in CNRS
        for f in FADINGS
        for s in range(1, seeds + 1)
    ]
    tasks += [
        ("wide", c, f, s, RX_CLIP_DB) for c in CNRS for f in FADINGS for s in range(1, seeds + 1)
    ]
    with ProcessPoolExecutor(workers) as ex:
        for i, rows in enumerate(ex.map(_bank_task, tasks)):
            wb._write(out, rows)
            print(f"bank {i + 1}/{len(tasks)}", flush=True)


# ---------------------------------------------------------------------- what the far end hears


@dataclass
class Curve:
    """One direction at one CNR and fading: the far station's SNDR against drive."""

    drives: np.ndarray
    mer: np.ndarray
    """The mean of the blocks' SNDR at each drive."""
    scatter: np.ndarray
    """The blocks' standard deviation about their run's mean, at each drive."""
    heard: np.ndarray
    clip: np.ndarray
    """The share of the received samples at full scale."""
    ceiling: float
    best: float
    lo: float
    hi: float

    @classmethod
    def of(cls, rows: list[dict[str, str]]) -> Curve:
        by: dict[float, list[dict[str, str]]] = defaultdict(list)
        for r in rows:
            by[float(r["drive"])].append(r)
        drives = np.array(sorted(by))
        mer, sc, heard, peak, sent = [], [], [], [], []
        for d in drives:
            blocks, dev = [], []
            for r in by[d]:
                b = (
                    [float(x) for x in r.get("mer_blocks", "").split()]
                    if r["found"] == "True"
                    else []
                )
                b = [x if math.isfinite(x) else -10.0 for x in b] or [-10.0] * 12
                blocks += b
                dev += list(np.array(b) - np.mean(b))
            mer.append(float(np.mean(blocks)))
            sc.append(float(np.std(dev)) if len(dev) > 1 else 1.0)
            heard.append(float(np.mean([float(r["heard_dbfs"]) for r in by[d]])))
            peak.append(float(np.mean([float(r.get("heard_clip") or 0) for r in by[d]])))
            sent.append(float(by[d][0]["sent_peak_db"]))
        ceiling = -float(np.median(sent))
        c = cls(
            drives,
            np.array(mer),
            np.array(sc),
            np.array(heard),
            np.array(peak),
            ceiling,
            0.0,
            0.0,
            0.0,
        )
        c.reference(ceiling)
        return c

    def reference(self, top: float) -> None:
        """The best level and its plateau (the run of drives about it within 0.5 dB of it),
        among the levels up to ``top``: the highest a station may hold, the probe's high
        frames and the rung with the highest peaks kept under the ceiling (C5)."""
        sm = np.convolve(np.pad(self.mer, 1, mode="edge"), np.ones(3) / 3, mode="valid")
        sm = np.where(self.drives <= top + 1e-9, sm, -np.inf)
        best = int(np.argmax(sm))
        on = set(np.flatnonzero(sm >= sm[best] - 0.5).tolist())
        lo_i = hi_i = best
        while lo_i - 1 in on:
            lo_i -= 1
        while hi_i + 1 in on:
            hi_i += 1
        self.best, self.lo, self.hi = (
            float(self.drives[best]),
            float(self.drives[lo_i]),
            float(self.drives[hi_i]),
        )

    def at(self, arr: np.ndarray, d: float) -> float:
        return float(np.interp(d, self.drives, arr))

    def draw(self, d: float, rng: np.random.Generator, seconds: float, block_s: float) -> float:
        """A segment's SNDR at drive ``d``: the mean and the block scatter, scaled for its
        length."""
        s = self.at(self.scatter, d) * math.sqrt(max(block_s / seconds, 1.0))
        mer = self.at(self.mer, d)
        if d < self.drives[0]:
            # under the bank: below the FM threshold the SNDR falls a decibel a decibel, and
            # the bank's last, noisiest row says nothing of the scatter there
            mer -= float(self.drives[0]) - d
            s = min(s, 2.0)
        return mer + float(rng.normal(0.0, s))

    def error(self, d: float) -> float:
        """Signed distance to the plateau."""
        if d < self.lo:
            return d - self.lo
        if d > self.hi:
            return d - self.hi
        return 0.0


@dataclass
class Decoder:
    """Whether a frame decodes at a block SNDR: a logistic per rung, fitted to the waveform
    bench's block errors."""

    mid: dict[str, float]
    width: dict[str, float]

    @classmethod
    def awgn(cls, blocks: int = 30, seed: int = 3) -> Decoder:
        """Each rung's block errors against the block's SNDR with Gaussian noise on the
        symbols, the logistic fitted through them. Above the FM threshold the noise after the
        equaliser is near Gaussian."""
        rng = np.random.default_rng(seed)
        mid, width = {}, {}
        for rung in cd.CANDIDATE_RUNGS:
            cw = cd.Codeword(rung, 480)
            con = cd.constellation(rung.modulation)
            xs, ys = [], []
            for snr in np.arange(-8.0, 32.0, 0.5):
                sent = rng.integers(0, 2, (blocks, cw.coded_bits)).astype(np.uint8)
                nv = 10 ** (-snr / 10)
                llr = []
                for b in sent:
                    sym = con.map(b)
                    sym = sym + rng.normal(0, math.sqrt(nv / 2), (len(sym), 2)) @ np.array([1, 1j])
                    llr.append(con.llr(sym, np.full(len(sym), nv)))
                llr_a = np.array(llr)
                if wb._mutual_information(llr_a, sent) < float(rung.rate) - 0.1:
                    ok = 0.0  # as the waveform bench counts it: the decoder is not run
                else:
                    ok = float(cw.decode_scrambled(llr_a, sent).mean())
                xs.append(snr)
                ys.append(ok)
                if ok == 1.0 and len(ys) > 2 and ys[-2] == 1.0:
                    break
            x, y = np.array(xs), np.array(ys)
            mid[rung.name] = float(np.interp(0.5, y, x))
            lo, hi = float(np.interp(0.1, y, x)), float(np.interp(0.9, y, x))
            width[rung.name] = max((hi - lo) / (2 * math.log(9)), 0.1)
        return cls(mid, width)

    def p(self, rung: str, mer: float) -> float:
        if rung not in self.mid:
            return 0.0
        return 1.0 / (1.0 + math.exp(-(mer - self.mid[rung]) / self.width[rung]))


# ------------------------------------------------------------------------------- the session


@dataclass(frozen=True)
class Parts:
    """What C8 takes out, one at a time."""

    stage1: bool = True
    stage2: bool = True
    classes: bool = True
    offsets: bool = True
    freeze_try: bool = True
    freeze_change: bool = True
    freeze_interference: bool = True
    step: float = lv.STEP_DB
    """Stage 1's ladder step."""
    seek: bool = True
    """Stage 2 moves a ladder step an exchange after a rising or falling ladder."""
    resend: bool = True
    """An irregular ladder is sent again, twice at most."""
    retry_up: bool = True
    """A call's second try, and the acceptance answering it, go :data:`lv.RETRY_UP_DB` louder."""
    segment: float = SEGMENT_S
    """A ladder step's length, s."""


@dataclass
class Scenario:
    curve: Curve
    back: Curve
    decoder: Decoder
    back_decoder: Decoder
    block_s: float
    offsets: dict[str, float]
    """Each rung's peak over the training's, dB."""
    agc: bool = False
    interference: bool = False


@dataclass
class Run:
    connected: bool
    error1: float
    """The level error after the call and the acceptance."""
    error10: float
    levels: list[float] = field(default_factory=list)
    errors: list[float] = field(default_factory=list)
    rungs: list[int] = field(default_factory=list)
    bits: list[float] = field(default_factory=list)
    seconds: float = 0.0
    above_ceiling: bool = False
    fault: lv.Fault = lv.Fault.NONE
    curve: lv.Curve = lv.Curve.PEAKED


RUNGS = [r for r in cd.CANDIDATE_RUNGS if r.modulation != "pi2bpsk"]
ROBUST = cd.CANDIDATE_RUNGS[0]


_PAYLOAD: dict[str, float] = {}


def _payload(rung: cd.Rung) -> float:
    """A frame's payload bits (480 data symbols, its CRC off)."""
    if rung.name not in _PAYLOAD:
        _PAYLOAD[rung.name] = cd.Codeword(rung, 480).payload_bytes * 8.0
    return _PAYLOAD[rung.name]


def _ladder(
    sc: Scenario, curve: Curve, start: float, rng: np.random.Generator, parts: Parts
) -> lv.Judgement:
    levels = lv.ladder_levels(start, curve.ceiling, parts.step)
    sndr = [curve.draw(x, rng, parts.segment, sc.block_s) for x in levels]
    heard = [curve.at(curve.heard, x) for x in levels]
    if sc.agc:
        heard = [heard[0] + float(rng.normal(0, AGC_SCATTER_DB)) for _ in heard]
    clip = [curve.at(curve.clip, x) for x in levels]
    return lv.judge_ladder(levels, sndr, heard, clip, classes=parts.classes)


def _connects(
    curve: Curve, dec: Decoder, level: float, rng: np.random.Generator, block_s: float
) -> bool:
    return rng.random() < dec.p(ROBUST.name, curve.draw(level, rng, block_s, block_s))


def _rung_for(dec: Decoder, est: float, offsets: dict[str, float] | None = None) -> int:
    """The rate controller's stand-in: the fastest rung that decodes 90 % of its frames a
    margin under the SNDR it reads. ``est`` is read at the level; a rung whose frames go
    under the level by its offset meets that much less."""
    best = 0
    for k, rung in enumerate(RUNGS):
        off = offsets[rung.name] if offsets else 0.0
        if dec.p(rung.name, est - off - MARGIN_DB) >= 0.9:
            best = k
    return best


def session(
    sc: Scenario,
    start: float,
    back_start: float,
    seed: int,
    parts: Parts,
    bits_wanted: float = 0.0,
    exchanges: int = EXCHANGES,
) -> Run:
    """One call, its acceptance and the session's data in one direction (the caller to the
    callee, ``sc.curve``)."""
    rng = np.random.default_rng(seed)
    curve = sc.curve
    # where each station starts: its stored level, never above the ceiling; the ladder is moved
    # down under the ceiling by itself (lv.ladder_levels), and a kept ladder keeps this level
    start = min(start, curve.ceiling)
    back_start = min(back_start, sc.back.ceiling)
    # the call (two tries) and the acceptance, each at its ladder's centre
    connected = False
    for k in range(2):
        if k and parts.retry_up:
            # a try unanswered: the caller goes louder, and so does the acceptance to a try
            # heard again (the first was lost), each under its ceiling
            start = min(start + lv.RETRY_UP_DB, curve.ceiling)
            back_start = min(back_start + lv.RETRY_UP_DB, sc.back.ceiling)
        if _connects(curve, sc.decoder, start, rng, sc.block_s) and _connects(
            sc.back, sc.back_decoder, back_start, rng, sc.block_s
        ):
            connected = True
            break
    j = _ladder(sc, curve, start, rng, parts)
    level = j.level if parts.stage1 and not j.keep else start
    margin = max(sc.offsets.values()) if parts.offsets else 0.0
    seek = {lv.Curve.RISING: 1, lv.Curve.FALLING: -1}.get(j.curve, 0) if parts.seek else 0
    loop = lv.LevelLoop(level, level, curve.ceiling - margin, seek=seek)
    run = Run(connected, curve.error(loop.level), 0.0, fault=j.fault, curve=j.curve)
    # a spoiled (irregular) ladder is sent again in the next exchanges, twice at most (FM
    # Bench 0.2.3's rule, the author's choice of 2026-12-12)
    for _ in range(RESENDS if parts.stage1 and parts.resend else 0):
        if j.curve is not lv.Curve.IRREGULAR:
            break
        j = _ladder(sc, curve, loop.level, rng, parts)
        run.seconds += lv.STEPS * parts.segment
        if not j.keep:
            seek = {lv.Curve.RISING: 1, lv.Curve.FALLING: -1}.get(j.curve, 0) if parts.seek else 0
            loop = lv.LevelLoop(j.level, j.level, curve.ceiling - margin, seek=seek)
    est = curve.at(curve.mer, loop.level)
    rung_i = _rung_for(sc.decoder, est, sc.offsets if parts.offsets else None)
    changed = False
    total = 0.0
    n = 0
    while n < exchanges or (bits_wanted and total < bits_wanted):
        trying = n % TRY_EVERY == TRY_EVERY - 1 and rung_i + 1 < len(RUNGS)
        rung = RUNGS[rung_i + 1] if trying else RUNGS[rung_i]
        off = sc.offsets[rung.name] if parts.offsets else 0.0
        hit = (
            set(rng.choice(FRAMES, 2, replace=False).tolist())
            if (sc.interference and rng.random() < INTERFERENCE)
            else set()
        )
        high, low, met = [], [], []
        decoded = 0
        for f in range(FRAMES):
            d = loop.frame_level(f) - off
            # the frame's peak against the sender's full scale: the training's peak sits at the
            # ceiling's distance, the rung's own peak higher or lower by its offset
            if d + sc.offsets[rung.name] > curve.ceiling + 1e-9:
                run.above_ceiling = True
            m = curve.draw(d, rng, sc.block_s, sc.block_s) - (10.0 if f in hit else 0.0)
            met.append(m + off)
            if rng.random() < sc.decoder.p(rung.name, m):
                total += _payload(rung)
                decoded += 1
            # the SNDR a frame met is read off its unique words, decoded or not, once the
            # frame is found (the preamble at the robust rung's reach)
            if rng.random() < sc.decoder.p(ROBUST.name, m):
                (high if f % 2 else low).append(m)
        run.bits.append(total)
        run.seconds += OVERHEAD_S + FRAMES * sc.block_s
        noisy = bool(high and low and max(np.ptp(high), np.ptp(low)) > 4.0)
        frozen = (
            (trying and parts.freeze_try)
            or (changed and parts.freeze_change)
            or (noisy and parts.freeze_interference)
        )
        delta = lv.measure_delta(high, low) if parts.stage2 else None
        loop.update(delta, frozen)
        run.levels.append(loop.level)
        run.errors.append(curve.error(loop.level))
        # what the frames met, at the level (the probe's halves average out)
        est = 0.5 * est + 0.5 * float(np.median(met))
        new = _rung_for(sc.decoder, est, sc.offsets if parts.offsets else None)
        if trying and decoded == FRAMES:
            new = max(new, rung_i + 1)
        changed = new != rung_i
        rung_i = new
        run.rungs.append(rung_i)
        n += 1
        if n > 3000:
            break
    run.error10 = run.errors[min(9, len(run.errors) - 1)]
    return run


def _changes(seq: list[float]) -> int:
    """How many times a sequence turns round."""
    d = np.diff(np.asarray(seq, dtype=np.float64))
    d = d[np.abs(d) > 1e-9]
    if len(d) < 2:
        return 0
    return int(np.sum(np.sign(d[1:]) != np.sign(d[:-1])))


# ---------------------------------------------------------------------------------- the judge


def _scenarios(
    bank_rows: list[dict[str, str]], awgn: Decoder
) -> dict[tuple[str, float, str, str], Scenario]:
    by: dict[tuple[str, float, str, float], list[dict[str, str]]] = defaultdict(list)
    for r in bank_rows:
        by[(r["link"], float(r["cnr"]), r["fading"], float(r.get("rx_gain_db") or 0))].append(r)
    curves = {k: Curve.of(v) for k, v in by.items()}
    decoders = {lk: awgn for lk in LINKS}
    offs = rung_offsets()
    out = {}
    for (lk, cnr, fad, gain), c in curves.items():
        back = curves.get((REVERSE.get(lk, lk), cnr, fad, 0.0))
        if back is None:
            continue
        params = wb.numerology("A", lk)
        assert isinstance(params, wf.ScFdeParams)
        kind = "clip" if gain else "plain"
        for cv in (c, back):
            cv.reference(cv.ceiling - max(offs.values()) - lv.PROBE_DB)
        out[(lk, cnr, fad, kind)] = Scenario(
            c, back, decoders[lk], decoders[REVERSE.get(lk, lk)], params.block_s, offs
        )
    return out


def rung_offsets() -> dict[str, float]:
    """Each rung's audio peak (at 10⁻⁴) over QPSK's, on the voice numerology."""
    sc = wf.ScFde(wf.SCFDE_VOICE)
    rng = np.random.default_rng(5)
    peaks = {}
    for mod in cd.MODULATIONS:
        con = cd.constellation(mod)
        blocks = [
            con.map(rng.integers(0, 2, wf.SCFDE_VOICE.data * cd.BITS[mod]).astype(np.uint8))
            for _ in range(60)
        ]
        peaks[mod] = lv.peak_offset_db(sc.audio(blocks))
    return {r.name: round(peaks[r.modulation] - peaks["qpsk"], 2) for r in cd.CANDIDATE_RUNGS}


def _cell(args: tuple[Scenario, Parts, int]) -> dict[str, object]:
    sc, parts, seeds = args
    c1 = c2 = c2n = c10 = c3 = 0
    one: dict[float, int] = defaultdict(int)
    ten: dict[float, int] = defaultdict(int)
    for e1 in ERRORS:
        for e2 in ERRORS:
            for s in range(seeds):
                seed = int(1000 * (e1 + 20) + 10 * (e2 + 20)) * 100 + s
                a = session(sc, sc.curve.best + e1, sc.back.best + e2, seed, parts, exchanges=10)
                c1 += a.connected
                b = session(
                    replace(
                        sc,
                        curve=sc.back,
                        back=sc.curve,
                        decoder=sc.back_decoder,
                        back_decoder=sc.decoder,
                    ),
                    sc.back.best + e2,
                    sc.curve.best + e1,
                    seed + 1,
                    parts,
                    exchanges=10,
                )
                c2 += abs(a.error1) <= 2.0 and abs(b.error1) <= 2.0
                one[e1] += abs(a.error1) <= 2.0
                c3 += abs(a.errors[2]) <= 2.0 and abs(b.errors[2]) <= 2.0
                c10 += abs(a.error10) <= 1.5 and abs(b.error10) <= 1.5
                ten[e1] += abs(a.error10) <= 1.5
                c2n += 1
    # C3: 30 kB from 10 dB off against from the best
    # C7: the same 30 kB with the level held at its true best
    t0, t10, t_held = [], [], []
    held = replace(parts, stage1=False, stage2=False, seek=False)
    for s in range(seeds):
        t0.append(
            session(sc, sc.curve.best, sc.back.best, 7000 + s, parts, SESSION_BITS, 0).seconds
        )
        t_held.append(
            session(sc, sc.curve.best, sc.back.best, 7000 + s, held, SESSION_BITS, 0).seconds
        )
        t10.append(
            max(
                session(
                    sc, sc.curve.best + e, sc.back.best, 7000 + s, parts, SESSION_BITS, 0
                ).seconds
                for e in (-10.0, 10.0)
            )
        )
    # C4, C5 and C7's turns: 50 exchanges from each start error
    steady, above, turns_l, turns_r = [], 0, [], []
    for e in ERRORS:
        for s in range(max(seeds // 5, 4)):
            r = session(sc, sc.curve.best + e, sc.back.best, 9000 + s, parts)
            steady.append(float(np.std(r.levels[10:])))
            above += r.above_ceiling
            turns_l.append(_changes(r.levels))
            turns_r.append(_changes([float(x) for x in r.rungs]))
    return {
        "C1": c1 / c2n,
        "C2": c2 / c2n,
        "C2_3": c3 / c2n,
        "C2_10": c10 / c2n,
        "C2_misses": " ".join(
            f"{e:+g}:{v / (len(ERRORS) * seeds):.2f}"
            for e, v in sorted(one.items())
            if v < 0.95 * len(ERRORS) * seeds
        )
        or "-",
        "C2_10_misses": " ".join(
            f"{e:+g}:{v / (len(ERRORS) * seeds):.2f}"
            for e, v in sorted(ten.items())
            if v < 0.95 * len(ERRORS) * seeds
        )
        or "-",
        "C3": float(np.mean(t10) / np.mean(t0)),
        "C4": float(np.median(steady)),
        "C4_90": float(np.quantile(steady, 0.9)),
        "C5": above,
        "C7_time": float(np.mean(t0) / np.mean(t_held)),
        "C7_level_turns": float(np.quantile(turns_l, 0.9)),
        "C7_rung_turns": float(np.quantile(turns_r, 0.9)),
    }


def _faults(
    scen: dict[tuple[str, float, str, str], Scenario], seeds: int, parts: Parts
) -> dict[str, float]:
    """C6: the fault named, from every start error, in each fault's scenario."""
    out: dict[str, list[bool]] = defaultdict(list)
    for (lk, cnr, fad, kind), sc in scen.items():
        cases = []
        if kind == "clip":
            cases.append(("clipping", sc, lv.Fault.CLIPPING))
        elif lk == "ic9700-ftm6000":
            cases.append(("compressor", sc, lv.Fault.COMPRESSED))
        if kind == "plain" and lk in ("wide", "ftm6000-d710"):
            cases.append(("agc", replace(sc, agc=True), lv.Fault.AGC))
        if kind == "plain" and lk != "ic9700-ftm6000":
            cases.append(("false alarm", sc, lv.Fault.NONE))
        for name, s, want in cases:
            for e in ERRORS:
                for k in range(seeds):
                    r = session(s, s.curve.best + e, s.back.best, 500 + k, parts, exchanges=1)
                    # an AGC is told by a level that does not follow the ladder, whatever the
                    # curve: a compressor and an AGC are both "levelled" and named apart by span
                    hit = r.fault is want or (
                        want is lv.Fault.AGC and r.fault is lv.Fault.COMPRESSED
                    )
                    if want is lv.Fault.NONE and r.fault is lv.Fault.CLIPPING:
                        # the receive card does clip where the ladder's top reaches full
                        # scale: on the synthetic links at a low CNR the noise lifts the audio
                        # to -8 dBFS there. Naming it is right, not a false alarm.
                        start = min(s.curve.best + e, s.curve.ceiling)
                        top = max(lv.ladder_levels(start, s.curve.ceiling, parts.step))
                        hit = s.curve.at(s.curve.clip, top) >= lv.CLIP_SHARE
                    out[f"{name} {lk} {cnr:g} {fad}"].append(hit)
    return {k: float(np.mean(v)) for k, v in out.items()}


def judge(
    bank_path: Path,
    workers: int,
    seeds: int,
    parts_names: list[str],
    out: Path | None,
    links: list[str] | None = None,
    steps: tuple[float, ...] = (),
    faults: bool = True,
    segment: float = SEGMENT_S,
) -> None:
    bank_rows = [
        r
        for r in csv.DictReader(bank_path.open())
        if not links or r["link"] in links or r["link"] in {REVERSE.get(x, x) for x in links}
    ]
    cache = bank_path.with_suffix(".decoder.json")
    if cache.exists():
        awgn = Decoder(**json.loads(cache.read_text()))
    else:
        awgn = Decoder.awgn()
        cache.write_text(json.dumps({"mid": awgn.mid, "width": awgn.width}))
    scen = _scenarios(bank_rows, awgn)
    plain = {k: v for k, v in scen.items() if k[3] == "plain" and (not links or k[0] in links)}
    lines = []
    base = Parts(segment=segment)
    variants: dict[str, tuple[Parts, bool]] = {"all": (base, False)}
    for name in parts_names:
        # the interference freeze is judged where there is interference, beside "all" there
        qrm = name == "freeze_interference"
        if qrm:
            variants["all, interference"] = (base, True)
        variants[f"no {name}"] = (replace(base, **{name: False}), qrm)
    for step in steps:
        variants[f"step {step:g}"] = (replace(base, step=step), False)
    print("rung offsets", scen[next(iter(scen))].offsets, flush=True)
    for vname, (parts, qrm) in variants.items():
        keys = sorted(plain)
        with ProcessPoolExecutor(workers) as ex:
            res = list(
                ex.map(
                    _cell,
                    [(replace(plain[k], interference=qrm), parts, seeds) for k in keys],
                )
            )
        for k, r in zip(keys, res, strict=True):
            c = plain[k].curve
            line = (
                f"{vname}\t{k[0]}\t{k[1]:g}\t{k[2]}\tbest {c.best:g} plateau {c.lo:g}..{c.hi:g}"
                f" ceiling {c.ceiling:.1f}\t"
                + "\t".join(
                    f"{n} {v:.3f}" if isinstance(v, float) else f"{n} {v}" for n, v in r.items()
                )
            )
            print(line, flush=True)
            lines.append(line)
    for k, v in sorted((_faults(scen, max(seeds // 5, 4), base) if faults else {}).items()):
        line = f"C6\t{k}\t{v:.3f}"
        print(line, flush=True)
        lines.append(line)
    if out:
        out.write_text("\n".join(lines) + "\n")


def main() -> None:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("bank")
    b.add_argument("--out", type=Path, required=True)
    b.add_argument("--workers", type=int, default=4)
    b.add_argument("--seeds", type=int, default=2)
    j = sub.add_parser("judge")
    j.add_argument("--bank", type=Path, required=True)
    j.add_argument("--workers", type=int, default=4)
    j.add_argument("--seeds", type=int, default=SEEDS)
    j.add_argument(
        "--ablate", nargs="*", default=[], help="Parts fields to take out one at a time (C8)"
    )
    j.add_argument("--out", type=Path)
    j.add_argument("--links", nargs="*", help="only these links (and their reverse)")
    j.add_argument(
        "--steps",
        nargs="*",
        type=float,
        default=[],
        help="Stage 1 ladder steps to try beside the ADR's 3 dB",
    )
    j.add_argument("--no-faults", action="store_true")
    j.add_argument("--segment", type=float, default=SEGMENT_S, help="a ladder step's length, s")
    a = ap.parse_args()
    if a.cmd == "bank":
        bank(a.out, a.workers, a.seeds)
    else:
        judge(
            a.bank,
            a.workers,
            a.seeds,
            a.ablate,
            a.out,
            a.links,
            tuple(a.steps),
            not a.no_faults,
            a.segment,
        )


if __name__ == "__main__":
    main()
