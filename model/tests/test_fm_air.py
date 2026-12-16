"""The FM air on the link engine (ADR-0119): FM's numbers, its call fields, its control frame.

The engine runs unchanged in its rules on :func:`aether_model.fm.air.phy_timing`; these tests
hold the timing to the waveform and the bench, a call to the lowest rung, the protocol and the
symbol rate to the call's check, and run sessions in the simulator with a field station's
timing.
"""

from __future__ import annotations

import csv
import random
from dataclasses import replace
from pathlib import Path

import numpy as np
import pytest

from aether_model.fm import air
from aether_model.fm import coding as cd
from aether_model.fm import waveform as wf
from aether_model.fm.frames import ControlFrame, LevelReport
from aether_model.link.frames import CONNECT_BODY_8_BYTES, PROTOCOL_VERSION, GrantFrame, GrantKind
from aether_model.link.granted import (
    MAX_DATA,
    WIDE_MAX_DATA,
    GrantConfig,
    GrantedEngine,
    State,
    Transmit,
)
from aether_model.link.phy import Container, PhyTiming, TxFrame
from aether_model.link.rate import TRY_FRAMES_EVERY
from aether_model.link.sim import TwoStationSim


class _Sim(TwoStationSim):
    """The simulator, keeping every transmission each station handed over."""

    def __init__(self, *args: object, **kwargs: object) -> None:
        super().__init__(*args, **kwargs)  # type: ignore[arg-type]
        self.sent: list[list[Transmit]] = [[], []]

    def _launch(self, who: int, at: float, tx: Transmit) -> None:
        self.sent[who].append(tx)
        super()._launch(who, at, tx)


BENCH = Path(__file__).resolve().parents[2] / "bench" / "baselines" / "fm_ladder.csv"


def _pair(
    a_cfg: dict[str, object] | None = None,
    b_cfg: dict[str, object] | None = None,
    timing: PhyTiming | None = None,
) -> tuple[GrantedEngine, GrantedEngine]:
    timing = timing or air.phy_timing()

    def config(extra: dict[str, object] | None) -> GrantConfig:
        base: dict[str, object] = {
            "max_burst_s": 26.0,
            "capabilities": air.capabilities(),
            "protocol": air.PROTOCOL,
        }
        return GrantConfig(**{**base, **(extra or {})})  # type: ignore[arg-type]

    return (
        GrantedEngine("W4ODA", timing, config(a_cfg), seed=21),
        GrantedEngine("KK4XYZ", timing, config(b_cfg), seed=22),
    )


def _station(rng: random.Random) -> dict[str, object]:
    """A field station: keying lead, a decode latency with a tail, a deaf moment after
    transmitting, false detections now and then."""

    def latency(_rx: int, _frame: TxFrame, _end: float) -> float:
        return 0.05 + rng.expovariate(1.0 / 0.03)

    return {
        "key_lead": lambda _who: rng.uniform(0.0, 0.35),
        "decode_latency": latency,
        "rx_recovery_s": (0.15, 0.15),
        "phantoms_per_min": 2.0,
        "phantom_trusted": 0.1,
    }


def test_every_frame_is_as_long_as_the_waveform_makes_it() -> None:
    t = air.phy_timing()
    p = air.PARAMS
    symbols = 2 * p.guard + 2 * p.sync + p.word_block + cd.FRAME_BLOCKS * p.n
    assert t.data_frame_s == t.control_frame_s
    # the filter adds its span either side as tails
    assert t.data_frame_s == pytest.approx((symbols + 2 * wf.SPAN) / p.rate)
    assert t.floor_modes == 0 and t.floor_data_frame_s is None


def test_a_call_fits_the_lowest_rung() -> None:
    """ADR-0116 §8.2: the lowest rung went to 1/4 so that the connect body, its DATA header and
    its length fit it, and calls stay on the ladder's floor."""
    a, _ = _pair()
    assert air.capacities()[0] >= CONNECT_BODY_8_BYTES + 5
    assert a.robust_mode(False) == 0


