"""ADR-0117's C7 on the real link engine: the level loop beside the rate controller.

    python tools/fm_c7_bench.py --bank bank.csv --out c7.txt

Phase C judged C7 with a stand-in for the rate controller; its rung clause was left to Phase D
(ADR-0117 §8). Here two :class:`~aether_model.link.granted.GrantedEngine` on FM's timing carry a
session through :class:`~aether_model.link.sim.TwoStationSim`, and what a frame meets comes from
the FM model:

* the far station's SNDR at the frame's drive is drawn from the level bench's bank
  (``fm_level_bench.py bank``), the drive being the station's level, the probe and the rung's
  peak offset;
* whether a frame decodes, and the SNR the receiver reads off it, come from the FM receiver's
  own runs on the ladder (``bench/baselines/fm_ladder.csv``), the SNDR taken as the noise added
  in the symbol band;
* a frame of the robust rung's reach is found, and its SNDR read, whether it decodes or not.

The probe goes by a data frame's place in its transmission, counted from the end: frames with an
odd number after them go :data:`~aether_model.fm.level.PROBE_DB` high, the others as low. The
receiver groups what it found that way, reports Δ in its next control frame, and the sender's
:class:`~aether_model.fm.level.LevelLoop` takes it when that frame decodes. Stage 1 is the call's
ladder, judged as the level bench judges it.

Two arms on each scenario and seed: calibrated (a start error, Stage 1, Stage 2) and held (the
level at the bank's best, no probe). C7: the calibrated arm's time to carry 30 kB within 5 % of
the held arm's, and in 50 exchanges from every start error the rung and the level each turn
round at most twice (the 90th percentile).
"""

from __future__ import annotations

import argparse
import csv
import json
import sys
from collections import defaultdict
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass, field, replace
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import fm_level_bench as lb
from aether_model.fm import air
from aether_model.fm import coding as cd
from aether_model.fm import level as lv
from aether_model.link.granted import GrantConfig, GrantedEngine, Transmit
from aether_model.link.phy import Container, TxFrame
from aether_model.link.sim import SimFrame, TwoStationSim

LADDER_CSV = Path(__file__).resolve().parents[1] / "bench" / "baselines" / "fm_ladder.csv"
HARQ_GAIN_DB = 3.0
"""What a copy adds when it combines, as the link bench counts it."""
TRANSFER = 30_000
PROBE_DB = lv.PROBE_DB
"""How far each probed frame goes above or below the level."""
PROBE_EVERY = 1
RATE: dict[str, float] = {}
"""The rate controller's settings over the engine's own for this air (``--prior``)."""
PRIORS = {
    "engine": {},
    "wide": {"prior_margin_db": 1.0, "family_gain_db": 1.0},
}
"""``engine``: what the engine gives FM's capability byte (rate code 0 reads as the 2 300 Hz
air, 1 dB and 1 dB); ``narrow``: the controller's own, as on HF's 500 Hz air."""
"""The probe goes on every this-many-th data transmission; the others go at the level."""
STEADY_EXCHANGES = 50


@dataclass
class Receiver:
    """The FM receiver on the ladder: each rung's decode rate and median reading against the
    SNDR."""

    snr: dict[int, np.ndarray]
    ok: dict[int, np.ndarray]
    read: dict[int, np.ndarray]

    @classmethod
    def of(cls, path: Path) -> Receiver:
        by: dict[tuple[int, float], list[tuple[float, int]]] = defaultdict(list)
        with path.open() as f:
            for row in csv.DictReader(f):
                by[(int(row["rung"]), float(row["snr"]))].append(
                    (float(row["reported"]), int(row["decoded"]))
                )
        snr, ok, read = {}, {}, {}
        for k in sorted({r for r, _ in by}):
            xs = sorted(s for r, s in by if r == k)
            snr[k] = np.array(xs)
            ok[k] = np.array([np.mean([d for _, d in by[(k, s)]]) for s in xs])
            read[k] = np.array([np.nanmedian([v for v, _ in by[(k, s)]]) for s in xs])
        return cls(snr, ok, read)

    def p(self, rung: int, sndr: float) -> float:
        return float(np.interp(sndr, self.snr[rung], self.ok[rung], left=0.0, right=1.0))

    def reading(self, rung: int, sndr: float) -> float:
        xs, ys = self.snr[rung], self.read[rung]
        if sndr <= xs[0]:
            return float(ys[0] + (sndr - xs[0]))
        if sndr >= xs[-1]:
            return float(ys[-1] + (sndr - xs[-1]))
        return float(np.interp(sndr, xs, ys))


