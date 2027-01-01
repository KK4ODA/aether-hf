//! Frame receiver: carrier-offset correction, channel estimation, equalisation, LLR weights.
//!
//! Given where a frame starts and roughly what its carrier offset is, the receiver
//!
//! 1. removes the offset from the whole frame, then measures the residual from the
//!    pilot-to-pilot phase progression across symbols — the channel cancels between
//!    consecutive symbols, so what is left is the offset — and corrects again. 64-QAM needs
//!    the residual well below 0.1 Hz, which the preamble estimate alone does not deliver;
//! 2. takes the transform of every symbol;
//! 3. for DATA frames reads the mode and redundancy version from the chips on the full pilot
//!    symbols, correlating against every (RV, mode) sequence and reporting the margin over
//!    the runner-up so a caller can retry if the CRC fails;
//! 4. estimates the channel on every symbol — full estimates on the pilot symbols once their
//!    chips are known, comb estimates smoothed over neighbouring symbols and interpolated
//!    across carriers elsewhere, the neighbours weighed less when the channel moves within
//!    the frame (ADR-0082);
//! 5. equalises the data carriers and returns the symbols with a **per-symbol** noise
//!    variance.
//!
//! That last point matters more on HF than the interpolation does. Impulsive noise is
//! concentrated in time: one hot sample damages every carrier of the symbol it lands in and
//! none of the others. A single frame-wide variance would average that damage over the clean
//! symbols, which both overstates the noise on those and — far worse — understates it on the
//! damaged one, so the decoder confidently believes exactly the values it should be throwing
//! away. Per symbol, a hit symbol's LLRs shrink on their own and it becomes an erasure.

use crate::{
    constellation::{Complex, Constellation},
    dense::DenseReceiver,
    modes::{AirInterface, FrameLayout, LONG, SHORT, air_interface},
    noise::{interp, shaped_levels},
    ofdm::{DemodError, OfdmDemodulator},
    preamble::{FrameType, Preamble, follows_of, follows_turn},
    waveform::{Modulation, WIDE_2300, WaveformParams},
};

/// Complex helpers, kept local so the crate has no numeric dependency of its own.
pub(crate) mod c {
    use super::Complex;

    pub fn add(a: Complex, b: Complex) -> Complex {
        (a.0 + b.0, a.1 + b.1)
    }
    pub fn sub(a: Complex, b: Complex) -> Complex {
        (a.0 - b.0, a.1 - b.1)
    }
    pub fn mul(a: Complex, b: Complex) -> Complex {
        (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
    }
    pub fn conj(a: Complex) -> Complex {
        (a.0, -a.1)
    }
    pub fn scale(a: Complex, k: f64) -> Complex {
        (a.0 * k, a.1 * k)
    }
    pub fn div(a: Complex, b: Complex) -> Complex {
        let d = b.0 * b.0 + b.1 * b.1;
        if d == 0.0 {
            return (0.0, 0.0);
        }
        ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
    }
    pub fn norm_sq(a: Complex) -> f64 {
        a.0 * a.0 + a.1 * a.1
    }
    pub fn from_angle(theta: f64) -> Complex {
        (theta.cos(), theta.sin())
    }
}

/// Which layout a frame type uses on the wide waveform. A receiver asks its own air
/// interface ([`AirInterface::layout_for`]); this is for the wide-only callers.
#[must_use]
pub fn layout_for(frame_type: FrameType) -> FrameLayout {
    match frame_type {
        FrameType::Data => LONG,
        FrameType::Control => SHORT,
    }
}

/// Where a frame is and what the preamble estimated about it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameSync {
    /// Sample index the frame starts at.
    pub start: usize,
    /// Carrier offset the preamble estimated, in hertz.
    pub cfo_hz: f64,
    /// Which container it is.
    pub frame_type: FrameType,
    /// The normalised matched-filter peak that declared this preamble (1.0 is a perfect
    /// match). The model's `FrameSync` has carried this since the detector was written; the
    /// port left it on `Acquisition`, where the streaming receiver dropped it.
    ///
    /// Compare it against the threshold that accepted it —
    /// [`AirInterface::acquisition_threshold`](crate::modes::AirInterface::acquisition_threshold)
    /// — for [`detect_confidence`](Self::detect_confidence), which is the only number that
    /// separates a real acquisition from noise on a **control** frame:
    /// [`mode_confidence`](ReceivedFrame::mode_confidence) is read from the pilot chips,
    /// which only a DATA frame carries, so a control frame always reports 1.0 there.
    pub timing_peak: f64,
    /// The winning frame type's bank peak over the other type's — how sure the DATA/CONTROL
    /// decision is. The model calls this `header_confidence`.
    pub type_confidence: f64,
}

impl FrameSync {
    /// How far above the threshold that accepted it acquisition saw this frame.
    ///
    /// 1.0 is exactly at the threshold — no evidence beyond the bare minimum — and it rises
    /// with the strength of the match, so it reads like
    /// [`mode_confidence`](ReceivedFrame::mode_confidence) and can be compared the same way.
    /// Unlike that one it is defined for every frame type, which is the point of it.
    #[must_use]
    pub fn detect_confidence(&self, air: &crate::modes::AirInterface) -> f64 {
        self.timing_peak / air.acquisition_threshold.max(1e-12)
    }
}

/// One demodulated frame.
#[derive(Debug, Clone)]
pub struct ReceivedFrame {
    /// Where it was and what it announced.
    pub sync: FrameSync,
    /// Equalised constellation symbols, time-major.
    pub symbols: Vec<Complex>,
    /// Effective complex noise variance per equalised symbol, for LLR weighting.
    pub noise_var: Vec<f64>,
    /// Mean symbol energy over noise per carrier, estimated from the pilots.
    pub snr_carrier_db: f64,
    /// The same, referenced to a 3 kHz noise bandwidth — the project convention.
    pub snr_3k_db: f64,
    /// Total carrier offset removed: the preamble estimate plus the data-aided residual.
    pub cfo_hz: f64,
    /// Mode read from the pilot chips, or the control mode.
    pub mode: usize,
    /// Redundancy version read from the same chips.
    pub rv: u8,
    /// Second-best chip hypothesis, for a retry.
    pub chip_runner_up: usize,
    /// Best chip metric over the runner-up; below about 1.3 a caller may retry.
    pub mode_confidence: f64,
    /// How many more frames of its burst the frame says follow it, read from the phase of
    /// its mode chips (ADR-0041); 0 for a control frame.
    pub follows: u8,
    /// The weight each neighbouring symbol's pilots had in the channel estimate when the
    /// channel moved within the frame (ADR-0082) — under a third, and the less the faster it
    /// moved; `None` for a channel steady over the frame, estimated as always.
    pub motion_weight: Option<f64>,
    /// The Doppler pick (ADR-0170): on an ordinary LONG data frame of an air with grid twins,
    /// the spread among [`DOPPLERS_HZ`] whose time filter predicts each comb pilot best from
    /// the others, which the link reads to ask for the grid. `None` otherwise.
    pub doppler_hz: Option<f64>,
}

/// The Doppler spreads (2 sigma) the pick chooses among (ADR-0170).
pub const DOPPLERS_HZ: [f64; 5] = [1.0, 3.0, 6.0, 10.0, 20.0];

