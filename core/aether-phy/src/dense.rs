//! The receiver of the dense data frame (ADR-0164).
//!
//! The dense layout carries the ordinary data frame's preamble and length, one full pilot
//! symbol (its first) and a pilot every eighth carrier on the others, moved by four from one
//! symbol to the next. The ordinary receiver's estimate, a three-symbol average and a straight
//! line between pilots, is not enough for it: 256-QAM needs the channel to about −30 dB, and an
//! echo 2 ms late turns a third of a circle between two pilots of the grid. So the channel is
//! estimated as a stationary random process, in time and then across frequency (the separable
//! Wiener filter):
//!
//! 1. the first pilot symbol names the mode, its redundancy version and the frames to follow
//!    ([`DenseReceiver::named`]); a frame it does not name is an ordinary one;
//! 2. on each of the fifteen carriers of the grid, the pilots of the whole frame give the
//!    channel at every symbol, taken to change as a Gaussian Doppler spectrum [`DOPPLER_HZ`]
//!    wide does;
//! 3. the longest delay is the one of [`DELAYS_S`] those values are likeliest under, and with it
//!    the fifteen carriers give all fifty-seven.
//!
//! Everything is worked with the channel's mean phase slope across frequency taken out, so the
//! delay spread is counted from its centre.

use crate::{
    Complex,
    modes::FrameLayout,
    noise::{interp, shaped_levels},
    ofdm::{DemodError, OfdmDemodulator},
    preamble::{Preamble, follows_of, follows_turn},
    rx::{FrameSync, ReceivedFrame, c},
    waveform::WaveformParams,
};

/// A frame is dense when its first pilot symbol matches one of the dense chip sequences in at
/// least this share of what the 42 carriers carry. An ordinary frame's chips reach 0.45 of it
/// by construction, noise about 0.4, and a dense frame at the SNR its slowest mode needs over
/// 0.95.
pub const NAMED_SHARE: f64 = 0.75;
/// The Doppler spread (F.1487's 2 sigma) the estimate is made for: ITU Poor's.
pub const DOPPLER_HZ: f64 = 1.0;
/// The delay windows tried: the longest is what the cyclic prefix covers. On AWGN the shortest
/// decodes 1.5 dB further down than the longest does; on ITU Poor (2 ms) it decodes nothing.
pub const DELAYS_S: [f64; 4] = [0.0008, 0.0016, 0.003, 0.005];
/// Every how many symbols the delay window's likelihood is read: 0.12 s, so that a fade turns
/// between them and the eight readings differ.
const LIKELIHOOD_STRIDE: usize = 4;
/// Least noise-to-signal ratio the filters are made for.
const RIDGE: f64 = 1e-5;

/// What a dense frame's first pilot symbol says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Named {
    /// Which dense chip sequence it matched.
    pub index: usize,
    /// The second best.
    pub runner_up: usize,
    /// The best match over the second best.
    pub confidence: f64,
    /// How many frames of the burst follow.
    pub follows: u8,
}

/// A real symmetric positive definite matrix's lower Cholesky factor, row by row.
struct Cholesky {
    rows: Vec<Vec<f64>>,
}

impl Cholesky {
    /// Factor the `n` by `n` matrix `at(i, j)`, whose diagonal gets `ridge` more: the ridge
    /// keeps it positive definite, so no pivot is ever checked for more than rounding.
    fn new(n: usize, ridge: f64, at: impl Fn(usize, usize) -> f64) -> Self {
        let mut rows: Vec<Vec<f64>> = Vec::with_capacity(n);
        for i in 0..n {
            let mut row = Vec::with_capacity(i + 1);
            for j in 0..=i {
                let above: &[f64] = rows.get(j).map_or(&row, Vec::as_slice);
                let dot: f64 = row[..j].iter().zip(above).map(|(a, b)| a * b).sum();
                let left = at(i, j) + if i == j { ridge } else { 0.0 } - dot;
                let value = if i == j {
                    left.max(1e-300).sqrt()
                } else {
                    left / above[j]
                };
                row.push(value);
            }
            rows.push(row);
        }
        Self { rows }
    }

    /// `L⁻¹ b`.
    fn whiten(&self, b: &mut [f64]) {
        for (i, row) in self.rows.iter().enumerate() {
            let dot: f64 = row[..i].iter().zip(&*b).map(|(a, x)| a * x).sum();
            b[i] = (b[i] - dot) / row[i];
        }
    }

