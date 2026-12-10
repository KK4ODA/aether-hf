//! What the far station measures in each step of a ladder: the SNDR against the known signal,
//! the level it arrived at, and whether its own sound card clipped (ADR-0117 §2.2).
//!
//! The SNDR is the received signal's power that a linear filter of the sent signal explains,
//! over the rest. The filter (a least-squares fit of a few milliseconds) takes up the radios'
//! emphasis, their filters and the path, so what is left is noise and the limiter's
//! distortion: what a receiver's equaliser cannot undo either. Both are kept to the signal's
//! band first, so hiss outside it is not counted.

#![allow(clippy::many_single_char_names)] // the signal-processing literature's x, y, h, a, b

use crate::plan::FS;

/// The fitted filter's length: 3.3 ms, longer than the in-band ring of a 300 Hz high-pass and
/// a 750 µs de-emphasis.
pub const TAPS: usize = 160;
/// Where in the filter the signal's own delay sits: taps before it take up a filter that leads.
const LEAD_TAPS: usize = 48;
/// The ridge on the fit's diagonal, as a share of its mean.
const RIDGE: f64 = 1e-6;
/// Left out at each end of a step: the level changes there, and the filters ring.
pub const TRIM_S: f64 = 0.01;

/// A step as the far station measured it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// Signal to noise and distortion, dB.
    pub sndr_db: f64,
    /// The level the step arrived at in the band, dBFS RMS.
    pub level_dbfs: f64,
    /// A sample at full scale: this station's sound card clipped.
    pub clipped: bool,
}

/// A linear-phase band-pass, Blackman-windowed, `n` taps (odd).
#[must_use]
pub fn bandpass(band: (f64, f64), n: usize) -> Vec<f64> {
    let m = (n - 1) as f64;
    let (lo, hi) = (band.0 / f64::from(FS), band.1 / f64::from(FS));
    (0..n)
        .map(|i| {
            let k = i as f64 - m / 2.0;
            let ideal = if k == 0.0 {
                2.0 * (hi - lo)
            } else {
                let pk = std::f64::consts::PI * k;
                ((std::f64::consts::TAU * hi * k).sin() - (std::f64::consts::TAU * lo * k).sin())
                    / pk
            };
            let x = std::f64::consts::TAU * i as f64 / m;
            ideal * (0.42 - 0.5 * x.cos() + 0.08 * (2.0 * x).cos())
        })
        .collect()
}

/// `x` through `h`, aligned so output `n` is input `n` (the filter's delay taken out); the ends
/// see zeros beyond the input.
#[must_use]
pub fn filter(x: &[f64], h: &[f64]) -> Vec<f64> {
    let half = h.len() / 2;
    (0..x.len())
        .map(|n| {
            let mut acc = 0.0;
            for (k, hk) in h.iter().enumerate() {
                let i = n + half;
                if i >= k && i - k < x.len() {
                    acc += hk * x[i - k];
                }
            }
            acc
        })
        .collect()
}

/// Where `template` starts in `x`, searched from `from` to `to`: the position and the
/// normalised correlation there. Coarse on every fourth sample, then exact around the best.
#[must_use]
pub fn locate(x: &[f32], template: &[f32], from: usize, to: usize) -> Option<(usize, f64)> {
    let to = to.min(x.len().saturating_sub(template.len()));
    if from >= to || template.is_empty() {
        return None;
    }
    let energy_t: f64 = template.iter().map(|v| f64::from(*v).powi(2)).sum();
    let score = |at: usize, step: usize| -> f64 {
        let mut dot = 0.0;
        let mut energy = 0.0;
        let mut j = 0;
        while j < template.len() {
            let a = f64::from(x[at + j]);
            dot += a * f64::from(template[j]);
            energy += a * a;
            j += step;
        }
        dot / (energy * energy_t / step as f64).sqrt().max(1e-12)
    };
    let mut best = (from, f64::MIN);
    let mut at = from;
    while at < to {
        let s = score(at, 4);
        if s > best.1 {
            best = (at, s);
        }
        at += 4;
    }
    let (centre, _) = best;
    let mut fine = (centre, f64::MIN);
    for at in centre.saturating_sub(4).max(from)..(centre + 5).min(to) {
        let s = score(at, 1);
        if s > fine.1 {
            fine = (at, s);
        }
    }
    Some(fine)
}

/// Solve `a x = b` for a small dense symmetric system, by Gaussian elimination with partial
/// pivoting. `None` when it is singular.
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

/// SNDR of `y` against `x`, both kept to the band and aligned so `y[m]` follows `x[m]`; `x` is
/// longer by `TAPS` samples, `LEAD_TAPS` of them before `y`'s first.
fn fitted_sndr(y: &[f64], x: &[f64]) -> f64 {
    let m = y.len();
    let at = |n: usize, k: usize| x[n + TAPS - 1 - k];
    // the covariance method, exactly: the first row directly, then each diagonal from the
    // element before it, with the sample that enters and the one that leaves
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
    // the signal fills a tenth of the band the taps can describe, so the system is nearly
    // singular, and rounding in the solve cost one step of one seed 4 dB; a small ridge on the
    // diagonal steadies it and changes the fit inside the band by nothing measurable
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
    // a fit of TAPS values takes that many of the noise's degrees of freedom with it
    let error = error * m as f64 / (m.saturating_sub(TAPS)).max(1) as f64;
    10.0 * (signal / error.max(1e-30)).log10()
}

