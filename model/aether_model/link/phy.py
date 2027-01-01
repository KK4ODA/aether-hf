"""What the link layer needs from a PHY — and nothing more (P2-1).

* :class:`TxFrame` — what the engine asks the PHY to send.
* :class:`SoftFrame` — what the PHY hands the engine for every frame it *detected*, whether
  or not the payload decoded. Decoding is the engine's call because it owns the HARQ
  buffers: it decides which earlier transmission a failed frame should be combined with.
* :class:`PhyTiming` — the durations the engine's timers are built from.

The HARQ buffer is opaque to the engine (``object``); the real PHY passes full-codeword
LLR arrays, the lossy-pipe simulator passes accumulated "energy".
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Protocol


class Container(Enum):
    DATA = 0
    CONTROL = 1


@dataclass(frozen=True)
class TxFrame:
    container: Container
    payload: bytes
    mode: int = 0
    rv: int = 0
    floor: bool = False
    """A CONTROL frame to go out on the floor — the tone floor's control frame (ADR-0013).
    A DATA frame's family follows its mode; this flag is only read for control frames."""
    follows: int = 0
    """How many more frames of its burst follow this DATA frame, at most three (ADR-0041).
    The engine sets it when it lays out a burst; a PHY whose frame cannot carry it (the tone
    floor's) leaves it off the air."""
    relay: bool = False
    """A digipeater's relay of another station's frame (ADR-0152): its bytes, rung and RV are
    the original's. The model marks every relayed frame; on the air the relay header's flag
    says it for its transmission. ``SoftFrame`` reports it as ``relay`` where it can; a PHY that
    cannot leaves it out, and the engine reads ``False``."""
    level_qdb: int = 0
    """The level this frame goes at, from the station's drive level, in quarter decibels: an
    FM air's level calibration (ADR-0117 §2.3) sets it for a block when it is cut, and every
    copy, re-encode and piece of the block keeps it. Never on the air; HF's air sends every
    frame at the drive level and ignores it."""
    grid: bool = False
    """A DATA frame at a rung with a grid twin, to go in the twin's layout (ADR-0170): set once
    the other station has asked for the grid, on frames cut at the twin's capacity."""
    r1: bool = False
    """A floor CONTROL frame to go as the air's reply frame R1 (ADR-0170,
    :attr:`PhyTiming.reply_control_s`)."""


class SoftFrame(Protocol):
    container: Container
    mode: int
    rv: int
    snr_db: float
    """Estimated SNR (3 kHz reference) of this frame, for rate control."""
    trusted: bool
    """Whether the frame's measurements mean something when it does not decode: acquisition
    was confident enough that a real frame was there (ADR-0020). A detection just over its
    threshold that does not decode is as likely the correlator on noise, and its SNR is an
    estimate of that noise — on the air one read -12 dB between frames decoding at +5 to +8.
    A frame that decodes is real whatever this says."""
    t_start: float
    t_end: float
    floor: bool
    """The frame is the floor's (the tone floor, ADR-0013). A DATA frame's family is also
    its mode's; for a control frame this is the only way the engine learns it."""
    follows: int | None
    """How many more frames of its burst the frame says follow it (ADR-0041), as the PHY read
    it; ``None`` when the frame cannot say — a tone-floor frame, a control frame."""
    echo: float | None
    """What of the path's echo the frame shows (ADR-0087,
    :func:`~aether_model.phy.tone.echo_share`): read on the tone floor's own kinds, ``None``
    on every other frame."""
    """Air time of the frame in the receiver's clock (seconds)."""
    grid: bool
    """An OFDM DATA frame in a grid twin's layout (ADR-0170); a PHY without twins need not set
    it, and the engine reads ``False``."""
    doppler_hz: float | None
    """The Doppler spread picked on an ordinary OFDM DATA frame (ADR-0170,
    :func:`~aether_model.phy.rx.doppler_pick`); ``None`` elsewhere, and from a PHY that does not
    read it. The engine reads a missing attribute as ``None``."""

    def decode(self, buffer: object | None = None) -> tuple[bytes | None, object]:
        """Payload (or ``None`` on CRC failure) and the HARQ buffer to keep for this
        sequence number. Combining with ``buffer`` must never mutate it."""
        ...


