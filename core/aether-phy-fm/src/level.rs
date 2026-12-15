//! The far station calibrates the level (ADR-0117): Stage 1's ladder and its judgement, Stage
//! 2's two-level probe and its control law.
//!
//! The port of `model/aether_model/fm/level.py`. Levels are dB of the modem's drive.

use crate::numeric::polyfit;

/// The ladder's steps.
pub const STEPS: usize = 11;
/// Between steps, dB.
pub const STEP_DB: f64 = 3.0;
/// One step's length, seconds.
pub const STEP_S: f64 = 0.25;
/// The ladder's air, seconds.
pub const LADDER_S: f64 = STEPS as f64 * STEP_S;
/// The level is put this far under the best step.
pub const BACK_OFF_DB: f64 = 1.0;
const KNEE_DB: f64 = 1.0;
const UNREAD_DB: f64 = 0.0;
const AGC_GAIN: f64 = 0.25;
const AGC_SPREAD_DB: f64 = 3.0;
const COMPRESSED_STEPS: usize = 4;
const COMPRESSED_KNEE_DB: f64 = 2.0;
const LEVELLED_SLOPE: f64 = 0.2;
/// A step with this share of its samples clipped is the receiver's ADC clipping.
pub const CLIP_SHARE: f64 = 1e-3;
/// A call's second try, and an acceptance answering a try heard again, go this much louder.
pub const RETRY_UP_DB: f64 = 9.0;
/// Stage 2's frames go this far either side of the level, by parity.
pub const PROBE_DB: f64 = 1.5;
/// Δ's step on the air, dB.
pub const DELTA_STEP_DB: f64 = 0.25;
/// The data frames one step of Stage 2's rate limits stands for (ADR-0151 §2.6): a Δ measured
/// over a room of 22 frames is steadier, and its exchange three times as long, so the limits
/// scale with the room and the level climbs as fast in time.
pub const FRAMES_A_STEP: usize = 6;
const DELTA_BITS: i32 = 6;

/// What the received level names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Nothing.
    None,
    /// Compressed at the sender.
    Compressed,
    /// An AGC at the receiver.
    Agc,
    /// The receiver's own sound card clipped.
    Clipping,
}

/// `STEPS` levels `step` apart around `centre`, moved down so the top step is no higher than
/// the ceiling.
#[must_use]
pub fn ladder_levels(centre: f64, ceiling: f64, step: f64) -> Vec<f64> {
    let offsets: Vec<f64> = (0..STEPS)
        .map(|k| (k as f64 - (STEPS - 1) as f64 / 2.0) * step)
        .collect();
    let top = centre + offsets[STEPS - 1];
    let shift = (ceiling - top).min(0.0);
    offsets.iter().map(|o| centre + o + shift).collect()
}

/// Stage 1's decision.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Judgement {
    /// Where the far station puts the sender's level.
    pub level: f64,
    /// The SNDR at the parabola's peak through the best step.
    pub sndr_db: f64,
    /// What the received level names.
    pub fault: Fault,
}

/// Stage 1's decision from the steps' SNDR: the parabola's vertex through the best step and
/// its neighbours, [`BACK_OFF_DB`] under, and the fault the received level names.
#[must_use]
pub fn judge_ladder(
    levels: &[f64],
    sndr: &[f64],
    heard_db: Option<&[f64]>,
    heard_clip: Option<&[f64]>,
) -> Judgement {
    let s: Vec<f64> = sndr
        .iter()
        .map(|&v| if v.is_finite() { v } else { -30.0 })
        .collect();
    // numpy's argmax: the first of equal maxima
    let mut i = 0;
    for (k, &v) in s.iter().enumerate() {
        if v > s[i] {
            i = k;
        }
    }
    let step = if levels.len() > 1 {
        (levels[levels.len() - 1] - levels[0]) / (levels.len() - 1) as f64
    } else {
        STEP_DB
    };
    let mut fault = Fault::None;
    if heard_clip.is_some_and(|c| c.iter().copied().fold(f64::MIN, f64::max) >= CLIP_SHARE) {
        fault = Fault::Clipping;
    } else if let Some(h) = heard_db {
        fault = levelled(levels, &s, h, i);
    }
    let (mut level, mut peak) = (levels[i], s[i]);
    if 0 < i && i < s.len() - 1 {
        let (a, b, c) = (s[i - 1], s[i], s[i + 1]);
        let den = a - 2.0 * b + c;
        if den < 0.0 {
            let x = (0.5 * (a - c) / den).clamp(-0.5, 0.5);
            level = levels[i] + x * step;
            peak = b - 0.25 * (a - c) * x;
        }
    }
    Judgement {
        level: level - BACK_OFF_DB,
        sndr_db: peak,
        fault,
    }
}

