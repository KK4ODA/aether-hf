"""Stage 1's ladder on the air (ADR-0117 §2.2): its training signal and its measurement."""

from __future__ import annotations

import numpy as np

from aether_model.fm import ladder as ld
from aether_model.fm import level as lv


def test_the_training_signal_is_the_same_for_a_seed_at_unit_rms() -> None:
    a = ld.training(7, 4800)
    assert np.array_equal(a, ld.training(7, 4800))
    assert not np.array_equal(a, ld.training(8, 4800))
    assert abs(float(np.sqrt(np.mean(a * a))) - 1.0) < 1e-9


def test_a_limited_path_is_judged_under_its_limiter() -> None:
    levels = lv.ladder_levels(-12.0, -3.0)
    x = ld.ladder_audio(levels)
    y = np.zeros(len(x) + 500)
    y[300 : 300 + len(x)] = 0.3 * np.clip(x, -0.25, 0.25)
    y += np.random.default_rng(1).normal(0.0, 0.002, len(y))
    r = ld.measure(y, 300, ld.training(ld.SEED, ld.LADDER_SAMPLES), ld.steps())
    j = lv.judge_ladder(levels, [q.sndr_db for q in r])
    # the training's peaks reach 0.25 about 9 dB under its RMS of 1: −21 dB and down is linear
    assert -26.0 < j.level < -18.0
    assert j.sndr_db > 25.0