class FmFrame(SimFrame):
    """A frame judged by the FM receiver's own decode rate."""

    rx: Receiver
    rung: int
    sndr: float

    def _success(self, gained: float) -> float:
        return self.rx.p(self.rung, self.sndr + gained)


@dataclass
class Station:
    curve: lb.Curve
    """What the other station hears of this one at each drive."""
    loop: lv.LevelLoop | None
    level: float
    probe: bool
    levels: list[float] = field(default_factory=list)
    rungs: list[int] = field(default_factory=list)
    sent: int = 0
    """Data transmissions so far: the probe goes on every :data:`PROBE_EVERY`-th."""


class FmSim(TwoStationSim):
    def __init__(
        self,
        a: GrantedEngine,
        b: GrantedEngine,
        sta: list[Station],
        rx: Receiver,
        offsets: dict[str, float],
        block_s: float,
        seed: int,
    ) -> None:
        super().__init__(a, b, seed=seed, prop_s=0.01)
        self.sta = sta
        self.rx = rx
        self.offsets = offsets
        self.block_s = block_s
        self.np_rng = np.random.default_rng(seed)
        self.found: list[tuple[list[float], list[float]]] = [([], []), ([], [])]
        """What each station found of the other's last transmission: high and low frames."""

    def _launch(self, who: int, at: float, tx: Transmit) -> None:
        st = self.sta[who]
        data = [f for f in tx.frames if f.container is Container.DATA]
        if data:
            # the rate controller's choice, not a try's rung or a copy's
            st.rungs.append(self.st[who].engine.current_mode)
            st.levels.append(st.level)
        if data:
            st.sent += 1
        if st.probe and len(data) > 1 and st.sent % PROBE_EVERY == 0:
            q = round(PROBE_DB * 4)
            frames, k = [], len(data)
            for f in tx.frames:
                if f.container is Container.DATA:
                    k -= 1
                    f = replace(f, level_qdb=f.level_qdb + (q if k % 2 else -q))
                frames.append(f)
            tx = replace(tx, frames=frames)
        # a new transmission: the other station starts grouping it afresh
        self.found[1 - who] = ([], [])
        super()._launch(who, at, tx)

    def _deliver(self, rx: int, frame: TxFrame, t0: float, t1: float, *, cut: bool = False) -> None:
        if self._busy(rx, t0, t1):
            return
        tx = self.sta[1 - rx]
        control = frame.container is Container.CONTROL
        rung = 0 if control else frame.mode
        mod = cd.LADDER[rung].modulation
        drive = tx.level + frame.level_qdb / 4.0 - self.offsets[mod]
        sndr = tx.curve.draw(drive, self.np_rng, self.block_s, self.block_s)
        if not control and self.np_rng.random() < self.rx.p(0, sndr):
            high, low = self.found[rx]
            (high if frame.level_qdb > 0 else low).append(sndr)
        sf = FmFrame(
            container=frame.container,
            mode=frame.mode,
            rv=frame.rv,
            snr_db=self.rx.reading(rung, sndr),
            t_start=t0 + self.prop_s,
            t_end=t1 + self.prop_s,
            payload=frame.payload,
            _draw=2.0 if cut else self.rng.random(),
            follows=None if control else frame.follows,
        )
        sf.rx, sf.rung, sf.sndr = self.rx, rung, sndr
        # the answer or header the other station keys next carries Δ of what it found
        if control and sf.decodes_alone():
            self._take_delta(1 - rx, rx)
        self._report(rx, sf, t1 + self.prop_s)

    def _take_delta(self, sender: int, receiver: int) -> None:
        """A control frame from ``sender`` decoded at ``receiver``: it carries Δ of what
        ``sender`` found of ``receiver``'s last data, which ``receiver``'s loop takes."""
        st = self.sta[receiver]
        if st.loop is None:
            return
        high, low = self.found[sender]
        if not high and not low:
            return
        delta = lv.measure_delta(high, low)
        noisy = bool(high and low and max(np.ptp(high), np.ptp(low)) > 4.0)
        st.level = st.loop.update(delta, noisy)
        self.found[sender] = ([], [])


