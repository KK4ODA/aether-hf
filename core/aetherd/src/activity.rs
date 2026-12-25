// SPDX-License-Identifier: MIT OR Apache-2.0
//! Channel-access review, Gate 1 candidate C2 (bench only): is someone else on the channel?
//!
//! One reading, one floor, one memory. The reading is the median power of the last half second
//! of blocks (a crash is a block or two and does not move a median). The floor follows the
//! reading down at once and up slowly, and never up while an activity is on, so a station whose
//! level dips cannot become the noise. An activity starts when the reading clears the floor by
//! `on_db`, and lasts while it clears it by `off_db` or within a hold of that: the hold is the
//! longest gap the activity itself has shown, times 1.5, between `hold_min_s` and `hold_max_s`.
//! An activity longer than `max_active_s` is taken for the new noise.

use std::collections::VecDeque;

/// Blocks (25 ms each) whose median shows a signal that has just begun, before the short
/// reading (half a second) can.
const ONSET_BLOCKS: usize = 6;
/// How far over the floor those blocks' median must stand, at least, and in noise spreads.
const ONSET_MIN_DB: f64 = 1.5;
const ONSET_SPREADS: f64 = 2.3;
/// How long an onset holds the channel: long enough for the short reading to confirm it as
/// an activity, short enough that a static crash costs a call nothing.
const ONSET_HOLD_S: f64 = 0.6;

/// The candidate's numbers.
#[derive(Clone, Copy, Debug)]
pub struct ActivityConfig {
    /// Blocks in the reading's median.
    pub median_blocks: usize,
    /// dB the reading must clear the floor by to start an activity.
    pub on_db: f64,
    /// dB it must clear the floor by to count as still on.
    pub off_db: f64,
    /// The floor's rise when nothing is on, dB a second.
    pub rise_db_s: f64,
    /// The floor's fall toward a lower reading, dB a second: slow, so an AGC's cut is not
    /// learned as the noise and its release read as a signal.
    pub fall_db_s: f64,
    /// Least hold, seconds.
    pub hold_min_s: f64,
    /// Most hold, seconds.
    pub hold_max_s: f64,
    /// An activity this long is taken for the noise.
    pub max_active_s: f64,
    /// Seconds of listening before the first floor.
    pub settle_s: f64,
    /// Blocks in the long reading's median, which sees a signal too weak for the short one.
    pub long_blocks: usize,
    /// Least margin of the long reading over the floor that keeps an activity on, dB; the
    /// margin grows with the noise's own spread (four standard errors of the long median).
    pub long_off_db: f64,
    /// The same to start one.
    pub long_on_db: f64,
}

impl Default for ActivityConfig {
    fn default() -> Self {
        Self {
            median_blocks: 20,
            on_db: 2.0,
            off_db: 1.0,
            rise_db_s: 0.05,
            fall_db_s: 0.3,
            hold_min_s: 8.0,
            hold_max_s: 12.0,
            max_active_s: 360.0,
            settle_s: 3.0,
            long_blocks: 80,
            long_off_db: 0.3,
            long_on_db: 0.5,
        }
    }
}

/// The candidate detector.
#[derive(Clone, Debug)]
pub struct Activity {
    cfg: ActivityConfig,
    recent: VecDeque<f64>,
    long: VecDeque<f64>,
    /// The spread of one block's reading on noise, dB (learned while nothing is on).
    spread_db: f64,
    long_db: f64,
    floor: Option<f64>,
    settled_at: f64,
    first: Option<f64>,
    last_t: Option<f64>,
    /// When the current activity began, if one is on.
    since: Option<f64>,
    /// When the reading last cleared `off_db` inside the activity.
    last_on: f64,
    /// When the current gap began, if the reading is under `off_db`.
    gap_from: Option<f64>,
    longest_gap: f64,
    reading_db: f64,
    /// Until when a signal that has just begun holds the channel.
    onset_until: f64,
}

impl Activity {
    /// A detector with `cfg`.
    #[must_use]
    pub fn new(cfg: ActivityConfig) -> Self {
        Self {
            cfg,
            recent: VecDeque::with_capacity(cfg.median_blocks),
            long: VecDeque::with_capacity(cfg.long_blocks),
            spread_db: 0.6,
            long_db: f64::NEG_INFINITY,
            floor: None,
            settled_at: f64::INFINITY,
            first: None,
            last_t: None,
            since: None,
            last_on: f64::NEG_INFINITY,
            gap_from: None,
            longest_gap: 0.0,
            reading_db: f64::NEG_INFINITY,
            onset_until: f64::NEG_INFINITY,
        }
    }

    /// Forget everything: another dial.
    pub fn reset(&mut self) {
        *self = Self::new(self.cfg);
    }