@dataclass(frozen=True)
class PhyTiming:
    data_frame_s: float
    control_frame_s: float
    turnaround_s: float = 0.25
    """Guard from the end of a received burst to keying up (PTT, audio latency, RX flush)."""
    detect_latency_s: float = 0.15
    """Worst-case delay from a frame's last sample to the engine hearing about it."""
    tx_latency_s: float = 0.0
    """Delay from the engine asking for a transmission to its first sample leaving the
    antenna: the keying lead, and the audio the daemon keeps queued ahead of the sound card.
    Zero for a simulator that plays what it is handed at once; a real station's is a few
    hundred milliseconds, and an engine that does not know it under-waits for every reply
    by that much. Found by two real daemons over a socket, not by the simulator."""
    preamble_detect_s: float | None = None
    """Delay from a frame's *first* sample to the PHY reporting its preamble via
    :meth:`~aether_model.link.granted.GrantedEngine.on_preamble`. A caller or a prober waits
    past a frame announced this way, which may be the answer; inside a session an announcement
    changes nothing (ADR-0069 §2.5). ``None``: the PHY announces nothing."""
    data_capacity: dict[int, int] | None = None
    """PHY payload bytes per DATA-container mode index (mode → bytes)."""
    common_modes: int | None = None
    """How many of the leading modes every station of this air has: the rest go only between two
    stations that offer :data:`~aether_model.link.frames.CAP_FAST` (ADR-0165). ``None``: all."""
    grid_capacity: dict[int, int] = field(default_factory=dict)
    """Payload bytes of each rung's grid twin (ADR-0170), 0 or absent where it has none; a rung
    only the grid has (the 500 Hz air's 15 and 16) has 0 in :attr:`data_capacity` until the
    session asks for the grid."""
    mode_threshold_db: dict[int, float] | None = None
    """Minimum usable SNR (3 kHz, AWGN) per mode index, as the PHY's own benchmark measured
    it — what the rate controller steps along. ``None`` means the wide waveform's table
    (:data:`~aether_model.link.rate.AWGN_THRESHOLD_DB`); a PHY with another mode table —
    the 500 Hz waveform, P7-0 — hands its own here, and the engine never knows which air
    it is on."""

    floor_data_frame_s: float | None = None
    """Air time of a DATA frame at a floor mode — the tone floor's frame (ADR-0013), five
    times an ordinary one. ``None`` on an air without a floor family."""
    floor_control_frame_s: float | None = None
    """Air time of the floor's control frame."""
    floor_modes: int = 0
    """How many of the leading modes are the floor's (the slowest ones)."""
    control_threshold_db: dict[bool, float] | None = None
    """The AWGN 10 % points of the air's two control frames, keyed by family (ordinary,
    floor) — what a simulated channel judges a control frame by. ``None``: the wide air's
    (:data:`~aether_model.link.rate.CONTROL_THRESHOLD_DB`)."""
    echo_limit: dict[int, float] | None = None
    """The echo share above which each rung that has one is kept off the ladder (ADR-0087,
    :attr:`~aether_model.link.rate.RateController.echo_limit`); ``None``: no rung has one."""
    floor_preamble_detect_s: float | None = None
    """:attr:`preamble_detect_s` for the floor's frames: the tone floor announces a frame
    once its first sync block is in and has beaten its neighbours, 0.54 s after it starts,
    where an ordinary preamble takes 0.12 s. ``None``: as :attr:`preamble_detect_s`."""
    call_lead_s: float = 0.0
    """Air the PHY sends ahead of a call try's frames and an acceptance's: FM's level ladder
    (ADR-0117 §2.2, §8), which the far station reads back from the audio before the frame once
    the frame decodes, and which is also the radio's key-up lead. The engine counts it in the
    try's and the acceptance's length and in the slot a try grants; nothing else changes. 0 on
    HF."""
    reply_control_s: float | None = None
    """Air time of the reply frame R1 (ADR-0170), the floor control frame a fast session's
    stations send on the 2 300 Hz air; ``None`` on an air without one."""

    def capacity(self, mode: int) -> int:
        if self.data_capacity is None:
            raise ValueError("PhyTiming.data_capacity not set")
        return self.data_capacity[mode]

    def is_floor(self, mode: int) -> bool:
        return mode < self.floor_modes

    def data_frame_s_for(self, mode: int) -> float:
        """Air time of a DATA frame at ``mode``."""
        if self.is_floor(mode) and self.floor_data_frame_s is not None:
            return self.floor_data_frame_s
        return self.data_frame_s

    def preamble_detect_s_for(self, floor: bool) -> float | None:
        """How soon a frame of the given family is announced (``None``: it is not)."""
        if floor and self.floor_preamble_detect_s is not None:
            return self.floor_preamble_detect_s
        return self.preamble_detect_s

    def control_frame_s_for(self, floor: bool) -> float:
        """Air time of a control frame of the given family."""
        if floor and self.floor_control_frame_s is not None:
            return self.floor_control_frame_s
        return self.control_frame_s

    def frame_s(self, frame: TxFrame) -> float:
        """Air time of a frame the engine is about to send."""
        if frame.container is Container.DATA:
            return self.data_frame_s_for(frame.mode)
        if frame.floor and frame.r1 and self.reply_control_s is not None:
            return self.reply_control_s
        return self.control_frame_s_for(frame.floor)
