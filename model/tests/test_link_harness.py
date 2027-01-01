"""Link layer over the *real* PHY and channel simulator (roadmap P2-1).

These drive two :class:`~aether_model.link.granted.GrantedEngine` stations through the actual
modem — real acquisition, demodulation, LDPC decoding and LLR-domain HARQ-IR combining — so they
are slower than the lossy-pipe tests in ``test_granted.py``. They prove the protocol works on
the waveform, not just on the abstract channel model."""

from __future__ import annotations

import pytest

from aether_model.frame.modes import WIDE
from aether_model.link.granted import QUICK_FIRST_TRIES, GrantConfig, GrantedEngine, State
from aether_model.link.harness import (
    PhyBridge,
    bandwidth_capabilities,
    phy_timing,
    two_modem_sim,
)
from aether_model.link.phy import Container, SoftFrame, TxFrame
from aether_model.waveform import NARROW_500, WIDE_2300, WaveformParams


@pytest.fixture(scope="module")
def timing() -> object:
    return phy_timing()


def test_real_phy_connect_transfer_disconnect(timing: object) -> None:
    a = GrantedEngine("W4ODA", timing, seed=1)
    b = GrantedEngine("KK4XYZ", timing, seed=2)
    sim = two_modem_sim(a, b, channel="awgn", snr_db=8.0, seed=7)
    msg = b"Aether HF link layer over the real waveform. The quick brown fox. 73" * 2
    a.connect("KK4XYZ")
    a.send(msg)
    a.disconnect()
    sim.run(until=600)
    assert sim.delivered(1) == msg
    assert a.state is State.IDLE and b.state is State.IDLE
    assert sim.bridge.detected == sim.bridge.rendered  # clean channel: nothing dropped


def test_real_phy_harq_ir_rescue_below_threshold(timing: object) -> None:
    """QPSK ½ pinned and driven at 0 dB (≈ 1 dB below its single-shot threshold): the
    transfer completes only because the receiver soft-combines real LLRs across redundancy
    versions."""
    rung = WIDE.rung_of(4)
    cfg = GrantConfig(initial_mode=rung, max_mode=rung, max_retries=40)
    a = GrantedEngine("W4ODA", timing, cfg, seed=1)
    b = GrantedEngine("KK4XYZ", timing, cfg, seed=2)
    # pinned, not capped: C1 at the sender (ADR-0094) chooses its own rung under the cap
    a.pin_mode(rung)
    sim = two_modem_sim(a, b, channel="awgn", snr_db=0.0, seed=3)
    msg = bytes((i * 91) % 256 for i in range(300))
    a.connect("KK4XYZ")
    a.send(msg)
    a.disconnect()
    sim.run(until=1500)
    assert sim.delivered(1) == msg
    assert b.stats.harq_rescues > 0


def test_the_bridge_leaves_room_for_a_control_burst_read_as_data() -> None:
    """On a fading channel the detector now and then reads a control burst's header as
    DATA and the receiver wants the long layout's samples; a real receiver has them,
    because audio keeps arriving, so the bridge's buffer must too. Found seven minutes
    into a Poor-channel run of the link bench, as "frame runs past the end of the buffer"."""
    for params in (WIDE_2300, NARROW_500):
        bridge = PhyBridge(channel="poor", snr_db=10.0, params=params)
        control = bridge.modem.control_burst(bytes(7), 0)
        buf = bridge.padded(control)
        # the longest OFDM layout of the air
        span = max(x.samples for x in bridge.modem.air.layouts) + bridge.modem.rx.dem.fft_offset
        # a start anywhere up to a symbol late still fits a DATA span
        assert len(buf) >= bridge.lead + params.symbol_samples + span, params.bandwidth
        for rung in (0, bridge.modem.air.floor_modes):  # the tone floor's, and an OFDM one
            capacity = int(phy_timing(params).data_capacity[rung])
            data = bridge.modem.rung_burst(bytes(capacity), rung, 0)
            assert len(bridge.padded(data)) >= bridge.lead + len(data) + bridge.tail


