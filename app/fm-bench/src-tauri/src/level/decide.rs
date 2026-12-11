//! What the far station makes of a ladder, and how the sending station moves its level
//! (ADR-0117 §2.2 and §2.3).

use serde::Serialize;

/// The shape of a ladder's SNDR against level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Class {
    /// The normal case: a maximum inside the ladder.
    Peaked,
    /// Best at the top step: weak RF, or a level far too low.
    Rising,
    /// Best at the bottom step: overdriven everywhere.
    Falling,
    /// No maximum: an ALC ahead of the emphasis, a compressor, an AGC, a fixed-level path.
    Flat,
    /// Neither: interference or fading during the ladder.
    Irregular,
}

impl Class {
    /// Its number in a report.
    #[must_use]
    pub fn code(self) -> u8 {
        match self {
            Self::Peaked => 0,
            Self::Rising => 1,
            Self::Falling => 2,
            Self::Flat => 3,
            Self::Irregular => 4,
        }
    }

    /// The class a report's number names.
    #[must_use]
    pub fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::Peaked,
            1 => Self::Rising,
            2 => Self::Falling,
            3 => Self::Flat,
            4 => Self::Irregular,
            _ => return None,
        })
    }
}

/// What the far station chose from a ladder.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Choice {
    /// The curve's shape.
    pub class: Class,
    /// How far to move the level, dB.
    pub change_db: f64,
}

/// The back-off from the maximum (ADR-0117 §2.2).
pub const BACK_OFF_DB: f64 = 1.0;
/// A rise or fall this small between steps is the measurement's own scatter.
const SCATTER_DB: f64 = 1.5;
/// A ladder whose readings span less than this has no shape.
const FLAT_SPAN_DB: f64 = 1.0;
/// Within this of the maximum counts as on the plateau.
const PLATEAU_DB: f64 = 1.0;
/// A top step this far under the one before it, 3 dB lower, is a disturbance, not the
/// limiter: the radios of the 2026-12-10 session fell 1-3 dB a 3 dB step past their peak, a
/// hard limiter at 2.5 dB/dB falls 7.5, and the step that dropped out that night fell 12.5.
const SUDDEN_FALL_DB: f64 = 10.0;