/// The inverse of a small symmetric positive-definite matrix, by Gauss-Jordan.
fn inverse(mut a: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    let n = a.len();
    let mut inv: Vec<Vec<f64>> = (0..n)
        .map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect())
        .collect();
    for col in 0..n {
        let pivot = (col..n)
            .max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))
            .unwrap_or(col);
        a.swap(col, pivot);
        inv.swap(col, pivot);
        let d = a[col][col];
        for j in 0..n {
            a[col][j] /= d;
            inv[col][j] /= d;
        }
        for row in 0..n {
            if row != col {
                let f = a[row][col];
                if f != 0.0 {
                    for j in 0..n {
                        a[row][j] -= f * a[col][j];
                        inv[row][j] -= f * inv[col][j];
                    }
                }
            }
        }
    }
    inv
}

/// Study 2c's Doppler pick, as the model's c4m arm reads it (`arms.py`, `_moving_in_time`):
/// `flat` is each data symbol's carriers over their known values, `comb` the carriers that hold
/// a pilot in every symbol, `full` the full pilot symbols.
fn doppler_pick(flat: &[Vec<Complex>], comb: &[usize], full: &[usize], period_s: f64) -> f64 {
    let n = flat.len();
    let n_carriers = flat[0].len();
    let mut fourth = 0.0;
    let mut count = 0usize;
    for &k in comb {
        for i in 0..n.saturating_sub(4) {
            let d = (0..5).fold((0.0, 0.0), |acc, j| {
                let w = [1.0, -4.0, 6.0, -4.0, 1.0][j];
                c::add(acc, c::scale(flat[i + j][k], w))
            });
            fourth += c::norm_sq(d);
            count += 1;
        }
    }
    let mut noise = fourth / count.max(1) as f64 / 70.0;
    let mut across = 0.0;
    let mut pairs = 0usize;
    for &s in full {
        for k in 0..n_carriers.saturating_sub(2) {
            let d = c::add(
                c::sub(flat[s][k + 2], c::scale(flat[s][k + 1], 2.0)),
                flat[s][k],
            );
            across += c::norm_sq(d);
            pairs += 1;
        }
    }
    if pairs > 0 {
        noise = noise.min(across / pairs as f64 / 6.0);
    }
    let mut energy = 0.0;
    let mut cells = 0usize;
    for (i, row) in flat.iter().enumerate() {
        for (k, &v) in row.iter().enumerate() {
            if full.contains(&i) || comb.contains(&k) {
                energy += c::norm_sq(v);
                cells += 1;
            }
        }
    }
    let power = (energy / cells.max(1) as f64 - noise).max(1e-12);
    let ratio = (noise / power).max(1e-5);
    let mut best: Option<(f64, f64)> = None;
    for doppler in DOPPLERS_HZ {
        let kernel: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                (0..n)
                    .map(|j| {
                        let phase = core::f64::consts::PI * doppler / 2.0
                            * (i as f64 - j as f64)
                            * period_s;
                        (-2.0 * phase * phase).exp() + if i == j { ratio } else { 0.0 }
                    })
                    .collect()
            })
            .collect();
        let inv = inverse(kernel);
        let mut err = 0.0;
        for &k in comb {
            for (i, inv_row) in inv.iter().enumerate() {
                let mut e = (0.0, 0.0);
                for (row, &w) in flat.iter().zip(inv_row) {
                    e = c::add(e, c::scale(row[k], w));
                }
                err += c::norm_sq(e) / (inv_row[i] * inv_row[i]);
            }
        }
        if best.is_none_or(|(b, _)| err < b) {
            best = Some((err, doppler));
        }
    }
    best.map_or(DOPPLERS_HZ[0], |(_, d)| d)
}

/// How much the channel must move for the receiver to follow it (ADR-0082): the comb pilots'
/// second difference in time, less what their noise puts there, at least this share of their
/// power. A Gaussian Doppler spectrum reaches it at about 4.5 Hz (2σ) on 31 ms symbols; ITU
/// Poor (1 Hz) puts 0.0005 there and a steady channel nothing, and a short control frame's
/// pilots carry about 0.02 of their own on any channel at high SNR.
pub const MOTION_SHARE: f64 = 0.1;

/// And the weight it asks for at most this — the motion at least four times the noise in the
/// pilots' second difference (ADR-0082). The noise is read from 20 (a 500 Hz control frame) to
/// 220 samples; at a few decibels on a steady channel the share alone fired on a third of the
/// frames, where the noise had read low, and each such frame's SNR read high by as much.
pub const MOTION_WEIGHT_MAX: f64 = 0.2;

/// `(weight, noise)` when the channel moves within the frame, `None` when it is steady
/// (ADR-0082).
///
/// Two second differences tell the channel's motion from the noise. Across frequency, on the
/// full pilot symbols — every carrier known, one instant — they hold the noise (with whatever
/// interferes between carriers and the transmitter's peak reduction) and, for the delay
/// spreads the prefix covers, little of the channel: `noise` is their mean power over six. In
/// time, on the comb pilots, they hold six times the noise plus the channel's own change; the
/// median over symbols, so an impulse in a few symbols is not taken for motion. The three-tap
/// time filter `[w, 1 − 2w, w]` leaves the least error at `w = 2·noise / D2` — a third on a
/// steady channel, which is the filter as it always was, and the less the more it moves; the
/// channel is followed when it moves by [`MOTION_SHARE`] of its power and `w` is at most
/// [`MOTION_WEIGHT_MAX`].
fn motion(
    comb: &[Vec<Complex>],
    raw: &[Vec<Complex>],
    known: &[Vec<Complex>],
    full: &[bool],
    pre: usize,
) -> Option<(f64, f64)> {
    let n_sym = comb.len();
    if n_sym < pre + 3 || !full.iter().any(|&f| f) {
        return None;
    }
    let second =
        |a: Complex, b: Complex, z: Complex| c::norm_sq(c::add(c::sub(a, c::scale(b, 2.0)), z));
    let per_symbol: Vec<f64> = (pre..n_sym - 2)
        .map(|s| {
            let row: f64 = (0..comb[s].len())
                .map(|k| second(comb[s][k], comb[s + 1][k], comb[s + 2][k]))
                .sum();
            row / comb[s].len() as f64
        })
        .collect();
    let moved = median(&per_symbol);
    let mut sum = 0.0;
    let mut count = 0usize;
    for (symbol, _) in full.iter().enumerate().filter(|&(_, &f)| f) {
        let direct: Vec<Complex> = raw[symbol]
            .iter()
            .zip(&known[symbol])
            .map(|(&r, &k)| c::div(r, k))
            .collect();
        for k in 0..direct.len().saturating_sub(2) {
            sum += second(direct[k], direct[k + 1], direct[k + 2]);
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    let noise = sum / count as f64 / 6.0;
    let cells = comb[pre..].iter().map(Vec::len).sum::<usize>();
    let power = comb[pre..]
        .iter()
        .flatten()
        .map(|&v| c::norm_sq(v))
        .sum::<f64>()
        / cells as f64;
    if moved - 6.0 * noise < MOTION_SHARE * power {
        return None;
    }
    let weight = 2.0 * noise / moved;
    (weight <= MOTION_WEIGHT_MAX).then_some((weight, noise))
}

/// The comb pilots smoothed in time by `[w, 1 − 2w, w]`, and `[1 − w, w]` at the frame's two
/// ends (ADR-0082).
fn follow(comb: &[Vec<Complex>], pre: usize, weight: f64) -> Vec<Vec<Complex>> {
    let n_sym = comb.len();
    let mut out = comb.to_vec();
    let edge = |a: &[Complex], b: &[Complex]| -> Vec<Complex> {
        a.iter()
            .zip(b)
            .map(|(&x, &y)| c::add(c::scale(x, 1.0 - weight), c::scale(y, weight)))
            .collect()
    };
    out[pre] = edge(&comb[pre], &comb[pre + 1]);
    out[n_sym - 1] = edge(&comb[n_sym - 1], &comb[n_sym - 2]);
    for s in pre + 1..n_sym - 1 {
        for k in 0..comb[s].len() {
            out[s][k] = c::add(
                c::add(
                    c::scale(comb[s - 1][k], weight),
                    c::scale(comb[s][k], 1.0 - 2.0 * weight),
                ),
                c::scale(comb[s + 1][k], weight),
            );
        }
    }
    out
}

/// A pilot carrier whose residual is over this many times the median pilot's carries an
/// interferer, and is left out of the reported SNR (ADR-0043).
const OUTLIER_PILOT: f64 = 4.0;

/// The median, as numpy takes it: the mean of the middle two of an even count.
fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        f64::midpoint(sorted[mid - 1], sorted[mid])
    } else {
        sorted[mid]
    }
}

