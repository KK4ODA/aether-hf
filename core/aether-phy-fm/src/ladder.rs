//! Stage 1's level ladder on the air: the training signal it is made of and what the far
//! station measures in each step (ADR-0117 §2.2, §8).
//!
//! The port of `model/aether_model/fm/ladder.py`. Each step is a piece of one training signal,
//! 16-QAM on the waveform's carrier and symbol rate, root-raised-cosine shaped, so it has the
//! data's spectrum and peaks. Both stations make the same samples from [`SEED`]; the far station
//! measures each step's SNDR as the share of the received power a short linear filter of the
//! sent signal explains ([`measure`]). Aether FM Bench's level test, tried on the air in Phase A,
//! is where it comes from.

use crate::FS;
use crate::level::{STEP_S, STEPS};

/// Symbols a second: the waveform's.
pub const RATE: f64 = 2000.0;
/// The carrier, hertz: the waveform's.
pub const CENTRE: f64 = 1650.0;
/// The band the measurement keeps, hertz.
pub const BAND: (f64, f64) = (450.0, 2850.0);
const ALPHA: f64 = 0.2;
/// Symbols the pulse spans on each side of its centre.
const SPAN: usize = 8;
/// The ladder's training seed: every FM station sends the same samples.
pub const SEED: u64 = 0x4145_5448_4552_4C44;

/// The fitted filter's length: 3.3 ms, longer than the in-band ring of a 300 Hz high-pass and a
/// 750 µs de-emphasis.
pub const TAPS: usize = 160;
/// Where in the filter the signal's own delay sits.
const LEAD_TAPS: usize = 48;
/// The ridge on the fit's diagonal, as a share of its mean.
const RIDGE: f64 = 1e-6;
/// Left out at each end of a step: the level changes there, and the filters ring.
pub const TRIM_S: f64 = 0.01;
const BANDPASS_TAPS: usize = 255;
const CLIP: f64 = 0.98;

/// One step's samples.
#[must_use]
pub fn step_samples() -> usize {
    (STEP_S * FS).round() as usize
}

/// The whole ladder's samples.
#[must_use]
pub fn ladder_samples() -> usize {
    STEPS * step_samples()
}

/// `SplitMix64`: the generator both ends reproduce exactly.
#[derive(Debug, Clone)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// Start from `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self(seed)
    }

    /// The next 64 bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// The root-raised-cosine pulse at `sps` samples a symbol, unit energy.
fn rrc(sps: usize) -> Vec<f64> {
    use std::f64::consts::{PI, SQRT_2};
    let n = 2 * SPAN * sps + 1;
    let centre = (SPAN * sps) as f64;
    let mut taps: Vec<f64> = (0..n)
        .map(|i| {
            let t = (i as f64 - centre) / sps as f64;
            if t.abs() < 1e-12 {
                1.0 - ALPHA + 4.0 * ALPHA / PI
            } else if ((4.0 * ALPHA * t).abs() - 1.0).abs() < 1e-9 {
                let a = PI / (4.0 * ALPHA);
                ALPHA / SQRT_2 * ((1.0 + 2.0 / PI) * a.sin() + (1.0 - 2.0 / PI) * a.cos())
            } else {
                let pt = PI * t;
                ((pt * (1.0 - ALPHA)).sin() + 4.0 * ALPHA * t * (pt * (1.0 + ALPHA)).cos())
                    / (pt * (1.0 - (4.0 * ALPHA * t).powi(2)))
            }
        })
        .collect();
    let energy: f64 = taps.iter().map(|x| x * x).sum();
    for tap in &mut taps {
        *tap /= energy.sqrt();
    }
    taps
}

/// Gray order by two bits: 00 −3, 01 −1, 11 +1, 10 +3.
const LEVELS: [f64; 4] = [-3.0, -1.0, 3.0, 1.0];

/// `samples` of the training signal for `seed`, at unit RMS.
#[must_use]
pub fn training(seed: u64, samples: usize) -> Vec<f64> {
    let sps = (FS / RATE).round() as usize;
    let pulse = rrc(sps);
    let lead = SPAN * sps;
    let total = samples + 2 * lead;
    let symbols = total / sps + 1;
    let mut rng = SplitMix64::new(seed);
    let length = total + pulse.len();
    let mut i_line = vec![0.0f64; length];
    let mut q_line = vec![0.0f64; length];
    for k in 0..symbols {
        let d = rng.next_u64();
        let (a, b) = (LEVELS[(d & 3) as usize], LEVELS[((d >> 2) & 3) as usize]);
        let at = k * sps;
        for (j, p) in pulse.iter().enumerate() {
            if at + j < length {
                i_line[at + j] += a * p;
                q_line[at + j] += b * p;
            }
        }
    }
    let w = std::f64::consts::TAU * CENTRE / FS;
    let x: Vec<f64> = (0..samples)
        .map(|n| {
            let m = n + 2 * lead;
            let phase = w * n as f64;
            i_line[m] * phase.cos() - q_line[m] * phase.sin()
        })
        .collect();
    let rms = (x.iter().map(|v| v * v).sum::<f64>() / samples.max(1) as f64).sqrt();
    x.iter().map(|v| v / rms.max(1e-12)).collect()
}

