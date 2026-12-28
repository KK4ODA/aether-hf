# SPDX-License-Identifier: MIT OR Apache-2.0
"""Study 2's candidate grids, put into the model's own transmitter and dense receiver.

Research only. `install(arm)` must run in a fresh process before any Modem is made: it replaces
the 2 300 Hz air's dense layout and dense modes with the arm's, so that rungs 7-16's
modulations and code rates go out on the arm's grid, named by its one full pilot symbol's chips
as the dense rungs are on the air (ADR-0164). Rung r (7-16) of today's ladder maps to the
arm's twin at `twin(r)`.

Arms: d8 (every 8th carrier moved by 4, one full pilot symbol), d8x2 (and a plain full pilot
symbol at 16), d12 (every 12th moved by 4 each symbol, one full pilot symbol). `spend` is
"bytes" (the rung's code rate, more bytes a frame) or "rate" (the rung's LONG bytes, a lower
code rate).
"""

from __future__ import annotations

import dataclasses
import functools
from dataclasses import dataclass
from fractions import Fraction

import numpy as np

from aether_model.frame import modes as M
from aether_model.phy import dense as D
from aether_model.phy import preamble as P

RUNGS = tuple(range(7, 17))
"""Today's rungs 7-16: OFDM modes 1-10 on LONG."""


@dataclass(frozen=True)
class Grid(M.FrameLayout):
    """A dense-family layout with its own comb, step and plain full pilot symbols."""

    every: int = 8
    step: int = 4
    plain: tuple[int, ...] = ()
    """Data symbols that are full pilot symbols besides the first."""
    chipped: bool = False
    """The full pilot symbols of `plain` carry the mode's chips too, so the mode is named from
    all of them (the sequences are as many symbols long)."""

    @property
    def pilot_symbol_indices(self) -> tuple[int, ...]:
        return (0, *self.plain) if self.chipped else (0,)

    @property
    def chip_symbols(self) -> tuple[int, ...]:
        return self.pilot_symbol_indices

    @property
    def comb(self) -> int:
        return self.every

    @property
    def period(self) -> int:
        return self.every // self.step

    def pilot_carriers(self, symbol: int) -> tuple[int, ...]:
        n = self.waveform.n_carriers
        if symbol in self.plain:
            return tuple(range(n))
        first = (self.step * symbol) % self.every
        return tuple(sorted({0, n - 1, *range(first, n, self.every)}))


GRIDS = {
    "d8": Grid("d8", data_symbols=32, dense=True, every=8, step=4),
    "d8x2": Grid("d8x2", data_symbols=32, dense=True, every=8, step=4, plain=(16,)),
    "d8x2c": Grid(
        "d8x2c", data_symbols=32, dense=True, every=8, step=4, plain=(16,), chipped=True
    ),
    "d12x2c": Grid(
        "d12x2c", data_symbols=32, dense=True, every=12, step=4, plain=(16,), chipped=True
    ),
    "d12": Grid("d12", data_symbols=32, dense=True, every=12, step=4),
}


def _modes(grid: Grid, spend: str) -> tuple[M.Mode, ...]:
    out = []
    for j, r in enumerate(RUNGS):
        base = M.WIDE.ladder[r].mode
        assert base is not None
        rate = base.code_rate
        if spend == "rate":
            want = base.info_bits(M.LONG)
            probe = M.Mode(0, base.modulation, rate)
            rate = Fraction(want, probe.block_bits(grid))
        out.append(M.Mode(len(M.MODES) + j, base.modulation, rate))
    return tuple(out)


def twin(rung: int) -> int:
    """The arm's rung that carries today's rung `rung`."""
    return M.WIDE.common_rungs + RUNGS.index(rung)


