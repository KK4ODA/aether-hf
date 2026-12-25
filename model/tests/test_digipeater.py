"""The FM digipeater (ADR-0152): one session between two stations, relayed by a third in the
slots the master's schedule leaves it.

A and B are stations 0 and 1 of the simulator, the digipeater C is station 2. Unless a test
says otherwise A and B do not hear each other: everything between them goes through C.
"""

from __future__ import annotations

import random
import statistics
from collections.abc import Callable

import pytest

from aether_model.fm import air
from aether_model.link.digipeater import Digipeater
from aether_model.link.frames import CALL_BYTES, ViaBody
from aether_model.link.granted import GrantConfig, GrantedEngine, State
from aether_model.link.phy import Container, TxFrame
from aether_model.link.sim import TwoStationSim

DIGI = "WD5EMA-5"


def _cfg() -> GrantConfig:
    return GrantConfig(max_burst_s=26.0, capabilities=air.capabilities(), protocol=air.PROTOCOL)


def _hidden(r: int, s: int) -> bool:
    """A and B out of each other's reach; each reaches C."""
    return {r, s} != {0, 1}


def _field(rng: random.Random) -> dict[str, object]:
    """Field stations' timing, as `test_fm_air`'s: a keying lead, a decode latency with a tail,
    a deaf moment after transmitting, false detections now and then."""

    def latency(_rx: int, _frame: TxFrame, _end: float) -> float:
        return 0.05 + rng.expovariate(1.0 / 0.03)

    return {
        "key_lead": lambda _who: rng.uniform(0.0, 0.35),
        "decode_latency": latency,
        "rx_recovery_s": (0.15, 0.15),
        "phantoms_per_min": 2.0,
        "phantom_trusted": 0.1,
    }


def _three(
    seed: int,
    *,
    snr: float = 16.0,
    hears: Callable[[int, int], bool] | None = _hidden,
    link_snr: Callable[[int, int, float], float] | None = None,
    field: bool = True,
) -> tuple[TwoStationSim, GrantedEngine, GrantedEngine, Digipeater]:
    t = air.phy_timing()
    a = GrantedEngine("W4ODA", t, _cfg(), seed=21 + seed)
    b = GrantedEngine("KK4XYZ", t, _cfg(), seed=22 + seed)
    c = Digipeater(DIGI, t, _cfg())
    extra = _field(random.Random(seed)) if field else {}
    sim = TwoStationSim(
        a,
        b,
        snr_db=snr,
        seed=seed,
        thresholds=t.mode_threshold_db,
        control_thresholds=t.control_threshold_db,
        others=[c],
        hears=hears,
        link_snr=link_snr,
        **extra,  # type: ignore[arg-type]
    )
    return sim, a, b, c


def _run(
    sim: TwoStationSim,
    a: GrantedEngine,
    b: GrantedEngine,
    done: Callable[[], bool],
    limit: float,
    step: float = 0.5,
) -> float:
    now = sim.t
    while now < limit and not done():
        now += step
        sim.run(until=now)
        a.tick(sim.t)
        b.tick(sim.t)
    return now


def _session(
    seed: int, to_b: int = 2000, to_a: int = 400, **kw: object
) -> tuple[TwoStationSim, GrantedEngine, GrantedEngine, Digipeater, bytes, bytes]:
    sim, a, b, c = _three(seed, **kw)  # type: ignore[arg-type]
    rng = random.Random(seed)
    data_b = bytes(rng.randrange(256) for _ in range(to_b))
    data_a = bytes(rng.randrange(256) for _ in range(to_a))
    a.connect(b.my_call, via=DIGI)
    a.send(data_b)
    b.send(data_a)
    _run(sim, a, b, lambda: sim.delivered(1) == data_b and sim.delivered(0) == data_a, 900.0)
    a.disconnect()
    _run(sim, a, b, lambda: a.state is State.IDLE and b.state is State.IDLE, sim.t + 300.0)
    return sim, a, b, c, data_b, data_a


def test_the_via_body_carries_both_callsigns() -> None:
    body = ViaBody(src="W4ODA", via=DIGI)
    raw = body.encode()
    assert len(raw) == 2 * CALL_BYTES
    assert ViaBody.decode(raw) == body


def test_only_the_fm_air_calls_through_a_digipeater() -> None:
    """The HF air has a floor family, which a relay slot is not sized for (ADR-0152 §2.1)."""
    from aether_model.link.harness import phy_timing

    hf = GrantedEngine("W4ODA", phy_timing(), GrantConfig())
    with pytest.raises(ValueError):
        hf.connect("KK4XYZ", via=DIGI)


