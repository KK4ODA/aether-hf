"""Frame receiver: CFO correction, channel estimation, equalization, LLR weighting (P1-6).

Given a :class:`~aether_model.phy.sync.FrameSync`, the receiver

1. removes the estimated CFO from the whole frame (phase-continuous from the frame start),
   then measures the residual CFO from the pilot-to-pilot phase progression across all
   symbols (the channel cancels between consecutive symbols) and corrects again — this
   data-aided step brings the offset error from the preamble's ≈ 0.7 Hz at 0 dB down to
   well under 0.1 Hz, which 64-QAM needs;
2. takes the FFT of every symbol (pilot symbols, data symbols);
3. for DATA frames, reads the mode and redundancy version: the data carriers of the full
   pilot symbols carry the (rv, mode) PN chips, which are correlated coherently (using the
   comb-pilot channel estimate of those symbols) against all 56 sequences; the
   best/runner-up ratio is reported so
   the caller can fall back to the runner-up if the CRC fails;
4. estimates the channel on every symbol:
   * full estimates (all carriers) on the full pilot symbols, once their chips are known;
   * comb estimates (every 4th carrier) on data symbols, smoothed over the neighbouring
     symbols (3-tap, ±1 symbol — well inside the coherence time of a 1 Hz Doppler channel)
     and linearly interpolated across carriers (both edges are pilots, so nothing is ever
     extrapolated) — with ``derotate``, the channel's phase slope across frequency taken out
     first and put back after (ADR-0131);
5. equalizes the data carriers by division and returns the constellation symbols in
   time-major order together with a per-symbol noise variance ``σ²/|Ĥ|²`` — the LLR
   weighting that lets the LDPC decoder discount faded carriers instead of trusting them.

Noise variance is measured from the pilot residuals per OFDM symbol, shrunk toward the
frame-wide value (P2-5) so that a symbol hit by an impulse becomes an erasure rather than
confident nonsense. SNR is reported
both per carrier and referenced to 3 kHz for the metrics bus.
"""

from __future__ import annotations

import numpy as np
from numpy.typing import NDArray

from aether_model.frame.modes import LONG, SHORT, FrameLayout, air_interface
from aether_model.phy.constellation import constellation
from aether_model.phy.dense import DenseReceiver
from aether_model.phy.frame_types import ReceivedFrame
from aether_model.phy.noise import shaped_levels
from aether_model.phy.ofdm import OfdmDemodulator
from aether_model.phy.preamble import (
    N_RV,
    FrameType,
    follows_of,
    preamble,
)
from aether_model.phy.sync import FrameSync
from aether_model.phy.wiener import (
    estimate_channel_statistics,
    frequency_filter,
    smooth_time,
    time_filter,
)
from aether_model.waveform import WIDE_2300, WaveformParams

ComplexArray = NDArray[np.complex128]
FloatArray = NDArray[np.float64]


def _follow(comb: ComplexArray, pre: int, weight: float) -> ComplexArray:
    """The comb pilots smoothed in time by ``[w, 1 − 2w, w]``, and ``[1 − w, w]`` at the frame's
    two ends (ADR-0082)."""
    out = comb.copy()
    out[pre] = (1.0 - weight) * comb[pre] + weight * comb[pre + 1]
    out[-1] = (1.0 - weight) * comb[-1] + weight * comb[-2]
    out[pre + 1 : -1] = (
        weight * comb[pre:-2] + (1.0 - 2.0 * weight) * comb[pre + 1 : -1] + weight * comb[pre + 2 :]
    )
    return out


def layout_for(header_type: FrameType, params: WaveformParams = WIDE_2300) -> FrameLayout:
    """The layout an OFDM frame of this type has on this waveform."""
    if params is WIDE_2300:
        return LONG if header_type is FrameType.DATA else SHORT
    return air_interface(params).layout_for(header_type is FrameType.DATA)


DOPPLERS_HZ = (1.0, 3.0, 6.0, 10.0, 20.0)
"""The Doppler spreads (2σ) the pick chooses among (ADR-0170)."""


