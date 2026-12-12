"""The FM waveform candidates and the level calibration (ADR-0116, ADR-0117; step 10.2c).

The candidates are checked on clean audio, through the FM model at a strong CNR and through
the sound cards' clocks at ±200 ppm; the code by its round trip; the level's Stage 1 judge by
the curve classes §2.2 names; and Stage 2's loop by its limits.
"""

from __future__ import annotations

import math
from dataclasses import replace
from fractions import Fraction

import numpy as np
import pytest

from aether_model.fm import channel as ch
from aether_model.fm import coding as cd
from aether_model.fm import level as lv
from aether_model.fm import profiles as pf
from aether_model.fm import waveform as wf

LEAD = int(0.3 * ch.FS)


def _bits(rng: np.random.Generator, n: int) -> np.ndarray:
    return rng.integers(0, 2, n).astype(np.uint8)


@pytest.mark.parametrize("modulation", cd.MODULATIONS)
def test_constellations_have_unit_power_and_their_llrs_sign_the_bits(modulation: str) -> None:
    con = cd.constellation(modulation)
    rng = np.random.default_rng(1)
    b = _bits(rng, 960 * cd.BITS[modulation])
    s = con.map(b)
    assert np.mean(np.abs(s) ** 2) == pytest.approx(1.0, rel=0.02)
    llr = con.llr(s, np.full(len(s), 1e-3))
    assert np.array_equal((llr < 0).astype(np.uint8), b)


@pytest.mark.parametrize(
    "rung", [cd.Rung("qpsk", Fraction(1, 2)), cd.Rung("qam64", Fraction(5, 6))]
)
def test_a_codeword_round_trips(rung: cd.Rung) -> None:
    cw = cd.Codeword(rung, 480)
    payload = bytes(np.random.default_rng(2).integers(0, 256, cw.payload_bytes, dtype=np.uint8))
    sym = cw.encode(payload)
    assert len(sym) == 480
    assert cw.decode(sym + 0.05 * np.exp(1j * np.arange(480)), 0.01) == payload
    assert cw.decode(np.zeros(480, dtype=complex), 0.01) is None


def _scfde_through(link: ch.FmLinkConfig, modulation: str) -> tuple[int, float]:
    sc = wf.ScFde(wf.SCFDE_VOICE)
    con = cd.constellation(modulation)
    rng = np.random.default_rng(3)
    sent = [_bits(rng, wf.SCFDE_VOICE.data * cd.BITS[modulation]) for _ in range(6)]
    blocks = [con.map(b) for b in sent]
    x = np.concatenate([np.zeros(LEAD), sc.audio(blocks) * 10 ** (-12 / 20), np.zeros(7200)])
    heard = ch.FmLink(link).process(x, keyed=True)
    r = sc.receive(wf.blank_clicks(heard), LEAD, len(blocks))
    errors = sum(
        int(np.sum((con.llr(s, nv) < 0).astype(np.uint8) != b))
        for s, nv, b in zip(r.symbols, r.noise_var, sent, strict=True)
    )
    return errors, r.snr_db


def test_scfde_carries_16qam_through_the_wide_profile() -> None:
    errors, snr = _scfde_through(pf.link("wide", 30.0, seed=1), "qam16")
    assert errors == 0
    assert snr > 20


@pytest.mark.parametrize("ppm", [-200.0, 200.0])
def test_scfde_follows_a_sound_card_200_ppm_off(ppm: float) -> None:
    cfg = pf.link("wide", 30.0, seed=1)
    cfg = replace(cfg, sender_card=replace(cfg.sender_card, clock_ppm=ppm))
    errors, snr = _scfde_through(cfg, "qam16")
    assert errors == 0
    assert snr > 20


def test_ofdm_and_fsk_round_trip_on_clean_audio() -> None:
    rng = np.random.default_rng(4)
    of = wf.CpOfdm(wf.OFDM_VOICE)
    con = cd.constellation("qpsk")
    nd = len(wf.OFDM_VOICE.data_index)
    b = _bits(rng, nd * 8 * 2)
    data = con.map(b)
    audio = np.concatenate([np.zeros(LEAD), of.audio(data), np.zeros(4800)])
    r = of.receive(audio, LEAD, 8)
    got = con.llr(np.concatenate(r.symbols), np.concatenate(r.noise_var)) < 0
    assert np.array_equal(got.astype(np.uint8), b)
    fs = wf.Cpfsk4(wf.FSK_VOICE)
    b = _bits(rng, 480)
    audio = np.concatenate([np.zeros(LEAD), fs.audio(b), np.zeros(4800)])
    llr, _ = fs.receive(audio, LEAD, 240)
    assert np.array_equal((llr < 0).astype(np.uint8), b)


LADDER = lv.ladder_levels(-20.0, 0.0)
# The class and fault rules do not depend on the ladder's length: six steps keep the cases short.
LEVELS = [-27.5 + 3.0 * k for k in range(6)]


def test_the_ladder_is_its_steps_3_db_apart_under_the_ceiling() -> None:
    assert len(LADDER) == lv.STEPS
    assert np.allclose(np.diff(LADDER), 3.0)
    assert np.mean(LADDER) == pytest.approx(-20.0)
    low = lv.ladder_levels(-5.0, -8.0)
    assert low[-1] == pytest.approx(-8.0)


def _curve(peak: float, width: float = 4.0) -> list[float]:
    return [20.0 - ((x - peak) / width) ** 2 for x in LEVELS]


