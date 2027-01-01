"""A call's own timing, and a call that lasts (ADR-0129): when each try of a call nobody answers
starts, as the engine reckons it, held to what the engine does through the simulator; the gaps a
scanning station's dwell and linger come from; and ``call_s``, the fewest tries that keep starting
for that long."""

from __future__ import annotations

import itertools

import pytest

from aether_model.frame.modes import NARROW, WIDE, AirInterface
from aether_model.link.granted import (
    MAX_CALL_TRIES,
    QUICK_FIRST_TRIES,
    GrantConfig,
    GrantedEngine,
    State,
)
from aether_model.link.harness import bandwidth_capabilities, phy_timing
from aether_model.link.sim import TwoStationSim, control_thresholds_for

HEARD = {"none": None, "strong": 15.0, "weak": -14.0}


def _pair(
    air: AirInterface, *, seed: int = 29, **cfg: float
) -> tuple[GrantedEngine, GrantedEngine, TwoStationSim]:
    timing = phy_timing(air.params)

    def config() -> GrantConfig:
        c = GrantConfig(max_mode=air.n_rungs - 1, capabilities=bandwidth_capabilities(air.params))
        for key, value in cfg.items():
            setattr(c, key, value)
        return c

    a = GrantedEngine("W4ODA", timing, config(), seed=seed)
    b = GrantedEngine("KK4XYZ", timing, config(), seed=seed + 1)
    sim = TwoStationSim(
        a, b, snr_db=-80.0, seed=seed, control_thresholds=control_thresholds_for(timing)
    )
    return a, b, sim


def _call_nobody_answers(
    a: GrantedEngine, sim: TwoStationSim, heard: float | None, call_s: float | None = None
) -> list[float]:
    """Each try's start on the air."""
    first = len(sim.radiated(0))
    a.connect("KK4XYZ", heard_db=heard, call_s=call_s)
    t = sim.t
    while a.state is not State.IDLE and t < sim.t + 400.0:
        t += 0.05
        sim.run(until=t)
    return [s for s, _ in sim.radiated(0)[first:]]


@pytest.mark.parametrize("air", [WIDE, NARROW], ids=["2300", "500"])
@pytest.mark.parametrize("heard", list(HEARD))
@pytest.mark.parametrize("tries", [2, 3, 6, 15])
def test_the_offsets_are_the_tries_the_engine_makes(
    air: AirInterface, heard: str, tries: int
) -> None:
    """Every gap is the offsets' to a microsecond without the tries' random parts, no pause before
    the last try (ADR-0171)."""
    a, _, sim = _pair(air, call_tries=tries, turnaround_s=0.2, answer_gap_s=0.4, call_jitter_s=0.0)
    starts = _call_nobody_answers(a, sim, HEARD[heard])
    want = a.call_offsets(a._call_plan)
    assert len(starts) == len(want) == len(a._call_plan)
    got = [s - starts[0] for s in starts]
    assert got == pytest.approx(want, abs=1e-6)
    # an earlier version's call is the same but for its pause, at its longest
    paused = a.call_offsets(a._call_plan, paused=True)
    assert paused[:-1] == pytest.approx(want[:-1], abs=1e-9)
    if len(want) > 1:
        extra = a.cfg.call_pause_s + a._try_s(a._call_plan[-1])
        assert paused[-1] - want[-1] == pytest.approx(extra, abs=1e-9)


@pytest.mark.parametrize("air", [WIDE, NARROW], ids=["2300", "500"])
@pytest.mark.parametrize("heard", list(HEARD))
def test_a_try_goes_later_by_its_random_part_alone(air: AirInterface, heard: str) -> None:
    """ADR-0171 §3: each gap is its offset's and at most ``call_jitter_s`` more, no gap longer
    than the longest of any call without the pause, no silence longer than its longest."""
    a, _, sim = _pair(air, call_tries=15, turnaround_s=0.2, answer_gap_s=0.4)
    starts = _call_nobody_answers(a, sim, HEARD[heard])
    plan = a._call_plan
    want = [y - x for x, y in itertools.pairwise(a.call_offsets(plan))]
    got = [y - x for x, y in itertools.pairwise(starts)]
    longest_gap, longest_silence = a._jitter_room()
    extra = [g - w for g, w in zip(got, want, strict=True)]
    assert min(extra) >= -1e-6
    assert max(extra) <= a.cfg.call_jitter_s + 1e-6
    assert max(extra) > 0.1  # the random part is drawn
    assert max(got) <= longest_gap + 1e-6
    silences = [g - a._try_s(k) for g, k in zip(got, plan, strict=False)]
    assert max(silences) <= longest_silence + 1e-6 <= 7.0


