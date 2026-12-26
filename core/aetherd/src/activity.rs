// SPDX-License-Identifier: MIT OR Apache-2.0
//! Channel-access review, Gate 1 candidate C2 (bench only): is someone else on the channel?
//!
//! One reading, one floor, one memory. The reading is the median power of the last half second
//! of blocks (a crash is a block or two and does not move a median). The floor follows the
//! reading down at once and up slowly, and never up while an activity is on, so a station whose
//! level dips cannot become the noise. An activity starts when the reading clears the floor by
//! `on_db`, and lasts while it clears it by `off_db` or within `hold_s` of that.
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
/// How many quiet readings (5 s) before the margins are taken from the noise's own wander.
const WANDER_READINGS: usize = 200;
/// The keep-on margins in spreads of the noise's own readings: far enough that the noise
/// alone seldom crosses them in the 8 to 12 s an activity's end is watched.
const SPREADS: f64 = 4.0;
/// After this long under the keep-on margins, only a clear return keeps an activity on: the
/// noise's own brief crossings of the margins after a signal has gone do not.
const REJOIN_S: f64 = 3.0;
/// The length of one block the detector is fed, in seconds.
const BLOCK_S: f64 = 0.025;
/// The least keep-on margins, for the 0.5 s and the 2 s readings.
const OFF_LEAST_DB: f64 = 0.5;
const LONG_OFF_LEAST_DB: f64 = 0.25;
/// An activity begun this recently when the gain is back, or this little before the gain began
/// to move back, is taken for the noise returning.
const RELEASE_RECENT_S: f64 = 3.0;
/// A gap this long between fed blocks is blocks left out while the radio's gain moved.
const SKIPPED_S: f64 = 0.1;
/// The room an activity's margins take once the gain has come back during it: what the
/// correction may be off by.
const RELEASE_ROOM_DB: f64 = 1.5;
/// Readings kept while nothing is on, one every this many blocks: every block, since the
/// keep-on test reads every block and its margin must hold the farthest of them.
const IDLE_EVERY: usize = 1;
/// How many of them the floor's aim and the margins come from (20 s).
const IDLE_READINGS: usize = 800;
/// How old a quiet reading must be before it counts for the floor's aim and the margins.
const IDLE_LAG_S: f64 = 5.0;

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
    /// How long the channel stays held after the reading last cleared the floor, seconds: the
    /// operator's rule that a channel quiet this long is free.
    pub hold_s: f64,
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
            off_db: 1.5,
            rise_db_s: 0.05,
            fall_db_s: 0.3,
            hold_s: 8.0,
            max_active_s: 360.0,
            settle_s: 3.0,
            long_blocks: 80,
            long_off_db: 0.8,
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
    /// Long readings taken while nothing was on: their median is where the floor heads. A
    /// median is the middle of the noise's own wander, where a floor that follows each fall
    /// sits at the bottom of it, as far under the noise as the long margin.
    idle: VecDeque<(f64, f64)>,
    /// Quiet readings not yet `IDLE_LAG_S` old: a signal's first seconds, before it starts an
    /// activity, read as quiet, so a reading joins `idle` only once nothing began after it.
    fresh: VecDeque<(f64, f64, f64)>,
    idle_count: usize,
    /// The spread of one block's reading on noise, dB (learned while nothing is on).
    spread_db: f64,
    long_db: f64,
    floor: Option<f64>,
    settled_at: f64,
    first: Option<f64>,
    last_t: Option<f64>,
    /// Where the last stretch of blocks left out (the radio's gain moving) began.
    skipped_from: f64,
    /// The radio's gain came back during the activity on now: the floor learned through the
    /// correction may sit a dB off the plain noise, so the margins take that room, and the
    /// floor is taken afresh when the activity ends.
    across_release: bool,
    /// A release of the radio's gain not yet acted on: the 2 s reading was not yet whole.
    release_due: Option<f64>,
    /// When the current activity began, if one is on.
    since: Option<f64>,
    /// When the reading last cleared `off_db` inside the activity.
    last_on: f64,
    /// When the current gap began, if the reading is under `off_db`.
    gap_from: Option<f64>,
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
            idle: VecDeque::with_capacity(IDLE_READINGS + 1),
            fresh: VecDeque::new(),
            idle_count: 0,
            spread_db: 0.6,
            long_db: f64::NEG_INFINITY,
            floor: None,
            settled_at: f64::INFINITY,
            first: None,
            last_t: None,
            skipped_from: f64::NEG_INFINITY,
            across_release: false,
            release_due: None,
            since: None,
            last_on: f64::NEG_INFINITY,
            gap_from: None,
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

    /// The keep-on margins for the 0.5 s and the 2 s readings, from the noise's own spread
    /// over the last 20 s of nothing on. Steady wideband noise spreads a tenth of a dB and a
    /// weak station a few tenths above it is kept; a band's noise wanders up to a dB and
    /// needs that much room. Until 5 s of quiet are in hand (the start, a release of the
    /// radio's gain) the configured margins stand.
    #[must_use]
    pub fn margins(&self) -> (f64, f64) {
        if self.idle.len() < WANDER_READINGS {
            return (self.cfg.off_db, self.cfg.long_off_db);
        }
        // the short reading's spread on quiet, from its median absolute deviation; the long
        // reading is the median of four times as many blocks, so it spreads half as far (its
        // own deviation, over readings that overlap, comes out too small). The short
        // reading's median sits a little above the long one's on noise (the median of fewer
        // blocks of a skewed power), and the floor is the long one's: the short reading's
        // margin starts from its own median.
        let m = median(self.idle.iter().map(|x| x.1));
        let skew = (m - median(self.idle.iter().map(|x| x.0))).max(0.0);
        let sigma = 1.4826 * median(self.idle.iter().map(|x| (x.1 - m).abs()));
        (
            skew + (SPREADS * sigma).max(OFF_LEAST_DB),
            (SPREADS * sigma / 2.0).max(LONG_OFF_LEAST_DB),
        )
    }

    /// Keep one quiet reading in every `IDLE_EVERY` blocks for the floor's aim and the margins.
    fn keep_idle(&mut self, t: f64, lr: f64, r: f64) {
        self.idle_count += 1;
        if self.idle_count >= IDLE_EVERY {
            self.idle_count = 0;
            self.fresh.push_back((t, lr, r));
        }
        while self.fresh.front().is_some_and(|x| t - x.0 >= IDLE_LAG_S) {
            if let Some((_, lr, r)) = self.fresh.pop_front() {
                self.idle.push_back((lr, r));
            }
            if self.idle.len() > IDLE_READINGS {
                self.idle.pop_front();
            }
        }
    }

    /// Add one block to the 0.5 s and 2 s readings and return them.
    fn take_block(&mut self, db: f64, t: f64) -> (f64, f64) {
        let dt = self.last_t.map_or(0.0, |l| (t - l).max(0.0));
        if dt > SKIPPED_S {
            // blocks were left out (the radio's gain moving, this station deaf): what the
            // readings held from before is another moment, and a signal's level kept in them
            // would hold an activity on after the signal has gone
            self.skipped_from = self.last_t.unwrap_or(t);
            self.recent.clear();
            self.long.clear();
        }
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
        (r, lr)
    }

    /// Act on a release of the radio's gain once the 2 s reading is whole again.
    fn take_release(
        &mut self,
        t: f64,
        r: f64,
        lr: f64,
        released: bool,
        long_whole: bool,
        f: &mut f64,
    ) {
        if released {
            self.release_due = Some(t);
        }
        let release = self.release_due.filter(|_| long_whole);
        if release.is_some() {
            self.release_due = None;
        }
        if let Some(tr) = release
            && self.since.is_none_or(|since| {
                since <= tr
                    && (tr - since < RELEASE_RECENT_S
                        || since >= self.skipped_from - RELEASE_RECENT_S)
            })
        {
            *f = lr;
            self.idle.clear();
            self.fresh.clear();
            self.idle.push_back((lr, r));
            self.settled_at = t;
            self.since = None;
        } else if release.is_some() {
            self.across_release = true;
        }
    }

    /// Take one block's power (already referred to the receiver's normal gain), ending at `t`.
    pub fn feed(&mut self, power: f64, t: f64, released: bool) {
        let db = 10.0 * power.max(1e-20).log10();
        let (r, lr) = self.take_block(db, t);
        let dt = self.last_t.map_or(0.0, |l| (t - l).max(0.0));
        // after left-out blocks the readings start over: the 0.5 s one starts an activity once
        // it is whole, the 2 s one counts once it holds half its blocks
        let short_whole = self.recent.len() >= self.cfg.median_blocks;
        let long_whole = self.long.len() * 2 >= self.cfg.long_blocks;
        let (off, long_off) = self.margins();
        let long_on = self.cfg.long_on_db.max(long_off + 0.2);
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
        let aim = if self.idle.is_empty() {
            if long_whole { lr } else { f }
        } else {
            median(self.idle.iter().map(|x| x.0))
        };
        if aim < f {
            f = aim.max(f - self.cfg.fall_db_s * dt);
        }
        if self.onset_db() >= f + ONSET_MIN_DB.max(ONSET_SPREADS * self.spread_db) {
            self.onset_until = t + ONSET_HOLD_S;
        }
        // the radio's gain is back where no correction is taken, and the long reading holds
        // only blocks heard since. With nothing on, or only what began as the gain came back
        // (the noise returning), the floor learned through the correction (good to a dB or so)
        // gives way to the plain noise, and starts over as at the start: quick to find its
        // level, the 2 s reading not yet trusted to start an activity. An activity on from
        // before is a signal still there, and the floor from before it stands.
        self.take_release(t, r, lr, released, long_whole, &mut f);
        match self.since {
            None => {
                if (short_whole && r >= f + self.cfg.on_db)
                    || (long_whole
                        && t - self.settled_at >= 3.0 * self.cfg.settle_s
                        && lr >= f + long_on)
                {
                    self.since = Some(t);
                    self.fresh.clear();
                    self.last_on = t;
                    self.gap_from = None;
                } else if long_whole {
                    self.keep_idle(t, lr, r);
                    if aim > f {
                        f = (f + rise * dt).min(aim);
                    }
                    // the spread of one block about the short median, on noise
                    let d = (db - r).abs() * 1.2533;
                    self.spread_db += (d - self.spread_db) * 0.002;
                }
            }
            Some(since) => {
                let room = if self.across_release {
                    RELEASE_ROOM_DB
                } else {
                    0.0
                };
                let lr_on = long_whole && lr >= f + long_off + room;
                let clear =
                    r >= f + self.cfg.on_db + room || (long_whole && lr >= f + long_on + room);
                let rejoins = self.gap_from.is_none_or(|g| t - g < REJOIN_S) || clear;
                if (r >= f + off + room || lr_on) && rejoins {
                    self.gap_from = None;
                    // a median says the signal was there up to the middle of its window: the
                    // hold counts from there, not from now
                    let lag = if r >= f + off + room {
                        self.recent.len()
                    } else {
                        self.long.len()
                    } as f64
                        * BLOCK_S
                        / 2.0;
                    self.last_on = self.last_on.max(t - lag);
                } else if self.gap_from.is_none() {
                    self.gap_from = Some(t);
                }
                if t - self.last_on >= self.cfg.hold_s {
                    self.since = None;
                    if self.across_release {
                        self.across_release = false;
                        f = lr;
                        self.idle.clear();
                        self.fresh.clear();
                        self.idle.push_back((lr, r));
                        self.settled_at = t;
                    }
                } else if t - since >= self.cfg.max_active_s {
                    self.since = None;
                    self.across_release = false;
                    f = r;
                    self.idle.clear();
                    self.fresh.clear();
                    self.idle.push_back((r, r));
                }
            }
        }
        self.floor = Some(f);
    }

    /// Whether an activity is on as of `now`.
    #[must_use]
    pub fn busy(&self, now: f64) -> bool {
        now < self.onset_until || (self.since.is_some() && now - self.last_on < self.cfg.hold_s)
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
    /// The last block's own reading of the gain, dB: noisier than `gain_db`, but not a
    /// quarter second late.
    block_db: Option<f64>,
}

