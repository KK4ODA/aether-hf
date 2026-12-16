"""The FM air's numbers for the link engine (ADR-0119 §2.1): one family, FM's frame lengths.

FM runs the granted engine unchanged in its rules; what differs comes in through
:class:`~aether_model.link.phy.PhyTiming`. Every FM frame, data or control, is one codeword
over two SC-FDE blocks with the frame word after the preamble (ADR-0116 §8.2), so a data frame
and a control frame take the same air whatever the rung. The air has no floor: ``floor_*`` stay
empty and the engine's floor rules are off (ADR-0119 §6).

The SNR the engine steps the ladder by is the one the FM receiver reads off a frame
(:attr:`~aether_model.fm.waveform.Received.snr_db`: the equalised symbols' power over their
noise). Each rung's threshold is its 10 % frame-error point in that reading on a steady channel,
measured by ``tools/fm_ladder_bench.py`` (``bench/baselines/fm_ladder.csv``) and held to it by
``model/tests/test_fm_air.py``.
"""

from __future__ import annotations

from aether_model.fm import coding as cd
from aether_model.fm import detect as dt
from aether_model.fm import level as lv
from aether_model.fm import waveform as wf
from aether_model.fm.channel import FS
from aether_model.link.frames import (
    CAP_BANDWIDTH_MASK,
    CAP_BANDWIDTH_SHIFT,
    CAP_COMPRESSION,
    FM_PROTOCOL_BASE,
)
from aether_model.link.phy import PhyTiming

PROTOCOL_BASE = FM_PROTOCOL_BASE
"""FM's link protocol numbers start at 1 and are HF's apart (ADR-0119 §2.4): FM's protocol ``n``
goes in the version fields as ``PROTOCOL_BASE + n``. The acceptance's field has six bits, HF's
numbers stand at 13, and the connect body keeps its turnaround and identifier bytes from 8 up, so
an FM call carries them."""

PROTOCOL = PROTOCOL_BASE + 3
"""FM link protocol 3, as the version fields carry it: protocol 2's rooms of up to 22 data frames
and 24-frame window (ADR-0151), and calls through a digipeater, whose relays send the relay
words (ADR-0152 §2.6)."""

SYMBOL_RATE_CODES: dict[float, int] = {2000.0: 0, 1600.0: 1, 2400.0: 2}
"""The symbol rate a call or an acceptance went at, in the capability byte's bits 1–2: on FM
they name the rate where HF names the bandwidth, and the engine refuses a call stating another,
as HF refuses one in another bandwidth (ADR-0116 §8.1, ADR-0119 §2.3). The first release sends
and hears 2 000 Bd alone; 1 600 and 2 400 Bd are named so a later release can offer them."""

PARAMS = wf.ScFdeParams(word=cd.WORD_SYMBOLS)
"""The shipped numerology with the frame word: what every FM frame is."""

THRESHOLD_DB: tuple[float, ...] = (-3.8, 2.0, 3.7, 7.1, 10.7, 12.0, 16.1, 17.6, 20.8, 22.7)
"""Each rung's 10 % point in the receiver's reading, slowest first (``fm_ladder_bench.py
table``)."""

DECODE_BUDGET_S = 0.15
"""From a frame's last sample to the engine hearing of it. The port takes at most 16 ms to
detect, receive and decode a frame on the cloud container (``cargo run --release -p
aether-phy-fm --example decode_time``, 2026-12-12, all ten rungs); the rest is the daemon's
20 ms capture block, its loop and the filter's tail, budgeted as HF's (0.15 s) until the
daemon's FM air measures it."""


CALL_LEAD_S = lv.LADDER_S
"""Stage 1's level ladder (ADR-0117 §2.2, §8) goes ahead of a call try's frame and an
acceptance's, so the far station reads it back from the audio before a frame it has decoded,
at a place the frame fixes, and the radio has keyed and the far squelch opened before the frame
starts."""


def frame_s() -> float:
    """Air time of every FM frame: the preamble, the word's block, two blocks and the filter's
    tail."""
    return wf.ScFde(PARAMS).length(cd.FRAME_BLOCKS) / FS


def capacities() -> dict[int, int]:
    """Each rung's payload, bytes: what the engine fills a frame with, its DATA header
    included."""
    return {
        k: cd.frame_codeword(rung, PARAMS.data).payload_bytes for k, rung in enumerate(cd.LADDER)
    }


def preamble_detect_s() -> float:
    """From a frame's first sample to the detector naming it: the sync's prefix, the sync
    twice, and the hold the detector waits past a peak before it is final
    (:data:`~aether_model.fm.detect.HOLD_SYMBOLS`)."""
    return (PARAMS.guard + 2 * PARAMS.sync + dt.HOLD_SYMBOLS) / PARAMS.rate


def capabilities(rate: float = 2000.0, compression: bool = False) -> int:
    """An FM station's capability byte: its symbol rate and whether it offers compression."""
    code = SYMBOL_RATE_CODES[rate]
    return (code << CAP_BANDWIDTH_SHIFT & CAP_BANDWIDTH_MASK) | (CAP_COMPRESSION * compression)


def phy_timing() -> PhyTiming:
    """The engine's numbers for the FM air."""
    if len(THRESHOLD_DB) != len(cd.LADDER):
        raise ValueError("a threshold for every rung")
    s = frame_s()
    return PhyTiming(
        data_frame_s=s,
        control_frame_s=s,
        turnaround_s=0.25,
        detect_latency_s=DECODE_BUDGET_S,
        preamble_detect_s=preamble_detect_s(),
        data_capacity=capacities(),
        mode_threshold_db=dict(enumerate(THRESHOLD_DB)),
        # a control frame is the lowest rung's codeword under another word: its point is the
        # lowest rung's; the port's table has two places, the engine reads the first
        control_threshold_db={False: THRESHOLD_DB[0], True: THRESHOLD_DB[0]},
        call_lead_s=CALL_LEAD_S,
    )
