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
from aether_model.fm import ladder as ld
from aether_model.fm import level as lv
from aether_model.fm import waveform as wf
from aether_model.fm.frames import ControlFrame, LevelReport
from aether_model.link.frames import CONTROL_BYTES, GRANT_WIDE_BYTES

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


WORD_ROWS = [0, 1, 63, 64, 130, 255, 256, 302, 511]

FRAMES = [
    # word (rung or None, copy, following[, relay]), payload seed, lead, gain, ppm, echo, noise, seed
    ((None, 0, 2), 300, 4100, 0.4, 0.0, (0, 0.0), 0.05, 51),
    ((0, 0, 0), 301, 6000, 0.3, 90.0, (0, 0.0), 0.3, 52),
    ((3, 2, 1), 302, 5200, 0.4, -60.0, (23, 0.25), 0.03, 53),
    ((8, 3, 3), 303, 4700, 0.4, 20.0, (0, 0.0), 0.003, 54),
    # a digipeater's relay (ADR-0152 §2.6): the word 256 above the original's
    ((5, 1, 2, True), 304, 5000, 0.4, -30.0, (11, 0.2), 0.03, 55),
]

HARQ_NOISE = 1.1
"""Noise on the HARQ case: one copy of 16-QAM 1/2 fails, copies 0 and 2 together decode."""


def frame_word_cases() -> dict[str, Any]:
    """The words, the value table, every copy of a codeword, frames with words received, and two
    copies combined."""
    p = wf.ScFdeParams(word=cd.WORD_SYMBOLS)
    sc = wf.ScFde(p)
    table = []
    for v in range(2 * cd.RELAY_WORDS):
        fw = cd.FrameWord.of(v)
        table.append(
            None
            if fw is None
            else {
                "value": v,
                "rung": fw.rung,
                "copy": fw.copy,
                "following": fw.following,
                "relay": fw.relay,
            }
        )
    cw = cd.frame_codeword(cd.LADDER[3], p.data)
    data = payload(cw.payload_bytes, 200)
    bits = np.unpackbits(np.frombuffer(data, dtype=np.uint8))
    info = np.zeros(cw.code.k, dtype=np.uint8)
    info[: cw.info_bits] = cd.PAYLOAD_CRC.attach(bits)
    mother = cw.code.encode(info)
    copies = []
    for c in range(4):
        e = cw.matchers[c].match(mother)
        interleaved = np.empty_like(e)
        interleaved[cw._perm] = e
        copies.append(np.packbits(interleaved).tobytes().hex())
    frames = []
    for word, p_seed, lead, gain, ppm, echo, noise, n_seed in FRAMES:
        fw = cd.FrameWord(*word)
        fcw = cd.frame_codeword(cd.LADDER[fw.rung or 0], p.data)
        sent = payload(fcw.payload_bytes, p_seed)
        symbols = fcw.encode(sent, 0, fw.copy)
        blocks = [symbols[: p.data], symbols[p.data :]]
        heard = impaired(sc.audio(blocks, fw.value), lead, gain, ppm, echo, noise, n_seed, 2400)
        r = sc.receive(heard, lead + 37, 2)
        assert r is not None
        full = fcw.soft(np.concatenate(r.symbols), np.concatenate(r.noise_var), 0, fw.copy)
        decoded = fcw.decode_soft(full)
        frames.append(
            {
                "word": fw.value,
                "payload_seed": p_seed,
                "lead": lead,
                "gain": gain,
                "clock_ppm": ppm,
                "echo": [echo[0], echo[1]],
                "noise": noise,
                "noise_seed": n_seed,
                "tail": 2400,
                "given_start": lead + 37,
                "audio_len": len(heard),
                "found_word": r.word,
                "word_margin": r.word_margin,
                "start": r.start,
                "snr_db": r.snr_db,
                "noise_var": [float(v[0]) for v in r.noise_var],
                "symbols": [cpx(b[::13]) for b in r.symbols],
                "soft_stride": 97,
                "soft": full[::97].tolist(),
                "decoded": decoded.hex() if decoded is not None else None,
                "sent": sent.hex(),
            }
        )
    # two copies of one frame, each too noisy alone
    harq = []
    buffer = None
    for i, c in enumerate((0, 2)):
        symbols = cw.encode(data, 0, c)
        blocks = [symbols[: p.data], symbols[p.data :]]
        word = cd.FrameWord(3, c, 0).value
        heard = impaired(sc.audio(blocks, word), 3000, 0.4, 0.0, (0, 0.0), HARQ_NOISE, 60 + i, 2400)
        r = sc.receive(heard, 3000, 2)
        assert r is not None
        sym = np.concatenate(r.symbols)
        nv = np.concatenate(r.noise_var)
        alone = cw.decode(sym, nv, 0, c)
        buffer = cw.soft(sym, nv, 0, c, buffer)
        harq.append(
            {
                "copy": c,
                "word": word,
                "noise_seed": 60 + i,
                "alone": alone.hex() if alone is not None else None,
                "combined": (lambda d: d.hex() if d is not None else None)(cw.decode_soft(buffer)),
            }
        )
    assert harq[0]["alone"] is None and harq[1]["combined"] == data.hex(), harq
    return {
        "length": cd.WORD_SYMBOLS,
        "rows": WORD_ROWS,
        "words": [cpx(sc.words[k]) for k in WORD_ROWS],
        "table": table,
        "copies_rung": cd.LADDER[3].name,
        "copies_payload": data.hex(),
        "copies": copies,
        "frames": frames,
        "harq_noise": HARQ_NOISE,
        "harq": harq,
    }


