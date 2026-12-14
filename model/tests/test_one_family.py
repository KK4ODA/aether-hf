"""The granted engine on an air of one family (ADR-0119 §2.1), and the level a block goes at.

FM's air has no tone floor. The engine runs on it unchanged in its rules: what it has only
because HF has two families is switched off when ``PhyTiming`` gives no floor. The air here is
:mod:`aether_model.link.bpsk_air`, a throwaway stand-in for FM's.
"""

from __future__ import annotations

import random
from collections.abc import Callable

import pytest

from aether_model.link.bpsk_air import phy_timing
from aether_model.link.granted import GrantConfig, GrantedEngine, State, Transmit
from aether_model.link.phy import Container, TxFrame
from aether_model.link.sim import TwoStationSim


class _Sim(TwoStationSim):
    """The simulator, keeping every transmission each station handed over."""

    def __init__(self, *args: object, **kwargs: object) -> None:
        super().__init__(*args, **kwargs)  # type: ignore[arg-type]
        self.sent: list[list[Transmit]] = [[], []]

    def _launch(self, who: int, at: float, tx: Transmit) -> None:
        self.sent[who].append(tx)
        super()._launch(who, at, tx)


def _pair(**cfg: object) -> tuple[GrantedEngine, GrantedEngine]:
    timing = phy_timing()

    def config() -> GrantConfig:
        return GrantConfig(max_mode=2, max_burst_s=26.0, **cfg)  # type: ignore[arg-type]

    return (
        GrantedEngine("W4ODA", timing, config(), seed=11),
        GrantedEngine("KK4XYZ", timing, config(), seed=12),
    )


def _station_model(rng: random.Random) -> dict[str, object]:
    """A field station: a keying lead, a decode latency with a tail, a receiver deaf a moment
    after transmitting, false detections now and then."""

    def latency(_rx: int, _frame: TxFrame, _end: float) -> float:
        return 0.12 + rng.expovariate(1.0 / 0.08)

    return {
        "key_lead": lambda _who: rng.uniform(0.0, 0.35),
        "decode_latency": latency,
        "rx_recovery_s": (0.1, 0.1),
        "phantoms_per_min": 3.0,
        "phantom_trusted": 0.1,
    }


def _frames(sim: _Sim, who: int | None = None) -> list[TxFrame]:
    """Every frame a station, or either, handed over."""
    return [f for w in ((0, 1) if who is None else (who,)) for tx in sim.sent[w] for f in tx.frames]


def _exchange(
    sim: _Sim, a: GrantedEngine, b: GrantedEngine, to_b: bytes, to_a: bytes
) -> float | None:
    a.connect(b.my_call)
    a.send(to_b)
    if to_a:
        b.send(to_a)
    done = None
    t = 0.0
    while t < 1500.0:
        t += 5.0
        sim.run(until=t)
        a.tick(sim.t)
        b.tick(sim.t)
        if done is None and sim.delivered(1) == to_b and sim.delivered(0) == to_a:
            done = t
            a.disconnect()
        if done is not None and a.state is State.IDLE and b.state is State.IDLE:
            break
    return done


def _message(rng: random.Random, n: int) -> bytes:
    return bytes(rng.randrange(256) for _ in range(n))


def _schedule(snr: float) -> Callable[[float], float]:
    """A fade and an outage in the middle of a session."""
    return lambda t: snr - 12.0 if 60.0 <= t < 80.0 else (-30.0 if 150.0 <= t < 170.0 else snr)


@pytest.mark.parametrize("seed", range(6))
def test_a_session_completes_on_one_family_with_nothing_on_a_floor(seed: int) -> None:
    rng = random.Random(seed)
    a, b = _pair()
    snr = (3.0, 6.0, 10.0)[seed % 3]
    if seed < 3:
        sim = _Sim(a, b, snr_db=snr, seed=seed, **_station_model(rng))  # type: ignore[arg-type]
    else:
        sim = _Sim(a, b, snr_schedule=_schedule(snr), seed=seed, **_station_model(rng))  # type: ignore[arg-type]
    to_b, to_a = _message(rng, 2000), _message(rng, 400)
    assert _exchange(sim, a, b, to_b, to_a) is not None
    assert a.state is State.IDLE and b.state is State.IDLE
    assert sim.overlaps() == []
    frames = _frames(sim)
    # no control frame went on a floor the air does not have, no header asked for one
    assert not any(f.floor for f in frames if f.container is Container.CONTROL)
    assert all(not a.timing.is_floor(f.mode) for f in frames)