/// Turns a located frame into symbols and LLR weights.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // four independent switches, the model's own, for benches
pub struct FrameReceiver {
    params: WaveformParams,
    air: AirInterface,
    demodulator: OfdmDemodulator,
    preamble: Preamble,
    /// Reads the frames on the dense layout (ADR-0164), where the air has one.
    dense: Option<DenseReceiver>,
    /// Reads the grid twins (ADR-0170).
    grid: Option<DenseReceiver>,
    /// Whether grid twins are named at all: a station's receiver looks for them only while its
    /// session has asked for the grid (the link's `expects_grid`), so a LONG frame is never
    /// taken for a twin in a session that sends none. On for tools and tests.
    pub grid_search: bool,
    /// How far each per-symbol noise estimate is pulled back toward the frame-wide one.
    /// Zero trusts fifteen pilots completely, one ignores them; a half flags a damaged symbol
    /// without letting pilot noise alone condemn a clean one.
    pub noise_shrinkage: f64,
    /// A symbol's variance is never allowed below this multiple of the frame value, so an
    /// unluckily quiet pilot set cannot make the decoder over-trust a symbol.
    pub noise_floor_fraction: f64,
    /// Weigh each data carrier by its own noise (ADR-0043). An interferer narrower than the
    /// signal — RTTY, a carrier, a PACTOR station — sits on a few carriers for the whole frame;
    /// the per-symbol estimate averages it over every carrier, and the decoder trusted exactly
    /// the bits it should have discarded.
    pub per_carrier_noise: bool,
    /// A carrier's slicing error must be this many times the median carrier's before its noise
    /// is raised: under it, the scatter of a clean carrier's estimate over 12–32 symbols.
    pub carrier_noise_threshold: f64,
    /// Follow a channel that moves within the frame (ADR-0082). The comb pilots are averaged
    /// over three symbols, a third each, which on a steady channel takes two thirds of their
    /// noise away and on ITU flutter (10 Hz) averages a channel that has turned over in three
    /// symbols: the estimate's own error was the frame's noise. Where the pilots' change from
    /// symbol to symbol stands clear of their noise, the neighbours' weight is the one that
    /// leaves the least error.
    pub track_motion: bool,
    /// Read the noise's shape across the carriers from the pilots (ADR-0104,
    /// [`crate::noise`]): each pilot carrier's residual power over the frame's data symbols,
    /// shaped by [`shaped_levels`], interpolated across the carriers in nepers and scaled to
    /// the per-symbol figure's mean. Off, one figure per symbol for every carrier, as the
    /// band's noise would be if nothing shaped it.
    pub noise_shape: bool,
    /// Take the channel's phase slope across frequency out before interpolating between the
    /// comb pilots, and put it back after (ADR-0131). The pilots are 160 Hz apart, and a
    /// channel centred a millisecond after the receiver's timing turns 58° between two of them:
    /// a straight line between two points of a rotating phasor cuts the corner, and on ITU Poor
    /// at 24 dB the data carriers lost 10–12 dB that the pilots did not. Each pilot carrier keeps
    /// its own value, so the residuals the noise is read from are the plain interpolation's, and
    /// the SNR is reported from the plain interpolation's power, as before.
    pub derotate: bool,
}

impl Default for FrameReceiver {
    fn default() -> Self {
        Self::new(WIDE_2300)
    }
}

impl FrameReceiver {
    /// Build it.
    #[must_use]
    pub fn new(params: WaveformParams) -> Self {
        let air = air_interface(params);
        let demodulator = OfdmDemodulator::new(params);
        Self {
            params,
            air,
            dense: air
                .dense
                .map(|layout| DenseReceiver::new(params, layout, &demodulator)),
            grid: (!air.grid_twins().is_empty())
                .then(|| DenseReceiver::new(params, air.grid_layout(), &demodulator)),
            demodulator,
            preamble: Preamble::new(params),
            noise_shrinkage: 0.5,
            noise_floor_fraction: 0.25,
            per_carrier_noise: true,
            carrier_noise_threshold: 2.0,
            track_motion: true,
            noise_shape: true,
            derotate: true,
            grid_search: true,
        }
    }

    /// The noise across all the carriers relative to its mean over the pilots
    /// ([`noise_shape`](Self::noise_shape)) from the pilots' residual powers `per_pilot` over
    /// `symbols` data symbols: 1 everywhere when off, or where the pilots differ by no more
    /// than their own estimates scatter.
    fn noise_shape_of(
        &self,
        per_pilot: &[f64],
        symbols: usize,
        pilot_carriers: &[usize],
        n_carriers: usize,
    ) -> Vec<f64> {
        if !self.noise_shape || symbols == 0 || per_pilot.is_empty() {
            return vec![1.0; n_carriers];
        }
        let level: Vec<f64> = per_pilot.iter().map(|v| v.max(1e-30).ln()).collect();
        let mean = level.iter().sum::<f64>() / level.len() as f64;
        // a pilot's residual over n symbols, each sharing its neighbours' noise through the
        // time filter, scatters by about 2/n in nepers squared (1.7–1.9/n measured on AWGN)
        let level = shaped_levels(&level, 2.0 / symbols as f64, mean);
        let xs: Vec<f64> = pilot_carriers.iter().map(|&p| p as f64).collect();
        let scale = level.iter().map(|v| v.exp()).sum::<f64>() / level.len() as f64;
        (0..n_carriers)
            .map(|carrier| interp(carrier as f64, &xs, &level).exp() / scale)
            .collect()
    }

    /// The noise the frame's SNR is reported against: the pilots' residual power, less the
    /// pilot carriers an interferer sits on (over [`OUTLIER_PILOT`] times the median pilot's)
    /// when [`per_carrier_noise`](Self::per_carrier_noise) weighs them out of the decode
    /// (ADR-0043) — otherwise an RTTY station on a few carriers read as a path 10 dB worse, and
    /// the rate controller kept a frame the decoder could read at the tone floor.
    fn reported_noise(&self, per_pilot: &[f64], sigma2: f64) -> f64 {
        if !self.per_carrier_noise || per_pilot.is_empty() {
            return sigma2;
        }
        let median = median(per_pilot);
        let clean: Vec<f64> = per_pilot
            .iter()
            .copied()
            .filter(|&value| value <= OUTLIER_PILOT * median)
            .collect();
        if clean.is_empty() {
            sigma2
        } else {
            clean.iter().sum::<f64>() / clean.len() as f64
        }
    }