    /// The solution of `A x = b`, in place.
    fn solve(&self, b: &mut [f64]) {
        self.whiten(b);
        for i in (0..self.rows.len()).rev() {
            b[i] /= self.rows[i][i];
            let x = b[i];
            for (value, factor) in b[..i].iter_mut().zip(&self.rows[i]) {
                *value -= factor * x;
            }
        }
    }

    /// The logarithm of the matrix's determinant, halved.
    fn half_log_det(&self) -> f64 {
        self.rows.iter().map(|row| row[row.len() - 1].ln()).sum()
    }
}

/// `sin(πx)/(πx)`.
fn sinc(x: f64) -> f64 {
    let y = core::f64::consts::PI * x;
    if y.abs() < 1e-20 { 1.0 } else { y.sin() / y }
}

/// Reads the frames of an air's dense layout. The demodulator and the preamble are the frame
/// receiver's own.
#[derive(Debug, Clone)]
pub struct DenseReceiver {
    params: WaveformParams,
    layout: FrameLayout,
    /// The grid: every carrier that is a pilot in one of two symbols, in carrier order.
    grid: Vec<usize>,
    /// Where the first pilot symbol's chips sit.
    chips_at: Vec<usize>,
    pilots: Vec<Complex>,
}

impl DenseReceiver {
    /// For the dense layout of an air with this numerology.
    #[must_use]
    pub fn new(params: WaveformParams, layout: FrameLayout, demodulator: &OfdmDemodulator) -> Self {
        let map = demodulator.map();
        Self {
            params,
            layout,
            grid: map.pilot_carriers().to_vec(),
            chips_at: map.data_carriers().to_vec(),
            pilots: map.pilot_sequence().to_vec(),
        }
    }

    // ── the first pilot symbol ────────────────────────────────────────

    /// The first pilot symbol's chip carriers against the channel its known pilots show.
    pub(crate) fn chips(&self, first: &[Complex]) -> Vec<Complex> {
        let own: Vec<Complex> = self
            .grid
            .iter()
            .map(|&k| c::div(first[k], self.pilots[k]))
            .collect();
        let turn = own.windows(2).fold((0.0, 0.0), |sum, pair| {
            c::add(sum, c::mul(pair[1], c::conj(pair[0])))
        });
        let slope = turn.1.atan2(turn.0) / (self.grid[1] - self.grid[0]) as f64;
        let turned = |k: usize| c::from_angle(slope * k as f64);
        let xs: Vec<f64> = self.grid.iter().map(|&k| k as f64).collect();
        let (re, im): (Vec<f64>, Vec<f64>) = own
            .iter()
            .zip(&self.grid)
            .map(|(&v, &k)| c::mul(v, c::conj(turned(k))))
            .unzip();
        self.chips_at
            .iter()
            .map(|&k| {
                let flat = (interp(k as f64, &xs, &re), interp(k as f64, &xs, &im));
                c::mul(first[k], c::conj(c::mul(turned(k), flat)))
            })
            .collect()
    }

    /// What the symbol says, with the chip sequence given or found, and the share of the
    /// carriers' amplitude that matches it.
    fn read(&self, preamble: &Preamble, first: &[Complex], index: Option<usize>) -> (Named, f64) {
        let z = self.chips(first);
        let found: Vec<Complex> = (0..preamble.n_dense_sequences())
            .map(|i| {
                preamble
                    .dense_sequence(i)
                    .iter()
                    .zip(&z)
                    .fold((0.0, 0.0), |sum, (&chip, &v)| {
                        c::add(sum, c::scale(v, chip))
                    })
            })
            .collect();
        let size: Vec<f64> = found.iter().map(|&v| c::norm_sq(v).sqrt()).collect();
        let mut order: Vec<usize> = (0..size.len()).collect();
        order.sort_by(|&a, &b| size[b].total_cmp(&size[a]));
        let chosen = index.unwrap_or(order[0]);
        let all: f64 = z.iter().map(|&v| c::norm_sq(v).sqrt()).sum();
        let named = Named {
            index: chosen,
            runner_up: order[1],
            confidence: size[order[0]] / size[order[1]].max(1e-30),
            follows: follows_of(found[chosen]),
        };
        (named, size[chosen] / all.max(1e-30))
    }