    /// The median of the last `ONSET_BLOCKS` blocks: a signal that has just begun, before the
    /// short reading (half a second) can show it.
    fn onset_db(&self) -> f64 {
        let n = self.recent.len().min(ONSET_BLOCKS);
        if n < ONSET_BLOCKS {
            return f64::NEG_INFINITY;
        }
        let mut last: Vec<f64> = self.recent.iter().rev().take(n).copied().collect();
        last.sort_by(f64::total_cmp);
        f64::midpoint(last[n / 2 - 1], last[n / 2])
    }

    fn hold(&self) -> f64 {
        (1.5 * self.longest_gap).clamp(self.cfg.hold_min_s, self.cfg.hold_max_s)
    }

    /// Take one block's power (already referred to the receiver's normal gain), ending at `t`.
    pub fn feed(&mut self, power: f64, t: f64, released: bool) {
        let db = 10.0 * power.max(1e-20).log10();
        self.recent.push_back(db);
        if self.recent.len() > self.cfg.median_blocks {
            self.recent.pop_front();
        }
        let mut sorted: Vec<f64> = self.recent.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let r = sorted[sorted.len() / 2];
        self.reading_db = r;
        self.long.push_back(db);
        if self.long.len() > self.cfg.long_blocks {
            self.long.pop_front();
        }
        let mut sorted: Vec<f64> = self.long.iter().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let lr = sorted[sorted.len() / 2];
        self.long_db = lr;
        let err = 4.0 * self.spread_db / (self.cfg.long_blocks as f64).sqrt();
        let long_off = self.cfg.long_off_db.max(err);
        let long_on = self.cfg.long_on_db.max(err + 0.2);
        let dt = self.last_t.map_or(0.0, |l| (t - l).max(0.0));
        self.last_t = Some(t);
        let first = *self.first.get_or_insert(t);
        let Some(mut f) = self.floor else {
            if t - first >= self.cfg.settle_s {
                self.floor = Some(lr);
                self.settled_at = t;
            }
            return;
        };
        // the first floor is from a few seconds of noise: let it find its level a while
        let rise = if t - self.settled_at < 3.0 * self.cfg.settle_s {
            10.0 * self.cfg.rise_db_s
        } else {
            self.cfg.rise_db_s
        };
        if lr < f {
            f = lr.max(f - self.cfg.fall_db_s * dt);
        }
        if self.onset_db() >= f + ONSET_MIN_DB.max(ONSET_SPREADS * self.spread_db) {
            self.onset_until = t + ONSET_HOLD_S;
        }
        match self.since {
            None => {
                if released && r > f {
                    // the radio's audio outside the channel just fell: an AGC letting go, and
                    // what rose in the channel is the noise coming back
                    f = r;
                } else if r >= f + self.cfg.on_db
                    || (t - self.settled_at >= 3.0 * self.cfg.settle_s && lr >= f + long_on)
                {
                    self.since = Some(t);
                    self.last_on = t;
                    self.gap_from = None;
                    self.longest_gap = 0.0;
                } else {
                    if lr > f {
                        f = (f + rise * dt).min(lr);
                    }
                    // the spread of one block about the short median, on noise
                    let d = (db - r).abs() * 1.2533;
                    self.spread_db += (d - self.spread_db) * 0.002;
                }
            }
            Some(since) if released && t - since < 1.0 => {
                self.since = None;
                f = r;
            }
            Some(since) => {
                if r >= f + self.cfg.off_db || lr >= f + long_off {
                    if let Some(g) = self.gap_from.take() {
                        self.longest_gap = self.longest_gap.max(t - g);
                    }
                    self.last_on = t;
                } else if self.gap_from.is_none() {
                    self.gap_from = Some(t);
                }
                if t - self.last_on >= self.hold() {
                    self.since = None;
                } else if t - since >= self.cfg.max_active_s {
                    self.since = None;
                    f = r;
                }
            }
        }
        self.floor = Some(f);
    }

    /// Whether an activity is on as of `now`.
    #[must_use]
    pub fn busy(&self, now: f64) -> bool {
        now < self.onset_until || (self.since.is_some() && now - self.last_on < self.hold())
    }

    /// Whether a floor has been taken.
    #[must_use]
    pub fn settled(&self) -> bool {
        self.floor.is_some()
    }

    /// The reading and the floor, dB.
    #[must_use]
    pub fn levels(&self) -> (f64, f64) {
        (self.reading_db, self.floor.unwrap_or(f64::NAN))
    }

    /// The long reading and the noise's spread, dB.
    #[must_use]
    pub fn long_levels(&self) -> (f64, f64) {
        (self.long_db, self.spread_db)
    }
}

