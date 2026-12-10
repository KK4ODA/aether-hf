//! The training signal a level ladder is made of: 16-QAM on one carrier, root-raised-cosine
//! shaped. It has the data's spectrum and peaks; a tone would mislead the radio's limiter
//! (ADR-0117 §2.2). Both stations make the same samples from the same seed, so the far station
//! knows exactly what was sent.

use crate::plan::FS;

/// A profile's signal: its symbol rate and centre, and the band its measurement looks in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Symbols a second.
    pub rate: f64,
    /// Carrier, hertz.
    pub centre: f64,
    /// The band the measurement keeps, hertz.
    pub band: (f64, f64),
}

/// Through the radio's microphone path (a data jack at 1200): `tools/fm_bench.py`'s `voice`.
pub const VOICE: Profile = Profile {
    rate: 2000.0,
    centre: 1650.0,
    band: (450.0, 2850.0),
};

/// Through a 9600 data port: `tools/fm_bench.py`'s `flat`.
pub const FLAT: Profile = Profile {
    rate: 4000.0,
    centre: 2700.0,
    band: (300.0, 5100.0),
};

/// The profile a settings name chooses.
#[must_use]
pub fn profile(name: &str) -> Profile {
    if name == "flat" { FLAT } else { VOICE }
}

/// The roll-off of the root-raised-cosine pulse.
const ALPHA: f64 = 0.2;
/// Symbols the pulse spans on each side of its centre.
const SPAN: usize = 8;

/// `SplitMix64`: a small generator both ends (and the Python model) reproduce exactly.
#[derive(Debug, Clone)]
pub struct SplitMix64(u64);

impl SplitMix64 {
    /// Start from `seed`.
    #[must_use]
    pub fn new(seed: u64) -> Self {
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
    let n = 2 * SPAN * sps + 1;
    let centre = (SPAN * sps) as f64;
    let mut taps: Vec<f64> = (0..n)
        .map(|i| {
            let t = (i as f64 - centre) / sps as f64;
            if t.abs() < 1e-12 {
                1.0 - ALPHA + 4.0 * ALPHA / std::f64::consts::PI
            } else if ((4.0 * ALPHA * t).abs() - 1.0).abs() < 1e-9 {
                let a = std::f64::consts::PI / (4.0 * ALPHA);
                ALPHA / std::f64::consts::SQRT_2
                    * ((1.0 + 2.0 / std::f64::consts::PI) * a.sin()
                        + (1.0 - 2.0 / std::f64::consts::PI) * a.cos())
            } else {
                let pi_t = std::f64::consts::PI * t;
                ((pi_t * (1.0 - ALPHA)).sin() + 4.0 * ALPHA * t * (pi_t * (1.0 + ALPHA)).cos())
                    / (pi_t * (1.0 - (4.0 * ALPHA * t).powi(2)))
            }
        })
        .collect();
    let energy: f64 = taps.iter().map(|x| x * x).sum();
    for tap in &mut taps {
        *tap /= energy.sqrt();
    }
    taps
}

/// `samples` of the training signal for `seed`, at unit RMS.
#[must_use]
pub fn training(profile: Profile, seed: u64, samples: usize) -> Vec<f32> {
    let sps = (f64::from(FS) / profile.rate).round() as usize;
    let pulse = rrc(sps);
    let lead = SPAN * sps;
    let total = samples + 2 * lead;
    let symbols = total / sps + 1;
    let mut rng = SplitMix64::new(seed);
    let level = |bits: u64| -> f64 {
        // Gray order: 00 −3, 01 −1, 11 +1, 10 +3
        match bits & 3 {
            0 => -3.0,
            1 => -1.0,
            3 => 1.0,
            _ => 3.0,
        }
    };
    let mut i_line = vec![0.0f64; total + pulse.len()];
    let mut q_line = vec![0.0f64; total + pulse.len()];
    for k in 0..symbols {
        let draw = rng.next_u64();
        let (a, b) = (level(draw), level(draw >> 2));
        let at = k * sps;
        for (j, p) in pulse.iter().enumerate() {
            if at + j < i_line.len() {
                i_line[at + j] += a * p;
                q_line[at + j] += b * p;
            }
        }
    }
    let w = std::f64::consts::TAU * profile.centre / f64::from(FS);
    let x: Vec<f64> = (0..samples)
        .map(|n| {
            let m = n + 2 * lead;
            let phase = w * n as f64;
            i_line[m] * phase.cos() - q_line[m] * phase.sin()
        })
        .collect();
    let rms = (x.iter().map(|v| v * v).sum::<f64>() / samples.max(1) as f64).sqrt();
    x.iter().map(|v| (v / rms.max(1e-12)) as f32).collect()
}

/// How far the signal's highest peak stands over its RMS, dB.
#[must_use]
pub fn crest_db(x: &[f32]) -> f64 {
    let rms = (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt();
    let peak = x.iter().fold(0f32, |m, v| m.max(v.abs()));
    20.0 * (f64::from(peak) / rms.max(1e-12)).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_seed_gives_the_same_samples_and_another_seed_others() {
        let a = training(VOICE, 7, 4_800);
        let b = training(VOICE, 7, 4_800);
        let c = training(VOICE, 8, 4_800);
        assert_eq!(a, b);
        assert_ne!(a, c);
        let rms = (a.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / 4_800.0).sqrt();
        assert!((rms - 1.0).abs() < 1e-6, "{rms}");
    }

    #[test]
    fn its_energy_lies_in_the_profiles_band_with_a_data_signals_crest() {
        for p in [VOICE, FLAT] {
            let x = training(p, 3, 48_000);
            // energy by a direct DFT at a few frequencies: inside the band against outside
            let power = |f: f64| {
                let w = std::f64::consts::TAU * f / 48_000.0;
                let (mut re, mut im) = (0.0, 0.0);
                for (n, v) in x.iter().enumerate() {
                    re += f64::from(*v) * (w * n as f64).cos();
                    im += f64::from(*v) * (w * n as f64).sin();
                }
                re * re + im * im
            };
            let inside = power(p.centre) + power(p.centre + p.rate * 0.3);
            let outside = power(p.band.1 + 600.0) + power((p.band.0 - 250.0).max(50.0));
            assert!(inside > 1000.0 * outside, "{p:?}: {inside} {outside}");
            let crest = crest_db(&x);
            assert!((5.0..11.0).contains(&crest), "{crest}");
        }
    }
}