def test_the_robust_mode_of_one_family_is_its_slowest_that_carries_a_call() -> None:
    a, _ = _pair()
    assert a.robust_mode(True) == a.robust_mode(False) == 0


def test_an_air_of_one_family_calls_in_its_one_family() -> None:
    a, b = _pair(call_tries=4)
    sim = _Sim(a, b, snr_db=-40.0, seed=1)  # nobody hears it
    a.connect(b.my_call)
    sim.run(until=200.0)
    a.tick(sim.t)
    calls = [f for f in _frames(sim) if f.container is Container.DATA]
    assert len(calls) == 4
    assert all(f.mode == 0 and f.follows == 0 for f in calls)
    assert a.state is State.IDLE


def test_a_block_keeps_its_level_through_its_copies() -> None:
    """Set when the block is cut, kept by every copy (ADR-0117 §2.3: HARQ copies go at their
    first copy's level); a block cut after a change goes at the new one."""
    a, b = _pair()
    lost: set[int] = set()

    def lose_first_copies(frame: TxFrame) -> float:
        # the first copy of every block a sends is lost: each goes at least twice
        if frame.container is Container.DATA and frame.level_qdb:
            key = hash(frame.payload)
            if key not in lost:
                lost.add(key)
                return -60.0
        return 0.0

    sim = _Sim(a, b, snr_db=12.0, seed=3, frame_snr_offset=lose_first_copies)
    a.set_data_level(-6)
    rng = random.Random(4)
    first, second = _message(rng, 300), _message(rng, 300)
    a.connect(b.my_call)
    a.send(first)
    t = 0.0
    while sim.delivered(1) != first and t < 400.0:
        t += 5.0
        sim.run(until=t)
    assert sim.delivered(1) == first
    a.set_data_level(4)
    a.send(second)
    while sim.delivered(1) != first + second and t < 800.0:
        t += 5.0
        sim.run(until=t)
    assert sim.delivered(1) == first + second
    data = [f for f in _frames(sim, 0) if f.container is Container.DATA]
    by_level: dict[int, int] = {}
    for f in data:
        by_level[f.level_qdb] = by_level.get(f.level_qdb, 0) + 1
    # the call goes at the drive level; every block at the level it was cut at, copies too
    assert set(by_level) == {0, -6, 4}
    copies: dict[bytes, set[int]] = {}
    for f in data:
        copies.setdefault(f.payload, set()).add(f.level_qdb)
    resent = [p for p in copies if sum(f.payload == p for f in data) > 1]
    assert resent, "no block went twice: the test lost nothing"
    # every copy of a block at one level
    assert all(len(levels) == 1 for levels in copies.values())
    assert not any(f.level_qdb for f in _frames(sim) if f.container is Container.CONTROL)


def test_a_cut_ends_the_slaves_session_no_later_than_the_masters() -> None:
    """A link cut with the slave sending: the slave declares it lost about when the master gives
    up. Its link timeout had counted the floor's open window, which an air of one family never
    opens, and FM's slave held a cut 107 s against its master's 70 (Phase F, 2026-12-14)."""
    a, b = _pair()
    cut = 30.0
    sim = TwoStationSim(a, b, snr_schedule=lambda t: -60.0 if t > cut else 20.0, seed=1)
    a.connect("KK4XYZ")
    b.send(b"x" * 50_000)
    ended: dict[int, float] = {}
    t = 0.0
    while len(ended) < 2 and t < cut + 300.0:
        t += 0.25
        sim.run(until=t)
        for who, engine in enumerate((a, b)):
            if who not in ended and t > cut and engine.state is State.IDLE:
                ended[who] = t - cut
    assert len(ended) == 2
    assert ended[1] <= ended[0] + 2.0, ended
    assert ended[1] < 2 * b.cfg.link_timeout_s, ended