    /// Raise the noise of the carriers that are noisier than the frame's typical one: each
    /// carrier's slicing error over the data symbols, in units of the noise the per-symbol
    /// estimate gave it, against the median carrier's (ADR-0043). `symbols` and `noise_var` are
    /// time-major, `n_data` carriers a symbol.
    fn weigh_carriers(
        &self,
        symbols: &[Complex],
        noise_var: &mut [f64],
        n_data: usize,
        modulation: Modulation,
    ) {
        if n_data == 0 || symbols.is_empty() {
            return;
        }
        let constellation = Constellation::new(modulation);
        let points = constellation.points();
        let mut error = vec![0.0f64; n_data];
        for (index, (&symbol, &variance)) in symbols.iter().zip(noise_var.iter()).enumerate() {
            let nearest = points
                .iter()
                .map(|&point| c::norm_sq(c::sub(symbol, point)))
                .fold(f64::INFINITY, f64::min);
            error[index % n_data] += nearest / variance;
        }
        let median = median(&error).max(1e-12);
        for (index, variance) in noise_var.iter_mut().enumerate() {
            let factor = error[index % n_data] / median;
            if factor >= self.carrier_noise_threshold {
                *variance *= factor;
            }
        }
    }

    /// How far into a symbol period the transform window is taken.
    ///
    /// A streaming caller needs this to know when a frame's last symbol is really complete.
    #[must_use]
    pub fn fft_offset(&self) -> usize {
        self.demodulator.fft_offset()
    }

    /// Where a frame starts and ends in the sample stream.
    #[must_use]
    pub fn frame_span(&self, sync: &FrameSync) -> (usize, usize) {
        let layout = self.air.layout_for(sync.frame_type == FrameType::Data);
        (sync.start, sync.start + layout.samples())
    }

    /// The grid twins' naming (ADR-0170): the chips of symbols 0 and 16, read from each
    /// symbol's own pilots, against every grid twin's sequence and against every ordinary
    /// sequence's parts on those symbols (0 and 2). A grid twin is named only when its best match
    /// beats the best ordinary one; otherwise the frame is named as before, from all four full
    /// pilot symbols. `hypothesis`, the runner-up's try, names a grid sequence by its index among
    /// all chip hypotheses.
    fn name_grid(
        &self,
        grid: &DenseReceiver,
        data: &[Vec<Complex>],
        hypothesis: Option<usize>,
    ) -> Option<crate::dense::Named> {
        let base = self.preamble.grid_sequence_base();
        let n_grid = self.preamble.n_grid_sequences();
        if let Some(h) = hypothesis
            && !(base..base + n_grid).contains(&h)
        {
            return None;
        }
        let z: Vec<Vec<Complex>> = [0, 16].iter().map(|&i| grid.chips(&data[i])).collect();
        let width = z[0].len();
        let against = |sequence: &[f64], parts: [usize; 2]| -> Complex {
            let mut sum = (0.0, 0.0);
            for (slot, &part) in parts.iter().enumerate() {
                for (&chip, &v) in sequence[part * width..(part + 1) * width]
                    .iter()
                    .zip(&z[slot])
                {
                    sum = c::add(sum, c::scale(v, chip));
                }
            }
            sum
        };
        let found: Vec<Complex> = (0..n_grid)
            .map(|g| against(self.preamble.grid_sequence(g), [0, 1]))
            .collect();
        let metric: Vec<f64> = found.iter().map(|&v| c::norm_sq(v)).collect();
        let mut order: Vec<usize> = (0..n_grid).collect();
        order.sort_by(|&a, &b| metric[b].total_cmp(&metric[a]));
        if let Some(h) = hypothesis {
            let chosen = h - base;
            let runner_up = if order[0] == chosen {
                order[1]
            } else {
                order[0]
            };
            return Some(crate::dense::Named {
                index: chosen,
                runner_up,
                confidence: 1.0,
                follows: follows_of(found[chosen]),
            });
        }
        let ordinary = (0..self.preamble.n_sequences())
            .map(|i| c::norm_sq(against(self.preamble.chip_sequence(i), [0, 2])))
            .fold(0.0f64, f64::max);
        (metric[order[0]] > ordinary).then(|| crate::dense::Named {
            index: order[0],
            runner_up: order[1],
            confidence: (metric[order[0]] / metric[order[1]].max(1e-30)).sqrt(),
            follows: follows_of(found[order[0]]),
        })
    }

