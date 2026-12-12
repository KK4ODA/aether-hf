"""The FM preamble detector's bench (ADR-0116 §4.4: detection at 99 % or better at the lowest
rung's 10 % block-error CNR, false alarms under one an hour on noise and on voice and packet
traffic). The detector is :mod:`aether_model.fm.detect`.

    python tools/fm_detect_bench.py detect --trials 200 --out detect.csv
    python tools/fm_detect_bench.py false --minutes 10 --out false.csv

``detect`` sends one frame of the lowest rung (π/2-BPSK 1/5, one codeword of two blocks) 0.3 s
after key-up through each link at the CNR where that rung reached 10 % block error or better in
Gate 3's grid (and one step of 1.5 dB under it, informative), static and fading. It counts the
frames that decode with the receiver started where the audio began (the known start), the frames
found within the receiver's search window (50 ms), the found among the decodable, the frames
that decode from the detector's start, and the extra detections. The detector's own measure is
the found among the decodable: a frame the squelch cut or the noise spoiled is lost to both. ``false`` runs minutes of audio with no
preamble through a link (noise with the key held and unkeyed, Bell 202 packet, a synthetic voice
with and without CTCSS, DTMF, and Aether FM's own data blocks with no preamble) and counts the
detections and the largest ρ² seen.
"""

from __future__ import annotations

import argparse
import csv
import math
import sys
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))

from aether_model.fm import coding as cd
from aether_model.fm import detect as dt
from aether_model.fm import profiles as pf
from aether_model.fm import waveform as wf
from aether_model.fm.channel import FS, FmLink, PathConfig

LEAD_S = 0.30
TAIL_S = 0.15
SEARCH = int(0.05 * FS)

STATIC = {
    # link: (CNR where π/2-BPSK 1/5 reached 10 % block error in the static grid, drive)
    "wide": (6.0, -9.0),
    "narrow": (3.0, -7.5),
    "flat": (3.0, 0.0),
    "ftm6000-d710": (3.0, -16.5),
    "d710-ftm6000": (6.0, -30.0),
    "ftm6000-ic9700": (3.0, -18.0),
    "ic9700-ftm6000": (6.0, -18.0),
}
"""The grid's lowest CNR is 3 dB: where a link decoded there, 3 dB is the point."""
FADING = {
    # (fading, Doppler, Rician K): CNR of 10 % block error, wide profile (05-waveform.md W4)
    ("rayleigh", 13.5, None): 7.5,
    ("rayleigh", 40.0, None): 9.0,
    ("rician", 13.5, 6.0): 7.5,
    ("rician", 40.0, 6.0): 6.0,
}


@dataclass(frozen=True)
class Trial:
    link: str
    cnr: float
    drive: float
    fading: str
    doppler: float
    k_db: float | None
    trials: int
    seed: int


def _decoded(sc: wf.ScFde, cw: cd.Codeword, heard: np.ndarray, start: float) -> bool:
    """The codeword decodes from ``heard`` with the receiver started at ``start``."""
    with np.errstate(all="ignore"):
        try:
            r = sc.receive(heard, round(start), 2)
        except (ValueError, IndexError, np.linalg.LinAlgError):
            return False
        if r is None:
            return False
        symbols = np.concatenate(r.symbols)
        noise = np.concatenate(r.noise_var)
        if not (np.all(np.isfinite(symbols)) and np.all(np.isfinite(noise))):
            return False
        return cw.decode(symbols, noise) is not None