def test_the_thresholds_are_the_benchs() -> None:
    """Each rung's threshold is the receiver's reading at its 10 % point in the committed
    bench, to a tenth of a decibel."""
    by: dict[tuple[int, float], list[tuple[float, int]]] = {}
    with BENCH.open() as f:
        for row in csv.DictReader(f):
            by.setdefault((int(row["rung"]), float(row["snr"])), []).append(
                (float(row["reported"]), int(row["decoded"]))
            )
    for k, threshold in enumerate(air.THRESHOLD_DB):
        xs = sorted(s for r, s in by if r == k)
        fer = [1 - float(np.mean([d for _, d in by[(k, s)]])) for s in xs]
        reads = [float(np.median([v for v, _ in by[(k, s)]])) for s in xs]
        i = next(j for j in range(len(xs) - 1) if fer[j] > 0.1 >= fer[j + 1])
        x = xs[i] + (xs[i + 1] - xs[i]) * (fer[i] - 0.1) / (fer[i] - fer[i + 1])
        assert float(np.interp(x, xs, reads)) == pytest.approx(threshold, abs=0.05), k
    assert list(air.THRESHOLD_DB) == sorted(air.THRESHOLD_DB)


def test_the_control_frame_carries_the_callsign_and_the_level_reports() -> None:
    engine = GrantFrame(GrantKind.HEADER, session=5, count=2).encode()
    frame = ControlFrame(engine, "KK4ODA-10", LevelReport(-4.5, 23.0), -1.25)
    payload = frame.encode()
    assert len(payload) == air.capacities()[0]
    assert ControlFrame.decode(payload) == frame
    plain = ControlFrame(engine, "W4ODA")
    assert ControlFrame.decode(plain.encode()) == plain
    # the longest callsign the field names fits with both reports
    longest = ControlFrame(engine, "A" * 15, LevelReport(1.0, 2.0), 0.5)
    assert ControlFrame.decode(longest.encode()) == longest


def test_a_wide_control_frame_keeps_the_engines_first_seven_bytes_in_place() -> None:
    """ADR-0151: FM protocol 2's two more engine bytes go after the reports, flagged, so the
    first seven are where FM protocol 1 reads them; a 15-character callsign with both reports
    leaves Δ out, then the report, never the engine's bytes or the callsign."""
    engine = GrantFrame(GrantKind.ANSWER, 5, count=22, n=12, wide=True).encode()
    assert len(engine) == 9
    frame = ControlFrame(engine, "VE3/KK4ODA-15", LevelReport(-1.0, 20.0), 0.75)
    payload = frame.encode()
    assert len(payload) == air.capacities()[0]
    assert payload[:7] == engine[:7]
    assert ControlFrame.decode(payload) == frame
    longest = ControlFrame(engine, "A" * 15, LevelReport(1.0, 2.0), 0.5)
    read = ControlFrame.decode(longest.encode())
    assert read == replace(longest, delta_db=None)
    assert GrantFrame.decode(read.engine).count == 22


def _bulk(protocol: int, snr_db: float) -> tuple[float, int]:
    """A 50 kB reply from the called station: its rate after the call, and its largest room."""
    a, b = _pair({"protocol": protocol}, {"protocol": protocol})
    sim = _Sim(a, b, snr_db=snr_db, seed=3)
    a.connect(b.my_call)
    b.send(bytes(range(256)) * 200)
    now, up = 0.0, None
    while len(sim.delivered(0)) < 51_200 and now < 600.0:
        now += 0.5
        sim.run(until=now)
        if up is None and a.state is State.CONNECTED:
            up = now
    assert up is not None and len(sim.delivered(0)) == 51_200
    rooms = [sum(f.container is Container.DATA for f in tx.frames) for tx in sim.sent[1]]
    return 8 * 51_200 / (now - up), max(rooms)


def test_fm_protocol_2_grants_rooms_of_22_frames_and_carries_more() -> None:
    """ADR-0151: six-frame rooms cap FM at about 61 % of the rung's rate (Phase F's F2); FM
    protocol 2 grants up to 22 and carries the same reply faster. Protocol 1 keeps six. 1.2, not
    1.25: a lost try goes again at the choice (§2.8), which the simulator's combining charges
    3 to 4 % that the air did not give back."""
    old_bps, old_room = _bulk(air.PROTOCOL_BASE + 1, 20.0)
    new_bps, new_room = _bulk(air.PROTOCOL, 20.0)
    assert (old_room, new_room) == (MAX_DATA, WIDE_MAX_DATA)
    assert new_bps > 1.2 * old_bps, (old_bps, new_bps)