def doppler_pick(
    flat: ComplexArray, comb: NDArray[np.int64], full: NDArray[np.int64], period_s: float
) -> float:
    """The Doppler spread whose time filter predicts each comb pilot best from the others, a
    LONG data frame's reading of how fast its path moves (ADR-0170; study 2c's c4m arm). ``flat``
    is each data symbol's carriers over their known values, ``comb`` the carriers that hold a
    pilot in every symbol, ``full`` the full pilot symbols."""
    n = len(flat)
    w = np.array([1.0, -4.0, 6.0, -4.0, 1.0])
    c = flat[:, comb]
    d4 = sum(w[j] * c[j : n - 4 + j] for j in range(5))
    noise = float(np.sum(np.abs(d4) ** 2)) / max(d4.size, 1) / 70.0
    if len(full):
        f = flat[full]
        d2 = f[:, 2:] - 2.0 * f[:, 1:-1] + f[:, :-2]
        noise = min(noise, float(np.sum(np.abs(d2) ** 2)) / d2.size / 6.0)
    mask = np.zeros(flat.shape, dtype=bool)
    mask[full] = True
    mask[:, comb] = True
    power = max(float(np.mean(np.abs(flat[mask]) ** 2)) - noise, 1e-12)
    ratio = max(noise / power, 1e-5)
    best = (np.inf, DOPPLERS_HZ[0])
    apart = np.arange(n)[:, None] - np.arange(n)[None, :]
    for doppler in DOPPLERS_HZ:
        phase = np.pi * doppler / 2.0 * apart * period_s
        inv = np.linalg.inv(np.exp(-2.0 * phase**2) + ratio * np.eye(n))
        e = inv @ c
        err = float(np.sum(np.abs(e) ** 2 / np.diag(inv)[:, None] ** 2))
        if err < best[0]:
            best = (err, doppler)
    return best[1]