def _engines(seed: int) -> tuple[GrantedEngine, GrantedEngine]:
    timing = air.phy_timing()
    cfg = GrantConfig(
        max_burst_s=26.0,
        capabilities=air.capabilities(),
        protocol=air.PROTOCOL,
        call_tries=3,
        rate=dict(RATE),
    )
    return (
        GrantedEngine("W4ODA", timing, cfg, seed=seed),
        GrantedEngine("KK4XYZ", timing, replace(cfg), seed=seed + 1),
    )


def _run(
    sc: lb.Scenario,
    rx: Receiver,
    start: float,
    back_start: float,
    seed: int,
    calibrated: bool,
    nbytes: int,
    exchanges: int | None,
    stage2: bool = True,
) -> tuple[float, Station]:
    rng = np.random.default_rng(seed)
    curve, back = sc.curve, sc.back
    margin = max(sc.offsets.values())
    if calibrated:
        start = min(start, curve.ceiling)
        back_start = min(back_start, back.ceiling)
        parts = lb.Parts()
        a_level = lb._ladder(sc, curve, start, rng, parts).level
        flip = replace(sc, curve=back, back=curve)
        b_level = lb._ladder(flip, back, back_start, rng, parts).level
        loop = lv.LevelLoop(a_level, a_level, curve.ceiling - margin)
        a = Station(curve, loop if stage2 else None, loop.level, probe=stage2)
        b = Station(back, None, min(b_level, back.ceiling - margin), probe=False)
    else:
        a = Station(curve, None, curve.best, probe=False)
        b = Station(back, None, back.best, probe=False)
    ea, eb = _engines(seed % 100_000)
    sim = FmSim(ea, eb, [a, b], rx, _peak_offsets(sc), sc.block_s, seed)
    ea.tick(sim.t)
    ea.connect("KK4XYZ")
    sim.run(until=60.0, idle_gap=1e9)
    payload = bytes(np.random.default_rng(seed + 7).integers(0, 256, nbytes, dtype=np.uint8))
    t0 = sim.t
    ea.send(payload)
    sim._pump(0, sim.t)
    limit = t0 + 1200.0
    while sim.t < limit:
        # run() stops short of a deadline past its horizon: reach for the next one
        ahead = [d for d in (ea.next_deadline(), eb.next_deadline()) if d is not None]
        ahead += [sim._q[0].t] if sim._q else []
        if not ahead:
            break
        sim.run(until=max(sim.t + 5.0, min(ahead) + 1e-6), idle_gap=1e9)
        if exchanges is not None and len(a.rungs) >= exchanges:
            break
        if exchanges is None and len(sim.delivered(1)) >= nbytes:
            break
    return sim.t - t0, a


_OFFSETS: dict[str, float] = {}


def _peak_offsets(sc: lb.Scenario) -> dict[str, float]:
    """Each modulation's audio peak over QPSK's."""
    if not _OFFSETS:
        for r in cd.CANDIDATE_RUNGS:
            _OFFSETS[r.modulation] = sc.offsets[r.name]
    return _OFFSETS


def _changes(seq: list[float]) -> int:
    return lb._changes(seq)