/// Stage 1: the class and the change from a ladder's steps, `offsets` dB from the level in
/// use (ascending, equally spaced) and their SNDRs. A step not measured (NaN) makes the ladder
/// irregular.
#[must_use]
pub fn stage1(offsets: &[f64], sndr: &[f64]) -> Choice {
    let keep = Choice {
        class: Class::Irregular,
        change_db: 0.0,
    };
    if offsets.len() < 3 || offsets.len() != sndr.len() || sndr.iter().any(|v| !v.is_finite()) {
        return keep;
    }
    // a top step that dropped out is left out, and the ladder judged on the rest: taken as a
    // peak, one such step stopped a test 7 dB under its level (2026-12-10, the mountain's −10)
    let n = sndr.len();
    if n > 3 && sndr[n - 1] < sndr[n - 2] - SUDDEN_FALL_DB {
        return stage1(&offsets[..n - 1], &sndr[..n - 1]);
    }
    let (top, best) =
        sndr.iter().enumerate().fold(
            (0, f64::MIN),
            |m, (i, v)| if *v > m.1 { (i, *v) } else { m },
        );
    let worst = sndr.iter().copied().fold(f64::MAX, f64::min);
    if best - worst < FLAT_SPAN_DB {
        return Choice {
            class: Class::Flat,
            change_db: 0.0,
        };
    }
    // rising to the maximum and falling after it, give or take the scatter
    let rises = sndr[..=top].windows(2).all(|w| w[1] > w[0] - SCATTER_DB);
    let falls = sndr[top..].windows(2).all(|w| w[1] < w[0] + SCATTER_DB);
    if !(rises && falls) {
        return keep;
    }
    let last = sndr.len() - 1;
    if top == 0 {
        return Choice {
            class: Class::Falling,
            change_db: offsets[0],
        };
    }
    let plateau = top < last && sndr[top..].iter().all(|v| best - v < PLATEAU_DB);
    if plateau {
        // the knee: the lowest step already within a decibel of the maximum
        let knee = sndr
            .iter()
            .position(|v| best - v < PLATEAU_DB)
            .unwrap_or(top);
        return Choice {
            class: Class::Flat,
            change_db: offsets[knee],
        };
    }
    if top == last {
        return Choice {
            class: Class::Rising,
            change_db: offsets[last],
        };
    }
    // a parabola through the maximum and its neighbours
    let (l, c, r) = (sndr[top - 1], sndr[top], sndr[top + 1]);
    let curve = l - 2.0 * c + r;
    let shift = if curve < 0.0 {
        (0.5 * (l - r) / curve).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let step = offsets[top + 1] - offsets[top];
    Choice {
        class: Class::Peaked,
        change_db: offsets[top] + shift * step - BACK_OFF_DB,
    }
}

/// Stage 2's reading: the mean SNDR of the frames sent high less that of the frames sent low.
/// `None` when either group has no reading.
#[must_use]
pub fn stage2(offsets: &[f64], sndr: &[f64]) -> Option<f64> {
    let mean = |high: bool| {
        let v: Vec<f64> = offsets
            .iter()
            .zip(sndr)
            .filter(|(o, s)| (**o > 0.0) == high && s.is_finite())
            .map(|(_, s)| *s)
            .collect();
        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
    };
    Some(mean(true)? - mean(false)?)
}

/// The sending station's level and the rules that move it.
#[allow(clippy::struct_field_names)] // each is a level in dBFS, and says so
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Level {
    /// The level in use, dBFS RMS.
    pub now_dbfs: f64,
    /// What Stage 1 found: Stage 2 stays within `RANGE_DB` of it.
    pub calibrated_dbfs: f64,
    /// The highest level at which this station's sound card does not clip.
    pub ceiling_dbfs: f64,
}

/// Stage 2's gain.
pub const MU: f64 = 0.5;
/// Stage 2's dead band on Δ, dB.
pub const DEAD_BAND_DB: f64 = 0.5;
/// Stage 2's largest steps, dB.
pub const MOST_DOWN_DB: f64 = 1.0;
/// Up.
pub const MOST_UP_DB: f64 = 0.5;
/// Stage 2's reach either side of the calibrated level.
pub const RANGE_DB: f64 = 6.0;
/// The lowest level a ladder may move to.
pub const FLOOR_DBFS: f64 = -60.0;
/// The most one Stage 1 report may move the level.
pub const MOST_STAGE1_DB: f64 = 15.0;

impl Level {
    /// Apply a Stage 1 choice. An irregular ladder keeps the level.
    pub fn apply_stage1(&mut self, choice: Choice) -> f64 {
        let before = self.now_dbfs;
        let change = choice.change_db.clamp(-MOST_STAGE1_DB, MOST_STAGE1_DB);
        self.now_dbfs = (self.now_dbfs + change).clamp(FLOOR_DBFS, self.ceiling_dbfs);
        self.calibrated_dbfs = self.now_dbfs;
        self.now_dbfs - before
    }

    /// Apply a Stage 2 Δ: d ← d + μΔ, with the dead band, the step limits, the reach and the
    /// ceiling.
    pub fn apply_stage2(&mut self, delta_db: f64) -> f64 {
        if !delta_db.is_finite() || delta_db.abs() < DEAD_BAND_DB {
            return 0.0;
        }
        let before = self.now_dbfs;
        let step = (MU * delta_db).clamp(-MOST_DOWN_DB, MOST_UP_DB);
        self.now_dbfs = (self.now_dbfs + step)
            .clamp(
                self.calibrated_dbfs - RANGE_DB,
                self.calibrated_dbfs + RANGE_DB,
            )
            .clamp(FLOOR_DBFS, self.ceiling_dbfs);
        self.now_dbfs - before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFSETS: [f64; 6] = [-7.5, -4.5, -1.5, 1.5, 4.5, 7.5];

    /// A radio's curve: 1 dB/dB below the knee, −2.5 dB/dB above it, best `peak` dB.
    fn curve(knee: f64, peak: f64) -> Vec<f64> {
        OFFSETS
            .iter()
            .map(|o| {
                if *o < knee {
                    peak - (knee - o)
                } else {
                    peak - 2.5 * (o - knee)
                }
            })
            .collect()
    }

    #[test]
    fn a_peaked_ladder_moves_to_just_under_its_maximum() {
        for knee in [-4.0, -1.0, 0.0, 2.0, 4.0] {
            let c = stage1(&OFFSETS, &curve(knee, 25.0));
            assert_eq!(c.class, Class::Peaked, "{knee}");
            // the parabola leans to the gentle side of a lopsided peak; within 1.5 dB of it
            assert!(
                (c.change_db - (knee - BACK_OFF_DB)).abs() < 1.5,
                "{knee}: {}",
                c.change_db
            );
        }
    }

    #[test]
    fn the_ends_and_the_flat_and_the_irregular_are_told_apart() {
        assert_eq!(stage1(&OFFSETS, &curve(10.0, 25.0)).class, Class::Rising);
        assert!((stage1(&OFFSETS, &curve(10.0, 25.0)).change_db - 7.5).abs() < 1e-9);
        let falling = stage1(&OFFSETS, &curve(-12.0, 25.0));
        assert_eq!(falling.class, Class::Falling);
        assert!((falling.change_db + 7.5).abs() < 1e-9);
        let flat = stage1(&OFFSETS, &[20.0, 20.3, 19.9, 20.2, 20.1, 20.0]);
        assert_eq!(
            flat,
            Choice {
                class: Class::Flat,
                change_db: 0.0
            }
        );
        // a compressor: rising, then a plateau; the knee is where it stops rising
        let knee = stage1(&OFFSETS, &[12.0, 15.0, 18.0, 20.0, 20.2, 19.9]);
        assert_eq!(knee.class, Class::Flat);
        assert!((knee.change_db - 1.5).abs() < 1e-9);
        // the mountain's second ladder of 2026-12-10: the top step dropped out, the rest rose
        let dropped = stage1(&OFFSETS, &[-1.38, 2.21, 4.55, 7.76, 9.48, -3.06]);
        assert_eq!(dropped.class, Class::Rising);
        assert!((dropped.change_db - 4.5).abs() < 1e-9);
        // a real fall past the peak is still a peak
        let real = stage1(&OFFSETS, &[8.0, 10.5, 11.8, 11.0, 9.5, 7.0]);
        assert_eq!(real.class, Class::Peaked);
        let bumpy = stage1(&OFFSETS, &[12.0, 22.0, 13.0, 21.0, 14.0, 20.0]);
        assert_eq!(bumpy.class, Class::Irregular);
        assert_eq!(
            stage1(&OFFSETS, &[1.0, 2.0, f64::NAN, 4.0, 5.0, 6.0]).class,
            Class::Irregular
        );
    }

    #[test]
    fn stage2_settles_a_little_under_the_peak_and_keeps_its_bounds() {
        // curve: +1 dB/dB under the peak at 0, −2.5 above; the probe steps ±1.5 dB
        let sndr = |d: f64| if d < 0.0 { 25.0 + d } else { 25.0 - 2.5 * d };
        let mut level = Level {
            now_dbfs: -6.0,
            calibrated_dbfs: -6.0,
            ceiling_dbfs: 0.0,
        };
        let offsets = [-1.5, 1.5, -1.5, 1.5, -1.5, 1.5, -1.5, 1.5];
        for _ in 0..60 {
            let readings: Vec<f64> = offsets.iter().map(|o| sndr(level.now_dbfs + o)).collect();
            let delta = stage2(&offsets, &readings).unwrap();
            level.apply_stage2(delta);
        }
        // the balance point of a 1 : 2.5 curve sits 0.64 dB under the peak; the dead band
        // leaves it within a few tenths of that
        assert!(
            (-1.3..=-0.2).contains(&level.now_dbfs),
            "{}",
            level.now_dbfs
        );
        // a large Δ moves at most the step limits, and never past the ceiling or the reach
        let mut l = Level {
            now_dbfs: -1.0,
            calibrated_dbfs: -1.0,
            ceiling_dbfs: -0.5,
        };
        assert!((l.apply_stage2(10.0) - 0.5).abs() < 1e-9);
        assert!((l.apply_stage2(10.0)).abs() < 1e-9, "the ceiling");
        assert!((l.apply_stage2(-10.0) + 1.0).abs() < 1e-9);
        assert!((l.apply_stage2(0.3)).abs() < 1e-9, "the dead band");
        for _ in 0..20 {
            l.apply_stage2(-10.0);
        }
        assert!((l.now_dbfs - (l.calibrated_dbfs - RANGE_DB)).abs() < 1e-9);
    }
}