@pytest.mark.parametrize("params", [WIDE_2300, NARROW_500], ids=["2300", "500"])
def test_real_phy_session_on_the_tone_floor(params: object) -> None:
    """At −14 dB (3 kHz, the OFDM frames' reference) nothing but the tone floor (ADR-0013)
    carries a frame on either air: the call's three quick tries go unread (ADR-0169), then its
    first both-ways try, its OFDM part then tone-24 (ADR-0126), is answered on its tone part, and
    the session runs data and acknowledgements on tone frames through the real modem."""
    timing = phy_timing(params)  # type: ignore[arg-type]
    a = GrantedEngine("W4ODA", timing, seed=1)
    b = GrantedEngine("KK4XYZ", timing, seed=2)
    sim = two_modem_sim(a, b, channel="awgn", snr_db=-14.0, seed=4, params=params)  # type: ignore[arg-type]
    msg = b"Aether HF on the tone floor. 73"
    a.connect("KK4XYZ")
    a.send(msg)
    a.disconnect()
    sim.run(until=900)
    assert sim.delivered(1) == msg
    assert a.state is State.IDLE and b.state is State.IDLE
    # the call both ways, answered at once on its floor part; everything after it on the floor
    air = sim.bridge.modem.air
    sent = sim.bridge.modes_sent
    quick = [a.robust_mode(False)] * QUICK_FIRST_TRIES  # ADR-0169's quick tries, unread
    both = len(quick) + 2
    assert sent[:both] == [*quick, a.robust_mode(False), 0] and a.stats.frames_sent > 0, sent
    assert set(sent[both:]) <= set(range(air.floor_modes)), sent


def test_real_phy_probe_reports_both_directions(timing: object) -> None:
    """A probe over the real modem: the answer carries the SNR the probe arrived at, and
    the prober measures the answer — two readings of one path, no session."""
    a = GrantedEngine("W4ODA", timing, seed=1)
    b = GrantedEngine("KK4XYZ", timing, seed=2)
    sim = two_modem_sim(a, b, channel="awgn", snr_db=8.0, seed=9)
    a.probe("KK4XYZ")
    sim.run(until=60)
    reports = [e for e in sim.events(0) if e.startswith("probe:")]
    assert len(reports) == 1, sim.events(0)
    words = reports[0].split()
    # "probe:KK4XYZ hears us at <x> dB, heard at <y> dB"
    theirs, ours = float(words[4]), float(words[8])
    assert abs(theirs - 8.0) < 3.0 and abs(ours - 8.0) < 3.0, reports
    assert any(e.startswith("probed:W4ODA at") for e in sim.events(1))
    assert a.state is State.IDLE and b.state is State.IDLE


@pytest.mark.slow
def test_real_phy_transfer_on_poor_channel(timing: object) -> None:
    """ITU Poor at +12 dB with adaptive rate: the transfer must still complete bit-exact."""
    a = GrantedEngine("W4ODA", timing, seed=1)
    b = GrantedEngine("KK4XYZ", timing, seed=2)
    sim = two_modem_sim(a, b, channel="poor", snr_db=12.0, seed=5)
    msg = bytes((i * 53) % 256 for i in range(500))
    a.connect("KK4XYZ")
    a.send(msg)
    a.disconnect()
    sim.run(until=2000)
    assert sim.delivered(1) == msg


@pytest.mark.parametrize(
    ("params", "snr_db"), [(WIDE_2300, 5.0), (NARROW_500, 15.0)], ids=["2300", "500"]
)
@pytest.mark.parametrize(("channel", "grid"), [("good", True), ("flutter", False)])
def test_real_phy_sessions_take_the_grid_only_on_a_slow_path(
    params: WaveformParams, snr_db: float, channel: str, grid: bool
) -> None:
    """ADR-0170: the receiver's Doppler pick on the LONG frames it reads sets its wish. On ITU
    Good (0.5 Hz) the session moves to the grid twins and its data still crosses; on 10 Hz
    flutter it keeps LONG, whose pilots in every symbol follow the channel."""
    timing = phy_timing(params)
    cfg = GrantConfig(capabilities=bandwidth_capabilities(params))
    a = GrantedEngine("W4ODA", timing, cfg, seed=1)
    b = GrantedEngine("KK4XYZ", timing, cfg, seed=2)
    sim = two_modem_sim(
        a, b, channel=channel, snr_db=snr_db, seed=7, params=params, continuous=True
    )
    sent: list[bool] = []
    render = sim._factory

    def spy(frame: TxFrame, *args: float) -> SoftFrame | None:
        if frame.container is Container.DATA:
            sent.append(frame.grid)
        return render(frame, *args)

    sim._factory = spy
    msg = bytes((i * 37) % 251 for i in range(6000))
    a.connect("KK4XYZ")
    a.send(msg)
    while sim.delivered(1) != msg and sim.t < 400.0:
        sim.run(until=sim.t + 10.0)
    assert sim.delivered(1) == msg
    assert a.grid_tx is grid
    assert any(sent) is grid