def test_a_try_in_a_room_of_22_puts_a_frame_at_the_rung_above_in_each_six() -> None:
    """ADR-0151 §2.5: a try is one frame in each six of the room. One frame in 22 made a try take
    three full rooms, and a wait counted in rooms of 22 outlasted a 50 kB transfer: the harness's
    clean path stayed at the rung it started on."""
    a, b = _pair({"protocol": air.PROTOCOL}, {"protocol": air.PROTOCOL})
    sim = _Sim(a, b, snr_db=20.0, seed=3)
    a.connect(b.my_call)
    b.send(bytes(range(256)) * 200)
    now = 0.0
    while len(sim.delivered(0)) < 51_200 and now < 600.0:
        now += 0.5
        sim.run(until=now)
    tries = []
    for tx in sim.sent[1]:
        modes = [f.mode for f in tx.frames if f.container is Container.DATA]
        if len(modes) == WIDE_MAX_DATA and len(set(modes)) == 2:
            tries.append(modes.count(max(modes)))
    assert tries and all(n == WIDE_MAX_DATA // TRY_FRAMES_EVERY for n in tries), tries


def test_a_try_in_a_room_of_22_goes_last() -> None:
    """ADR-0151 §2.7: a long room's tries are its last new frames. At its start a lost try held
    the window's base, and the 24-frame window let F3's next room of 22 carry 5 frames."""
    a, b = _pair({"protocol": air.PROTOCOL}, {"protocol": air.PROTOCOL})
    sim = _Sim(a, b, snr_db=20.0, seed=3)
    a.connect(b.my_call)
    b.send(bytes(range(256)) * 200)
    now = 0.0
    while len(sim.delivered(0)) < 51_200 and now < 600.0:
        now += 0.5
        sim.run(until=now)
    placed = []
    for tx in sim.sent[1]:
        modes = [f.mode for f in tx.frames if f.container is Container.DATA]
        if len(modes) == WIDE_MAX_DATA and len(set(modes)) == 2:
            top = max(modes)
            k = modes.count(top)
            placed.append(modes[-k:] == [top] * k)
    assert placed and all(placed), placed


def test_a_lost_try_is_resent_below_its_rung() -> None:
    """ADR-0151 §2.8: a try of the rung above that failed goes again at the choice (in pieces
    when its body fits no slower rung), not at its own rung: lost there again it held the
    window's base, and F4's next room of 22 carried 5 frames."""
    a, b = _pair({"protocol": air.PROTOCOL}, {"protocol": air.PROTOCOL})
    t = air.phy_timing()
    sim = _Sim(
        a,
        b,
        snr_db=16.0,
        seed=3,
        thresholds=t.mode_threshold_db,
        control_thresholds=t.control_threshold_db,
    )
    a.connect(b.my_call)
    b.send(bytes(range(256)) * 200)
    now = 0.0
    while len(sim.delivered(0)) < 51_200 and now < 600.0:
        now += 0.5
        sim.run(until=now)
        a.tick(sim.t)
        b.tick(sim.t)
    assert len(sim.delivered(0)) == 51_200
    first: dict[int, int] = {}
    again = []
    for tx in sim.sent[1]:
        data = [f for f in tx.frames if f.container is Container.DATA]
        top = max((f.mode for f in data), default=None)
        for f in data:
            seq = f.payload[1]
            if seq in first:
                again.append((first[seq], f.mode))
            elif len({g.mode for g in data}) == 2 and f.mode == top:
                first[seq] = f.mode
    assert again and all(later < tried for tried, later in again), again


@pytest.mark.parametrize("seed", range(4))
def test_an_fm_session_completes_with_no_overlap(seed: int) -> None:
    rng = random.Random(seed)
    a, b = _pair()
    snr = (8.0, 14.0, 22.0, 4.0)[seed]
    t = air.phy_timing()
    sim = TwoStationSim(
        a,
        b,
        snr_db=snr,
        seed=seed,
        thresholds=t.mode_threshold_db,
        control_thresholds=t.control_threshold_db,
        **_station(rng),  # type: ignore[arg-type]
    )
    to_b = bytes(rng.randrange(256) for _ in range(6000))
    to_a = bytes(rng.randrange(256) for _ in range(800))
    a.connect(b.my_call)
    a.send(to_b)
    b.send(to_a)
    now = 0.0
    while now < 900.0 and not (sim.delivered(1) == to_b and sim.delivered(0) == to_a):
        now += 1.0
        sim.run(until=now)
        a.tick(sim.t)
        b.tick(sim.t)
    assert sim.delivered(1) == to_b and sim.delivered(0) == to_a
    a.disconnect()
    while now < 1300.0 and not (a.state is State.IDLE and b.state is State.IDLE):
        now += 1.0
        sim.run(until=now)
        a.tick(sim.t)
        b.tick(sim.t)
    assert a.state is State.IDLE and b.state is State.IDLE
    assert sim.overlaps() == []


def test_a_station_ignores_a_call_of_hfs_protocol() -> None:
    a, b = _pair(a_cfg={"protocol": 13, "call_tries": 2})
    sim = TwoStationSim(a, b, snr_db=20.0, seed=1)
    a.connect(b.my_call)
    sim.run(until=120.0)
    a.tick(sim.t)
    b.tick(sim.t)
    assert b.state is State.IDLE and a.state is State.IDLE
    assert any("link protocol 13" in e for e in sim.st[1].events)


def test_a_station_refuses_a_call_at_another_symbol_rate() -> None:
    a, b = _pair(a_cfg={"capabilities": air.capabilities(2400.0), "call_tries": 2})
    sim = TwoStationSim(a, b, snr_db=20.0, seed=1)
    a.connect(b.my_call)
    sim.run(until=120.0)
    a.tick(sim.t)
    b.tick(sim.t)
    assert b.state is State.IDLE and a.state is State.IDLE


def test_every_data_frame_of_a_session_is_on_the_ladder() -> None:
    a, b = _pair()
    sim = _Sim(a, b, snr_db=30.0, seed=3)
    a.connect(b.my_call)
    a.send(bytes(3000))
    now = 0.0
    while sim.delivered(1) != bytes(3000) and now < 300.0:
        now += 1.0
        sim.run(until=now)
    assert sim.delivered(1) == bytes(3000)
    sent = [f for tx in sim.sent[0] for f in tx.frames if f.container is Container.DATA]
    assert sent and all(0 <= f.mode < len(cd.LADDER) and not f.floor for f in sent)


def test_the_ladder_goes_ahead_of_a_call_and_an_acceptance_and_the_call_connects_first_try() -> (
    None
):
    # with no preamble announced, only the slot the try grants waits for the acceptance
    a, b = _pair({"call_tries": 3}, timing=replace(air.phy_timing(), preamble_detect_s=None))
    sim = _Sim(a, b, snr_db=20.0, seed=4, key_lead=lambda who: 0.35)
    a.connect(b.my_call)
    now = 0.0
    while len(sim.sent[0]) < 2 and now < 60.0:
        now += 0.5
        sim.run(until=now)
        a.tick(sim.t)
        b.tick(sim.t)
    assert a.state is State.CONNECTED
    call, accept = sim.sent[0][0], sim.sent[1][0]
    for tx in (call, accept):
        assert tx.lead_s == pytest.approx(air.CALL_LEAD_S)  # type: ignore[attr-defined]
        assert tx.duration_s == pytest.approx(air.CALL_LEAD_S + air.frame_s())
    assert sum(1 for tx in sim.sent[0] if tx.cause == "connect") == 1  # type: ignore[attr-defined]
    # a header carries no ladder
    later = [tx for tx in sim.sent[0][1:] if tx.frames]
    assert later and all(tx.lead_s == 0.0 for tx in later)  # type: ignore[attr-defined]


def test_fm_guesses_with_the_controllers_own_prior() -> None:
    """FM's rate code 0 shares the capability bits with HF's 2 300 Hz air, whose guess is 1 dB.
    On FM's ladder that guess turned the rung round every exchange with the level held still
    (``07-c7-engine.md``), so an FM protocol takes the controller's own 3 dB and 0.5 dB."""
    a, _ = _pair()
    assert a.rate.prior_margin_db == 3.0
    assert a.rate.family_gain_db == 0.5
    hf, _ = _pair({"protocol": PROTOCOL_VERSION})
    assert hf.rate.prior_margin_db == 1.0


@pytest.mark.parametrize("protocol", [air.PROTOCOL, PROTOCOL_VERSION])
def test_every_fm_transmission_keeps_its_header(protocol: int) -> None:
    """ADR-0123 §2.1: the header carries the sender's callsign, FM's identification, so no FM
    transmission leaves it out (R7's elision is HF's alone). The same transfer on HF's protocol
    elides headers, so the check can fail (pinned, with no reply wait, as R7's own test)."""
    a, b = _pair({"protocol": protocol, "reply_wait_s": 0.0}, {"protocol": protocol})
    a.pin_mode(4)
    sim = _Sim(a, b, snr_db=30.0, seed=3)
    a.connect(b.my_call)
    a.send(bytes(20000))
    now = 0.0
    while sim.delivered(1) != bytes(20000) and now < 600.0:
        now += 1.0
        sim.run(until=now)
        a.tick(sim.t)
        b.tick(sim.t)
    assert sim.delivered(1) == bytes(20000)
    # a call is a DATA frame whose body names both callsigns
    keyed = [tx for tx in sim.sent[0] if tx.frames and tx.cause != "connect"]  # type: ignore[attr-defined]
    headless = [tx for tx in keyed if tx.frames[0].container is Container.DATA]
    if protocol == air.PROTOCOL:
        assert a.stats.headers_elided == 0 and headless == []
    else:
        assert a.stats.headers_elided > 0


@pytest.mark.parametrize("queued", [50_000, 2_000])
def test_a_cut_is_declared_lost_at_both_ends_within_a_minute(queued: int) -> None:
    """Gate 6's J.2: a link cut mid-transfer is declared lost at both ends within 60 s. The
    called station (the slave, a gateway sending) had held a cut 107 s: its link timeout counted
    the floor's open window FM never opens, and four of FM's exchanges are 62 s (Phase F,
    2026-12-14)."""
    a, b = _pair()
    cut = 30.0
    sim = TwoStationSim(a, b, snr_schedule=lambda t: -60.0 if t > cut else 20.0, seed=1)
    a.connect("KK4XYZ")
    b.send(b"x" * queued)
    ended: dict[int, float] = {}
    t = 0.0
    while len(ended) < 2 and t < cut + 300.0:
        t += 0.25
        sim.run(until=t)
        for who, engine in enumerate((a, b)):
            if who not in ended and t > cut and engine.state is State.IDLE:
                ended[who] = t - cut
    assert len(ended) == 2
    assert max(ended.values()) < 60.0, ended


def test_a_relay_says_so_in_its_frame_word() -> None:
    """ADR-0152 §2.6: a digipeater's relay sends the word 256 above the original's, read back as a
    relay before any decoding; a relay word stands 1.49 word lengths or more from every other."""
    from aether_model.fm import coding as cd
    from aether_model.fm import waveform as wf

    for word in (cd.FrameWord(None), cd.FrameWord(9, 3, 2)):
        relay = cd.FrameWord(word.rung, word.copy, word.following, relay=True)
        assert relay.value == word.value + 256
        assert cd.FrameWord.of(relay.value) == relay
        assert cd.FrameWord.of(word.value) == word
    assert cd.FrameWord.of(512) is None
    words = wf.word_codebook(cd.WORD_SYMBOLS)
    assert len(words) == 512
    n = cd.WORD_SYMBOLS
    gram = np.real(words.conj() @ words.T) / n
    np.fill_diagonal(gram, -np.inf)
    assert gram[:256, :256].max() < 1e-9  # the direct words as before: 2·n apart
    assert 2 * n * (1 - gram.max()) >= 1.49 * n