class GridReceiver(D.DenseReceiver):
    """The dense receiver with the pilot period and plain pilot symbols of the arm's grid.

    It names a frame dense by the first pilot symbol alone, as ADR-0164's does, with another
    rule: the frame is dense when the best dense sequence there correlates more than the best
    ordinary one does (each ordinary sequence's first symbol of chips). ADR-0164's share gate
    (0.75 of the carriers' magnitude) is passed by a dense frame only at about 14 dB; at 0 dB on
    MPG it named none of rung 7's twins, though their best sequence was the right one in 15 of
    16. An ordinary frame named dense by this rule is a loss, counted with `--long`.
    """

    _rest: list = []
    """The other chip symbols of the frame being named, set by `install`'s wrapper."""

    def _all_chips(self, first):
        return np.concatenate([self._chips(first), *[self._chips(r) for r in self._rest]])

    def _read(self, first, index):  # type: ignore[override]
        z = self._all_chips(first)
        found = np.array([np.vdot(s, z) for s in self.pre.dense_sequences])
        size = np.abs(found)
        order = np.argsort(size)[::-1]
        chosen = int(order[0]) if index is None else index
        share = float(size[chosen] / max(float(np.sum(np.abs(z))), 1e-30))
        confidence = float(size[order[0]] / max(float(size[order[1]]), 1e-30))
        # the countdown is read from the first symbol's chips, as ADR-0164's receiver does
        n0 = len(self.data_c)
        follows = D.follows_of(complex(np.vdot(self.pre.dense_sequences[chosen][:n0], z[:n0])))
        return D.Named(chosen, int(order[1]), confidence, follows), share

    def named(self, first):  # type: ignore[override]
        z = self._all_chips(first)
        n = len(z)
        ordinary = max(abs(np.vdot(_at_chip_symbols(s, self.air.dense, len(self.data_c)), z))
                       for s in self.pre.sequences)
        dense = max(abs(np.vdot(s, z)) for s in self.pre.dense_sequences)
        if dense <= ordinary:
            return None
        return self._read(first, None)[0]

    def receive(self, samples, sync, named):  # type: ignore[override]
        layout = self.air.dense
        period = layout.period
        n = layout.data_symbols
        per = self.p.symbol_samples
        t = np.arange(len(samples)) / self.p.fs_baseband
        mode_idx, rv = self.pre.chip_hypothesis(
            self.pre.chip_index(self.pre.n_modes, 0) + named.index
        )

        def demod(cfo: float):
            seg = samples * np.exp(-2j * np.pi * cfo * t)
            return np.stack(
                [self.dem.carriers(seg, (layout.preamble_symbols + i) * per) for i in range(n)]
            )

        known = np.tile(self.seq, (n, 1))
        held = np.zeros((n, len(self.carriers)), dtype=bool)
        for no, sym in enumerate(layout.chip_symbols):
            known[sym, self.data_c] = self.pre.mode_chips(
                mode_idx, no, rv, layout, named.follows
            )
        for sym in layout.plain:
            held[sym] = True
        held[0] = True
        for i in range(1, n):
            held[i, list(layout.pilot_carriers(i))] = True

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

        fourth = 0.0
        count = 0
        own = np.full((n, len(self.grid)), np.nan)
        regular = {}
        for g, k in enumerate(self.grid):
            at = np.flatnonzero(held[:, k])
            if 0 < g < len(self.grid) - 1:
                at = at[at % period == at[-1] % period]
            regular[g] = at
            v = flat[at, k]
            d4 = v[:-4] - 4.0 * v[1:-3] + 6.0 * v[2:-2] - 4.0 * v[3:-1] + v[4:]
            fourth += float(np.sum(np.abs(d4) ** 2))
            count += len(d4)
            own[at[1:-1], g] = np.abs(v[1:-1] - (v[:-2] + v[2:]) / 2.0) ** 2
        noise = fourth / count / 70.0
        power = max(float(np.mean(np.abs(flat[held]) ** 2)) - noise, 1e-12)
        ratio = max(noise / power, D.RIDGE)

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

        rows = grid[D.LIKELIHOOD_STRIDE // 2 :: D.LIKELIHOOD_STRIDE] / np.sqrt(power)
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
        scatter = 2.0 / float(np.min(np.sum(seen, axis=0)))
        level = D.shaped_levels(level, scatter, float(np.mean(level)))
        shape = np.exp(np.interp(self.carriers, self.grid, level)) / float(np.mean(np.exp(level)))

        eq, nv = [], []
        for i in range(1, n):
            d = list(layout.data_carriers(i))
            if not d:
                continue
            eq.append(raw[i, d] / h[i, d])
            nv.append((sigma[i] * shape[d] + error) / np.maximum(np.abs(h[i, d]) ** 2, 1e-9))
        snr = power / max(noise, 1e-12)
        ordinary = self.pre.chip_index(self.pre.n_modes, 0)
        return D.ReceivedFrame(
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


def install(arm: str, spend: str = "bytes") -> None:
    grid = GRIDS[arm]
    dense_modes = _modes(grid, spend)
    air = dataclasses.replace(M.WIDE, dense=grid, dense_modes=dense_modes)
    M.AIR_INTERFACES[M.WIDE.params.bandwidth] = air
    P.MODE_INDICES = len(M.MODES) + len(dense_modes)
    P.preamble.cache_clear()
    from aether_model.phy import rx as R

    R.DenseReceiver = GridReceiver  # the FrameReceiver builds it by this name
    if grid.chipped:
        _long_sequences(grid)
        _stash_rest(R, grid)


def _at_chip_symbols(seq, grid: Grid, n_data: int):  # noqa: ANN001, ANN202
    """An ordinary frame's chips on the data symbols that carry the grid's chips: LONG's full
    pilot symbols are every eighth, its sequence a symbol of chips each."""
    period = M.LONG.waveform.pilot_symbol_period
    parts = [seq[(k // period) * n_data : (k // period + 1) * n_data] for k in grid.chip_symbols]
    return np.concatenate(parts)


def _long_sequences(grid: Grid) -> None:
    """Dense chip sequences as long as the grid's chip symbols, chosen as ADR-0164's are."""

    def dense_sequences(self):  # noqa: ANN001, ANN202
        k = len(grid.chip_symbols)
        n = self.n_data * k
        count = P.N_RV * len(self.air.dense_modes)
        rng = np.random.default_rng(P.DENSE_CHIP_SEED)
        bound = P.DENSE_CORRELATION_BOUND * n
        avoid = [_at_chip_symbols(s, grid, self.n_data) for s in self.sequences]
        chosen: list = []
        for _ in range(4000 * count):
            if len(chosen) == count:
                break
            cand = (1.0 - 2.0 * rng.integers(0, 2, n)).astype(np.complex128)
            if all(abs(np.vdot(cand, c)) <= bound for c in (*avoid, *chosen)):
                chosen.append(cand)
        if len(chosen) != count:
            raise RuntimeError("could not find enough dense chip sequences")
        return tuple(chosen)

    P.Preamble.dense_sequences = functools.cached_property(dense_sequences)
    P.Preamble.dense_sequences.__set_name__(P.Preamble, "dense_sequences")


def _stash_rest(R, grid: Grid) -> None:  # noqa: ANN001
    """Before the frame receiver names a frame from its first pilot symbol, demodulate the
    grid's other chip symbols at the detector's offset and hand them to the dense receiver."""
    original = R.FrameReceiver.receive

    def receive(self, x, sync, hypothesis=None):  # noqa: ANN001, ANN202
        start, _ = self.frame_span(sync)
        per = self.p.symbol_samples
        pre = grid.preamble_symbols
        rest = []
        for sym in grid.chip_symbols[1:]:
            at = start + (pre + sym) * per
            seg = np.asarray(x[at : at + 2 * per], dtype=np.complex128)
            t = (np.arange(len(seg)) + (pre + sym) * per) / self.p.fs_baseband
            seg = seg * np.exp(-2j * np.pi * sync.cfo_hz * t)
            rest.append(self.dem.carriers(seg, 0) if len(seg) >= per else np.zeros(57, complex))
        self.dense._rest = rest
        return original(self, x, sync, hypothesis)

    R.FrameReceiver.receive = receive
