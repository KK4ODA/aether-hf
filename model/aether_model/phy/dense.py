"""The receiver of the dense data frame (ADR-0164).

The dense layout carries the ordinary data frame's preamble and length, one full pilot symbol
(its first) and a pilot every eighth carrier on the others, moved by four from one symbol to the
next. The ordinary receiver's estimate, a three-symbol average and a straight line between pilots,
is not enough for it: 256-QAM needs the channel to about -30 dB, and an echo 2 ms late turns a
third of a circle between two pilots of the grid. So the channel is estimated as a stationary
random process, in time and then across frequency (the separable Wiener filter):

1. the first pilot symbol names the mode, its redundancy version and the frames to follow
   (:meth:`DenseReceiver.named`); a frame it does not name is an ordinary one;
2. on each of the fifteen carriers of the grid, the pilots of the whole frame give the channel at
   every symbol, taken to change as a Gaussian Doppler spectrum :data:`DOPPLER_HZ` wide does;
3. the longest delay is the one of :data:`DELAYS_S` those values are likeliest under, and with it
   the fifteen carriers give all fifty-seven.

Everything is worked with the channel's mean phase slope across frequency taken out, so the delay
spread is counted from its centre.
"""

from __future__ import annotations

from dataclasses import dataclass

import numpy as np
from numpy.typing import NDArray

from aether_model.frame.modes import air_interface
from aether_model.phy.frame_types import ReceivedFrame
from aether_model.phy.noise import shaped_levels
from aether_model.phy.ofdm import OfdmDemodulator
from aether_model.phy.preamble import follows_of, preamble
from aether_model.phy.sync import FrameSync
from aether_model.waveform import WIDE_2300, WaveformParams

ComplexArray = NDArray[np.complex128]
FloatArray = NDArray[np.float64]

NAMED_SHARE = 0.75
"""A frame is dense when its first pilot symbol matches one of the dense chip sequences in at
least this share of what the 42 carriers carry. An ordinary frame's chips reach 0.45 of it by
construction, noise about 0.4, and a dense frame at the SNR its slowest mode needs over 0.95."""
DOPPLER_HZ = 1.0
"""The Doppler spread (F.1487's 2 sigma) the estimate is made for: ITU Poor's."""
DELAYS_S = (0.0008, 0.0016, 0.003, 0.005)
"""The delay windows tried: the longest is what the cyclic prefix covers. On AWGN the shortest
decodes 1.5 dB further down than the longest does; on ITU Poor (2 ms) it decodes nothing."""
LIKELIHOOD_STRIDE = 4
"""Every how many symbols the delay window's likelihood is read: 0.12 s, so that a fade turns
between them and the eight readings differ."""
RIDGE = 1e-5
"""Least noise-to-signal ratio the filters are made for."""


@dataclass(frozen=True)
class Named:
    """What a dense frame's first pilot symbol says."""

    index: int
    """Which dense chip sequence it matched."""
    runner_up: int
    confidence: float
    follows: int


