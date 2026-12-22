"""The dense rungs (ADR-0164): the layout, its frame's two code blocks, its names and receiver."""

from __future__ import annotations

import numpy as np
import pytest

from aether_model.channel import make_channel
from aether_model.frame.codec import FrameCodec, scrambling_bits
from aether_model.frame.modes import DENSE, DENSE_MODES, LONG, MODES, WIDE
from aether_model.phy.blanker import NoiseBlanker
from aether_model.phy.pipeline import DecodedFrame, Modem
from aether_model.phy.preamble import DENSE_CORRELATION_BOUND, N_RV, preamble
from aether_model.waveform import NARROW_500, WIDE_2300

DENSE_RUNGS = [WIDE.rung_of(m.index) for m in DENSE_MODES]


def _heard(modem: Modem, burst: np.ndarray, channel: str, snr: float, seed: int) -> DecodedFrame:
    rng = np.random.default_rng(seed)
    x = np.concatenate((np.zeros(1200), burst, np.zeros(1600)))
    y = make_channel(
        channel,
        snr_db=snr,
        fs=8000,
        seed=seed,
        signal_power=1.0,
        cfo_hz=float(rng.uniform(-100, 100)),
        sro_ppm=float(rng.uniform(-50, 50)),
    ).process(x)
    frames = [d for d in modem.decode_buffer(y) if d.frame is not None]
    assert len(frames) == 1
    return frames[0]


def test_a_dense_frame_is_as_long_as_an_ordinary_one_and_carries_more() -> None:
    assert DENSE.duration_s == LONG.duration_s
    assert DENSE.qam_symbols > 1.25 * LONG.qam_symbols
    assert [r.index for r in WIDE.ladder[WIDE.common_rungs :]] == DENSE_RUNGS
    rates = [WIDE.ladder[r].payload_bytes for r in DENSE_RUNGS]
    assert rates == sorted(rates) and rates[0] > WIDE.ladder[WIDE.common_rungs - 1].payload_bytes


def test_every_dense_symbol_has_the_band_edges_and_its_pilots_move() -> None:
    odd, even = DENSE.pilot_carriers(1), DENSE.pilot_carriers(2)
    assert {odd[0], odd[-1]} == {even[0], even[-1]}, "the edges are always pilots"
    assert set(odd[1:-1]).isdisjoint(even[1:-1])


@pytest.mark.parametrize("mode", DENSE_MODES, ids=lambda m: m.name)
def test_a_frame_crosses_the_codec_whole_or_not_at_all(mode) -> None:  # type: ignore[no-untyped-def]
    codec = FrameCodec(mode, DENSE)
    payload = np.random.default_rng(mode.index).bytes(codec.payload_bytes)
    symbols = codec.encode(payload)
    assert len(symbols) == DENSE.qam_symbols
    noise = np.full(len(symbols), 1e-3)
    assert codec.decode(symbols, noise)[0] == payload
    broken = symbols.copy()
    broken[::2] = -broken[::2]
    got, held = codec.decode(broken, noise)
    assert got is None
    assert len(held) % codec.blocks == 0
    # the soft bits of the bad copy and a good one together
    assert codec.decode(symbols, noise * 0.1, buffer=held)[0] == payload


def test_the_dense_names_are_far_from_each_other() -> None:
    names = np.array(preamble(WIDE_2300).dense_sequences)
    assert len(names) == N_RV * len(DENSE_MODES)
    cross = np.abs(names.conj() @ names.T) / names.shape[1]
    np.fill_diagonal(cross, 0.0)
    assert cross.max() <= DENSE_CORRELATION_BOUND


def test_the_narrow_air_has_no_dense_rung() -> None:
    assert not preamble(NARROW_500).dense_sequences


@pytest.mark.parametrize("rung", DENSE_RUNGS)
def test_a_dense_frame_is_named_and_read_through_the_whole_receiver(rung: int) -> None:
    modem = Modem(WIDE_2300)
    rng = np.random.default_rng(rung)
    payload = rng.bytes(modem.rung_payload_bytes(rung))
    rv, follows = rung % 4, (rung + 1) % 4
    d = _heard(modem, modem.rung_burst(payload, rung, rv=rv, follows=follows), "awgn", 34.0, rung)
    assert d.frame is not None
    assert WIDE.rung_of(d.frame.mode) == rung
    assert (d.frame.rv, d.frame.follows) == (rv, follows)
    if rv in (0, 3):  # the versions that decode alone
        assert d.payload == payload


def test_a_dense_frame_is_read_through_a_fading_path() -> None:
    modem = Modem(WIDE_2300)
    read = 0
    for seed in range(8):
        payload = np.random.default_rng(seed).bytes(modem.rung_payload_bytes(20))
        d = _heard(modem, modem.rung_burst(payload, 20), "poor", 24.0, seed)
        read += d.payload == payload
    assert read >= 7


@pytest.mark.parametrize("mode", [MODES[0], MODES[7], MODES[13]], ids=lambda m: m.name)
def test_an_ordinary_frame_is_never_taken_for_a_dense_one(mode) -> None:  # type: ignore[no-untyped-def]
    modem = Modem(WIDE_2300)
    for seed in range(6):
        rng = np.random.default_rng(seed)
        payload = rng.bytes(modem.payload_bytes(mode))
        burst = modem.data_burst(payload, mode, rv=seed % 4, follows=(seed + 1) % 4)
        d = _heard(modem, burst, "moderate", 15.0, seed)
        assert d.frame is not None and d.frame.mode == mode.index


def test_the_blanker_leaves_a_frames_last_samples() -> None:
    """The segment a frame ends in is mostly silence: judged by its own level alone, up to 40
    samples of the last symbol were blanked as impulses."""
    modem = Modem(WIDE_2300)
    burst = modem.rung_burst(bytes(range(256)) * 4 + bytes(modem.rung_payload_bytes(23) - 1024), 23)
    for lead in range(0, 160, 13):
        x = np.concatenate((np.zeros(1200 + lead), burst, np.zeros(1600)))
        noise = np.random.default_rng(lead).normal(size=(2, len(x))) * 0.02
        y = x + noise[0] + 1j * noise[1]
        got = NoiseBlanker().process(y)
        end = 1200 + lead + len(burst)
        assert np.count_nonzero(got.blanked[end - 60 : end]) == 0


def test_the_scrambling_sequence_is_the_standards() -> None:
    """ETSI EN 300 421 §4.4.1: the sequence begins 03 F6 08 34 30 B8."""
    assert np.packbits(scrambling_bits(48)).tobytes() == bytes.fromhex("03f6083430b8")


@pytest.mark.parametrize("rung", [21, 22, 25])
def test_a_nearly_empty_dense_frame_is_read_too(rung: int) -> None:
    """The last block of a message: a few bytes, then zeros to the frame's end. Unscrambled, the
    zeros were one constellation point on every carrier, and no copy of such a frame decoded at
    +25 dB."""
    modem = Modem(WIDE_2300)
    n = modem.rung_payload_bytes(rung)
    payload = np.random.default_rng(rung).bytes(n // 20) + bytes(n - n // 20)
    d = _heard(modem, modem.rung_burst(payload, rung), "awgn", 27.0, rung)
    assert d.payload == payload