@pytest.mark.parametrize("seed", range(4))
def test_a_relayed_session_carries_data_both_ways_and_never_overlaps(seed: int) -> None:
    """D1 and D2: with field stations' timing, a session through the digipeater delivers both
    ways in full, ends clean, and no two of the three stations ever transmit at once."""
    sim, a, b, c, data_b, data_a = _session(seed)
    assert sim.delivered(1) == data_b
    assert sim.delivered(0) == data_a
    assert a.state is State.IDLE and b.state is State.IDLE
    assert c.relayed > 0
    assert sim.overlaps() == []


def test_a_weaker_leg_through_the_digipeater_still_completes() -> None:
    """C hears B 8 dB under A: frames C misses leave silences in its relay, and the session
    recovers them end to end."""

    def link_snr(rx: int, tx: int, _t: float) -> float:
        return 9.0 if {rx, tx} == {1, 2} else 17.0

    sim, _a, _b, _c, data_b, data_a = _session(1, link_snr=link_snr)
    assert sim.delivered(1) == data_b and sim.delivered(0) == data_a
    assert sim.overlaps() == []


@pytest.mark.parametrize("sender", [0, 1])
def test_the_digipeater_missing_whole_headers_costs_a_silent_slot_and_nothing_else(
    sender: int,
) -> None:
    """D2: C never detects the control frame of three of A's (or B's) transmissions, so it
    relays none of them; each is an exchange with nothing heard, and the session still delivers
    both ways in full, ends clean, and no two stations ever transmit at once."""
    sim, a, b, _c = _three(4)
    missed: dict[float, bool] = {}
    pick = {3, 4, 6}

    def unheard(rx: int, container: object, t0: float) -> bool:
        if rx != 2 or container is not Container.CONTROL:
            return False
        if t0 not in missed:
            spans = sim.radiated(sender)
            index = next((n for n, (s0, s1) in enumerate(spans) if s0 - 1e-6 <= t0 < s1), None)
            missed[t0] = index in pick
        return missed[t0]

    sim.unheard = unheard
    rng = random.Random(4)
    data_b = bytes(rng.randrange(256) for _ in range(6000))
    data_a = bytes(rng.randrange(256) for _ in range(3000))
    a.connect(b.my_call, via=DIGI)
    a.send(data_b)
    b.send(data_a)
    _run(sim, a, b, lambda: sim.delivered(1) == data_b and sim.delivered(0) == data_a, 900.0)
    a.disconnect()
    _run(sim, a, b, lambda: a.state is State.IDLE and b.state is State.IDLE, sim.t + 300.0)
    assert sum(missed.values()) >= 3, "the test missed fewer headers than it meant to"
    assert sim.delivered(1) == data_b and sim.delivered(0) == data_a
    assert a.state is State.IDLE and b.state is State.IDLE
    assert sim.overlaps() == []


def test_stations_that_hear_each_other_keep_to_the_relay() -> None:
    """A and B in reach of each other too: each takes only what C relays, and nothing
    collides (ADR-0152 §2.4)."""
    sim, _a, _b, _c, data_b, data_a = _session(2, hears=None)
    assert sim.delivered(1) == data_b and sim.delivered(0) == data_a
    assert sim.overlaps() == []


def test_a_direct_call_is_not_relayed() -> None:
    """D4: a call that names no digipeater runs as before, and the digipeater beside it keys
    nothing."""
    sim, a, b, c = _three(3, hears=None, field=False)
    data = bytes(random.Random(3).randrange(256) for _ in range(1500))
    a.connect(b.my_call)
    a.send(data)
    _run(sim, a, b, lambda: sim.delivered(1) == data, 300.0)
    assert sim.delivered(1) == data
    assert c.relayed == 0
    assert sim.radiated(2) == []


def test_bulk_through_the_digipeater_is_at_least_two_fifths_of_direct() -> None:
    """D3, bulk: 20 kB from A to B, three draws, relayed against the same pair direct."""
    t = air.phy_timing()

    def bulk(relayed: bool, seed: int) -> float:
        a = GrantedEngine("W4ODA", t, _cfg(), seed=21 + seed)
        b = GrantedEngine("KK4XYZ", t, _cfg(), seed=22 + seed)
        sim = TwoStationSim(
            a,
            b,
            snr_db=22.0,
            seed=seed,
            thresholds=t.mode_threshold_db,
            control_thresholds=t.control_threshold_db,
            others=[Digipeater(DIGI, t, _cfg())] if relayed else [],
            hears=_hidden if relayed else None,
        )
        data = bytes(random.Random(seed).randrange(256) for _ in range(20000))
        a.connect(b.my_call, via=DIGI if relayed else None)
        a.send(data)
        up: list[float] = []

        def done() -> bool:
            if not up and a.state is State.CONNECTED:
                up.append(sim.t)
            return sim.delivered(1) == data

        end = _run(sim, a, b, done, 2000.0)
        assert sim.delivered(1) == data and sim.overlaps() == []
        return end - up[0]

    direct = statistics.median(bulk(False, s) for s in range(3))
    relayed = statistics.median(bulk(True, s) for s in range(3))
    assert direct / relayed >= 0.40