CONTROL_FRAMES = [
    ("W4ODA", None, None),
    ("KK4ODA-15", (-3.5, 14.0), None),
    ("N0CALL", None, -0.75),
    ("AB1CD-7", (7.25, -2.4), 1.125),
    ("K1A", (-80.0, 200.0), -40.0),
    ("", None, 0.375),
]
"""Control frames for the port: callsigns of every length class, reports and Δ alone and together,
values off their steps (rounded half to even) and past an int8 (held)."""


def control_frame_cases() -> list[dict[str, Any]]:
    """The air's bytes of an FM control frame, and what they read back as."""
    out = []
    # FM protocol 2's frames carry the engine's two more bytes (ADR-0151); the last has a
    # 15-character callsign and both reports, one byte over, so Δ is left out
    wide = [
        ("VE3/KK4ODA-15", (-1.0, 20.0), 0.75),
        ("A" * 15, (1.0, 2.0), 0.5),
    ]
    cases = [(c, CONTROL_BYTES) for c in CONTROL_FRAMES]
    cases += [(c, CONTROL_BYTES + GRANT_WIDE_BYTES) for c in wide]
    for k, ((call, report, delta), size) in enumerate(cases):
        engine = payload(size, 9000 + k)
        cf = ControlFrame(
            engine,
            call,
            None if report is None else LevelReport(*report),
            delta,
        )
        back = ControlFrame.decode(cf.encode())
        out.append(
            {
                "engine": engine.hex(),
                "callsign": call,
                "report": report,
                "delta_db": delta,
                "bytes": cf.encode().hex(),
                "read_report": None
                if back.report is None
                else [back.report.offset_db, back.report.sndr_db],
                "read_delta_db": back.delta_db,
            }
        )
    return out


LADDER_PATHS = [
    # (centre, ceiling, rms, clip, noise, delay)
    (-12.0, -3.0, 1.0, 0.25, 0.002, 777),
    (-30.0, -20.0, 1.0, 0.9, 0.01, 1500),
]


def ladder_path(
    offsets: list[float], rms: float, clip: float, noise: float, delay: int, seed: int
) -> FloatArray:
    """The ladder through a closed-form path: a one-pole low-pass (0.7, 0.3), a limiter at
    ``clip``, ×0.3, ``delay`` zeros ahead and 2 000 behind, and SplitMix64 noise."""
    x = ld.ladder_audio(offsets, rms)
    y = np.zeros(len(x) + delay + 2000)
    st = 0.0
    for i, v in enumerate(x):
        st = 0.7 * st + 0.3 * v
        y[i + delay] = 0.3 * min(clip, max(-clip, st))
    return y + noise * draws(len(y), seed)


def ladder_cases() -> dict[str, Any]:
    """The training signal's first samples, and ladders through two paths as the far station
    measures and judges them; then Stage 2's loop over a run of Δ."""
    paths = []
    for k, (centre, ceiling, rms, clip, noise, delay) in enumerate(LADDER_PATHS):
        levels = lv.ladder_levels(centre, ceiling)
        y = ladder_path(levels, rms, clip, noise, delay, 7000 + k)
        reference = ld.training(ld.SEED, ld.LADDER_SAMPLES)
        found = ld.locate(y, reference[: ld.STEP_SAMPLES // 4], delay - 200, delay + 200)
        assert found is not None
        r = ld.measure(y, found[0], reference, ld.steps())
        j = lv.judge_ladder(levels, [q.sndr_db for q in r], [q.level_db for q in r])
        paths.append(
            {
                "centre": centre,
                "ceiling": ceiling,
                "rms": rms,
                "clip": clip,
                "noise": noise,
                "delay": delay,
                "seed": 7000 + k,
                "levels": levels,
                "found": found[0],
                "sndr_db": [q.sndr_db for q in r],
                "level_db": [q.level_db for q in r],
                "clipped": [q.clipped for q in r],
                "level": j.level,
                "judged_sndr_db": j.sndr_db,
                "fault": j.fault.name,
            }
        )
    deltas = [0.8, None, -5.0, 0.4, 3.0, 3.0, 3.0, -0.6, 12.0]
    loop = lv.LevelLoop(-20.0, -20.0, -15.0)
    trace = [loop.update(d) for d in deltas]
    room = lv.LevelLoop(-20.0, -20.0, -10.0)
    room_frames = [22, 22, 6, 1, 13, 22]
    room_deltas = [4.0, 6.0, 4.0, -3.0, -9.0, 1.0]
    room_trace = [room.update(d, frames=n) for d, n in zip(room_deltas, room_frames, strict=True)]
    return {
        "seed": ld.SEED,
        "training_head": ld.training(ld.SEED, 600).tolist(),
        "paths": paths,
        "loop": {"start": -20.0, "ceiling": -15.0, "deltas": deltas, "levels": trace},
        "room_loop": {
            "start": -20.0,
            "ceiling": -10.0,
            "deltas": room_deltas,
            "frames": room_frames,
            "levels": room_trace,
        },
        "deltas": [[d, lv.quantise_delta(d)] for d in (0.37, -0.125, 0.125, 100.0, -100.0)],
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
        "frame_words": frame_word_cases(),
        "control_frames": control_frame_cases(),
        "ladder": ladder_cases(),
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