/// The radio's gain, read from its audio outside the channel: the noise there follows the
/// radio's AGC, while a signal inside the channel does not reach it. Each bin of the radio's
/// audio outside the channel that carries noise (its level on quiet within `NOISE_BINS_DB` of
/// the channel's) is averaged over a quarter second and compared with its level on quiet; the
/// lower quartile of those differences is the gain: a signal in a bin only raises it, so
/// signals in up to three bins in four do not move the reading.
#[derive(Clone, Debug, Default)]
pub struct OutsideGain {
    reference: Vec<f64>,
    channel_ref: f64,
    sums: Vec<f64>,
    channel_sum: f64,
    count: usize,
    gain_db: Option<f64>,
    last_t: Option<f64>,
}

/// Blocks averaged for one reading.
const GAIN_BLOCKS: usize = 10;
/// A bin carries noise when its level on quiet is within this of the channel's.
const NOISE_BINS_DB: f64 = 10.0;
/// A bin whose level on quiet stands more than this over the channel's holds a signal.
const SIGNAL_ABOVE_DB: f64 = 3.0;
/// Least noise-bearing bins for a reading.
const GAIN_BINS: usize = 4;
/// How fast a bin's level on quiet follows, dB a second.
const GAIN_LEARN_DB_S: f64 = 0.5;

impl OutsideGain {
    /// Take one block: the channel's median bin power and each outside bin's power (linear),
    /// at `t`; `quiet` when nothing is on, so the levels on quiet may learn.
    pub fn feed(&mut self, t: f64, channel: f64, outside: &[f64], quiet: bool) {
        if self.sums.len() != outside.len() {
            *self = Self {
                sums: vec![0.0; outside.len()],
                ..Self::default()
            };
        }
        for (s, p) in self.sums.iter_mut().zip(outside) {
            *s += p;
        }
        self.channel_sum += channel;
        self.count += 1;
        if self.count < GAIN_BLOCKS {
            return;
        }
        let n = self.count as f64;
        let db = |p: f64| 10.0 * (p / n).max(1e-20).log10();
        let levels: Vec<f64> = self.sums.iter().map(|&p| db(p)).collect();
        let channel = db(self.channel_sum);
        self.sums.iter_mut().for_each(|s| *s = 0.0);
        self.channel_sum = 0.0;
        self.count = 0;
        let dt = self.last_t.map_or(0.0, |l| (t - l).max(0.0));
        self.last_t = Some(t);
        if self.reference.is_empty() {
            self.reference = levels;
            self.channel_ref = channel;
            return;
        }
        let mut d: Vec<f64> = levels
            .iter()
            .zip(&self.reference)
            .filter(|&(_, r)| (-NOISE_BINS_DB..=SIGNAL_ABOVE_DB).contains(&(r - self.channel_ref)))
            .map(|(l, r)| l - r)
            .collect();
        self.gain_db = if d.len() >= GAIN_BINS {
            d.sort_by(f64::total_cmp);
            Some(d[d.len() / 2])
        } else {
            None
        };
        if quiet && self.gain_db.is_none_or(|g| g.abs() < 2.0) {
            let step = GAIN_LEARN_DB_S * dt;
            for (r, l) in self.reference.iter_mut().zip(&levels) {
                *r += (l - *r).clamp(-step, step);
            }
            self.channel_ref += (channel - self.channel_ref).clamp(-step, step);
        }
    }

    /// The gain against the levels on quiet, dB, when enough bins carry noise.
    #[must_use]
    pub fn gain_db(&self) -> Option<f64> {
        self.gain_db
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(a: &mut Activity, from: f64, to: f64, level: impl Fn(f64) -> f64) -> Vec<(f64, bool)> {
        let mut out = Vec::new();
        let mut t = from;
        while t < to {
            t += 0.025;
            a.feed(10f64.powf(level(t) / 10.0), t, false);
            out.push((t, a.busy(t)));
        }
        out
    }

    #[test]
    fn a_long_signal_with_dips_stays_busy_and_does_not_become_the_floor() {
        let mut a = Activity::new(ActivityConfig::default());
        run(&mut a, 0.0, 30.0, |_| -20.0);
        // +4 dB with a dip to +0.5 dB every 5 s for a second
        let out = run(&mut a, 30.0, 300.0, |t| {
            if (t % 5.0) < 1.0 { -19.5 } else { -16.0 }
        });
        assert!(out.iter().filter(|(t, _)| *t > 32.0).all(|(_, b)| *b));
        assert!((a.levels().1 + 20.0).abs() < 0.5);
        let out = run(&mut a, 300.0, 330.0, |_| -20.0);
        let cleared = out.iter().find(|(_, b)| !b).map(|(t, _)| *t).unwrap();
        assert!(cleared < 300.0 + 12.5, "{cleared}");
    }
}
