//! The model's numerical helpers, as the model computes them (`aether_model.fm.waveform`,
//! `aether_model.fm.signals`): sequences, filters, fits, interpolation and medians.

use std::f64::consts::PI;

use rustfft::num_complex::Complex64;

/// A Chu (Zadoff–Chu, even length) sequence: constant amplitude, ideal periodic
/// autocorrelation. `exp(−jπ·root·n²/length)`.
#[must_use]
pub fn chu(length: usize, root: u64) -> Vec<Complex64> {
    (0..length as u64)
        .map(|n| {
            // n² mod 2·length keeps the angle small without changing it
            let m = (root * n * n) % (2 * length as u64);
            Complex64::from_polar(1.0, -PI * m as f64 / length as f64)
        })
        .collect()
}

/// A root-raised-cosine filter of roll-off `alpha`, `sps` samples a symbol, `span` symbols each
/// side, unit energy.
#[must_use]
pub fn rrc_taps(alpha: f64, sps: usize, span: usize) -> Vec<f64> {
    let half = (span * sps) as i64;
    let mut h: Vec<f64> = (-half..=half)
        .map(|i| {
            let t = i as f64 / sps as f64;
            if t.abs() < 1e-12 {
                1.0 - alpha + 4.0 * alpha / PI
            } else if alpha > 0.0 && ((4.0 * alpha * t).abs() - 1.0).abs() < 1e-9 {
                (alpha / 2f64.sqrt())
                    * ((1.0 + 2.0 / PI) * (PI / (4.0 * alpha)).sin()
                        + (1.0 - 2.0 / PI) * (PI / (4.0 * alpha)).cos())
            } else {
                ((PI * t * (1.0 - alpha)).sin() + 4.0 * alpha * t * (PI * t * (1.0 + alpha)).cos())
                    / (PI * t * (1.0 - (4.0 * alpha * t).powi(2)))
            }
        })
        .collect();
    let energy: f64 = h.iter().map(|v| v * v).sum::<f64>().sqrt();
    for v in &mut h {
        *v /= energy;
    }
    h
}

/// numpy's median: the middle value, or the mean of the two middle values.
#[must_use]
pub fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n % 2 == 1 {
        v[n / 2]
    } else {
        f64::midpoint(v[n / 2 - 1], v[n / 2])
    }
}

/// The fractional position of the largest value (the first of equals), by a parabola through
/// it and its neighbours.
#[must_use]
pub fn peak(c: &[f64]) -> f64 {
    let mut i = 0;
    for (k, &v) in c.iter().enumerate() {
        if v > c[i] {
            i = k;
        }
    }
    if i > 0 && i + 1 < c.len() {
        let (a, b, d) = (c[i - 1], c[i], c[i + 1]);
        let den = a - 2.0 * b + d;
        if den < 0.0 {
            return i as f64 + 0.5 * (a - d) / den;
        }
    }
    i as f64
}

/// Least squares of a polynomial of `degree` (1 or 2) through the points, each residual
/// weighted by `weight` (numpy's `polyfit(x, y, degree, w=weight)`). Highest power first.
#[must_use]
pub fn polyfit(x: &[f64], y: &[f64], degree: usize, weight: Option<&[f64]>) -> Vec<f64> {
    let m = degree + 1;
    // the normal equations of the weighted problem, in centred columns for conditioning
    let mut a = vec![vec![0.0; m]; m];
    let mut b = vec![0.0; m];
    for (k, (&xi, &yi)) in x.iter().zip(y).enumerate() {
        let w = weight.map_or(1.0, |w| w[k]);
        let w2 = w * w;
        let powers: Vec<f64> = (0..m).map(|p| xi.powi((degree - p) as i32)).collect();
        for r in 0..m {
            b[r] += w2 * powers[r] * yi;
            for c in 0..m {
                a[r][c] += w2 * powers[r] * powers[c];
            }
        }
    }
    solve(a, b)
}

/// Gaussian elimination with partial pivoting.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for col in 0..n {
        let mut pivot = col;
        for r in col + 1..n {
            if a[r][col].abs() > a[pivot][col].abs() {
                pivot = r;
            }
        }
        a.swap(col, pivot);
        b.swap(col, pivot);
        let d = a[col][col];
        if d == 0.0 {
            continue;
        }
        for r in col + 1..n {
            let f = a[r][col] / d;
            for c in col..n {
                a[r][c] -= f * a[col][c];
            }
            b[r] -= f * b[col];
        }
    }
    let mut out = vec![0.0; n];
    for r in (0..n).rev() {
        let mut s = b[r];
        for c in r + 1..n {
            s -= a[r][c] * out[c];
        }
        out[r] = if a[r][r] == 0.0 { 0.0 } else { s / a[r][r] };
    }
    out
}

/// A least-squares line through the points, refitted without those off it by more than
/// `tolerance` (or three times the median residual), three passes at most. `(slope, intercept)`.
#[must_use]
pub fn robust_line(x: &[f64], y: &[f64], tolerance: f64) -> (f64, f64) {
    let mut keep = vec![true; x.len()];
    let mut slope = 0.0;
    let mut icept = median(y);
    for _ in 0..3 {
        let kept: usize = keep.iter().filter(|&&k| k).count();
        if kept >= 2 {
            let xs: Vec<f64> = x.iter().zip(&keep).filter(|p| *p.1).map(|p| *p.0).collect();
            let ys: Vec<f64> = y.iter().zip(&keep).filter(|p| *p.1).map(|p| *p.0).collect();
            let c = polyfit(&xs, &ys, 1, None);
            slope = c[0];
            icept = c[1];
        } else if kept == 1 {
            slope = 0.0;
            icept = y[keep.iter().position(|&k| k).unwrap_or(0)];
        }
        let r: Vec<f64> = x
            .iter()
            .zip(y)
            .map(|(&xi, &yi)| (yi - (slope * xi + icept)).abs())
            .collect();
        let limit = tolerance.max(median(&r) * 3.0);
        let new: Vec<bool> = r.iter().map(|&v| v <= limit).collect();
        if new == keep {
            break;
        }
        keep = new;
    }
    (slope, icept)
}