def _detect_run(t: Trial) -> dict[str, object]:
    sc = wf.ScFde()
    rung = next(r for r in cd.CANDIDATE_RUNGS if r.modulation == "pi2bpsk")
    cw = cd.Codeword(rung, 2 * sc.p.data)
    genie = found = both = after = extra = 0
    offsets: list[float] = []
    rhos: list[float] = []
    for i in range(t.trials):
        rng = np.random.default_rng([t.seed, i, int(t.cnr * 10) + 100])
        payload = rng.integers(0, 256, cw.payload_bytes, dtype=np.uint8).tobytes()
        symbols = cw.encode(payload)
        blocks = [symbols[: sc.p.data], symbols[sc.p.data :]]
        audio = sc.audio(blocks) * 10 ** (t.drive / 20)
        lead = int(LEAD_S * FS) + int(rng.integers(0, 2400))
        x = np.concatenate([np.zeros(lead), audio, np.zeros(int(TAIL_S * FS))])
        cfg = pf.link(t.link, t.cnr, seed=t.seed * 1000 + i)
        if t.fading != "none":
            # Rayleigh is the model's Rician path with no line of sight
            cfg = pf.with_path(
                cfg, PathConfig(fading="rician", doppler_hz=t.doppler, rician_k_db=t.k_db)
            )
        heard = wf.blank_clicks(FmLink(cfg).process(x, keyed=True))
        g = _decoded(sc, cw, heard, lead)
        genie += g
        hits = dt.detect(sc, heard)
        near = [h for h in hits if abs(h.start - lead) <= SEARCH]
        if near:
            found += 1
            both += g
            best = max(near, key=lambda h: h.rho2)
            offsets.append(best.start - lead)
            rhos.append(best.rho2)
            after += _decoded(sc, cw, heard, best.start)
        extra += len(hits) - len(near[:1])
    return {
        "link": t.link,
        "cnr": t.cnr,
        "drive": t.drive,
        "fading": t.fading,
        "doppler": t.doppler,
        "trials": t.trials,
        "decoded_known_start": genie,
        "found": found,
        "found_of_decodable": both,
        "decoded_after_detection": after,
        "extra": extra,
        "offset_ms_median": round(float(np.median(offsets)) / FS * 1000, 2) if offsets else "",
        "offset_ms_spread": round(float(np.ptp(offsets)) / FS * 1000, 2) if offsets else "",
        "rho2_min": round(min(rhos), 3) if rhos else "",
        "rho2_median": round(float(np.median(rhos)), 3) if rhos else "",
    }


def detect_trials(n: int, seed: int) -> list[Trial]:
    out = []
    for link, (cnr, drive) in STATIC.items():
        for c in (cnr, cnr - 1.5):
            out.append(Trial(link, c, drive, "none", 0.0, None, n, seed))
    for (fading, doppler, k), cnr in FADING.items():
        for c in (cnr, cnr - 1.5):
            out.append(Trial("wide", c, -9.0, fading, doppler, k, n, seed))
    return out


# ── traffic without a preamble ─────────────────────────────────────────