/// Measure each step of a ladder whose unit-level signal `reference` starts at `start` in `rx`.
/// `steps` are sample ranges of the reference; `band` is the profile's.
#[must_use]
pub fn measure(
    rx: &[f32],
    start: usize,
    reference: &[f32],
    steps: &[(usize, usize)],
    band: (f64, f64),
) -> Vec<Reading> {
    let h = bandpass(band, 255);
    let trim = (TRIM_S * f64::from(FS)) as usize;
    steps
        .iter()
        .map(|&(a, b)| {
            let (a, b) = (a + trim, b.saturating_sub(trim));
            if b <= a + TAPS * 4 || start + b > rx.len() || a < TAPS {
                return Reading {
                    sndr_db: f64::NAN,
                    level_dbfs: f64::NAN,
                    clipped: false,
                };
            }
            let raw = &rx[start + a..start + b];
            let clipped = raw.iter().any(|v| v.abs() >= 0.98);
            // filter with margins so the band-pass has settled over the kept span
            let margin = h.len();
            let lo = (start + a).saturating_sub(margin);
            let hi = (start + b + margin).min(rx.len());
            let y_all: Vec<f64> = rx[lo..hi].iter().map(|v| f64::from(*v)).collect();
            let y_band = filter(&y_all, &h);
            let y = &y_band[start + a - lo..start + b - lo];
            let x_lo = (a + LEAD_TAPS + 1).saturating_sub(TAPS + margin);
            let x_hi = (b + LEAD_TAPS + margin).min(reference.len());
            let x_all: Vec<f64> = reference[x_lo..x_hi]
                .iter()
                .map(|v| f64::from(*v))
                .collect();
            let x_band = filter(&x_all, &h);
            // x[n + TAPS - 1 - k] is the reference LEAD_TAPS + n - k samples ahead of y's start
            let first = a + LEAD_TAPS + 1 - TAPS - x_lo;
            let x = &x_band[first..first + y.len() + TAPS - 1];
            let level = y.iter().map(|v| v * v).sum::<f64>() / y.len() as f64;
            Reading {
                sndr_db: fitted_sndr(y, x),
                level_dbfs: 10.0 * level.max(1e-20).log10(),
                clipped,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::training::{VOICE, training};

    fn noise(n: usize, seed: u64, rms: f64) -> Vec<f64> {
        let mut rng = crate::level::training::SplitMix64::new(seed);
        // a sum of uniforms, close enough to Gaussian for a level
        (0..n)
            .map(|_| {
                let s: f64 = (0..12)
                    .map(|_| (rng.next_u64() >> 11) as f64 / (1u64 << 53) as f64)
                    .sum();
                (s - 6.0) * rms
            })
            .collect()
    }

    #[test]
    fn a_known_snr_through_a_filter_and_a_delay_reads_back() {
        let n = 48_000;
        let reference = training(VOICE, 11, n);
        // the path: a delay, a one-pole low-pass (a de-emphasis' kind of tilt), a gain
        let delay = 1_234;
        let mut path = vec![0.0f64; n + delay];
        let mut state = 0.0;
        for i in 0..n {
            state = 0.7 * state + 0.3 * f64::from(reference[i]);
            path[i + delay] = 0.2 * state;
        }
        let signal_rms = (path.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
        for snr_db in [10.0, 20.0, 30.0] {
            let noise_rms = signal_rms / 10f64.powf(snr_db / 20.0);
            let w = noise(path.len(), 5, noise_rms);
            let rx: Vec<f32> = path.iter().zip(&w).map(|(s, v)| (s + v) as f32).collect();
            let (found, corr) = locate(&rx, &reference[..4_800], 0, 4_000).unwrap();
            assert!(
                found.abs_diff(delay) <= 3,
                "{found} against {delay}, {corr}"
            );
            let steps = [(4_800, 16_800), (16_800, 28_800)];
            let readings = measure(&rx, found, &reference, &steps, VOICE.band);
            for r in readings {
                // white noise over the whole band, measured in the signal's band: the band
                // keeps the noise's share inside it, so the reading is a little higher
                let in_band = 10.0 * (24_000.0 / (VOICE.band.1 - VOICE.band.0)).log10();
                let expected = snr_db + in_band;
                assert!(
                    (r.sndr_db - expected).abs() < 1.5,
                    "{snr_db}: read {} expected {expected}",
                    r.sndr_db
                );
                assert!(!r.clipped);
            }
        }
    }

    #[test]
    fn clipping_reads_as_distortion_and_is_flagged() {
        let n = 24_000;
        let reference = training(VOICE, 2, n);
        let level = |g: f32| -> Vec<f32> {
            reference
                .iter()
                .map(|v| (v * g).clamp(-0.99, 0.99))
                .collect()
        };
        let quiet = measure(&level(0.1), 0, &reference, &[(2_400, 21_600)], VOICE.band)[0];
        let loud = measure(&level(1.5), 0, &reference, &[(2_400, 21_600)], VOICE.band)[0];
        assert!(quiet.sndr_db > 40.0, "{quiet:?}");
        assert!(loud.sndr_db < 20.0, "{loud:?}");
        assert!(loud.clipped && !quiet.clipped);
        assert!(loud.level_dbfs > quiet.level_dbfs + 15.0);
    }
}