def _cell(args: tuple[lb.Scenario, Receiver, int]) -> dict[str, float]:
    sc, rx, seeds = args
    t_cal, t_one, t_held = [], [], []
    for s in range(seeds):
        best, back = sc.curve.best, sc.back.best
        t_held.append(_run(sc, rx, best, back, 7000 + s, False, TRANSFER, None)[0])
        t_cal.append(_run(sc, rx, best, back, 7000 + s, True, TRANSFER, None)[0])
        t_one.append(_run(sc, rx, best, back, 7000 + s, True, TRANSFER, None, stage2=False)[0])
    turns_l, turns_r, turns_held = [], [], []
    for e in lb.ERRORS:
        for s in range(max(seeds // 5, 2)):
            seed = 9000 + s + int(10 * (e + 20))
            for calibrated, out in ((True, turns_r), (False, turns_held)):
                _, st = _run(
                    sc,
                    rx,
                    sc.curve.best + e,
                    sc.back.best,
                    seed,
                    calibrated,
                    400_000,
                    STEADY_EXCHANGES,
                )
                out.append(_changes([float(x) for x in st.rungs[:STEADY_EXCHANGES]]))
                if calibrated:
                    turns_l.append(_changes(st.levels[:STEADY_EXCHANGES]))
    return {
        "C7_time": float(np.mean(t_cal) / np.mean(t_held)),
        "stage1_time": float(np.mean(t_one) / np.mean(t_held)),
        "held_s": float(np.mean(t_held)),
        "C7_level_turns": float(np.quantile(turns_l, 0.9)),
        "C7_rung_turns": float(np.quantile(turns_r, 0.9)),
        "held_rung_turns": float(np.quantile(turns_held, 0.9)),
    }


def _settle(probe_db: float, probe_every: int, rate: dict[str, float]) -> None:
    global PROBE_DB, PROBE_EVERY, RATE
    PROBE_DB, PROBE_EVERY, RATE = probe_db, probe_every, rate


def main() -> None:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    ap.add_argument("--bank", type=Path, required=True)
    ap.add_argument("--seeds", type=int, default=10)
    ap.add_argument("--workers", type=int, default=4)
    ap.add_argument("--links", type=str, default="")
    ap.add_argument("--out", type=Path)
    ap.add_argument("--probe-db", type=float, default=lv.PROBE_DB)
    ap.add_argument("--probe-every", type=int, default=1)
    ap.add_argument("--prior", choices=sorted(PRIORS), default="engine")
    a = ap.parse_args()
    _settle(a.probe_db, a.probe_every, PRIORS[a.prior])
    links = [x for x in a.links.split(",") if x]
    rows = [
        r
        for r in csv.DictReader(a.bank.open())
        if not links or r["link"] in links or r["link"] in {lb.REVERSE.get(x, x) for x in links}
    ]
    cache = a.bank.with_suffix(".decoder.json")
    if cache.exists():
        dec = lb.Decoder(**json.loads(cache.read_text()))
    else:
        dec = lb.Decoder.awgn()
        cache.write_text(json.dumps({"mid": dec.mid, "width": dec.width}))
    scen = lb._scenarios(rows, dec)
    plain = {k: v for k, v in scen.items() if k[3] == "plain" and (not links or k[0] in links)}
    rx = Receiver.of(LADDER_CSV)
    keys = sorted(plain)
    with ProcessPoolExecutor(
        a.workers, initializer=_settle, initargs=(PROBE_DB, PROBE_EVERY, RATE)
    ) as ex:
        res = list(ex.map(_cell, [(plain[k], rx, a.seeds) for k in keys]))
    lines = []
    for k, r in zip(keys, res, strict=True):
        c = plain[k].curve
        line = f"{k[0]}\t{k[1]:g}\t{k[2]}\tbest {c.best:g}\t" + "\t".join(
            f"{n} {v:.3f}" for n, v in r.items()
        )
        print(line, flush=True)
        lines.append(line)
    if a.out:
        a.out.write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