/// Each step's sample range in the ladder.
#[must_use]
pub fn steps() -> Vec<(usize, usize)> {
    let n = step_samples();
    (0..STEPS).map(|k| (k * n, (k + 1) * n)).collect()
}

/// The ladder's audio: each step the training signal at `rms` moved by its offset, dB.
///
/// # Panics
/// When `offsets_db` does not have [`STEPS`] steps.
#[must_use]
pub fn ladder_audio(offsets_db: &[f64], rms: f64) -> Vec<f64> {
    assert_eq!(offsets_db.len(), STEPS, "a ladder has {STEPS} steps");
    let mut x = training(SEED, ladder_samples());
    for ((a, b), o) in steps().into_iter().zip(offsets_db) {
        let g = rms * 10f64.powf(o / 20.0);
        for v in &mut x[a..b] {
            *v *= g;
        }
    }
    x
}

/// A linear-phase band-pass, Blackman-windowed, `n` taps (odd).
#[must_use]
pub fn bandpass(band: (f64, f64), n: usize) -> Vec<f64> {
    use std::f64::consts::{PI, TAU};
    let m = (n - 1) as f64;
    let (lo, hi) = (band.0 / FS, band.1 / FS);
    (0..n)
        .map(|i| {
            let k = i as f64 - m / 2.0;
            let ideal = if k == 0.0 {
                2.0 * (hi - lo)
            } else {
                ((TAU * hi * k).sin() - (TAU * lo * k).sin()) / (PI * k)
            };
            let x = TAU * i as f64 / m;
            ideal * (0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos())
        })
        .collect()
}

/// `x` through `h`, output `n` aligned with input `n`; zeros beyond the ends.
#[must_use]
pub fn filter(x: &[f64], h: &[f64]) -> Vec<f64> {
    let half = h.len() / 2;
    (0..x.len())
        .map(|n| {
            let i = n + half;
            let k_lo = i.saturating_sub(x.len() - 1);
            let k_hi = i.min(h.len() - 1);
            (k_lo..=k_hi).map(|k| h[k] * x[i - k]).sum()
        })
        .collect()
}

/// Solve `a x = b` by Gaussian elimination with partial pivoting; `None` when singular.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() < 1e-18 {
            return None;
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        for row in col + 1..n {
            let f = a[row][col] / a[col][col];
            if f != 0.0 {
                for k in col..n {
                    a[row][k] -= f * a[col][k];
                }
                b[row] -= f * b[col];
            }
        }
    }
    let mut x = vec![0.0; n];
    for row in (0..n).rev() {
        let s: f64 = (row + 1..n).map(|k| a[row][k] * x[k]).sum();
        x[row] = (b[row] - s) / a[row][row];
    }
    Some(x)
}

/// SNDR of `y` against `x`; `x` is [`TAPS`] − 1 samples longer, and `x[n + TAPS − 1 − k]` is
/// tap `k`'s sample for `y[n]`.
#[must_use]
pub fn fitted_sndr(y: &[f64], x: &[f64]) -> f64 {
    let m = y.len();
    let at = |n: usize, k: usize| x[n + TAPS - 1 - k];
    // the covariance method: the first row directly, then each diagonal from the element
    // before it, with the sample that enters and the one that leaves
    let mut a = vec![vec![0.0f64; TAPS]; TAPS];
    for (j, cell) in a[0].iter_mut().enumerate() {
        *cell = (0..m).map(|n| at(n, 0) * at(n, j)).sum();
    }
    for i in 0..TAPS - 1 {
        for j in i..TAPS - 1 {
            let entering = x[TAPS - 2 - i] * x[TAPS - 2 - j];
            let leaving = x[m + TAPS - 2 - i] * x[m + TAPS - 2 - j];
            a[i + 1][j + 1] = a[i][j] + entering - leaving;
        }
    }
    for i in 0..TAPS {
        for j in 0..i {
            a[i][j] = a[j][i];
        }
    }
    let ridge = RIDGE * (0..TAPS).map(|i| a[i][i]).sum::<f64>() / TAPS as f64;
    for (i, row) in a.iter_mut().enumerate() {
        row[i] += ridge;
    }
    let b: Vec<f64> = (0..TAPS)
        .map(|k| (0..m).map(|n| y[n] * at(n, k)).sum())
        .collect();
    let Some(h) = solve(a, b) else {
        return f64::NAN;
    };
    let (mut signal, mut error) = (0.0, 0.0);
    for (n, &yn) in y.iter().enumerate() {
        let fit: f64 = h.iter().enumerate().map(|(k, hk)| hk * at(n, k)).sum();
        signal += fit * fit;
        error += (yn - fit).powi(2);
    }
    let error = error * m as f64 / m.saturating_sub(TAPS).max(1) as f64;
    10.0 * (signal / error.max(1e-30)).log10()
}