def test_a_peaked_curve_backs_off_a_decibel_from_the_parabola() -> None:
    j = lv.judge_ladder(LEVELS, _curve(-19.0))
    assert j.curve is lv.Curve.PEAKED
    assert j.level == pytest.approx(-20.0, abs=0.3)


def test_rising_falling_flat_and_irregular_curves() -> None:
    assert lv.judge_ladder(LEVELS, list(np.linspace(5, 20, 6))).curve is lv.Curve.RISING
    j = lv.judge_ladder(LEVELS, list(np.linspace(20, 5, 6)))
    assert j.curve is lv.Curve.FALLING
    assert j.level == LEVELS[0]
    flat = [10, 15, 16, 16.2, 16.1, 16.3]
    j = lv.judge_ladder(LEVELS, [16.0 + 0.2 * k for k in range(6)])
    assert j.curve is lv.Curve.FLAT
    assert j.keep
    j = lv.judge_ladder(LEVELS, [16.0, 16.2, 16.5, 16.4, 16.6, 16.4])
    assert j.curve is lv.Curve.FLAT
    j = lv.judge_ladder(LEVELS, flat)
    assert j.curve is lv.Curve.FLAT
    assert j.level == LEVELS[2]  # the knee
    j = lv.judge_ladder(LEVELS, [10, 14, 6, 15, 17, 12])
    assert j.curve is lv.Curve.IRREGULAR
    assert j.keep


def _radio(knee: float, after: float) -> tuple[list[float], list[float]]:
    """A recorded radio's shape on the ladder: the SNDR rises 3 dB a step to 12.5 dB at
    ``knee`` and changes by ``after`` dB a step past it; the received level is a floor of
    -33 dBFS plus the signal over a noise 6 dB above the SNDR's (the FTM-6000's high floor
    lets half the rise through)."""
    sndr = [12.5 + (x - knee if x < knee else (x - knee) * after / 3.0) for x in LADDER]
    heard = [-33.0 + 10 * math.log10(1 + 10 ** ((min(x, knee) - knee + 6.5) / 10)) for x in LADDER]
    rise = [max(0.0, x - knee) * 0.33 if after < 0 else 0.0 for x in LADDER]
    heard = [h + r for h, r in zip(heard, rise, strict=True)]
    return sndr, heard


def test_the_received_level_names_compression_an_agc_and_clipping() -> None:
    # a deviation limiter past the best (the D710): the SNDR falls, the level rises slowly
    limiter, follows = _radio(-26.0, -0.8)
    assert lv.judge_ladder(LADDER, limiter, follows).fault is lv.Fault.NONE
    # a compressor (the IC-9700's): the SNDR and the level both stop at the knee
    plateau, held_top = _radio(-30.0, 0.0)
    assert lv.judge_ladder(LADDER, plateau, held_top).fault is lv.Fault.COMPRESSED
    # an AGC: the SNDR rises through the ladder, the level does not move
    rising = [x + 30.0 for x in LADDER]
    held = [-20.0 + 0.2 * (k % 2) for k in range(len(LADDER))]
    assert lv.judge_ladder(LADDER, rising, held).fault is lv.Fault.AGC
    assert lv.judge_ladder(LADDER, rising, [x - 3 for x in LADDER]).fault is lv.Fault.NONE
    clicks = [0.0] * len(LADDER)
    clicks[3], clicks[8] = 2e-4, 3e-4  # a click at full scale is no clipping
    assert lv.judge_ladder(LADDER, limiter, follows, clicks).fault is lv.Fault.NONE
    clipped = [0.0] * (len(LADDER) - 2) + [4e-3, 0.03]
    assert lv.judge_ladder(LADDER, limiter, follows, clipped).fault is lv.Fault.CLIPPING


def test_stage_2_moves_by_the_reported_delta_within_its_limits() -> None:
    loop = lv.LevelLoop(-20.0, -20.0, ceiling=-10.0)
    assert loop.frame_level(1) == -18.5
    assert loop.frame_level(0) == -21.5
    assert loop.update(0.4) == -20.0  # inside the deadband
    assert loop.update(4.0) == -19.5  # 0.5 dB up at most
    assert loop.update(-8.0) == -20.5  # 1 dB down at most
    assert loop.update(-8.0, frozen=True) == -20.5
    for _ in range(40):
        loop.update(6.0)
    assert loop.level == -14.0  # 6 dB above the calibrated level
    tight = lv.LevelLoop(-12.0, -12.0, ceiling=-12.0)
    assert tight.level == -13.5  # the probe's high frames stay under the ceiling
    assert lv.quantise_delta(0.37) == 0.25
    assert lv.quantise_delta(99.0) == pytest.approx(31 * 0.25)


def test_the_noise_is_read_near_each_symbol_and_never_under_the_pilots() -> None:
    con = cd.constellation("qpsk")
    rng = np.random.default_rng(5)
    sym = con.map(_bits(rng, 2 * 400))
    noisy = sym.copy()
    noisy[200:240] += rng.normal(0, 0.5, 40) + 1j * rng.normal(0, 0.5, 40)  # a fade's burst
    nv = con.track_noise(noisy, 0.01)
    assert np.all(nv >= 0.01)
    assert np.median(nv[210:230]) > 10 * np.median(nv[:150])
    assert np.median(nv[:150]) == pytest.approx(0.01)