class DenseReceiver:
    def __init__(self, params: WaveformParams = WIDE_2300, grid: bool = False) -> None:
        """The dense layout's receiver, or with ``grid`` the grid twins' (ADR-0170)."""
        self.p = params
        self.air = air_interface(params)
        self.is_grid = grid
        self.layout = self.air.grid if grid else self.air.dense
        self.pre = preamble(params)
        self.dem = OfdmDemodulator(params)
        cmap = self.dem.cmap
        self.seq = cmap.pilot_sequence
        self.grid = cmap.pilot_carriers
        self.data_c = cmap.data_carriers
        self.carriers = np.arange(cmap.n_carriers)

    # ── the first pilot symbol ────────────────────────────────────────

    def _chips(self, first: ComplexArray) -> ComplexArray:
        """The first pilot symbol's chip carriers against the channel its known pilots show."""
        pilots = first[self.grid] / self.seq[self.grid]
        step = int(self.grid[1] - self.grid[0])
        turn = complex(np.sum(pilots[1:] * np.conj(pilots[:-1])))
        rot = np.exp(1j * np.angle(turn) / step * self.carriers)
        flat = pilots * np.conj(rot[self.grid])
        h = rot * (
            np.interp(self.carriers, self.grid, flat.real)
            + 1j * np.interp(self.carriers, self.grid, flat.imag)
        )
        return np.asarray(first[self.data_c] * np.conj(h[self.data_c]), dtype=np.complex128)

    def _read(self, first: ComplexArray, index: int | None) -> tuple[Named, float]:
        z = self._chips(first)
        n = len(z)
        found = np.array([np.vdot(s[:n], z) for s in self._sequences])
        size = np.abs(found)
        order = np.argsort(size)[::-1]
        chosen = int(order[0]) if index is None else index
        share = float(size[chosen] / max(float(np.sum(np.abs(z))), 1e-30))
        confidence = float(size[order[0]] / max(float(size[order[1]]), 1e-30))
        return Named(chosen, int(order[1]), confidence, follows_of(complex(found[chosen]))), share

    def named(self, first: ComplexArray) -> Named | None:
        """The mode, redundancy version and countdown the frame's first pilot symbol names, or
        ``None`` for a frame that is not dense."""
        named, share = self._read(first, None)
        return named if share >= NAMED_SHARE else None

    def named_grid(
        self, first: ComplexArray, second: ComplexArray, index: int | None = None
    ) -> Named | None:
        """A grid twin's name from its two full pilot symbols (0 and 16), or ``None`` when the
        ordinary sequences' parts on those symbols match better (ADR-0170, the port's
        ``name_grid``); ``index``, the runner-up's try, names one of the twins' sequences."""
        z = [self._chips(first), self._chips(second)]
        width = len(z[0])

        def against(sequence: ComplexArray, parts: tuple[int, int]) -> complex:
            return complex(
                sum(
                    np.sum(sequence[part * width : (part + 1) * width].real * z[slot])
                    for slot, part in enumerate(parts)
                )
            )

        found = np.array([against(g, (0, 1)) for g in self.pre.grid_sequences])
        metric = np.abs(found) ** 2
        order = np.argsort(-metric, kind="stable")
        if index is not None:
            runner = int(order[1]) if int(order[0]) == index else int(order[0])
            return Named(index, runner, 1.0, follows_of(complex(found[index])))
        ordinary = max(float(abs(against(s, (0, 2))) ** 2) for s in self.pre.sequences)
        if metric[order[0]] <= ordinary:
            return None
        confidence = float(np.sqrt(metric[order[0]] / max(float(metric[order[1]]), 1e-30)))
        return Named(int(order[0]), int(order[1]), confidence, follows_of(complex(found[order[0]])))

    def hypothesis(self, first: ComplexArray, index: int) -> Named:
        """The same with the chip sequence given: the runner-up's try."""
        return self._read(first, index)[0]

    @property
    def _sequences(self) -> tuple[ComplexArray, ...]:
        return self.pre.grid_sequences if self.is_grid else self.pre.dense_sequences

    @property
    def _base(self) -> int:
        """Where this receiver's sequences start among the chip hypotheses."""
        if self.is_grid:
            return self.pre.grid_sequence_base
        return self.pre.chip_index(self.pre.n_modes, 0)

    # ── the channel ───────────────────────────────────────────────────

    def _in_time(self, symbols: NDArray[np.int64]) -> FloatArray:
        """The channel's correlation between two symbols this many apart."""
        phase = np.pi * DOPPLER_HZ / 2.0 * symbols * self.p.symbol_period_s
        return np.asarray(np.exp(-2.0 * phase**2), dtype=np.float64)

    def _across(self, carriers: NDArray[np.int64], delay_s: float) -> FloatArray:
        """And between two carriers this many apart, every delay of the window as likely."""
        return np.asarray(
            np.sinc(carriers * delay_s * self.p.subcarrier_spacing_hz), dtype=np.float64
        )

    def _delay_window(self, rows: ComplexArray, noise: float) -> float:
        """The delay window ``rows`` (the grid's channel, unit power) is likeliest under."""
        apart = self.grid[:, None] - self.grid[None, :]
        best, chosen = np.inf, DELAYS_S[-1]
        for delay in DELAYS_S:
            low = np.linalg.cholesky(self._across(apart, delay) + noise * np.eye(len(self.grid)))
            white = np.linalg.solve(low, rows.T)
            cost = float(np.sum(np.abs(white) ** 2))
            cost += 2.0 * len(rows) * float(np.sum(np.log(np.diag(low))))
            if cost < best:
                best, chosen = cost, delay
        return chosen

    def receive(self, samples: ComplexArray, sync: FrameSync, named: Named) -> ReceivedFrame:
        """Equalize a dense frame whose samples start at ``samples[0]``."""
        layout = self.layout
        assert layout is not None
        n = layout.data_symbols
        period = layout.comb // (layout.step or layout.comb // 2)
        per = self.p.symbol_samples
        t = np.arange(len(samples)) / self.p.fs_baseband
        mode_idx, rv = self.pre.chip_hypothesis(self._base + named.index)

        def demod(cfo: float) -> ComplexArray:
            seg = samples * np.exp(-2j * np.pi * cfo * t)
            return np.stack(
                [self.dem.carriers(seg, (layout.preamble_symbols + i) * per) for i in range(n)]
            )

        known = np.tile(self.seq, (n, 1))
        known[0, self.data_c] = self.pre.mode_chips(mode_idx, 0, rv, layout, named.follows)
        held = np.zeros((n, len(self.carriers)), dtype=bool)
        held[0] = True
        if layout.plain is not None:
            known[layout.plain, self.data_c] = self.pre.mode_chips(
                mode_idx, 1, rv, layout, named.follows
            )
            held[layout.plain] = True
        for i in range(1, n):
            held[i, list(layout.pilot_carriers(i))] = True

        # the offset left over, from the pilots a pattern apart: the same carriers again
        raw = demod(sync.cfo_hz)
        both = held[period:] & held[:-period]
        turned = np.sum(((raw / known)[period:] * np.conj((raw / known)[:-period]))[both])
        cfo = sync.cfo_hz + float(np.angle(turned)) / (
            2.0 * np.pi * period * self.p.symbol_period_s
        )
        raw = demod(cfo)

        ls = raw / known
        slope = complex(np.sum(ls[0, 1:] * np.conj(ls[0, :-1])))
        rot = np.exp(1j * np.angle(slope) * self.carriers)
        flat = ls * np.conj(rot)

        # The noise, from each grid carrier's pilots: their fourth difference holds seventy times
        # the noise and nothing of a channel that moves slowly; the second difference, with less
        # reach, says which symbols and which carriers have more of it than the rest.
        fourth = 0.0
        count = 0
        own = np.full((n, len(self.grid)), np.nan)
        for g, k in enumerate(self.grid):
            at = np.flatnonzero(held[:, k])
            at = at[at % period == at[-1] % period] if 0 < g < len(self.grid) - 1 else at
            v = flat[at, k]
            d4 = v[:-4] - 4.0 * v[1:-3] + 6.0 * v[2:-2] - 4.0 * v[3:-1] + v[4:]
            fourth += float(np.sum(np.abs(d4) ** 2))
            count += len(d4)
            own[at[1:-1], g] = np.abs(v[1:-1] - (v[:-2] + v[2:]) / 2.0) ** 2
        noise = fourth / count / 70.0
        power = max(float(np.mean(np.abs(flat[held]) ** 2)) - noise, 1e-12)
        ratio = max(noise / power, RIDGE)

        # in time, on each carrier of the grid
        symbols = np.arange(n)
        grid = np.empty((n, len(self.grid)), dtype=np.complex128)
        left = 0.0
        for g, k in enumerate(self.grid):
            at = np.flatnonzero(held[:, k])
            among = self._in_time(at[:, None] - at[None, :]) + ratio * np.eye(len(at))
            weights = np.linalg.solve(among, self._in_time(at[:, None] - symbols[None, :])).T
            grid[:, g] = weights @ flat[at, k]
            left += float(np.sum(weights**2))
        left *= ratio / grid.size

        # and across frequency
        rows = grid[LIKELIHOOD_STRIDE // 2 :: LIKELIHOOD_STRIDE] / np.sqrt(power)
        delay = self._delay_window(rows, left)
        among = self._across(self.grid[:, None] - self.grid[None, :], delay)
        among = among + left * np.eye(len(self.grid))
        towards = self._across(self.grid[:, None] - self.carriers[None, :], delay)
        weights = np.linalg.solve(among, towards).T
        h = (grid @ weights.T) * rot
        error = left * float(np.mean(np.sum(weights**2, axis=1))) * power

        seen = ~np.isnan(own)
        typical = float(np.mean(own[seen]))
        by_symbol = np.array(
            [np.mean(o[s]) / typical if s.any() else 1.0 for o, s in zip(own, seen, strict=True)]
        )
        sigma = noise * np.maximum(0.5 + 0.5 * by_symbol, 0.25)
        level = np.log(
            [max(float(np.mean(o[s])), 1e-30) for o, s in zip(own.T, seen.T, strict=True)]
        )
        # a carrier's second differences over n pilots scatter by about 2/n in nepers squared
        scatter = 2.0 / float(np.min(np.sum(seen, axis=0)))
        level = shaped_levels(level, scatter, float(np.mean(level)))
        shape = np.exp(np.interp(self.carriers, self.grid, level)) / float(np.mean(np.exp(level)))

        eq, nv = [], []
        for i in range(1, n):
            if i == layout.plain:
                continue
            d = list(layout.data_carriers(i))
            eq.append(raw[i, d] / h[i, d])
            nv.append((sigma[i] * shape[d] + error) / np.maximum(np.abs(h[i, d]) ** 2, 1e-9))
        snr = power / max(noise, 1e-12)
        ordinary = self._base
        return ReceivedFrame(
            sync=sync,
            layout=layout,
            symbols=np.concatenate(eq),
            noise_var=np.concatenate(nv),
            snr_carrier_db=10 * np.log10(snr),
            snr_3k_db=10 * np.log10(snr * self.p.occupied_bandwidth_hz / 3000.0),
            channel=h,
            cfo_hz=cfo,
            mode=mode_idx,
            rv=rv,
            chip_runner_up=ordinary + named.runner_up,
            mode_confidence=named.confidence,
            follows=named.follows,
        )