    /// Demodulate and equalise one frame.
    ///
    /// `hypothesis` overrides the chip decision with a specific `(mode, rv)` index — used for
    /// the runner-up retry after a CRC failure.
    ///
    /// # Errors
    /// If the frame runs past the end of the buffer.
    ///
    /// # Panics
    /// If the chip metrics are not finite, which would mean the input contained NaN.
    #[allow(clippy::too_many_lines)]
    pub fn receive(
        &self,
        samples: &[Complex],
        sync: &FrameSync,
        hypothesis: Option<usize>,
    ) -> Result<ReceivedFrame, DemodError> {
        let layout = self.air.layout_for(sync.frame_type == FrameType::Data);
        let period = self.params.symbol_samples();
        let n_sym = layout.total_symbols();
        let pre = layout.preamble_symbols;
        // the comb-pilot estimate is averaged over ±radius symbols
        let radius = layout.pilot_smoothing;
        let map = self.demodulator.map();
        let pilot_carriers = map.pilot_carriers().to_vec();
        let data_carriers = map.data_carriers().to_vec();
        let n_carriers = map.n_carriers();

        let (start, end) = self.frame_span(sync);
        // One extra period so the last symbol's transform window is inside the slice; the
        // demodulator re-checks each symbol, so a short tail surfaces there rather than here.
        let segment_end = (end + period).min(samples.len());
        if start >= segment_end {
            return Err(DemodError::OutOfRange {
                start,
                available: samples.len(),
            });
        }
        let segment = &samples[start..segment_end];

        // 1. remove the preamble's offset estimate, then the data-aided residual
        let demodulate = |cfo_hz: f64| -> Result<Vec<Vec<Complex>>, DemodError> {
            let rotated: Vec<Complex> = segment
                .iter()
                .enumerate()
                .map(|(index, &sample)| {
                    let t = index as f64 / self.params.fs_baseband;
                    c::mul(
                        sample,
                        c::from_angle(-2.0 * core::f64::consts::PI * cfo_hz * t),
                    )
                })
                .collect();
            (0..n_sym)
                .map(|i| self.demodulator.carriers(&rotated, i * period))
                .collect()
        };

        let raw = demodulate(sync.cfo_hz)?;
        if let Some(dense) = &self.dense
            && sync.frame_type == FrameType::Data
        {
            let first = &raw[pre];
            let named = match hypothesis {
                None => dense.named(&self.preamble, first),
                Some(index) => index
                    .checked_sub(self.preamble.n_sequences())
                    .filter(|&i| i < self.preamble.n_dense_sequences())
                    .map(|i| dense.hypothesis(&self.preamble, first, i)),
            };
            if let Some(named) = named {
                return dense.receive(&self.preamble, sync, named, &demodulate);
            }
        }
        if let Some(grid) = &self.grid
            && self.grid_search
            && sync.frame_type == FrameType::Data
            && let Some(named) = self.name_grid(grid, &raw[pre..], hypothesis)
        {
            return grid.receive(&self.preamble, sync, named, &demodulate);
        }
        let pilot_reference: Vec<Complex> = pilot_carriers
            .iter()
            .map(|&p| map.pilot_sequence()[p])
            .collect();
        let mut progression = (0.0, 0.0);
        for symbol in pre + 1..n_sym {
            for (slot, &carrier) in pilot_carriers.iter().enumerate() {
                let reference = pilot_reference[slot];
                let term = c::mul(
                    c::mul(raw[symbol][carrier], c::conj(raw[symbol - 1][carrier])),
                    c::mul(reference, c::conj(reference)),
                );
                progression = c::add(progression, term);
            }
        }
        let residual = progression.1.atan2(progression.0)
            / (2.0 * core::f64::consts::PI * self.params.symbol_period_s());
        let cfo_total = sync.cfo_hz + residual;
        let raw = demodulate(cfo_total)?;

        // 2. comb estimates on every symbol after the preamble, smoothed over +-1 symbol
        let mut comb = vec![vec![(0.0, 0.0); pilot_carriers.len()]; n_sym];
        for symbol in pre..n_sym {
            for (slot, &carrier) in pilot_carriers.iter().enumerate() {
                comb[symbol][slot] = c::div(raw[symbol][carrier], pilot_reference[slot]);
            }
        }
        let mut smoothed = comb.clone();
        for (symbol, row) in smoothed.iter_mut().enumerate().skip(pre) {
            let low = symbol.saturating_sub(radius).max(pre);
            let high = (symbol + radius).min(n_sym - 1);
            let count = (high - low + 1) as f64;
            for (slot, value) in row.iter_mut().enumerate() {
                let mut sum = (0.0, 0.0);
                for neighbour in &comb[low..=high] {
                    sum = c::add(sum, neighbour[slot]);
                }
                *value = c::scale(sum, 1.0 / count);
            }
        }
        let interpolate = |row: &[Complex]| -> Vec<Complex> {
            let mut out = vec![(0.0, 0.0); n_carriers];
            for (carrier, slot) in out.iter_mut().enumerate() {
                // locate the bracketing pilots
                let upper = pilot_carriers.partition_point(|&p| p < carrier);
                if upper < pilot_carriers.len() && pilot_carriers[upper] == carrier {
                    *slot = row[upper];
                    continue;
                }
                let hi = upper.min(pilot_carriers.len() - 1);
                let lo = hi.saturating_sub(1);
                let (x0, x1) = (pilot_carriers[lo] as f64, pilot_carriers[hi] as f64);
                let t = if (x1 - x0).abs() < f64::EPSILON {
                    0.0
                } else {
                    (carrier as f64 - x0) / (x1 - x0)
                };
                *slot = (
                    row[lo].0 + t * (row[hi].0 - row[lo].0),
                    row[lo].1 + t * (row[hi].1 - row[lo].1),
                );
            }
            out
        };

        // the phase slope out, a straight line between the pilots, the slope back; at the pilots
        // themselves their own values, exactly, so the residuals the noise and the SNR are read
        // from are the plain interpolation's (ADR-0131 §2.3)
        let interpolate_turned = |row: &[Complex], turn: &[Complex]| -> Vec<Complex> {
            let level: Vec<Complex> = row
                .iter()
                .zip(&pilot_carriers)
                .map(|(&value, &carrier)| c::mul(value, c::conj(turn[carrier])))
                .collect();
            let mut out: Vec<Complex> = interpolate(&level)
                .into_iter()
                .zip(turn)
                .map(|(value, &t)| c::mul(value, t))
                .collect();
            for (&value, &carrier) in row.iter().zip(&pilot_carriers) {
                out[carrier] = value;
            }
            out
        };

        let pilot_symbols: Vec<usize> = layout
            .pilot_symbol_indices()
            .into_iter()
            .map(|i| pre + i)
            .collect();
        let data_symbols: Vec<usize> = (pre..n_sym)
            .filter(|s| !pilot_symbols.contains(s))
            .collect();

        // 3. mode and redundancy version from the chips on the pilot symbols
        let (mut mode, mut rv, mut runner_up, mut confidence) = (0usize, 0u8, 0usize, 1.0f64);
        let mut follows = 0u8;
        if sync.frame_type == FrameType::Data {
            let mut observed: Vec<Complex> = Vec::new();
            for &symbol in &pilot_symbols {
                let channel = interpolate(&smoothed[symbol]);
                for &carrier in &data_carriers {
                    observed.push(c::mul(raw[symbol][carrier], c::conj(channel[carrier])));
                }
            }
            let energy: f64 = observed.iter().map(|&v| c::norm_sq(v)).sum::<f64>().sqrt();
            if energy > 0.0 {
                for value in &mut observed {
                    *value = c::scale(*value, 1.0 / energy);
                }
            }
            let used = observed.len();
            let mut metrics = vec![0.0f64; self.preamble.n_sequences()];
            let mut correlations = vec![(0.0f64, 0.0f64); self.preamble.n_sequences()];
            for (index, metric) in metrics.iter_mut().enumerate() {
                let sequence = self.preamble.chip_sequence(index);
                let mut accumulator = (0.0, 0.0);
                for (slot, &chip) in sequence.iter().take(used).enumerate() {
                    accumulator = c::add(accumulator, c::scale(observed[slot], chip));
                }
                correlations[index] = accumulator;
                *metric = c::norm_sq(accumulator).sqrt() / (used as f64).sqrt();
            }
            let mut order: Vec<usize> = (0..metrics.len()).collect();
            order.sort_by(|&a, &b| metrics[b].partial_cmp(&metrics[a]).expect("finite metrics"));
            let best = order[0];
            runner_up = order[1];
            confidence = metrics[best] / metrics[runner_up].max(1e-12);
            let chosen = hypothesis.unwrap_or(best);
            let (m, r) = self.preamble.chip_hypothesis(chosen);
            mode = m;
            rv = r;
            // the turn does not touch the magnitude the hypothesis was picked by; its phase
            // against the comb pilots' channel estimate is the burst countdown (ADR-0041)
            follows = follows_of(correlations[chosen]);
        }

        // 4. known carrier values per symbol, then the channel estimates
        let mut known = vec![vec![(0.0, 0.0); n_carriers]; n_sym];
        let mut is_pilot_symbol = vec![false; n_sym];
        for (pilot_number, &symbol) in pilot_symbols.iter().enumerate() {
            known[symbol].copy_from_slice(map.pilot_sequence());
            if sync.frame_type == FrameType::Data {
                let chips = self.preamble.mode_chips(mode, pilot_number, rv);
                let turn = follows_turn(follows);
                for (&carrier, &chip) in data_carriers.iter().zip(&chips) {
                    known[symbol][carrier] = (chip * turn.0, chip * turn.1);
                }
            }
            is_pilot_symbol[symbol] = true;
        }
        for &symbol in &data_symbols {
            for (slot, &carrier) in pilot_carriers.iter().enumerate() {
                known[symbol][carrier] = pilot_reference[slot];
            }
        }
        // the channel's phase slope across frequency (ADR-0131), now that the full pilot symbols'
        // chips are known: carrier to adjacent carrier, H[k+1]·H*[k] turns by the slope whatever
        // the channel's magnitude; until here (the chips) the interpolation was plain
        let turn: Option<Vec<Complex>> = if self.derotate {
            let mut slope = (0.0, 0.0);
            for symbol in (pre..n_sym).filter(|&s| is_pilot_symbol[s]) {
                let direct: Vec<Complex> = (0..n_carriers)
                    .map(|carrier| c::div(raw[symbol][carrier], known[symbol][carrier]))
                    .collect();
                for pair in direct.windows(2) {
                    slope = c::add(slope, c::mul(pair[1], c::conj(pair[0])));
                }
            }
            (c::norm_sq(slope) > 0.0).then(|| {
                let angle = slope.1.atan2(slope.0);
                (0..n_carriers)
                    .map(|carrier| c::from_angle(angle * carrier as f64))
                    .collect()
            })
        } else {
            None
        };
        let estimate = |row: &[Complex]| -> Vec<Complex> {
            match &turn {
                Some(turn) => interpolate_turned(row, turn),
                None => interpolate(row),
            }
        };
        let doppler_hz = (self.grid.is_some() && sync.frame_type == FrameType::Data).then(|| {
            let flat: Vec<Vec<Complex>> = (pre..n_sym)
                .map(|symbol| {
                    (0..n_carriers)
                        .map(|carrier| {
                            let v = c::div(raw[symbol][carrier], known[symbol][carrier]);
                            turn.as_ref().map_or(v, |t| c::mul(v, c::conj(t[carrier])))
                        })
                        .collect()
                })
                .collect();
            let full: Vec<usize> = pilot_symbols.iter().map(|s| s - pre).collect();
            doppler_pick(&flat, &pilot_carriers, &full, self.params.symbol_period_s())
        });
        let moving = if self.track_motion {
            motion(&comb, &raw, &known, &is_pilot_symbol, pre)
        } else {
            None
        };

        let mut channel = vec![vec![(0.0, 0.0); n_carriers]; n_sym];
        for symbol in pre..n_sym {
            if is_pilot_symbol[symbol] {
                let direct: Vec<Complex> = (0..n_carriers)
                    .map(|carrier| c::div(raw[symbol][carrier], known[symbol][carrier]))
                    .collect();
                // three-tap smoothing across carriers, edges left alone
                for carrier in 0..n_carriers {
                    channel[symbol][carrier] = if carrier == 0 || carrier == n_carriers - 1 {
                        direct[carrier]
                    } else {
                        let mut sum = c::scale(direct[carrier], 0.5);
                        sum = c::add(sum, c::scale(direct[carrier - 1], 0.25));
                        c::add(sum, c::scale(direct[carrier + 1], 0.25))
                    };
                }
            } else {
                channel[symbol] = estimate(&smoothed[symbol]);
            }
        }

        // 5. noise variance, per symbol and frame-wide
        // undo the (2r+1)-tap averaging bias: 3/2 for the ordinary ±1
        let bias = (2 * radius + 1) as f64 / (2 * radius) as f64;
        let mut per_symbol = Vec::with_capacity(data_symbols.len());
        let mut per_pilot = vec![0.0f64; pilot_carriers.len()];
        let mut total = 0.0f64;
        let mut count = 0usize;
        for &symbol in &data_symbols {
            let mut sum = 0.0;
            for (slot, &carrier) in pilot_carriers.iter().enumerate() {
                let expected = c::mul(channel[symbol][carrier], known[symbol][carrier]);
                let residual = c::norm_sq(c::sub(raw[symbol][carrier], expected));
                sum += residual;
                per_pilot[slot] += residual;
            }
            let mean = sum / pilot_carriers.len() as f64;
            per_symbol.push(mean * bias);
            total += sum;
            count += pilot_carriers.len();
        }
        let sigma2 = if count == 0 {
            0.0
        } else {
            total / count as f64 * bias
        };
        let floor = sigma2 * self.noise_floor_fraction;
        let mut sigma2_symbol: Vec<f64> = per_symbol
            .iter()
            .map(|&value| {
                (self.noise_shrinkage * sigma2 + (1.0 - self.noise_shrinkage) * value).max(floor)
            })
            .collect();
        for value in &mut per_pilot {
            *value = *value / data_symbols.len().max(1) as f64 * bias;
        }
        let mut reported = self.reported_noise(&per_pilot, sigma2);
        let mut estimated_from = &smoothed;
        let followed_rows;
        if let Some((weight, noise)) = moving {
            // re-estimate between the full pilot symbols with the weight the motion asks for;
            // the residuals above, from the steady estimate, keep their shape — which symbols an
            // impulse hit, which carriers an interferer sits on — scaled to what the frame's
            // noise is, read across frequency, plus the error this estimate leaves
            followed_rows = follow(&comb, pre, weight);
            for &symbol in &data_symbols {
                channel[symbol] = estimate(&followed_rows[symbol]);
            }
            estimated_from = &followed_rows;
            let scale = (noise * (5.0 / 3.0 - 2.0 * weight) / sigma2.max(1e-12)).min(1.0);
            for value in &mut sigma2_symbol {
                *value *= scale;
            }
            reported *= scale;
        }

        // the SNR is reported as it was (ADR-0131 §2.3): from the plain interpolation's power,
        // which cuts the corners the de-rotated one does not
        let signal_power: f64 = if turn.is_some() {
            data_symbols
                .iter()
                .flat_map(|&s| interpolate(&estimated_from[s]))
                .map(c::norm_sq)
                .sum::<f64>()
        } else {
            data_symbols
                .iter()
                .flat_map(|&s| (0..n_carriers).map(move |carrier| (s, carrier)))
                .map(|(s, carrier)| c::norm_sq(channel[s][carrier]))
                .sum::<f64>()
        } / (data_symbols.len() * n_carriers) as f64;
        let snr_carrier = signal_power / reported.max(1e-12);
        let bandwidth_ratio = self.params.occupied_bandwidth_hz() / 3000.0;

        // 6. equalise the data carriers, time-major
        let shape =
            self.noise_shape_of(&per_pilot, data_symbols.len(), &pilot_carriers, n_carriers);
        let mut symbols = Vec::with_capacity(layout.qam_symbols());
        let mut noise_var = Vec::with_capacity(layout.qam_symbols());
        for (position, &symbol) in data_symbols.iter().enumerate() {
            for &carrier in &data_carriers {
                let h = channel[symbol][carrier];
                symbols.push(c::div(raw[symbol][carrier], h));
                noise_var.push(sigma2_symbol[position] * shape[carrier] / c::norm_sq(h).max(1e-9));
            }
        }

        if self.per_carrier_noise {
            let modulation = if sync.frame_type == FrameType::Data {
                self.air.modes[mode].modulation
            } else {
                self.air.control_mode().modulation
            };
            self.weigh_carriers(&symbols, &mut noise_var, data_carriers.len(), modulation);
        }

        Ok(ReceivedFrame {
            sync: *sync,
            symbols,
            noise_var,
            snr_carrier_db: 10.0 * snr_carrier.log10(),
            snr_3k_db: 10.0 * (snr_carrier * bandwidth_ratio).log10(),
            cfo_hz: cfo_total,
            mode,
            rv,
            chip_runner_up: runner_up,
            mode_confidence: confidence,
            follows,
            motion_weight: moving.map(|(weight, _)| weight),
            doppler_hz,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        codec::FrameCodec,
        constellation::NoiseVar,
        modes::{CONTROL_MODE, MODES},
        preamble::FrameHeader,
        tx::FrameTransmitter,
    };

    fn payload(n: usize) -> Vec<u8> {
        (0..n).map(|i| ((i * 43) % 256) as u8).collect()
    }

    /// Transmit a frame into a buffer with lead-in silence, as a receiver would see it.
    fn transmit(mode_index: usize, rv: u8, lead: usize) -> (Vec<Complex>, Vec<u8>, FrameSync) {
        transmit_with(mode_index, rv, lead, false)
    }

    /// `peak_reduced` selects whether ADR-0004 clipping is applied. Most receiver tests want
    /// it off, so that what they measure is the receiver rather than the transmitter's own
    /// deliberate distortion.
    fn transmit_with(
        mode_index: usize,
        rv: u8,
        lead: usize,
        peak_reduced: bool,
    ) -> (Vec<Complex>, Vec<u8>, FrameSync) {
        let mut tx = FrameTransmitter::default();
        tx.papr_reduction = peak_reduced;
        let codec = FrameCodec::new(MODES[mode_index], LONG).expect("codec");
        let data = payload(codec.payload_bytes);
        let qam = codec.encode(&data, rv).expect("encode");
        let header = FrameHeader::new(FrameType::Data, mode_index, rv).expect("header");
        let frame = tx.baseband(&header, &LONG, &qam).expect("baseband");
        let mut buffer = vec![(0.0, 0.0); lead];
        buffer.extend_from_slice(&frame);
        buffer.extend(std::iter::repeat_n((0.0, 0.0), 600));
        (
            buffer,
            data,
            FrameSync {
                start: lead,
                cfo_hz: 0.0,
                frame_type: FrameType::Data,
                timing_peak: 1.0,
                type_confidence: 1.0,
            },
        )
    }

    #[test]
    fn a_peak_reduced_frame_still_decodes_and_says_what_it_cost() {
        // ADR-0004 buys transmit power with in-band distortion, so a peak-reduced frame has
        // a signal-to-noise ratio ceiling of its own that no receiver can see past. Every
        // mode has to stay decodable under it, and the ceiling has to stay where the ADR
        // measured it — if it drops, the mode thresholds move and the rate table is wrong.
        for mode_index in [0usize, 4, 8, 13] {
            let (buffer, data, sync) = transmit_with(mode_index, 0, 500, true);
            let rx = FrameReceiver::default();
            let frame = rx.receive(&buffer, &sync, None).expect("receive");
            assert_eq!(frame.mode, mode_index, "mode of {mode_index}");

            let codec = FrameCodec::new(MODES[mode_index], LONG).expect("codec");
            let (payload, _) = codec
                .decode(
                    &frame.symbols,
                    NoiseVar::PerSymbol(&frame.noise_var),
                    0,
                    None,
                )
                .expect("decode");
            assert_eq!(
                payload.as_deref(),
                Some(data.as_slice()),
                "mode {mode_index} did not survive its own peak reduction"
            );

            // the clip targets are −22.8 dB EVM for the PSK modes and −31.9 dB for the QAM
            // ones; anything much below 20 dB here would mean the clipper had changed
            let floor = if MODES[mode_index].modulation.bits_per_symbol() >= 4 {
                28.0
            } else {
                20.0
            };
            assert!(
                frame.snr_carrier_db > floor,
                "mode {mode_index}: peak reduction left {:.1} dB, expected better than {floor}",
                frame.snr_carrier_db
            );
        }
    }

    #[test]
    fn a_clean_frame_reports_the_mode_and_redundancy_version_it_was_sent_with() {
        // Reading (mode, rv) off the pilot chips is the receiver's job and has to work for
        // every combination, including the redundancy versions that are not decodable alone.
        for mode_index in [0usize, 4, 8, 13] {
            for rv in 0..4u8 {
                let (buffer, _, sync) = transmit(mode_index, rv, 500);
                let rx = FrameReceiver::default();
                let frame = rx.receive(&buffer, &sync, None).expect("receive");
                assert_eq!(frame.mode, mode_index, "mode of {mode_index}/rv{rv}");
                assert_eq!(frame.rv, rv, "rv of {mode_index}/rv{rv}");
                assert!(
                    frame.mode_confidence > 2.0,
                    "{mode_index}/rv{rv}: chip confidence {}",
                    frame.mode_confidence
                );
                assert!(
                    frame.snr_carrier_db > 30.0,
                    "{mode_index}/rv{rv}: clean SNR reads {}",
                    frame.snr_carrier_db
                );
            }
        }
    }

    #[test]
    fn a_clean_first_transmission_decodes_for_every_mode() {
        // Redundancy version 0 is the one that carries the systematic bits and is meant to
        // stand alone; the others are parity and only make sense combined (see below).
        for (mode_index, mode) in MODES.iter().enumerate() {
            let (buffer, data, sync) = transmit(mode_index, 0, 500);
            let rx = FrameReceiver::default();
            let frame = rx.receive(&buffer, &sync, None).expect("receive");
            let codec = FrameCodec::new(*mode, LONG).expect("codec");
            let (decoded, _) = codec
                .decode(
                    &frame.symbols,
                    NoiseVar::PerSymbol(&frame.noise_var),
                    0,
                    None,
                )
                .expect("decode");
            assert_eq!(decoded.as_deref(), Some(&data[..]), "{}", mode.name());
        }
    }

    #[test]
    fn a_later_redundancy_version_decodes_once_combined_with_the_first() {
        // The protocol never decodes an RV on its own except RV 0: a retransmission is
        // combined with what the receiver already holds. This walks that path through the
        // receiver rather than straight from the codec.
        let mode_index = 4;
        let codec = FrameCodec::new(MODES[mode_index], LONG).expect("codec");
        let mut buffer_llrs: Option<Vec<f64>> = None;
        let mut payload_out = None;
        for rv in 0..2u8 {
            let (buffer, data, sync) = transmit(mode_index, rv, 500);
            let rx = FrameReceiver::default();
            let frame = rx.receive(&buffer, &sync, None).expect("receive");
            assert_eq!(frame.rv, rv);
            let (decoded, llrs) = codec
                .decode(
                    &frame.symbols,
                    NoiseVar::PerSymbol(&frame.noise_var),
                    frame.rv,
                    buffer_llrs.as_deref(),
                )
                .expect("decode");
            buffer_llrs = Some(llrs);
            if rv == 1 {
                payload_out = decoded.map(|d| (d, data));
            }
        }
        let (decoded, expected) = payload_out.expect("the combined decode produced nothing");
        assert_eq!(
            decoded, expected,
            "combining RV0 and RV1 did not recover the payload"
        );
    }

    #[test]
    fn a_carrier_offset_is_measured_and_removed() {
        let (buffer, data, mut sync) = transmit(4, 0, 500);
        let offset = 37.5;
        let rotated: Vec<Complex> = buffer
            .iter()
            .enumerate()
            .map(|(index, &sample)| {
                let t = index as f64 / WIDE_2300.fs_baseband;
                c::mul(
                    sample,
                    c::from_angle(2.0 * core::f64::consts::PI * offset * t),
                )
            })
            .collect();
        // hand the receiver a deliberately imperfect preamble estimate
        sync.cfo_hz = offset - 1.5;
        let rx = FrameReceiver::default();
        let frame = rx.receive(&rotated, &sync, None).expect("receive");
        assert!(
            (frame.cfo_hz - offset).abs() < 0.1,
            "residual not removed: {} vs {offset}",
            frame.cfo_hz
        );
        let codec = FrameCodec::new(MODES[4], LONG).expect("codec");
        let (decoded, _) = codec
            .decode(
                &frame.symbols,
                NoiseVar::PerSymbol(&frame.noise_var),
                0,
                None,
            )
            .expect("decode");
        assert_eq!(decoded.as_deref(), Some(&data[..]));
    }

    #[test]
    fn a_control_frame_needs_no_chips() {
        let tx = FrameTransmitter::default();
        let codec = FrameCodec::new(CONTROL_MODE, SHORT).expect("codec");
        let data = payload(codec.payload_bytes);
        let qam = codec.encode(&data, 0).expect("encode");
        let frame = tx
            .baseband(&FrameHeader::control(), &SHORT, &qam)
            .expect("baseband");
        let mut buffer = vec![(0.0, 0.0); 400];
        buffer.extend_from_slice(&frame);
        buffer.extend(std::iter::repeat_n((0.0, 0.0), 600));
        let sync = FrameSync {
            start: 400,
            cfo_hz: 0.0,
            frame_type: FrameType::Control,
            timing_peak: 1.0,
            type_confidence: 1.0,
        };

        let rx = FrameReceiver::default();
        let received = rx.receive(&buffer, &sync, None).expect("receive");
        assert_eq!(received.symbols.len(), SHORT.qam_symbols());
        let (decoded, _) = codec
            .decode(
                &received.symbols,
                NoiseVar::PerSymbol(&received.noise_var),
                0,
                None,
            )
            .expect("decode");
        assert_eq!(decoded.as_deref(), Some(&data[..]));
    }

    #[test]
    fn the_runner_up_hypothesis_can_be_forced() {
        let (buffer, _, sync) = transmit(4, 1, 500);
        let rx = FrameReceiver::default();
        let frame = rx.receive(&buffer, &sync, None).expect("receive");
        let forced = rx
            .receive(&buffer, &sync, Some(frame.chip_runner_up))
            .expect("receive");
        let (mode, rv) = rx.preamble.chip_hypothesis(frame.chip_runner_up);
        assert_eq!((forced.mode, forced.rv), (mode, rv));
    }

    /// A pseudo-random stream for the tests: xorshift, Box–Muller.
    struct Gauss(u64);

    impl Gauss {
        fn uniform(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            ((self.0 >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        }

        fn complex(&mut self, variance: f64) -> Complex {
            let r = (-variance * self.uniform().ln()).sqrt();
            let a = std::f64::consts::TAU * self.uniform();
            (r * a.cos(), r * a.sin())
        }
    }

    #[test]
    fn a_narrowband_interferer_costs_only_the_carriers_it_sits_on() {
        // ADR-0043: 200 Hz of interference at the signal's power — an RTTY station, roughly —
        // lies on five of 42 data carriers for the whole frame. Weighed carrier by carrier
        // they become erasures and the frame decodes; under one variance a symbol the decoder
        // believes them, and it does not.
        let mode_index = 8; // 16-QAM ½
        let codec = FrameCodec::new(MODES[mode_index], LONG).expect("codec");
        for seed in 1..=4u64 {
            let (mut buffer, data, sync) = transmit(mode_index, 0, 500);
            let frame_samples = &buffer[500..buffer.len() - 600];
            let power = frame_samples.iter().map(|&x| c::norm_sq(x)).sum::<f64>()
                / frame_samples.len() as f64;
            let mut rng = Gauss(0x9E37_79B9_7F4A_7C15 ^ seed);
            // white noise 18 dB under the signal in 3 kHz of the 8 kHz baseband
            let noise = power / 10f64.powf(1.8) * WIDE_2300.fs_baseband / 3000.0;
            // twenty carriers across 200 Hz around +300 Hz, at the signal's power in all
            let tones: Vec<(f64, f64)> = (0..20)
                .map(|_| {
                    (
                        200.0 + 200.0 * rng.uniform(),
                        std::f64::consts::TAU * rng.uniform(),
                    )
                })
                .collect();
            let amplitude = (power / tones.len() as f64).sqrt();
            for (n, sample) in buffer.iter_mut().enumerate() {
                let t = n as f64 / WIDE_2300.fs_baseband;
                for &(f, phase) in &tones {
                    let a = std::f64::consts::TAU * f * t + phase;
                    *sample = c::add(*sample, (amplitude * a.cos(), amplitude * a.sin()));
                }
                *sample = c::add(*sample, rng.complex(noise));
            }
            let mut decoded = Vec::new();
            let mut reported = Vec::new();
            for weighed in [false, true] {
                // without the weighing, the noise read flat too, as before either (the
                // noise read pilot by pilot catches an interferer on a pilot as well, ADR-0104)
                let rx = FrameReceiver {
                    per_carrier_noise: weighed,
                    noise_shape: weighed,
                    ..FrameReceiver::default()
                };
                let frame = rx.receive(&buffer, &sync, None).expect("receive");
                let (payload, _) = codec
                    .decode(
                        &frame.symbols,
                        NoiseVar::PerSymbol(&frame.noise_var),
                        0,
                        None,
                    )
                    .expect("decode");
                decoded.push(payload.as_deref() == Some(data.as_slice()));
                reported.push(frame.snr_3k_db);
            }
            assert_eq!(decoded, [false, true], "seed {seed}: [unweighed, weighed]");
            // the SNR the rate controller is told leaves the interfered pilots out
            assert!(
                reported[1] > 10.0 && reported[0] + 10.0 < reported[1],
                "seed {seed}: reported {reported:?}"
            );
        }
    }

    #[test]
    fn a_damaged_symbol_gets_a_higher_noise_variance_than_its_neighbours() {
        // one hot sample inside one symbol: the per-symbol estimate must notice
        let (mut buffer, _, sync) = transmit(4, 0, 500);
        let victim = 500 + 10 * WIDE_2300.symbol_samples() + WIDE_2300.symbol_samples() / 2;
        buffer[victim] = (buffer[victim].0 + 60.0, buffer[victim].1);

        let rx = FrameReceiver::default();
        let frame = rx.receive(&buffer, &sync, None).expect("receive");
        let per_carrier = WIDE_2300.n_data_carriers();
        let means: Vec<f64> = frame
            .noise_var
            .chunks_exact(per_carrier)
            .map(|chunk| chunk.iter().sum::<f64>() / chunk.len() as f64)
            .collect();
        let worst = means.iter().copied().fold(f64::MIN, f64::max);
        let median = {
            let mut sorted = means.clone();
            sorted.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
            sorted[sorted.len() / 2]
        };
        assert!(
            worst > median * 5.0,
            "damaged symbol not distrusted: {worst} vs {median}"
        );
    }

    #[test]
    fn a_frame_past_the_end_of_the_buffer_is_an_error() {
        let rx = FrameReceiver::default();
        let sync = FrameSync {
            start: 0,
            cfo_hz: 0.0,
            frame_type: FrameType::Data,
            timing_peak: 1.0,
            type_confidence: 1.0,
        };
        assert!(rx.receive(&[(0.0, 0.0); 100], &sync, None).is_err());
    }
}