/// A step as the far station measured it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// Signal to noise and distortion, dB.
    pub sndr_db: f64,
    /// The level the step arrived at in the band, dB (power, full scale 1).
    pub level_db: f64,
    /// A sample at full scale: this station's sound card clipped.
    pub clipped: bool,
}

/// Measure each span of `reference` (its sample ranges) as it arrived at `start` in `rx`.
#[must_use]
pub fn measure(
    rx: &[f64],
    start: usize,
    reference: &[f64],
    spans: &[(usize, usize)],
    band: (f64, f64),
) -> Vec<Reading> {
    let h = bandpass(band, BANDPASS_TAPS);
    let trim = (TRIM_S * FS) as usize;
    spans
        .iter()
        .map(|&(a0, b0)| {
            let (a, b) = (a0 + trim, b0.saturating_sub(trim));
            if b <= a + TAPS * 4 || start + b > rx.len() || a < TAPS {
                return Reading {
                    sndr_db: f64::NAN,
                    level_db: f64::NAN,
                    clipped: false,
                };
            }
            let raw = &rx[start + a..start + b];
            let clipped = raw.iter().any(|v| v.abs() >= CLIP);
            let margin = h.len();
            let lo = (start + a).saturating_sub(margin);
            let hi = (start + b + margin).min(rx.len());
            let y_band = filter(&rx[lo..hi], &h);
            let y = &y_band[start + a - lo..start + b - lo];
            let x_lo = (a + LEAD_TAPS + 1).saturating_sub(TAPS + margin);
            let x_hi = (b + LEAD_TAPS + margin).min(reference.len());
            let x_band = filter(&reference[x_lo..x_hi], &h);
            let first = a + LEAD_TAPS + 1 - TAPS - x_lo;
            let x = &x_band[first..first + y.len() + TAPS - 1];
            let level = y.iter().map(|v| v * v).sum::<f64>() / y.len() as f64;
            Reading {
                sndr_db: fitted_sndr(y, x),
                level_db: 10.0 * level.max(1e-20).log10(),
                clipped,
            }
        })
        .collect()
}

/// Where `template` starts in `x`, searched from `lo` to `hi`: the position and the normalised
/// correlation there.
#[must_use]
pub fn locate(x: &[f64], template: &[f64], lo: usize, hi: usize) -> Option<(usize, f64)> {
    let hi = hi.min(x.len().saturating_sub(template.len()));
    if lo >= hi || template.is_empty() {
        return None;
    }
    let et: f64 = template.iter().map(|v| v * v).sum();
    let mut best = (lo, f64::NEG_INFINITY);
    for at in lo..hi {
        let seg = &x[at..at + template.len()];
        let (mut dot, mut e) = (0.0, 0.0);
        for (s, t) in seg.iter().zip(template) {
            dot += s * t;
            e += s * s;
        }
        let s = dot / (e * et).sqrt().max(1e-12);
        if s > best.1 {
            best = (at, s);
        }
    }
    Some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_samples_at_unit_rms() {
        let a = training(7, 4_800);
        assert_eq!(a, training(7, 4_800));
        assert_ne!(a, training(8, 4_800));
        let rms = (a.iter().map(|v| v * v).sum::<f64>() / 4_800.0).sqrt();
        assert!((rms - 1.0).abs() < 1e-9, "{rms}");
    }

    #[test]
    fn clipping_reads_as_distortion_and_is_flagged() {
        let reference = training(2, 24_000);
        let level = |g: f64| -> Vec<f64> {
            reference
                .iter()
                .map(|v| (v * g).clamp(-0.99, 0.99))
                .collect()
        };
        let quiet = measure(&level(0.1), 0, &reference, &[(2_400, 21_600)], BAND)[0];
        let loud = measure(&level(1.5), 0, &reference, &[(2_400, 21_600)], BAND)[0];
        assert!(quiet.sndr_db > 40.0, "{quiet:?}");
        assert!(loud.sndr_db < 20.0, "{loud:?}");
        assert!(loud.clipped && !quiet.clipped);
    }
}
