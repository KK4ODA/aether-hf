"""A throwaway air of one family, for proving the link engine and the daemon's boundary.

Aether FM's air has no tone floor (ADR-0119 §2.1): one family of frames, the count of frames to
follow read from a header field, and every rule the engine has only because HF has two families
off. Before FM's waveform exists, this air stands in for it: plain BPSK at 1 000 baud on a
1 500 Hz carrier, repetition-coded, with a CRC. It is never on the air. The daemon's tests carry
a session through the same numbers (``core/aetherd/tests/second_air.rs``), and the granted
vectors carry this timing to the port.

Frames, in symbols: a 64-symbol preamble, a 64-symbol header (control flag, rung, RV and the
count of frames to follow, with a CRC-8, four times over), the payload ``r`` times over, and a
CRC-32 four times over. Every data frame is 1 024 symbols whatever its rung (24 bytes at ``r`` =
4, 48 at 2, 96 at 1); a control frame carries 7 bytes at ``r`` = 4, 480 symbols.
"""

from __future__ import annotations

from aether_model.link.phy import PhyTiming

SYMBOL_RATE = 1000.0
"""Symbols a second."""

PREAMBLE_SYMBOLS = 64
HEADER_SYMBOLS = 64
CRC_SYMBOLS = 32 * 4

REPEATS = (4, 2, 1)
"""Each rung's repetition, slowest first."""

CAPACITY = (24, 48, 96)
"""Each rung's payload, bytes: every rung's data frame is as long as the others."""

CONTROL_BYTES = 7
CONTROL_REPEATS = 4

THRESHOLD_DB = (-2.0, 1.0, 4.0)
"""Each rung's SNR (3 kHz) for about one frame in ten lost on AWGN, reckoned, not measured: BPSK
needs about 9 dB of Es/N0 a bit for a 1 000-bit frame; the 1 kHz symbol rate is 4.8 dB under a
3 kHz reference, and each doubling of the repetition gains 3 dB."""

CONTROL_THRESHOLD_DB = -2.0


def frame_symbols(payload_bytes: int, repeats: int) -> int:
    """A frame's length in symbols."""
    return PREAMBLE_SYMBOLS + HEADER_SYMBOLS + payload_bytes * 8 * repeats + CRC_SYMBOLS


def phy_timing() -> PhyTiming:
    """The engine's numbers for this air: one family, ``floor_*`` empty."""
    data = {frame_symbols(c, r) for c, r in zip(CAPACITY, REPEATS, strict=True)}
    if len(data) != 1:
        raise ValueError("every data frame of a family is as long as the others")
    return PhyTiming(
        data_frame_s=data.pop() / SYMBOL_RATE,
        control_frame_s=frame_symbols(CONTROL_BYTES, CONTROL_REPEATS) / SYMBOL_RATE,
        turnaround_s=0.25,
        detect_latency_s=0.15,
        preamble_detect_s=None,
        data_capacity=dict(enumerate(CAPACITY)),
        mode_threshold_db=dict(enumerate(THRESHOLD_DB)),
        # the engine reads the ordinary family's; the second entry is only there because the
        # port's table has two places
        control_threshold_db={False: CONTROL_THRESHOLD_DB, True: CONTROL_THRESHOLD_DB},
    )
