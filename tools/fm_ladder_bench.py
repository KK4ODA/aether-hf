"""Each FM rung's 10 % point, in the SNR the receiver reports (ADR-0119 §2.1, Phase D).

The rate controller steps a ladder by the SNR the receiver reads off each frame and a table of
each rung's threshold on a steady channel. On HF that table is the 10 % frame-error point on AWGN
in a 3 kHz noise band. The FM receiver reads its SNR from its own equalised symbols
(:attr:`~aether_model.fm.waveform.Received.snr_db`: the symbols' power over the noise each
carries), and the FM air's table is the 10 % point in that reading. So this bench adds white
noise to a frame's audio, receives it at its known start, and keeps for every trial the reading
and whether the codeword decoded: the table is the reading at each rung's 10 % point, whatever
the reading's own offset from the noise added.

Frames are the shipped ones: one codeword over two blocks with the frame word (ADR-0116 §8.2).
The control frame is the lowest rung's codeword under another word, so its point is rung 0's.

    python tools/fm_ladder_bench.py run --trials 200 --out bench/baselines/fm_ladder.csv
    python tools/fm_ladder_bench.py table bench/baselines/fm_ladder.csv
"""

from __future__ import annotations

import argparse
import csv
import math
import multiprocessing as mp
import sys
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))

from aether_model.fm import coding as cd
from aether_model.fm import waveform as wf
from aether_model.fm.channel import FS

LEAD = 2400
TAIL = 2400
STEP_DB = 0.5
TARGET = 0.10


def _sc() -> wf.ScFde:
    return wf.ScFde(wf.ScFdeParams(word=cd.WORD_SYMBOLS))


def nominal_snr_db(sigma2: float) -> float:
    """The noise added, as an SNR in the symbol band: the audio is unit RMS for unit-power
    symbols, and white noise of variance ``sigma2`` at ``FS`` puts ``sigma2 · rate / (FS/2)``
    of it in a band as wide as the symbol rate."""
    rate = wf.SCFDE_VOICE.rate
    return -10 * math.log10(sigma2 * rate / (FS / 2))


def _point(args: tuple[int, float, int, int]) -> list[dict[str, object]]:
    rung_index, snr, trials, seed = args
    sc = _sc()
    rung = cd.LADDER[rung_index]
    cw = cd.frame_codeword(rung, sc.p.data)
    word = cd.FrameWord(rung_index).value
    sigma = math.sqrt((FS / 2) / sc.p.rate * 10 ** (-snr / 10))
    rows: list[dict[str, object]] = []
    for i in range(trials):
        rng = np.random.default_rng([seed, rung_index + 10, round(snr * 10) + 1000, i])
        payload = rng.integers(0, 256, cw.payload_bytes, dtype=np.uint8).tobytes()
        s = cw.encode(payload)
        audio = sc.audio([s[: sc.p.data], s[sc.p.data :]], word)
        x = np.concatenate([np.zeros(LEAD), audio, np.zeros(TAIL)])
        x = x + sigma * rng.standard_normal(len(x))
        decoded = False
        reported = float("nan")
        word_ok = False
        with np.errstate(all="ignore"):
            r = sc.receive(x, LEAD, cd.FRAME_BLOCKS)
            if r is not None:
                reported = r.snr_db
                word_ok = r.word == word
                got = cw.decode(np.concatenate(r.symbols), np.concatenate(r.noise_var))
                decoded = got == payload
        rows.append(
            {
                "rung": rung_index,
                "snr": snr,
                "trial": i,
                "reported": round(reported, 3),
                "decoded": int(decoded),
                "word": int(word_ok),
            }
        )
    return rows


# where to look for each rung's 10 % point, in dB of the noise added (found by a first pass)
SPANS = {
    0: (-5.0, 2.0),
    1: (-2.0, 5.0),
    2: (0.0, 7.0),
    3: (3.0, 10.0),
    4: (7.0, 14.0),
    5: (9.0, 16.0),
    6: (13.0, 20.0),
    7: (15.0, 22.0),
    8: (18.0, 26.0),
    9: (21.0, 28.0),
}


def run(trials: int, seed: int, out: Path, rungs: list[int], jobs: int) -> None:
    jobs_list = []
    for k in rungs:
        lo, hi = SPANS[k]
        n = round((hi - lo) / STEP_DB)
        jobs_list += [(k, lo + j * STEP_DB, trials, seed) for j in range(n + 1)]
    with mp.Pool(jobs) as pool:
        results = pool.map(_point, jobs_list)
    rows = [r for block in results for r in block]
    out.parent.mkdir(parents=True, exist_ok=True)
    with out.open("w", newline="") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0]))
        w.writeheader()
        w.writerows(rows)
    table(out)


def _crossing(xs: list[float], fer: list[float]) -> float | None:
    """The first ``x`` (rising) where the frame error falls through :data:`TARGET`, linear
    between points."""
    for (x0, f0), (x1, f1) in zip(
        zip(xs, fer, strict=True), zip(xs[1:], fer[1:], strict=True), strict=False
    ):
        if f0 > TARGET >= f1:
            return x0 + (x1 - x0) * (f0 - TARGET) / (f0 - f1)
    return None


def table(path: Path) -> dict[int, tuple[float, float]]:
    """Each rung's 10 % point: the noise added and the receiver's median reading there."""
    by: dict[tuple[int, float], list[tuple[float, int]]] = {}
    with path.open() as f:
        for row in csv.DictReader(f):
            key = (int(row["rung"]), float(row["snr"]))
            by.setdefault(key, []).append((float(row["reported"]), int(row["decoded"])))
    out: dict[int, tuple[float, float]] = {}
    print("rung  name           bytes  added  reported  (10 % point)")
    for k in sorted({r for r, _ in by}):
        xs = sorted(s for r, s in by if r == k)
        fer = [1 - float(np.mean([d for _, d in by[(k, s)]])) for s in xs]
        reads = [float(np.nanmedian([v for v, _ in by[(k, s)]])) for s in xs]
        x = _crossing(xs, fer)
        if x is None:
            print(f"{k:4}  no crossing in {xs[0]}..{xs[-1]} (FER {fer[0]:.2f}..{fer[-1]:.2f})")
            continue
        reading = float(np.interp(x, xs, reads))
        out[k] = (x, reading)
        rung = cd.LADDER[k]
        name = f"{rung.modulation} {rung.rate}"
        cw = cd.frame_codeword(rung, wf.SCFDE_VOICE.data)
        print(f"{k:4}  {name:13}  {cw.payload_bytes:5}  {x:5.2f}  {reading:8.2f}")
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("--trials", type=int, default=200)
    r.add_argument("--seed", type=int, default=1)
    r.add_argument("--rungs", type=str, default=",".join(str(k) for k in SPANS))
    r.add_argument("--jobs", type=int, default=4)
    r.add_argument("--out", type=Path, required=True)
    t = sub.add_parser("table")
    t.add_argument("path", type=Path)
    a = ap.parse_args()
    if a.cmd == "run":
        run(a.trials, a.seed, a.out, [int(k) for k in a.rungs.split(",")], a.jobs)
    else:
        table(a.path)


if __name__ == "__main__":
    main()