/// numpy's `unwrap`: steps over π folded back by whole turns.
#[must_use]
pub fn unwrap(phases: &[f64]) -> Vec<f64> {
    let mut out = Vec::with_capacity(phases.len());
    let mut correction = 0.0;
    for (i, &p) in phases.iter().enumerate() {
        if i > 0 {
            let d = p - phases[i - 1];
            let mut dd = (d + PI).rem_euclid(2.0 * PI) - PI;
            #[allow(clippy::float_cmp)] // numpy compares exactly
            if dd == -PI && d > 0.0 {
                dd = PI;
            }
            if d.abs() >= PI {
                correction += dd - d;
            }
        }
        out.push(p + correction);
    }
    out
}

/// numpy's `interp` on increasing `xp`: linear, held at the ends.
#[must_use]
pub fn interp(x: f64, xp: &[f64], fp: &[f64]) -> f64 {
    if x <= xp[0] {
        return fp[0];
    }
    let last = xp.len() - 1;
    if x >= xp[last] {
        return fp[last];
    }
    let j = xp.partition_point(|&v| v <= x) - 1;
    let t = (x - xp[j]) / (xp[j + 1] - xp[j]);
    fp[j] + t * (fp[j + 1] - fp[j])
}

/// numpy's `fftfreq(n)`: bin frequencies in cycles a sample.
#[must_use]
pub fn fftfreq(n: usize) -> Vec<f64> {
    (0..n)
        .map(|k| {
            let k = if k < n.div_ceil(2) {
                k as f64
            } else {
                k as f64 - n as f64
            };
            k / n as f64
        })
        .collect()
}

/// Windowed-sinc interpolation of an oversampled signal at fractional positions (half-width
/// 8, a cos² window), indices clipped to the signal.
#[must_use]
pub fn sinc_interp(z: &[Complex64], positions: &[f64]) -> Vec<Complex64> {
    const HALF: i64 = 8;
    let last = z.len() as i64 - 1;
    positions
        .iter()
        .map(|&p| {
            let base = p.floor();
            let frac = p - base;
            let base = base as i64;
            let mut acc = Complex64::new(0.0, 0.0);
            for k in (-HALF + 1)..=HALF {
                let idx = (base + k).clamp(0, last) as usize;
                let d = frac - k as f64;
                let sinc = if d == 0.0 {
                    1.0
                } else {
                    (PI * d).sin() / (PI * d)
                };
                let w = sinc * (PI * d / (2.0 * HALF as f64)).cos().powi(2);
                acc += z[idx] * w;
            }
            acc
        })
        .collect()
}

/// A noise spectrum read from few samples a bin: a quadratic in frequency fitted to the
/// logarithm, never more than 2.3 nepers from the median, the exponential's bias put back.
#[must_use]
pub fn smooth_noise(level: &[f64], freq: &[f64], weight: Option<&[f64]>) -> Vec<f64> {
    let lv: Vec<f64> = level.iter().map(|&v| v.max(1e-12).ln()).collect();
    let mean = freq.iter().sum::<f64>() / freq.len() as f64;
    let lo = freq.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = freq.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let ptp = (hi - lo).max(1e-9);
    let f: Vec<f64> = freq.iter().map(|&v| (v - mean) / ptp).collect();
    let coef = polyfit(&f, &lv, 2, weight);
    let med = median(&lv);
    f.iter()
        .map(|&fi| {
            let fit = (coef[0] * fi + coef[1]) * fi + coef[2];
            (fit.clamp(med - 2.3, med + 2.3) + 0.5772).exp()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_median_takes_the_two_middle_values_of_an_even_count() {
        assert!((median(&[4.0, 1.0, 3.0, 2.0]) - 2.5).abs() < 1e-15);
        assert!((median(&[5.0, 1.0, 3.0]) - 3.0).abs() < 1e-15);
    }

    #[test]
    fn a_line_through_points_off_it_leaves_them_out() {
        let x: Vec<f64> = (0..8).map(f64::from).collect();
        let mut y: Vec<f64> = x.iter().map(|v| 2.0 * v + 1.0).collect();
        y[5] += 40.0;
        let (s, c) = robust_line(&x, &y, 1.0);
        assert!((s - 2.0).abs() < 1e-9 && (c - 1.0).abs() < 1e-9, "{s} {c}");
    }

    #[test]
    fn unwrap_follows_a_ramp_across_the_fold() {
        let raw: Vec<f64> = (0..20)
            .map(|k| (0.9 * f64::from(k) + PI).rem_euclid(2.0 * PI) - PI)
            .collect();
        let u = unwrap(&raw);
        for w in u.windows(2) {
            assert!((w[1] - w[0] - 0.9).abs() < 1e-12);
        }
    }

    #[test]
    fn the_chu_sequence_has_constant_amplitude() {
        for v in chu(64, 1) {
            assert!((v.norm() - 1.0).abs() < 1e-12);
        }
    }
}
