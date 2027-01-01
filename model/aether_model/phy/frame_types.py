"""What the OFDM receivers hand on: one frame's equalized symbols and what was read with them."""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np
from numpy.typing import NDArray

from aether_model.frame.modes import FrameLayout
from aether_model.phy.sync import FrameSync

ComplexArray = NDArray[np.complex128]
FloatArray = NDArray[np.float64]


@dataclass
class ReceivedFrame:
    sync: FrameSync
    layout: FrameLayout
    symbols: ComplexArray
    """Equalized constellation symbols, time-major (``layout.qam_symbols``)."""
    noise_var: FloatArray
    """Effective complex noise variance per equalized symbol (for LLRs)."""
    snr_carrier_db: float
    """Mean E_s/N_0 per carrier estimated from pilots."""
    snr_3k_db: float
    """The same SNR referenced to a 3 kHz noise bandwidth (the project convention)."""
    channel: ComplexArray
    """Channel estimate per data symbol × carrier (diagnostics: shape (n_symbols, n_carriers))."""
    cfo_hz: float = 0.0
    """Total carrier offset actually removed (preamble estimate + data-aided residual)."""
    mode: int = 0
    """Mode index read from the pilot-symbol chips (DATA) or the control mode (CONTROL)."""
    rv: int = 0
    """Redundancy version read from the same chips (0 for CONTROL frames)."""
    chip_runner_up: int = 0
    """Second-best chip hypothesis (:func:`~aether_model.phy.preamble.chip_hypothesis`)."""
    mode_confidence: float = 1.0
    """Best chip metric divided by the runner-up; below ~1.3 the caller may retry with
    ``chip_runner_up`` if the CRC fails."""
    follows: int = 0
    """How many more frames of its burst the frame says follow it, read from the phase of its
    mode chips (ADR-0041); 0 for CONTROL frames."""
    motion_weight: float | None = None
    """The weight each neighbouring symbol's pilots had in the channel estimate when the
    channel moved within the frame (ADR-0082) — under a third, and the less the faster it
    moved; ``None`` for a channel steady over the frame, estimated as always."""
    doppler_hz: float | None = None
    """A LONG data frame's Doppler pick on an air with grid twins (ADR-0170); ``None`` else."""