fn levelled(lv: &[f64], s: &[f64], h: &[f64], best: usize) -> Fault {
    let mut sorted = s.to_vec();
    sorted.sort_by(f64::total_cmp);
    let second = sorted[sorted.len().saturating_sub(2)];
    let top: Vec<usize> = (0..s.len())
        .filter(|&k| s[k] >= second - COMPRESSED_KNEE_DB && h[k].is_finite())
        .collect();
    if top.len() >= COMPRESSED_STEPS {
        let x: Vec<f64> = top.iter().map(|&k| lv[k]).collect();
        let y: Vec<f64> = top.iter().map(|&k| h[k]).collect();
        if polyfit(&x, &y, 1, None)[0] < LEVELLED_SLOPE {
            return Fault::Compressed;
        }
    }
    let max = s.iter().copied().fold(f64::MIN, f64::max);
    let rising: Vec<usize> = (0..s.len())
        .filter(|&k| k < best && s[k] < max - KNEE_DB && s[k] > UNREAD_DB && h[k].is_finite())
        .collect();
    if rising.len() >= 3 {
        let expect: Vec<f64> = rising
            .iter()
            .map(|&k| 10.0 * (1.0 + 10f64.powf(s[k] / 10.0)).log10())
            .collect();
        let lo = expect.iter().copied().fold(f64::MAX, f64::min);
        let hi = expect.iter().copied().fold(f64::MIN, f64::max);
        if hi - lo >= AGC_SPREAD_DB {
            let y: Vec<f64> = rising.iter().map(|&k| h[k]).collect();
            if polyfit(&expect, &y, 1, None)[0] < AGC_GAIN {
                return Fault::Agc;
            }
        }
    }
    Fault::None
}

/// Δ as the answer carries it: 0.25 dB steps in six signed bits.
#[must_use]
pub fn quantise_delta(delta: f64) -> f64 {
    let top = f64::from(2i32.pow((DELTA_BITS - 1) as u32) - 1) * DELTA_STEP_DB;
    ((delta / DELTA_STEP_DB).round_ties_even() * DELTA_STEP_DB).clamp(-top - DELTA_STEP_DB, top)
}

/// The Δ a receiver reports: the mean SNDR of the high frames less the low ones'.
#[must_use]
pub fn measure_delta(high: &[f64], low: &[f64]) -> Option<f64> {
    if high.is_empty() || low.is_empty() {
        return None;
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    Some(quantise_delta(mean(high) - mean(low)))
}

/// Stage 2's control law (§2.3).
#[derive(Debug, Clone, PartialEq)]
pub struct LevelLoop {
    /// The level now.
    pub level: f64,
    /// Where Stage 1 put it.
    pub calibrated: f64,
    /// The highest a frame may go.
    pub ceiling: f64,
    /// The loop's gain.
    pub mu: f64,
    /// Δ inside this changes nothing.
    pub deadband: f64,
    /// The most it rises an answer.
    pub up: f64,
    /// The most it falls an answer.
    pub down: f64,
    /// How far from the calibrated level it may wander.
    pub window: f64,
}

impl LevelLoop {
    /// A loop at `level`, calibrated there, under `ceiling`.
    #[must_use]
    pub fn new(level: f64, calibrated: f64, ceiling: f64) -> Self {
        let mut l = Self {
            level,
            calibrated,
            ceiling,
            mu: 0.5,
            deadband: 0.5,
            up: 0.5,
            down: 1.0,
            window: 6.0,
        };
        l.level = l.bound(level);
        l
    }

    fn bound(&self, d: f64) -> f64 {
        d.clamp(self.calibrated - self.window, self.calibrated + self.window)
            .min(self.ceiling - PROBE_DB)
    }

    /// Frame `index` of a transmission: odd frames high, even frames low.
    #[must_use]
    pub fn frame_level(&self, index: usize) -> f64 {
        self.level + if index % 2 == 1 { PROBE_DB } else { -PROBE_DB }
    }

    /// The level after an answer reporting `delta`, measured over six data frames.
    pub fn update(&mut self, delta: Option<f64>, frozen: bool) -> f64 {
        self.update_over(delta, frozen, FRAMES_A_STEP)
    }

    /// The level after an answer reporting `delta` measured over `frames` data frames: the
    /// rate limits are per [`FRAMES_A_STEP`] of them.
    pub fn update_over(&mut self, delta: Option<f64>, frozen: bool, frames: usize) -> f64 {
        let Some(delta) = delta else {
            return self.level;
        };
        if frozen || delta.abs() <= self.deadband {
            return self.level;
        }
        #[allow(clippy::cast_precision_loss)]
        let n = frames.div_ceil(FRAMES_A_STEP).max(1) as f64;
        let step = (self.mu * delta).clamp(-self.down * n, self.up * n);
        self.level = self.bound(self.level + step);
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_peaked_ladder_is_read_at_its_vertex_less_the_back_off() {
        let levels = ladder_levels(-12.0, -3.0, STEP_DB);
        let sndr: Vec<f64> = levels
            .iter()
            .map(|l| 30.0 - 0.1 * (l + 20.0).powi(2))
            .collect();
        let j = judge_ladder(&levels, &sndr, None, None);
        assert!((j.level - (-21.0)).abs() < 0.6, "{j:?}");
        assert_eq!(j.fault, Fault::None);
    }

    #[test]
    fn the_loop_moves_by_half_delta_within_its_limits() {
        let mut l = LevelLoop::new(-20.0, -20.0, -3.0);
        assert!((l.update(Some(0.8), false) - (-19.6)).abs() < 1e-12);
        assert!((l.update(Some(-5.0), false) - (-20.6)).abs() < 1e-12);
        assert!((l.update(Some(0.4), false) - (-20.6)).abs() < 1e-12);
        assert!((quantise_delta(0.37) - 0.25).abs() < 1e-12);
        assert!((quantise_delta(100.0) - 7.75).abs() < 1e-12);
    }
}