/// Blocks averaged for one reading.
const GAIN_BLOCKS: usize = 10;
/// A bin carries noise when its level on quiet is within this of the channel's.
const NOISE_BINS_DB: f64 = 10.0;
/// A bin whose level on quiet stands more than this over the channel's holds a signal.
const SIGNAL_ABOVE_DB: f64 = 3.0;
/// Least noise-bearing bins for a reading.
const GAIN_BINS: usize = 4;
/// One block's bin power, in dB, has its median this far under the bins' mean (an
/// exponential's median is ln 2 of its mean).
const BLOCK_MEDIAN_DB: f64 = -1.59;
/// How far a block's own reading may stand from the quarter second's before the gain is taken
/// to be moving under the reading.
pub const GAIN_MOVING_DB: f64 = 5.0;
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
        self.block_db = if self.reference.is_empty() {
            None
        } else {
            let mut d: Vec<f64> = outside
                .iter()
                .zip(&self.reference)
                .filter(|&(_, r)| {
                    (-NOISE_BINS_DB..=SIGNAL_ABOVE_DB).contains(&(r - self.channel_ref))
                })
                .map(|(&p, r)| 10.0 * p.max(1e-20).log10() - BLOCK_MEDIAN_DB - r)
                .collect();
            (d.len() >= GAIN_BINS).then(|| {
                d.sort_by(f64::total_cmp);
                d[d.len() / 2]
            })
        };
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

    /// Whether the last block's own reading of the gain stands `GAIN_MOVING_DB` or more from
    /// the quarter second's: the radio's gain is moving, and a block corrected by the older
    /// reading would show a signal that is not there.
    #[must_use]
    pub fn moving(&self) -> bool {
        match (self.block_db, self.gain_db) {
            (Some(b), Some(g)) => (b - g).abs() >= GAIN_MOVING_DB,
            (Some(b), None) => b.abs() >= GAIN_MOVING_DB,
            _ => false,
        }
    }
}

fn median(it: impl Iterator<Item = f64>) -> f64 {
    let mut q: Vec<f64> = it.collect();
    q.sort_by(f64::total_cmp);
    q[q.len() / 2]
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