class FrameReceiver:
    noise_shrinkage: float = 0.5
    """How far each per-symbol noise estimate is pulled back toward the frame-wide one.
    0 trusts 15 pilots completely, 1 ignores them; 0.5 flags a damaged symbol without
    letting pilot noise alone condemn a clean one (P2-5)."""
    noise_floor_fraction: float = 0.25
    """A symbol's variance is never allowed below this multiple of the frame value, so an
    unluckily quiet pilot set cannot make the decoder over-trust a symbol."""
    wiener_doppler_max_hz: float = 1.5
    wiener_time_half_width: int = 1
    wiener_tau_max_s: float | None = None
    wiener_design_snr_db: float | None = None
    """Wiener design parameters (:mod:`aether_model.phy.wiener`). Delay spread and SNR are
    ``None`` = measured from the pilots on every frame, which is what makes the estimator
    worth having: matched to the channel it beats linear interpolation everywhere, while a
    fixed worst-case design loses to it nearly everywhere (P2-6)."""
    wiener_pilot_passthrough: bool = True
    """Use the raw (time-smoothed) LS values at the *pilot* carriers when measuring noise.
    The noise estimate is ``raw - h*known`` at the pilots, which measures noise only if ``h``
    reproduces them — true of linear interpolation, false of any filter that denoises. Without
    this the Wiener filter's own smoothing is charged to the noise estimate and every LLR in
    the frame is scaled wrong."""
    channel_estimator: str = "linear"
    """``"linear"`` (default) is linear-in-frequency with a 3-tap time average; ``"wiener"``
    is the MMSE interpolator of :mod:`aether_model.phy.wiener`.

    P2-6 asked for MMSE estimation *if benchmarks justify it*. They did not, and the default
    stays linear. Matched to the delay spread actually present, Wiener interpolation beats
    linear on raw interpolation error by 1.3 dB (ITU Poor) to 5.3 dB (AWGN) — but that gain
    does not survive into frame error rate here, and on the fading channels the receiver ends
    up worse. The most likely reason is that the two smoothers overlap: the ±1-symbol time
    average has already removed most of the pilot noise by the time the frequency filter
    runs, so its noise-averaging buys little while its design mismatch still costs. Both
    implementations and the measurements are kept so the question can be reopened with a
    joint 2-D design rather than two separable ones bolted together."""
    per_carrier_noise: bool = True
    """Weigh each data carrier by its own noise (ADR-0043). An interferer narrower than the
    signal — RTTY, a carrier, a PACTOR station on 40 m on a contest weekend — sits on a few
    carriers for the whole frame; the per-symbol estimate averages it over every carrier, so
    the decoder trusted exactly the bits it should have discarded. Each carrier's slicing
    error over the frame's data symbols, against the median carrier's, scales its noise
    variance when it stands out (:attr:`carrier_noise_threshold`)."""
    carrier_noise_threshold: float = 2.0
    """A carrier's slicing error must be this many times the median carrier's before its noise
    is raised: under it, the scatter of a clean carrier's estimate over 12–32 symbols."""
    noise_shape: bool = True
    """Read the noise's shape across the carriers from the pilots (ADR-0104,
    :mod:`aether_model.phy.noise`): each pilot carrier's residual power over the frame's data
    symbols, shaped by :func:`~aether_model.phy.noise.shaped_levels`, interpolated across the
    carriers in nepers and scaled to the per-symbol figure's mean. Off, one figure per symbol
    for every carrier, as the band's noise would be if nothing shaped it."""
    track_motion: bool = True
    """Follow a channel that moves within the frame (ADR-0082). The comb pilots are averaged
    over three symbols, a third each, which on a steady channel takes two thirds of their noise
    away and on ITU flutter (10 Hz) averages a channel that has turned over in three symbols:
    the estimate's own error was the frame's noise, the SNR read about −3.4 dB whatever the
    path's, and 16-QAM ½ decoded 4 frames of 20 at +8 dB of the 18 that following the channel
    decodes. Where the pilots' change from symbol to symbol stands clear of their noise, the
    neighbours' weight is the one that leaves the least error (:meth:`_motion`)."""
    derotate: bool = True
    """Take the channel's phase slope across frequency out before interpolating between the comb
    pilots, and put it back after (ADR-0131; the port's ``derotate`` too, on in both). The
    pilots are 160 Hz apart, and a channel centred 1 ms after the receiver's timing turns 58°
    between two of them: a straight line between two points of a rotating phasor cuts the corner,
    and on ITU Poor at 24 dB the data carriers lost 10–12 dB that the pilots did not
    (``tools/mer_reading.py``); taken out, ITU Poor decodes 44 % more frames on both airs. The
    slope is read carrier to adjacent carrier on the full pilot symbols, 40 Hz apart, so it does
    not alias below 12.5 ms. Linear interpolation only."""
    MOTION_SHARE = 0.1
    """How much the channel must move for the receiver to follow it: the comb pilots' second
    difference in time, less what their noise puts there, at least this share of their power.
    A Gaussian Doppler spectrum reaches it at about 4.5 Hz (2σ) on 31 ms symbols; ITU Poor
    (1 Hz) puts 0.0005 there and a steady channel nothing, and a short control frame's
    pilots carry about 0.02 of their own on any channel at high SNR."""
    MOTION_WEIGHT_MAX = 0.2
    """And the weight it asks for at most this — the motion at least four times the noise in
    the pilots' second difference. The noise is read from 20 (a 500 Hz control frame) to 220
    samples; at a few decibels on a steady channel the share alone fired on a third of the
    frames, where the noise had read low, and each such frame's SNR read high by as much. With
    the cap it fires on 1–15 % of steady frames, mostly short control frames, and on 80–95 % of
    500 Hz data frames on flutter from +4 dB."""

    def __init__(self, params: WaveformParams = WIDE_2300) -> None:
        self.p = params
        self.dem = OfdmDemodulator(params)
        self.cmap = self.dem.cmap
        self.pre = preamble(params)
        self.pilot_seq = self.cmap.pilot_sequence
        self.pilot_c = self.cmap.pilot_carriers
        self.data_c = self.cmap.data_carriers
        self.dense = DenseReceiver(params)
        """Reads the frames on the dense layout (ADR-0164)."""
        air = air_interface(params)
        self.grid = DenseReceiver(params, grid=True) if air.grid_twins else None
        """Reads the grid twins (ADR-0170)."""
        self.grid_search = True
        """Whether grid twins are named at all: a station's receiver looks for them only while
        its session has asked for the grid (the link's ``expects_grid``), so a LONG frame is
        never taken for a twin in a session that sends none. On for tools and tests."""

    def _carrier_factors(
        self, eq: ComplexArray, nv: FloatArray, sync: FrameSync, mode_idx: int
    ) -> FloatArray:
        """How much noisier each data carrier is than the frame's typical one: the slicing
        error of its equalized symbols, in units of the noise the per-symbol estimate gave
        it, against the median carrier's — 1 where it does not stand out."""
        air = air_interface(self.p)
        control = sync.header.frame_type is FrameType.CONTROL
        modulation = (air.control_mode if control else air.modes[mode_idx]).modulation
        points = constellation(modulation).points
        nearest = points[np.argmin(np.abs(eq[:, :, None] - points[None, None, :]), axis=2)]
        err = np.mean(np.abs(eq - nearest) ** 2 / nv, axis=0)
        factor = err / max(float(np.median(err)), 1e-12)
        return np.where(factor >= self.carrier_noise_threshold, factor, 1.0)

    def _noise_shape(self, resid: ComplexArray, bias: float) -> FloatArray:
        """The noise across all the carriers relative to its mean over the pilots
        (:attr:`noise_shape`): 1 everywhere when off, or where the pilots differ by no more
        than their own estimates scatter."""
        n = self.cmap.n_carriers
        if not self.noise_shape or resid.size == 0:
            return np.ones(n)
        per_pilot = np.mean(np.abs(resid) ** 2, axis=0) * bias
        level = np.log(np.maximum(per_pilot, 1e-30))
        # a pilot's residual over n symbols, each sharing its neighbours' noise through the
        # time filter, scatters by about 2/n in nepers squared (1.7–1.9/n measured on AWGN)
        level = shaped_levels(level, 2.0 / len(resid), float(np.mean(level)))
        shape = np.exp(np.interp(np.arange(n), self.pilot_c, level))
        return np.asarray(shape / float(np.mean(np.exp(level))), dtype=np.float64)

    def _reported_noise(self, resid: ComplexArray, bias: float, sigma2: float) -> float:
        """The noise the frame's SNR is reported against: the pilots' residual power, less
        the pilot carriers an interferer sits on (over :attr:`OUTLIER_PILOT` times the median
        pilot's) when :attr:`per_carrier_noise` weighs them out of the decode (ADR-0043) —
        otherwise an RTTY station on a few carriers read as a path 10 dB worse, and the rate
        controller kept a frame the decoder could read at the tone floor."""
        if not self.per_carrier_noise:
            return sigma2
        per_pilot = np.mean(np.abs(resid) ** 2, axis=0) * bias
        clean = per_pilot[per_pilot <= self.OUTLIER_PILOT * float(np.median(per_pilot))]
        return float(np.mean(clean)) if len(clean) else sigma2

    OUTLIER_PILOT = 4.0

    def _motion(
        self,
        comb: ComplexArray,
        raw: ComplexArray,
        known: ComplexArray,
        full: NDArray[np.bool_],
        pre: int,
    ) -> tuple[float, float] | None:
        """``(weight, noise)`` when the channel moves within the frame, ``None`` when it is
        steady (ADR-0082).

        Two second differences tell the channel's motion from the noise. Across frequency, on
        the full pilot symbols — every carrier known, one instant — they hold the noise
        (with whatever interferes between carriers and the transmitter's peak reduction) and,
        for the delay spreads the prefix covers, little of the channel: ``noise`` is their
        mean power over six. In time, on the comb pilots, they hold six times the noise plus
        the channel's own change, ``D2``; the median over symbols, so an impulse in a few
        symbols is not taken for motion. The three-tap time filter ``[w, 1 − 2w, w]`` leaves
        the least error at ``w = 2·noise / D2`` — a third on a steady channel, which is the
        filter as it always was, and the less the more the channel moves; the channel is
        followed when it moves by :attr:`MOTION_SHARE` of its power and ``w`` is at most
        :attr:`MOTION_WEIGHT_MAX`.
        """
        n_sym = len(comb)
        if n_sym - pre < 3 or not full.any():
            return None
        d2 = comb[pre : n_sym - 2] - 2.0 * comb[pre + 1 : n_sym - 1] + comb[pre + 2 :]
        moved = float(np.median(np.mean(np.abs(d2) ** 2, axis=1)))
        direct = raw[full] / known[full]
        f2 = direct[:, :-2] - 2.0 * direct[:, 1:-1] + direct[:, 2:]
        noise = float(np.mean(np.abs(f2) ** 2)) / 6.0
        power = float(np.mean(np.abs(comb[pre:]) ** 2))
        if moved - 6.0 * noise < self.MOTION_SHARE * power:
            return None
        weight = 2.0 * noise / moved
        return (weight, noise) if weight <= self.MOTION_WEIGHT_MAX else None

    def frame_span(self, sync: FrameSync) -> tuple[int, int]:
        layout = layout_for(sync.header.frame_type, self.p)
        return sync.start, sync.start + layout.samples

    def receive(
        self, x: ComplexArray, sync: FrameSync, hypothesis: int | None = None
    ) -> ReceivedFrame:
        """Demodulate and equalize one frame. ``hypothesis`` (a chip-sequence index)
        overrides chip-based (mode, rv) detection — used for the runner-up retry."""
        layout = layout_for(sync.header.frame_type, self.p)
        start, end = self.frame_span(sync)
        if end + self.dem.fft_offset > len(x):
            raise ValueError("frame runs past the end of the buffer")
        per = self.p.symbol_samples
        fs = self.p.fs_baseband
        n_sym = layout.total_symbols
        pre = layout.preamble_symbols
        pilot_syms = [pre + i for i in layout.pilot_symbol_indices]
        data_syms = [s for s in range(pre, n_sym) if s not in pilot_syms]
        raw_in = np.asarray(x[start : end + per], dtype=np.complex128)
        t = np.arange(len(raw_in)) / fs

        def demod(cfo: float) -> ComplexArray:
            seg = raw_in * np.exp(-2j * np.pi * cfo * t)
            return np.stack([self.dem.carriers(seg, i * per) for i in range(n_sym)])

        # 1. CFO removal, then data-aided residual from comb-pilot phase progression
        raw = demod(sync.cfo_hz)
        ordinary = N_RV * self.pre.n_modes
        grid_base = self.pre.grid_sequence_base if self.grid is not None else None
        dense_hyp = hypothesis is not None and hypothesis >= ordinary and (
            grid_base is None or hypothesis < grid_base
        )
        if sync.header.frame_type is FrameType.DATA and self.pre.dense_sequences:
            named = self.dense.named(raw[pre]) if hypothesis is None else None
            if dense_hyp:
                assert hypothesis is not None
                named = self.dense.hypothesis(raw[pre], hypothesis - ordinary)
            if named is not None:
                return self.dense.receive(raw_in, sync, named)
        if (
            self.grid is not None
            and self.grid_search
            and sync.header.frame_type is FrameType.DATA
            and (hypothesis is None or (grid_base is not None and hypothesis >= grid_base))
        ):
            assert self.grid.layout is not None and self.grid.layout.plain is not None
            rel = None if hypothesis is None else hypothesis - (grid_base or 0)
            named = self.grid.named_grid(raw[pre], raw[pre + self.grid.layout.plain], rel)
            if named is not None:
                return self.grid.receive(raw_in, sync, named)
        pc = self.pilot_c
        ref = self.pilot_seq[pc]
        prod = raw[pre + 1 :, pc] * np.conj(raw[pre:-1, pc]) * ref * np.conj(ref)
        residual = float(np.angle(prod.sum()) / (2 * np.pi * self.p.symbol_period_s))
        cfo_total = sync.cfo_hz + residual
        raw = demod(cfo_total)

        # 2. comb LS estimates on every symbol after the preamble (pilot carriers are known
        #    on all of them), smoothed over ±1 symbol
        radius = layout.pilot_smoothing
        comb = np.zeros((n_sym, len(pc)), dtype=np.complex128)
        comb[pre:] = raw[pre:, pc] / ref
        carriers = np.arange(self.cmap.n_carriers)
        if self.channel_estimator == "wiener":
            tau, snr_design = estimate_channel_statistics(comb[pre:], self.p)
            if self.wiener_tau_max_s is not None:
                tau = self.wiener_tau_max_s
            if self.wiener_design_snr_db is not None:
                snr_design = self.wiener_design_snr_db
            sm = smooth_time(
                comb,
                pre,
                time_filter(
                    self.p,
                    self.wiener_doppler_max_hz,
                    snr_design,
                    self.wiener_time_half_width,
                ),
            )
            weights = frequency_filter(self.p, tau, snr_design)

            def interp(row: ComplexArray) -> ComplexArray:
                return np.asarray(weights @ row, dtype=np.complex128)
        else:
            sm = comb.copy()
            for s_i in range(pre, n_sym):
                lo, hi = max(pre, s_i - radius), min(n_sym - 1, s_i + radius)
                sm[s_i] = comb[lo : hi + 1].mean(axis=0)

            def interp(row: ComplexArray) -> ComplexArray:
                if rot is None:
                    return plain(row)
                # the phase slope out, a straight line between the pilots, the slope back; at the
                # pilots themselves their own values, exactly, so the residual the noise and the
                # SNR are read from is the plain interpolation's to the last bit (ADR-0131 §2.3)
                out = rot * plain(row * np.conj(rot[pc]))
                out[pc] = row
                return out

        def plain(row: ComplexArray) -> ComplexArray:
            return np.interp(carriers, pc, row.real) + 1j * np.interp(carriers, pc, row.imag)

        # the channel's phase slope across frequency (ADR-0131), once the full pilot symbols'
        # chips are known (step 4); until then the interpolation is plain
        rot: ComplexArray | None = None

        # 3. mode and redundancy version from the pilot-symbol chips (DATA frames)
        mode_idx, rv, runner_up, confidence, follows = 0, 0, 0, 1.0, 0
        if sync.header.frame_type is FrameType.DATA:
            dc = self.data_c
            z_parts = []
            for s_i in pilot_syms:
                h_est = interp(sm[s_i])[dc]
                z_parts.append(raw[s_i, dc] * np.conj(h_est))
            z = np.concatenate(z_parts)
            z /= max(float(np.linalg.norm(z)), 1e-12)
            seqs = self.pre.sequences_for(layout)
            n_used = len(z)
            correlations = np.array([np.vdot(seq[:n_used], z) for seq in seqs])
            metrics = np.abs(correlations) / np.sqrt(n_used)
            order = np.argsort(metrics)[::-1]
            best, runner_up = int(order[0]), int(order[1])
            confidence = float(metrics[order[0]] / max(metrics[order[1]], 1e-12))
            chosen = best if hypothesis is None else hypothesis
            mode_idx, rv = self.pre.chip_hypothesis(chosen)
            follows = follows_of(complex(correlations[chosen]))

        # 4. known carrier values per symbol, then channel estimates
        known = np.zeros((n_sym, self.cmap.n_carriers), dtype=np.complex128)
        full = np.zeros(n_sym, dtype=bool)
        for pilot_no, s_i in enumerate(pilot_syms):
            known[s_i] = self.pilot_seq
            if sync.header.frame_type is FrameType.DATA:
                known[s_i, self.data_c] = self.pre.mode_chips(
                    mode_idx, pilot_no, rv, layout, follows
                )
            full[s_i] = True
        for s_i in data_syms:
            known[s_i, pc] = ref
        if self.derotate and self.channel_estimator == "linear":
            # carrier to adjacent carrier on the full pilot symbols, every carrier now known:
            # H[k+1]·H*[k] turns by the slope whatever the channel's magnitude
            direct_full = raw[full] / known[full]
            slope = complex(np.sum(direct_full[:, 1:] * np.conj(direct_full[:, :-1])))
            if abs(slope) > 0.0:
                rot = np.exp(1j * np.angle(slope) * carriers)
        doppler = None
        if self.grid is not None and sync.header.frame_type is FrameType.DATA:
            flat = raw[pre:] / np.where(known[pre:] == 0, 1.0, known[pre:])
            if rot is not None:
                flat = flat * np.conj(rot)[None, :]
            doppler = doppler_pick(
                flat, pc, np.flatnonzero(full[pre:]), self.p.symbol_period_s
            )
        motion = (
            self._motion(comb, raw, known, full, pre)
            if self.track_motion and self.channel_estimator == "linear"
            else None
        )
        h = np.zeros((n_sym, self.cmap.n_carriers), dtype=np.complex128)
        for s_i in range(pre, n_sym):
            if full[s_i]:
                direct = raw[s_i] / known[s_i]
                h[s_i] = np.convolve(direct, np.array([0.25, 0.5, 0.25]), mode="same")
                h[s_i, 0], h[s_i, -1] = direct[0], direct[-1]
            else:
                h[s_i] = interp(sm[s_i])
        # Noise variance from pilot residuals on data symbols (smoothed estimate vs raw),
        # estimated *per symbol* (P2-5). Impulsive noise is concentrated in time: one hot
        # sample damages every carrier of the symbol it lands in and none of the others. A
        # single frame-wide variance would average that damage over clean symbols, which both
        # overstates the noise on the clean ones and — far worse — understates it on the
        # damaged ones, so the decoder trusts exactly the LLRs it should be discarding. Per
        # symbol, a hit symbol's LLRs shrink on their own and it becomes an erasure.
        if self.channel_estimator == "wiener" and self.wiener_pilot_passthrough:
            h[pre:, pc] = sm[pre:]
        resid = raw[data_syms][:, pc] - h[data_syms][:, pc] * known[data_syms][:, pc]
        bias = (2 * radius + 1) / (2 * radius)  # undo the (2r+1)-tap averaging bias
        sigma2 = float(np.mean(np.abs(resid) ** 2)) * bias
        per_symbol = np.mean(np.abs(resid) ** 2, axis=1) * bias
        # Only 15 pilots back each per-symbol estimate, so shrink it toward the frame value:
        # enough freedom to flag a damaged symbol, not enough for pilot noise alone to
        # condemn a clean one.
        sigma2_sym = np.maximum(
            self.noise_shrinkage * sigma2 + (1.0 - self.noise_shrinkage) * per_symbol,
            sigma2 * self.noise_floor_fraction,
        )
        reported = self._reported_noise(resid, bias, sigma2)
        if motion is not None:
            # re-estimate between the full pilot symbols with the weight the motion asks for;
            # the residuals above, from the steady estimate, keep their shape — which symbols
            # an impulse hit, which carriers an interferer sits on — scaled to what the
            # frame's noise is, read across frequency, plus the error this estimate leaves
            weight, noise = motion
            sm = _follow(comb, pre, weight)
            for s_i in data_syms:
                h[s_i] = interp(sm[s_i])
            scale = min(1.0, noise * (5.0 / 3.0 - 2.0 * weight) / max(sigma2, 1e-12))
            sigma2_sym = sigma2_sym * scale
            reported *= scale
        if rot is None:
            sig_power = float(np.mean(np.abs(h[data_syms]) ** 2))
        else:
            # the SNR is reported as it was (ADR-0131 §2.3): the plain interpolation's power, which
            # cuts the corners the de-rotated one does not
            sig_power = float(np.mean([np.abs(plain(sm[s_i])) ** 2 for s_i in data_syms]))
        snr_carrier = sig_power / max(reported, 1e-12)
        bw_ratio = self.p.occupied_bandwidth_hz / 3000.0
        # 5. equalize data carriers of payload symbols, time-major
        eq = raw[data_syms][:, self.data_c] / h[data_syms][:, self.data_c]
        shape = self._noise_shape(resid, bias)[self.data_c]
        nv = (
            sigma2_sym[:, None]
            * shape[None, :]
            / np.maximum(np.abs(h[data_syms][:, self.data_c]) ** 2, 1e-9)
        )
        if self.per_carrier_noise:
            nv = nv * self._carrier_factors(eq, nv, sync, mode_idx)[None, :]
        return ReceivedFrame(
            sync=sync,
            layout=layout,
            symbols=eq.reshape(-1),
            noise_var=nv.reshape(-1),
            snr_carrier_db=10 * np.log10(snr_carrier),
            snr_3k_db=10 * np.log10(snr_carrier * bw_ratio),
            channel=h[pre:],
            cfo_hz=cfo_total,
            mode=mode_idx,
            rv=rv,
            chip_runner_up=runner_up,
            mode_confidence=confidence,
            follows=follows,
            motion_weight=None if motion is None else motion[0],
            doppler_hz=doppler,
        )
