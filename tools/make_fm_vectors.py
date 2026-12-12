"""Generate Aether FM's PHY cross-validation vectors for the Rust core (step 10.4).

    python tools/make_fm_vectors.py [--out core/aether-phy-fm/tests/data/fm_vectors.json]

The model (``aether_model.fm``) is the specification; ``core/aether-phy-fm`` is its port, and
``core/aether-phy-fm/tests/model_vectors.rs`` reads this file. Exact: the numerology's whole
numbers, constellation points, every rung's payload size and interleaved coded bits. To a
tolerance: filters, audio, LLRs, the receiver's readings and symbols, the detector's ρ².

The impaired audio is built from closed forms both languages compute alike: a lead of zeros,
a gain, a clock offset by linear interpolation, an echo at a whole number of samples, and
SplitMix64 noise uniform in ``[−1, 1)``. Complex values are ``[re, im]`` pairs.
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path
from typing import Any

import numpy as np
from numpy.typing import NDArray

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "model"))

from aether_model.fm import coding as cd
from aether_model.fm import detect as dt
from aether_model.fm import waveform as wf

MASK64 = (1 << 64) - 1
FloatArray = NDArray[np.float64]


def draws(n: int, seed: int) -> FloatArray:
    """SplitMix64 draws mapped to ``[−1, 1)``."""
    state = seed & MASK64
    out = np.empty(n)
    for i in range(n):
        state = (state + 0x9E3779B97F4A7C15) & MASK64
        z = state
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK64
        z ^= z >> 31
        out[i] = (z >> 11) * 2.0**-53 * 2.0 - 1.0
    return out


def payload(n: int, seed: int) -> bytes:
    return bytes(int((d + 1.0) * 128.0) & 0xFF for d in draws(n, seed))


def cpx(values: Any) -> list[list[float]]:
    return [[float(v.real), float(v.imag)] for v in np.asarray(values)]


def impaired(
    audio: FloatArray,
    lead: int,
    gain: float,
    clock_ppm: float,
    echo: tuple[int, float],
    noise: float,
    seed: int,
    tail: int,
) -> FloatArray:
    """``audio`` after ``lead`` zeros, scaled, resampled to a clock ``clock_ppm`` fast by
    linear interpolation, plus an echo ``echo[1]`` times as strong ``echo[0]`` samples late,
    plus noise."""
    x = np.concatenate([np.zeros(lead), audio * gain, np.zeros(tail)])
    step = 1.0 + clock_ppm * 1e-6
    n = math.floor((len(x) - 1) / step) + 1
    y = np.empty(n)
    for k in range(n):
        t = k * step
        i = math.floor(t)
        j = min(i + 1, len(x) - 1)
        y[k] = x[i] + (t - i) * (x[j] - x[i])
    d, a = echo
    if d > 0:
        y[d:] = y[d:] + a * y[:-d].copy()
    return np.asarray(y + noise * draws(n, seed), dtype=np.float64)


def frame(sc: wf.ScFde, rung: cd.Rung, seed: int) -> tuple[bytes, list[NDArray[np.complex128]]]:
    cw = cd.frame_codeword(rung, sc.p.data)
    data = payload(cw.payload_bytes, seed)
    symbols = cw.encode(data)
    return data, [symbols[: sc.p.data], symbols[sc.p.data :]]


def numerology_cases() -> list[dict[str, Any]]:
    out = []
    for name, p in (
        ("voice", wf.SCFDE_VOICE),
        ("narrow", wf.SCFDE_NARROW),
        ("flat", wf.SCFDE_FLAT),
    ):
        sc = wf.ScFde(p)
        out.append(
            {
                "name": name,
                "audio_sps": sc.audio_sps,
                "sps": sc.sps,
                "decimation": sc.decimation,
                "taps_len": len(sc.taps),
                "length_2": sc.length(2),
                "audio_taps": [float(v) for v in sc.audio_taps],
            }
        )
    return out


def constellation_cases() -> list[dict[str, Any]]:
    out = []
    for name in cd.MODULATIONS:
        con = cd.constellation(name)
        m = con.bits_per_symbol
        bits = (draws(24 * m, 11 + m) > 0).astype(np.uint8)
        sent = con.map(bits, 3)
        noisy = sent + 0.3 * (draws(24, 21 + m) + 1j * draws(24, 31 + m))
        nv = 0.05 + 0.01 * np.arange(24)
        out.append(
            {
                "modulation": name,
                "points": cpx(con.points),
                "bits": bits.tolist(),
                "first": 3,
                "mapped": cpx(sent),
                "received": cpx(noisy),
                "noise_var": nv.tolist(),
                "tracked": con.track_noise(noisy, nv, 3).tolist(),
                "llr": con.llr(noisy, nv, 3).tolist(),
            }
        )
    return out


def codeword_cases() -> list[dict[str, Any]]:
    sc = wf.ScFde()
    out = []
    for i, rung in enumerate(cd.LADDER):
        cw = cd.frame_codeword(rung, sc.p.data)
        data = payload(cw.payload_bytes, 100 + i)
        bits = np.unpackbits(np.frombuffer(data, dtype=np.uint8))
        info = np.zeros(cw.code.k, dtype=np.uint8)
        info[: cw.info_bits] = cd.PAYLOAD_CRC.attach(bits)
        e = cw.matcher.match(cw.code.encode(info))
        interleaved = np.empty_like(e)
        interleaved[cw._perm] = e
        out.append(
            {
                "rung": rung.name,
                "payload_bytes": cw.payload_bytes,
                "payload": data.hex(),
                "coded_bits": cw.coded_bits,
                "bits": np.packbits(interleaved).tobytes().hex(),
            }
        )
    return out


def transmit_case() -> dict[str, Any]:
    sc = wf.ScFde()
    _, blocks = frame(sc, cd.LADDER[3], 7)
    audio = sc.audio(blocks)
    stride = 37
    return {
        "rung": cd.LADDER[3].name,
        "seed": 7,
        "length": len(audio),
        "stride": stride,
        "samples": audio[::stride].tolist(),
        "energy": float(np.sum(audio**2)),
    }


RECEIVE = [
    # rung index, payload seed, lead, gain, clock ppm, echo (samples, amplitude), noise, seed
    (0, 1, 4000, 0.35, 0.0, (0, 0.0), 0.0, 0),
    (0, 2, 7321, 0.5, 120.0, (0, 0.0), 0.3, 41),
    (3, 3, 5012, 0.4, -80.0, (31, 0.3), 0.05, 42),
    (6, 4, 6400, 0.4, 40.0, (17, -0.2), 0.01, 43),
    (9, 5, 4800, 0.4, 0.0, (0, 0.0), 0.002, 44),
]


def receive_cases() -> list[dict[str, Any]]:
    sc = wf.ScFde()
    out = []
    for r_i, p_seed, lead, gain, ppm, echo, noise, n_seed in RECEIVE:
        rung = cd.LADDER[r_i]
        data, blocks = frame(sc, rung, p_seed)
        heard = impaired(sc.audio(blocks), lead, gain, ppm, echo, noise, n_seed, 2400)
        given = lead + 37  # the receiver is told a start a little off, as a detector gives
        r = sc.receive(heard, given, 2)
        assert r is not None
        cw = cd.frame_codeword(rung, sc.p.data)
        symbols = np.concatenate(r.symbols)
        noise_var = np.concatenate(r.noise_var)
        decoded = cw.decode(symbols, noise_var)
        stride = 13
        z = sc._baseband(heard)
        out.append(
            {
                "rung": rung.name,
                "payload_seed": p_seed,
                "lead": lead,
                "gain": gain,
                "clock_ppm": ppm,
                "echo": [echo[0], echo[1]],
                "noise": noise,
                "noise_seed": n_seed,
                "tail": 2400,
                "given_start": given,
                "audio_len": len(heard),
                "baseband_len": len(z),
                "baseband": cpx(z[lead // sc.decimation : lead // sc.decimation + 400 : 7]),
                "baseband_from": lead // sc.decimation,
                "start": r.start,
                "found_ppm": r.clock_ppm,
                "snr_db": r.snr_db,
                "noise_var": [float(v[0]) for v in r.noise_var],
                "stride": stride,
                "symbols": [cpx(b[::stride]) for b in r.symbols],
                "decoded": decoded.hex() if decoded is not None else None,
                "sent": data.hex(),
            }
        )
    return out


def detect_case() -> dict[str, Any]:
    """Three frames in a stretch of noise, one weak, and a stretch of noise alone."""
    sc = wf.ScFde()
    parts = []
    leads = []
    at = 0
    for i, (gain, gap) in enumerate(((0.5, 9000), (0.08, 5000), (0.5, 12000))):
        _, blocks = frame(sc, cd.LADDER[0], 50 + i)
        audio = sc.audio(blocks) * gain
        parts += [np.zeros(gap), audio]
        at += gap
        leads.append(at)
        at += len(audio)
    parts.append(np.zeros(20000))
    x = np.concatenate(parts)
    x = x + 0.05 * draws(len(x), 77)
    found = dt.detect(sc, x)
    z = sc._baseband(x)
    rho2 = dt.correlation(sc, z)
    stride = 11
    return {
        "leads": leads,
        "frame_gains": [0.5, 0.08, 0.5],
        "gaps": [9000, 5000, 12000],
        "after": 20000,
        "noise": 0.05,
        "noise_seed": 77,
        "rho2_len": len(rho2),
        "stride": stride,
        "rho2": rho2[::stride].tolist(),
        "detections": [[d.start, d.rho2] for d in found],
    }


def silence_case() -> dict[str, Any]:
    """A closed squelch's exact zeros: the receiver says it heard nothing."""
    sc = wf.ScFde()
    n, start = 24000, 4000
    return {
        "audio_len": n,
        "start": start,
        "received": sc.receive(np.zeros(n), start, 2) is not None,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--out", default="core/aether-phy-fm/tests/data/fm_vectors.json")
    args = ap.parse_args()
    document = {
        "numerology": numerology_cases(),
        "constellations": constellation_cases(),
        "codewords": codeword_cases(),
        "transmit": transmit_case(),
        "receive": receive_cases(),
        "detect": detect_case(),
        "silence": silence_case(),
        "sample_tolerance": 1e-9,
        "receive_tolerance": 1e-7,
        "llr_tolerance": 1e-9,
    }
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(document, indent=1) + "\n", encoding="utf-8", newline="\n")
    counts = {k: len(v) for k, v in document.items() if isinstance(v, list)}
    print(f"wrote {out} ({counts})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