    /// The mode, redundancy version and countdown the frame's first pilot symbol names, or
    /// `None` for a frame that is not dense.
    #[must_use]
    pub fn named(&self, preamble: &Preamble, first: &[Complex]) -> Option<Named> {
        let (named, share) = self.read(preamble, first, None);
        (share >= NAMED_SHARE).then_some(named)
    }

    /// The same with the chip sequence given: the runner-up's try.
    #[must_use]
    pub fn hypothesis(&self, preamble: &Preamble, first: &[Complex], index: usize) -> Named {
        self.read(preamble, first, Some(index)).0
    }

    // ── the channel ───────────────────────────────────────────────────

    /// The channel's correlation between two symbols this many apart.
    fn in_time(&self, a: usize, b: usize) -> f64 {
        let phase = core::f64::consts::PI * DOPPLER_HZ / 2.0
            * a.abs_diff(b) as f64
            * self.params.symbol_period_s();
        (-2.0 * phase * phase).exp()
    }

    /// And between two carriers this many apart, every delay of the window as likely.
    fn across(&self, a: usize, b: usize, delay_s: f64) -> f64 {
        sinc(a.abs_diff(b) as f64 * delay_s * self.params.subcarrier_spacing_hz())
    }

    /// The delay window `rows` (the grid's channel, unit power) is likeliest under.
    fn delay_window(&self, rows: &[Vec<Complex>], noise: f64) -> f64 {
        let mut best = f64::INFINITY;
        let mut chosen = DELAYS_S[DELAYS_S.len() - 1];
        for delay in DELAYS_S {
            let low = Cholesky::new(self.grid.len(), noise, |i, j| {
                self.across(self.grid[i], self.grid[j], delay)
            });
            let mut cost = 2.0 * rows.len() as f64 * low.half_log_det();
            for row in rows {
                let (mut re, mut im): (Vec<f64>, Vec<f64>) = row.iter().copied().unzip();
                low.whiten(&mut re);
                low.whiten(&mut im);
                cost += re.iter().chain(&im).map(|v| v * v).sum::<f64>();
            }
            if cost < best {
                best = cost;
                chosen = delay;
            }
        }
        chosen
    }