def _afsk(seconds: float, rng: np.random.Generator) -> np.ndarray:
    """Bell 202: 1 200 Bd, mark 1 200 Hz, space 2 200 Hz, continuous phase, random bits."""
    n = int(seconds * FS)
    bits = rng.integers(0, 2, math.ceil(seconds * 1200) + 1)
    f = np.where(np.repeat(bits, int(FS // 1200) + 1)[:n] == 1, 1200.0, 2200.0)
    return np.sin(2 * math.pi * np.cumsum(f) / FS)


def _voice(seconds: float, rng: np.random.Generator) -> np.ndarray:
    """A synthetic talker: a glottal pulse train (pitch wandering 90–250 Hz) through three
    formants that move every syllable, with unvoiced hiss between, under a 4 Hz syllable
    envelope and pauses."""
    from scipy import signal

    n = int(seconds * FS)
    out = np.zeros(n)
    at = 0
    while at < n:
        syl = int(rng.uniform(0.12, 0.35) * FS)
        seg = min(syl, n - at)
        voiced = rng.random() < 0.75
        if voiced:
            f0 = rng.uniform(90, 250) * (1 + 0.1 * np.sin(np.linspace(0, math.pi, seg)))
            ph = np.cumsum(f0 / FS)
            src = (np.diff(np.floor(ph), prepend=0) > 0).astype(float)
        else:
            src = rng.normal(0, 0.3, seg)
        y = src
        for fc, bw in (
            (rng.uniform(300, 900), 80),
            (rng.uniform(900, 2300), 120),
            (rng.uniform(2300, 3200), 200),
        ):
            r = math.exp(-math.pi * bw / FS)
            a = [1, -2 * r * math.cos(2 * math.pi * fc / FS), r * r]
            y = signal.lfilter([1 - r], a, y)
        env = np.sin(np.linspace(0, math.pi, seg)) ** 2
        y = y * env
        out[at : at + seg] = y / max(float(np.sqrt(np.mean(y**2))), 1e-9)
        at += seg + (int(rng.uniform(0.0, 0.6) * FS) if rng.random() < 0.3 else 0)
    return out / max(float(np.sqrt(np.mean(out**2))), 1e-9)


def _dtmf(seconds: float, rng: np.random.Generator) -> np.ndarray:
    lo, hi = (697, 770, 852, 941), (1209, 1336, 1477, 1633)
    n = int(seconds * FS)
    out = np.zeros(n)
    at = 0
    while at < n:
        d = int(0.1 * FS)
        seg = min(d, n - at)
        t = np.arange(seg) / FS
        out[at : at + seg] = np.sin(2 * math.pi * lo[rng.integers(4)] * t) + np.sin(
            2 * math.pi * hi[rng.integers(4)] * t
        )
        at += seg + int(0.08 * FS)
    return out / math.sqrt(np.mean(out**2))


def _data(seconds: float, rng: np.random.Generator) -> np.ndarray:
    """Aether FM data blocks with their unique words and no preamble."""
    sc = wf.ScFde()
    n_blocks = math.ceil(seconds / sc.p.block_s) + 1
    con = cd.constellation("qpsk")
    blocks = [con.map(rng.integers(0, 2, 2 * sc.p.data)) for _ in range(n_blocks)]
    a = sc.audio(blocks)
    skip = int((2 * sc.p.guard + 2 * sc.p.sync) * sc.audio_sps)
    return a[skip : skip + int(seconds * FS)]


def traffic(kind: str, seconds: float, rng: np.random.Generator) -> np.ndarray:
    if kind == "afsk":
        return _afsk(seconds, rng)
    if kind == "voice":
        return _voice(seconds, rng)
    if kind == "voice+ctcss":
        t = np.arange(int(seconds * FS)) / FS
        return _voice(seconds, rng) + 0.15 * np.sin(2 * math.pi * 100.0 * t)
    if kind == "dtmf":
        return _dtmf(seconds, rng)
    if kind == "data":
        return _data(seconds, rng)
    raise ValueError(kind)


KINDS = ("noise-keyed", "noise-unkeyed", "afsk", "voice", "voice+ctcss", "dtmf", "data")


def _false_run(args: tuple[str, str, float, int]) -> dict[str, object]:
    kind, link, minutes, seed = args
    sc = wf.ScFde()
    chunk_s = 30.0
    count = 0
    top = 0.0
    for c in range(math.ceil(minutes * 60 / chunk_s)):
        rng = np.random.default_rng([seed, c, KINDS.index(kind)])
        n = int(chunk_s * FS)
        if kind.startswith("noise"):
            cnr = 6.0 if kind == "noise-keyed" else -10.0
            cfg = pf.link(link, cnr, seed=seed * 1000 + c)
            heard = FmLink(cfg).process(np.zeros(n), keyed=kind == "noise-keyed")
        else:
            cfg = pf.link(link, 20.0, seed=seed * 1000 + c)
            x = traffic(kind, chunk_s, rng) * 10 ** (-12 / 20)
            heard = FmLink(cfg).process(x[:n], keyed=True)
        heard = wf.blank_clicks(heard)
        z = sc._baseband(heard)
        rho2 = dt.correlation(sc, z)
        # the filter's start-up and the chunk's end are skipped: no candidate spans them
        edge = 4 * len(sc.taps)
        body = rho2[edge:-edge] if len(rho2) > 2 * edge else rho2
        top = max(top, float(body.max()) if len(body) else 0.0)
        count += len(dt.candidates(body, sc.sps))
    return {
        "kind": kind,
        "link": link,
        "minutes": minutes,
        "detections": count,
        "per_hour": round(count * 60 / minutes, 2),
        "rho2_max": round(top, 4),
    }


def main() -> None:
    ap = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sub = ap.add_subparsers(dest="cmd", required=True)
    d = sub.add_parser("detect")
    d.add_argument("--trials", type=int, default=200)
    d.add_argument("--seed", type=int, default=1)
    d.add_argument("--out", type=Path, required=True)
    d.add_argument("--workers", type=int, default=4)
    f = sub.add_parser("false")
    f.add_argument("--minutes", type=float, default=10.0)
    f.add_argument("--links", nargs="+", default=["wide", "d710-ftm6000"])
    f.add_argument("--seed", type=int, default=1)
    f.add_argument("--out", type=Path, required=True)
    f.add_argument("--workers", type=int, default=4)
    a = ap.parse_args()
    with ProcessPoolExecutor(a.workers) as pool:
        if a.cmd == "detect":
            rows = list(pool.map(_detect_run, detect_trials(a.trials, a.seed)))
        else:
            jobs = [(k, link, a.minutes, a.seed) for link in a.links for k in KINDS]
            rows = list(pool.map(_false_run, jobs))
    with a.out.open("w", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=list(rows[0]))
        w.writeheader()
        w.writerows(rows)
    for r in rows:
        print(r)


if __name__ == "__main__":
    main()
