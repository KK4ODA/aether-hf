//! Aether FM's preamble detector (ADR-0116 §4.4, §8; the model's `aether_model.fm.detect`).
//!
//! The detector correlates the receiver's baseband (the matched filter applied, `sps` samples
//! a symbol) against the preamble's two sync periods at symbol spacing and normalises by the
//! energy read there:
//!
//! `ρ²(d) = |Σₖ z[d + k·sps]·conj(s[k])|² / (128 · Σₖ |z[d + k·sps]|²)`, `k = 0 … 127`.
//!
//! ρ² is 1 for a clean preamble and on noise alone an exponential variable of mean 1/128. A
//! candidate reaches [`THRESHOLD`] and is the largest within [`HOLD_SYMBOLS`] either side.

use crate::Complex64;
use crate::numeric::peak;
use crate::scfde::ScFde;

/// ρ² a candidate needs.
pub const THRESHOLD: f64 = 0.25;
/// A candidate is the largest ρ² this many symbols either side.
pub const HOLD_SYMBOLS: usize = 128;
/// The least mean power a baseband sample counts with (−90 dB under full scale), so exact
/// zeros (a closed squelch, a muted input) read as ρ² near 0, not a ratio of rounding errors.
pub const QUIET: f64 = 1e-9;

/// A preamble found: where its audio began (audio samples, fractional) and its ρ².
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Detection {
    /// The audio sample where the transmission began.
    pub start: f64,
    /// Its ρ².
    pub rho2: f64,
}

/// ρ² at every baseband sample whose two sync periods lie inside `z`.
#[must_use]
pub fn correlation(sc: &ScFde, z: &[Complex64]) -> Vec<f64> {
    let sps = sc.sps();
    let sync = sc.sync();
    let n = 2 * sync.len();
    let span = (n - 1) * sps + 1;
    if z.len() < span {
        return Vec::new();
    }
    (0..=z.len() - span)
        .map(|d| {
            let mut c = Complex64::new(0.0, 0.0);
            let mut e = 0.0;
            for k in 0..n {
                let v = z[d + k * sps];
                c += v * sync[k % sync.len()].conj();
                e += v.norm_sqr();
            }
            let nf = n as f64;
            (c.norm_sqr() / (nf * e.max(nf * QUIET))).clamp(0.0, 1.0)
        })
        .collect()
}

/// Samples whose ρ² reaches `threshold` and is the largest within the hold either side (the
/// first of equal values).
#[must_use]
pub fn candidates(rho2: &[f64], sps: usize, threshold: f64) -> Vec<usize> {
    let hold = HOLD_SYMBOLS * sps;
    let mut out = Vec::new();
    for (i, &v) in rho2.iter().enumerate() {
        if v < threshold {
            continue;
        }
        let lo = i.saturating_sub(hold);
        let hi = (i + hold + 1).min(rho2.len());
        let mut best = lo;
        for k in lo..hi {
            if rho2[k] > rho2[best] {
                best = k;
            }
        }
        if best == i {
            out.push(i);
        }
    }
    out
}

/// Every preamble in `audio`, offline.
#[must_use]
pub fn detect(sc: &ScFde, audio: &[f64], threshold: f64) -> Vec<Detection> {
    let z = sc.baseband(audio);
    let rho2 = correlation(sc, &z);
    let delay = (sc.taps_len() - 1) as f64;
    let guard = sc.params().guard as f64;
    candidates(&rho2, sc.sps(), threshold)
        .into_iter()
        .map(|i| {
            let lo = i.saturating_sub(1);
            let hi = (i + 2).min(rho2.len());
            let at = lo as f64 + peak(&rho2[lo..hi]);
            Detection {
                start: (at - delay - guard * sc.sps() as f64) * sc.decimation() as f64,
                rho2: rho2[i],
            }
        })
        .collect()
}