    /// Equalise a dense frame whose samples start at `segment[0]`; `demodulate` turns them
    /// into every symbol's carriers, preamble first, with a carrier offset taken out.
    ///
    /// # Errors
    /// What `demodulate` gives when the frame runs past the samples.
    #[allow(clippy::too_many_lines)] // the estimate, step by step as the model has it
    pub(crate) fn receive(
        &self,
        preamble: &Preamble,
        sync: &FrameSync,
        named: Named,
        demodulate: &dyn Fn(f64) -> Result<Vec<Vec<Complex>>, DemodError>,
    ) -> Result<ReceivedFrame, DemodError> {
        let n = self.layout.data_symbols;
        let pre = self.layout.preamble_symbols;
        let n_carriers = self.pilots.len();
        // the grid twins have sequences of their own, after the dense ones (ADR-0170)
        let ordinary = if self.layout.plain.is_some() {
            preamble.grid_sequence_base()
        } else {
            preamble.n_sequences()
        };
        let (mode, rv) = preamble.chip_hypothesis(ordinary + named.index);
        let period = self.layout.period();

        let mut known = vec![self.pilots.clone(); n];
        let turn = follows_turn(named.follows);
        for (&k, chip) in self.chips_at.iter().zip(preamble.mode_chips(mode, 0, rv)) {
            known[0][k] = c::scale(turn, chip);
        }
        if let Some(plain) = self.layout.plain {
            let part = 1;
            debug_assert_eq!(self.layout.pilot_symbol_indices(), vec![0, plain]);
            for (&k, chip) in self
                .chips_at
                .iter()
                .zip(preamble.mode_chips(mode, part, rv))
            {
                known[plain][k] = c::scale(turn, chip);
            }
        }
        let held: Vec<Vec<bool>> = (0..n)
            .map(|i| {
                let mut row = vec![i == 0 || self.layout.plain == Some(i); n_carriers];
                for k in self.layout.pilot_carriers(i) {
                    row[k] = true;
                }
                row
            })
            .collect();
        let least_squares = |raw: &[Vec<Complex>]| -> Vec<Vec<Complex>> {
            raw[pre..]
                .iter()
                .zip(&known)
                .map(|(row, reference)| {
                    row.iter()
                        .zip(reference)
                        .map(|(&v, &k)| c::div(v, k))
                        .collect()
                })
                .collect()
        };

        // the offset left over, from the pilots two symbols apart: the same carriers again
        let rough = least_squares(&demodulate(sync.cfo_hz)?);
        let mut turned = (0.0, 0.0);
        for i in period..n {
            for k in (0..n_carriers).filter(|&k| held[i][k] && held[i - period][k]) {
                turned = c::add(turned, c::mul(rough[i][k], c::conj(rough[i - period][k])));
            }
        }
        let residual = turned.1.atan2(turned.0)
            / (2.0 * core::f64::consts::PI * period as f64 * self.params.symbol_period_s());
        let cfo_hz = sync.cfo_hz + residual;
        let raw = demodulate(cfo_hz)?;
        let mut flat = least_squares(&raw);
        let slope = flat[0].windows(2).fold((0.0, 0.0), |sum, pair| {
            c::add(sum, c::mul(pair[1], c::conj(pair[0])))
        });
        let slope = slope.1.atan2(slope.0);
        let rot: Vec<Complex> = (0..n_carriers)
            .map(|k| c::from_angle(slope * k as f64))
            .collect();
        for row in &mut flat {
            for (value, &r) in row.iter_mut().zip(&rot) {
                *value = c::mul(*value, c::conj(r));
            }
        }

        // The noise, from each grid carrier's pilots: their fourth difference holds seventy
        // times the noise and nothing of a channel that moves slowly; the second difference,
        // with less reach, says which symbols and which carriers have more of it than the rest.
        let last = self.grid.len() - 1;
        let at: Vec<Vec<usize>> = self
            .grid
            .iter()
            .map(|&k| (0..n).filter(|&i| held[i][k]).collect())
            .collect();
        let mut fourth = 0.0;
        let mut count = 0usize;
        let mut own = vec![vec![None; self.grid.len()]; n];
        for (g, &k) in self.grid.iter().enumerate() {
            let parity = at[g][at[g].len() - 1] % period;
            let even: Vec<usize> = at[g]
                .iter()
                .copied()
                .filter(|i| g == 0 || g == last || i % period == parity)
                .collect();
            let v: Vec<Complex> = even.iter().map(|&i| flat[i][k]).collect();
            for w in v.windows(5) {
                let ends = c::add(w[0], w[4]);
                let inner = c::scale(c::add(w[1], w[3]), -4.0);
                fourth += c::norm_sq(c::add(c::add(ends, inner), c::scale(w[2], 6.0)));
                count += 1;
            }
            for (w, &i) in v.windows(3).zip(&even[1..]) {
                let middle = c::scale(c::add(w[0], w[2]), 0.5);
                own[i][g] = Some(c::norm_sq(c::sub(w[1], middle)));
            }
        }
        let noise = fourth / count as f64 / 70.0;
        let pilots: Vec<f64> = flat
            .iter()
            .zip(&held)
            .flat_map(|(row, on)| row.iter().zip(on))
            .filter(|&(_, &on)| on)
            .map(|(&v, _)| c::norm_sq(v))
            .collect();
        let power = (pilots.iter().sum::<f64>() / pilots.len() as f64 - noise).max(1e-12);
        let ratio = (noise / power).max(RIDGE);

        // in time, on each carrier of the grid
        let mut grid = vec![vec![(0.0, 0.0); self.grid.len()]; n];
        let mut left = 0.0;
        for (g, &k) in self.grid.iter().enumerate() {
            let at = &at[g];
            let among = Cholesky::new(at.len(), ratio, |i, j| self.in_time(at[i], at[j]));
            for (symbol, row) in grid.iter_mut().enumerate() {
                let mut weights: Vec<f64> = at.iter().map(|&i| self.in_time(i, symbol)).collect();
                among.solve(&mut weights);
                row[g] = at.iter().zip(&weights).fold((0.0, 0.0), |sum, (&i, &w)| {
                    c::add(sum, c::scale(flat[i][k], w))
                });
                left += weights.iter().map(|w| w * w).sum::<f64>();
            }
        }
        left *= ratio / (n * self.grid.len()) as f64;

        // and across frequency
        let unit = 1.0 / power.sqrt();
        let rows: Vec<Vec<Complex>> = grid
            .iter()
            .skip(LIKELIHOOD_STRIDE / 2)
            .step_by(LIKELIHOOD_STRIDE)
            .map(|row| row.iter().map(|&v| c::scale(v, unit)).collect())
            .collect();
        let delay = self.delay_window(&rows, left);
        let among = Cholesky::new(self.grid.len(), left, |i, j| {
            self.across(self.grid[i], self.grid[j], delay)
        });
        let weights: Vec<Vec<f64>> = (0..n_carriers)
            .map(|carrier| {
                let mut w: Vec<f64> = self
                    .grid
                    .iter()
                    .map(|&k| self.across(k, carrier, delay))
                    .collect();
                among.solve(&mut w);
                w
            })
            .collect();
        let error =
            left * power * weights.iter().flatten().map(|w| w * w).sum::<f64>() / n_carriers as f64;
        let channel = |symbol: usize, carrier: usize| {
            let flat = grid[symbol]
                .iter()
                .zip(&weights[carrier])
                .fold((0.0, 0.0), |sum, (&v, &w)| c::add(sum, c::scale(v, w)));
            c::mul(flat, rot[carrier])
        };

        let mean = |values: &mut dyn Iterator<Item = f64>| {
            let (sum, count) = values.fold((0.0, 0usize), |(s, n), v| (s + v, n + 1));
            (count > 0).then_some(sum / count as f64)
        };
        let typical = mean(&mut own.iter().flatten().filter_map(|&v| v)).unwrap_or(1.0);
        let sigma: Vec<f64> = own
            .iter()
            .map(|row| {
                let share = mean(&mut row.iter().filter_map(|&v| v)).map_or(1.0, |v| v / typical);
                noise * (0.5 + 0.5 * share).max(0.25)
            })
            .collect();
        let seen = |g: usize| own.iter().filter_map(move |row| row[g]);
        let level: Vec<f64> = (0..self.grid.len())
            .map(|g| mean(&mut seen(g)).unwrap_or(0.0).max(1e-30).ln())
            .collect();
        // a carrier's second differences over n pilots scatter by about 2/n in nepers squared
        let fewest = (0..self.grid.len())
            .map(|g| seen(g).count())
            .min()
            .unwrap_or(1);
        let average = level.iter().sum::<f64>() / level.len() as f64;
        let level = shaped_levels(&level, 2.0 / fewest as f64, average);
        let scale = level.iter().map(|v| v.exp()).sum::<f64>() / level.len() as f64;
        let xs: Vec<f64> = self.grid.iter().map(|&k| k as f64).collect();
        let shape: Vec<f64> = (0..n_carriers)
            .map(|k| interp(k as f64, &xs, &level).exp() / scale)
            .collect();

        let mut symbols = Vec::with_capacity(self.layout.qam_symbols());
        let mut noise_var = Vec::with_capacity(self.layout.qam_symbols());
        for i in 1..n {
            for k in (0..n_carriers).filter(|&k| !held[i][k]) {
                let h = channel(i, k);
                symbols.push(c::div(raw[pre + i][k], h));
                noise_var.push((sigma[i] * shape[k] + error) / c::norm_sq(h).max(1e-9));
            }
        }
        let snr = power / noise.max(1e-12);
        Ok(ReceivedFrame {
            sync: *sync,
            symbols,
            noise_var,
            snr_carrier_db: 10.0 * snr.log10(),
            snr_3k_db: 10.0 * (snr * self.params.occupied_bandwidth_hz() / 3000.0).log10(),
            cfo_hz,
            mode,
            rv,
            chip_runner_up: ordinary + named.runner_up,
            mode_confidence: named.confidence,
            follows: named.follows,
            motion_weight: None,
            doppler_hz: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_factor_solves_and_measures_the_matrix() {
        let a = [[4.0, 2.0, 0.6], [2.0, 5.0, 1.0], [0.6, 1.0, 3.0]];
        let low = Cholesky::new(3, 0.0, |i, j| a[i][j]);
        let mut x = vec![1.0, -2.0, 0.5];
        low.solve(&mut x);
        for (row, want) in a.iter().zip([1.0, -2.0, 0.5]) {
            let got: f64 = row.iter().zip(&x).map(|(p, q)| p * q).sum();
            assert!((got - want).abs() < 1e-12, "{got} {want}");
        }
        let det: f64 = 4.0 * (15.0 - 1.0) - 2.0 * (6.0 - 0.6) + 0.6 * (2.0 - 3.0);
        assert!((low.half_log_det() - det.ln() / 2.0).abs() < 1e-12);
    }
}