def test_the_gaps_are_the_longest_of_every_call() -> None:
    a, _, _ = _pair(WIDE)
    before, longest = a.call_gaps()
    seen_before = seen = 0.0
    for n in range(2, MAX_CALL_TRIES + 1):
        for heard in HEARD.values():
            starts = a.call_offsets(a._plan_for(heard, n), paused=True)
            gaps = [y - x for x, y in itertools.pairwise(starts)]
            seen = max(seen, *gaps)
            if len(gaps) > 1:
                seen_before = max(seen_before, *gaps[:-1])
    assert (before, longest) == (seen_before, seen)
    # a gap before the pause is a try and its slot; the pause's holds the 15 s silence: a
    # scanning station lingers for an earlier version's caller (ADR-0171)
    assert before < a.cfg.call_pause_s < longest


@pytest.mark.parametrize("call_s", [10.0, 27.0, 54.0, 100.0])
def test_a_call_asked_to_last_makes_the_fewest_tries_that_do(call_s: float) -> None:
    a, _, sim = _pair(WIDE)
    n = a.tries_lasting(call_s)
    starts = a.call_offsets(a._plan_for(None, n))
    assert starts[-2] - starts[0] >= call_s
    fewer = a.call_offsets(a._plan_for(None, n - 1))
    assert n == a.cfg.call_tries or fewer[-2] - fewer[0] < call_s
    tried = _call_nobody_answers(a, sim, None, call_s=call_s)
    assert len(tried) == QUICK_FIRST_TRIES + n  # ADR-0169: the quick tries come first
    assert tried[-2] - tried[0] >= call_s - 1e-6


def test_a_call_without_call_s_is_the_setting() -> None:
    a, _, _ = _pair(WIDE, call_tries=6)
    assert a.tries_lasting(None) == 6
    assert a.tries_lasting(0.0) == 6
    # never fewer than the setting, however short
    assert a.tries_lasting(1.0) == 6


def test_a_call_asked_to_last_too_long_makes_the_most_tries() -> None:
    a, _, _ = _pair(WIDE)
    assert a.tries_lasting(10_000.0) == MAX_CALL_TRIES
    assert a.tries_lasting(10_000.0, -14.0) == MAX_CALL_TRIES


def test_a_try_moved_past_a_frame_heard_arriving_moves_at_most_the_deferral() -> None:
    """ADR-0129 §9: a caller that hears a frame arriving moves its next try past it
    (``on_preamble``); a frame of the longest kind, starting the moment the try was due, moves it
    by ``call_deferral_s`` and no more, which a scanning station's dwell covers."""
    a, _, sim = _pair(WIDE, call_tries=6)
    a.connect("KK4XYZ")
    t = 0.0
    while a.connect_tries < 2:
        t += 0.05
        sim.run(until=t)
    due = a.connect_due
    assert due is not None
    timing = a.timing
    longest = max(timing.data_frame_s, timing.floor_data_frame_s or 0.0)
    a.on_preamble(due, due, longest)
    moved = a.connect_due
    assert moved is not None
    assert 0.0 < moved - due <= a.call_deferral_s() + 1e-9
    assert a.call_deferral_s() >= longest


@pytest.mark.parametrize("air", [WIDE, NARROW], ids=["2300", "500"])
@pytest.mark.parametrize("tries", [1, 4, 15])
def test_a_call_given_its_own_tries_makes_them_whatever_the_setting(
    air: AirInterface, tries: int
) -> None:
    """ADR-0126 §12: a host program's ``RETRIES`` is the call's own count, in place of
    ``call_tries``, fewer as well as more; ADR-0169: the count is of both-ways tries, after the
    quick ones."""
    a, _, sim = _pair(air, call_tries=6)
    first = len(sim.radiated(0))
    a.connect("KK4XYZ", tries=tries)
    assert len(a._call_plan) == QUICK_FIRST_TRIES + tries
    t = sim.t
    while a.state is not State.IDLE and t < sim.t + 400.0:
        t += 0.05
        sim.run(until=t)
    assert a.state is State.IDLE
    tried = sim.radiated(0)[first:]
    assert len(tried) == QUICK_FIRST_TRIES + tries
    # the next call is the setting's again
    a.connect("KK4XYZ")
    assert len(a._call_plan) == QUICK_FIRST_TRIES + 6


def test_a_call_asked_to_last_counts_up_from_its_own_tries() -> None:
    a, _, _ = _pair(WIDE)
    assert a.tries_lasting(None, None, 4) == 4
    assert a.tries_lasting(1.0, None, 4) == 4
    assert a.tries_lasting(54.0, None, 1) == a.tries_lasting(54.0)
    assert a.tries_lasting(10_000.0, None, 3) == MAX_CALL_TRIES


@pytest.mark.parametrize("tries", [0, -1, MAX_CALL_TRIES + 1])
def test_a_call_refuses_a_count_outside_its_range(tries: int) -> None:
    a, _, _ = _pair(WIDE)
    with pytest.raises(ValueError, match="tries"):
        a.connect("KK4XYZ", tries=tries)
    assert a.state is State.IDLE
    with pytest.raises(ValueError, match="tries"):
        a.tries_lasting(None, None, tries)
