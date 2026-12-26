// SPDX-License-Identifier: MIT OR Apache-2.0
//! Channel-access review, the spectrum-shape reading (bench only, `AETHER_SENSE=shape`;
//! `docs/research/channel-access/03-shape.md`): is someone else on the channel?
//!
//! Each 40 Hz bin of the radio's audio is read against its own level on quiet, so the radio's
//! filter and the band's coloured noise cancel. The radio's gain is read from bins outside the
//! channel: their median of how far each stands from its level on quiet, never above 0 dB. It is
//! taken out of the channel's reading. A rise of the whole band of 1.5 dB or more, read from
//! the lower reference bins, moves the levels on quiet up with it (amendment A1 of 03-shape.md). The reading is the median over 2 s of the channel's
//! excess over its level on quiet; 1 dB or more is activity, and the channel is held 8 s after
//! the last of it. The levels on quiet are learned only while the channel is not held.

use std::collections::VecDeque;

use rustfft::num_complex::Complex;

/// The audio block the reading takes, seconds (1200 samples at 48 kHz, 40 Hz bins).
const BLOCK_S: f64 = 0.025;
/// Learning the levels on quiet before the first reading, seconds.
const LEARN_S: f64 = 2.0;
/// The reading's median window, seconds.
const WINDOW_S: f64 = 2.0;
/// The reading at or over which the channel is active, dB.
pub const THRESHOLD_DB: f64 = 1.5;
/// How long the channel stays held after the last active reading, seconds.
pub const HOLD_S: f64 = 8.0;
/// How fast the levels on quiet follow the band once learned: an average over this long.
const FOLLOW_S: f64 = 30.0;
/// The guard between the channel and the bins the gain is read from, Hz.
const GUARD_HZ: f64 = 100.0;
/// The radio's audio the gain may be read from, Hz.
const AUDIO_HZ: (f64, f64) = (200.0, 3200.0);
/// A bin whose level on quiet stands this far from the channel's is left out of the reference:
/// under it, outside the radio's filter (the radio's own noise, not its gain); over it, a signal
/// that was on the air while the levels were learned, dB.
const FILTERED_DB: f64 = 15.0;
/// The fewest bins the gain is read from; with fewer it is taken as 0 dB.
const FEWEST_REFERENCE: usize = 3;
/// A rise of the whole band is read from the reference bin this far up from the quietest (half
/// way when there are fewer than twice as many bins), so a wide signal over most of them is not
/// read: at 500 Hz the 25th percentile, at 2300 Hz the median.
const QUIETEST: usize = 15;
/// A rise of the whole band this large over 2 s moves the levels on quiet up with it, dB.
const REBASE_DB: f64 = 1.5;
/// A rise of the whole band this large within `WINDOW_S`, with the channel risen no more than
/// `FOLLOWED_DB` over it, means the levels on quiet were learned under a cut: they are learned
/// again (amendment A2 of 03-shape.md), dB.
const RELEARN_DB: f64 = 6.0;
/// How much quiet the channel's own bias on quiet is taken from, s (amendment A3).
const QUIET_S: f64 = 20.0;
/// How far the channel may rise over the band for a rise to count as the band's, dB.
const FOLLOWED_DB: f64 = 6.0;

/// A planned FFT: its length, the plan and its window.
type Plan = (usize, std::sync::Arc<dyn rustfft::Fft<f64>>, Vec<f64>);

/// The reading.
#[derive(Clone)]
pub struct ShapeReading {
    channel: (f64, f64),
    partial: Vec<f32>,
    fft: Option<Plan>,
    /// Per-bin levels learned so far: sums in dB during learning, then the levels.
    learn_sum: Vec<f64>,
    learned_blocks: usize,
    shape: Vec<f64>,
    /// The channel's excess on quiet, dB (its own bias), and the excesses while learning.
    offset: f64,
    /// The excess of the latest blocks while nothing held the channel, for `offset` (A3).
    quiet: VecDeque<f64>,
    /// Blocks the levels on quiet have followed since they were learned.
    followed: usize,
    learn_excess: Vec<f64>,
    excess: VecDeque<f64>,
    /// The same for the rise of the whole band (amendment A1).
    rise_offset: f64,
    learn_rise: Vec<f64>,
    rise: VecDeque<f64>,
    /// The whole band's rise followed in the current run of rebases, dB, and when last.
    risen: f64,
    risen_at: f64,
    held_until: f64,
    last_reading: f64,
    last_gain: f64,
    started: Option<f64>,
}

impl ShapeReading {
    /// A reading of a channel spanning `channel` Hz of the radio's audio.
    #[must_use]
    pub fn new(channel: (f64, f64)) -> Self {
        Self {
            channel,
            partial: Vec::new(),
            fft: None,
            learn_sum: Vec::new(),
            learned_blocks: 0,
            shape: Vec::new(),
            offset: 0.0,
            quiet: VecDeque::new(),
            followed: 0,
            learn_excess: Vec::new(),
            excess: VecDeque::new(),
            rise_offset: 0.0,
            learn_rise: Vec::new(),
            rise: VecDeque::new(),
            risen: 0.0,
            risen_at: f64::NEG_INFINITY,
            held_until: f64::NEG_INFINITY,
            last_reading: f64::NAN,
            last_gain: 0.0,
            started: None,
        }
    }

    /// The channel for a station's bandwidth: 1300-1700 Hz at 500 Hz, 400-2600 Hz otherwise.
    #[must_use]
    pub fn for_bandwidth(passband_hz: f64) -> Self {
        Self::new(if passband_hz < 1000.0 {
            (1300.0, 1700.0)
        } else {
            (400.0, 2600.0)
        })
    }

    /// Start learning again (a dial move); the hold is kept.
    pub fn reset(&mut self) {
        let (channel, held) = (self.channel, self.held_until);
        *self = Self::new(channel);
        self.held_until = held;
    }

    /// Audio captured while this station transmitted is not heard: drop the part block.
    pub fn skip(&mut self) {
        self.partial.clear();
    }

    /// Feed the radio's audio, `now` being the time of its last sample.
    pub fn feed(&mut self, audio: &[f32], rate: f64, now: f64) {
        let n = (BLOCK_S * rate).round() as usize;
        if self.fft.as_ref().is_none_or(|f| f.0 != n) {
            let fft = rustfft::FftPlanner::<f64>::new().plan_fft_forward(n);
            let window = (0..n)
                .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())
                .collect();
            self.fft = Some((n, fft, window));
        }
        self.started.get_or_insert(now - audio.len() as f64 / rate);
        self.partial.extend_from_slice(audio);
        let mut used = 0;
        while self.partial.len() - used >= n {
            let end = now - (self.partial.len() - used - n) as f64 / rate;
            let levels = {
                let Some((_, fft, window)) = self.fft.as_ref() else {
                    return;
                };
                let mut buf: Vec<Complex<f64>> = self.partial[used..used + n]
                    .iter()
                    .zip(window)
                    .map(|(&x, w)| Complex::new(w * f64::from(x), 0.0))
                    .collect();
                fft.process(&mut buf);
                buf[..n / 2]
                    .iter()
                    .map(|c| 10.0 * c.norm_sqr().max(1e-30).log10())
                    .collect::<Vec<f64>>()
            };
            self.block(&levels, rate / n as f64, end);
            used += n;
        }
        self.partial.drain(..used);
    }

    /// The reference bins' levels over their levels on quiet, and the radio's gain read from
    /// them (never above 0 dB).
    fn reference_and_gain(&self, levels: &[f64], hz: f64) -> (Vec<f64>, f64) {
        let in_channel = |f: f64| f >= self.channel.0 && f <= self.channel.1;
        let channel_quiet = {
            let mut c: Vec<f64> = (0..levels.len())
                .filter(|&k| in_channel(k as f64 * hz))
                .map(|k| self.shape[k])
                .collect();
            median(&mut c)
        };
        let reference: Vec<f64> = (0..levels.len())
            .filter(|&k| {
                let f = k as f64 * hz;
                f >= AUDIO_HZ.0
                    && f <= AUDIO_HZ.1
                    && (f < self.channel.0 - GUARD_HZ || f > self.channel.1 + GUARD_HZ)
                    && (self.shape[k] - channel_quiet).abs() <= FILTERED_DB
            })
            .map(|k| levels[k] - self.shape[k])
            .collect();
        let gain = if reference.len() >= FEWEST_REFERENCE {
            // the upper quartile: bins a signal left since the levels were learned fall
            // alone, while an AGC cut takes every bin down (amendment A4)
            {
                let mut r = reference.clone();
                r.sort_by(f64::total_cmp);
                r[(3 * r.len()) / 4].min(0.0)
            }
        } else {
            0.0
        };
        (reference, gain)
    }

    fn block(&mut self, levels: &[f64], hz: f64, t: f64) {
        let learn_blocks = (LEARN_S / BLOCK_S).round() as usize;
        if self.learned_blocks < learn_blocks {
            if self.learn_sum.len() != levels.len() {
                self.learn_sum = vec![0.0; levels.len()];
            }
            for (s, l) in self.learn_sum.iter_mut().zip(levels) {
                *s += l;
            }
            self.learned_blocks += 1;
            if self.learned_blocks == learn_blocks {
                self.shape = self
                    .learn_sum
                    .iter()
                    .map(|s| s / learn_blocks as f64)
                    .collect();
            }
            return;
        }
        if self.shape.len() != levels.len() {
            self.reset();
            return;
        }
        let (reference, gain) = self.reference_and_gain(levels, hz);
        let in_channel = |f: f64| f >= self.channel.0 && f <= self.channel.1;
        self.last_gain = gain;
        let (mut sum, mut count) = (0.0, 0usize);
        for k in 0..levels.len() {
            if in_channel(k as f64 * hz) {
                sum += 10f64.powf((levels[k] - self.shape[k] - gain) / 10.0);
                count += 1;
            }
        }
        let excess = 10.0 * (sum / count.max(1) as f64).max(1e-30).log10();
        // The whole band rising (an AGC letting go of a cut the levels on quiet were learned
        // under, a noise step) raises the low reference bins too, which a wide signal over most
        // of them leaves alone.
        let mut raised: Vec<f64> = reference.iter().map(|d| d - gain).collect();
        raised.sort_by(f64::total_cmp);
        let rise = raised
            .get((raised.len() / 2).clamp(1, QUIETEST) - 1)
            .copied()
            .unwrap_or(0.0);
        let window = (WINDOW_S / BLOCK_S).round() as usize;
        // the channel's own bias on quiet, from the first window after learning
        if self.learn_excess.len() < window {
            self.learn_excess.push(excess);
            self.learn_rise.push(rise);
            if self.learn_excess.len() == window {
                self.offset = median(&mut self.learn_excess.clone());
                self.quiet = self.learn_excess.iter().copied().collect();
                self.rise_offset = median(&mut self.learn_rise.clone());
            }
        }
        self.excess.push_back(excess);
        self.rise.push_back(rise);
        if self.excess.len() > window {
            self.excess.pop_front();
            self.rise.pop_front();
        }
        if self.learn_excess.len() < window {
            return;
        }
        if self.follow_a_rise(t) {
            return;
        }
        let mut w: Vec<f64> = self.excess.iter().copied().collect();
        let reading = median(&mut w) - self.offset;
        self.last_reading = reading;
        if reading >= THRESHOLD_DB {
            self.held_until = self.held_until.max(t + HOLD_S);
        }
        // the levels on quiet follow the band only while nothing holds the channel and no cut
        // of the radio's gain is read: a strong signal near the reference bins biases the gain
        // read under a cut, and following it would learn the bias (amendment A3)
        if t >= self.held_until && gain >= 0.0 {
            // a running mean of every quiet block until FOLLOW_S has passed, then an EWMA
            self.followed += 1;
            let a = (BLOCK_S / FOLLOW_S).max(1.0 / (learn_blocks + self.followed) as f64);
            for (s, l) in self.shape.iter_mut().zip(levels) {
                *s += a * (l - gain - *s);
            }
            // the bias on quiet follows with them, so the two stay one measure
            self.quiet.push_back(excess);
            if self.quiet.len() > (QUIET_S / BLOCK_S).round() as usize {
                self.quiet.pop_front();
            }
            self.offset = median(&mut self.quiet.iter().copied().collect::<Vec<f64>>());
        }
    }

    /// Whether the channel is held at `now`.
    #[must_use]
    pub fn busy(&self, now: f64) -> bool {
        now < self.held_until || !self.settled()
    }

    /// Whether the reading has learned its levels and filled its window (Q = 4 s).
    #[must_use]
    pub fn settled(&self) -> bool {
        self.learn_excess.len() >= (WINDOW_S / BLOCK_S).round() as usize
    }

    /// The last reading and gain, dB (for traces).
    #[must_use]
    pub fn reading(&self) -> (f64, f64) {
        (self.last_reading, self.last_gain)
    }
}

impl ShapeReading {
    /// Amendment A1: when the whole band has risen, the levels on quiet move up with it.
    fn follow_a_rise(&mut self, t: f64) -> bool {
        let mut q: Vec<f64> = self.rise.iter().copied().collect();
        let band_rise = median(&mut q) - self.rise_offset;
        if band_rise < REBASE_DB {
            return false;
        }
        for s in &mut self.shape {
            *s += band_rise;
        }
        for e in &mut self.excess {
            *e -= band_rise;
        }
        for r in &mut self.rise {
            *r -= band_rise;
        }
        for q in &mut self.quiet {
            *q -= band_rise;
        }
        if t - self.risen_at > WINDOW_S {
            self.risen = 0.0;
        }
        self.risen += band_rise;
        self.risen_at = t;
        let mut w: Vec<f64> = self.excess.iter().copied().collect();
        if self.risen >= RELEARN_DB
            && self.last_gain > -REBASE_DB
            && median(&mut w) - self.offset <= FOLLOWED_DB
        {
            self.relearn();
            return true;
        }
        false
    }

    /// Learn the levels on quiet again from the next blocks, keeping the hold.
    fn relearn(&mut self) {
        // the levels on quiet stay (A1 has moved them up); only the bias is learned again
        self.learn_excess.clear();
        self.learn_rise.clear();
        self.excess.clear();
        self.rise.clear();
        self.quiet.clear();
        self.followed = 0;
        self.risen = 0.0;
        self.risen_at = f64::NEG_INFINITY;
    }
}

fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f64::total_cmp);
    let m = v.len() / 2;
    if v.len() % 2 == 1 {
        v[m]
    } else {
        f64::midpoint(v[m - 1], v[m])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(seed: &mut u64, n: usize, amp: f32) -> Vec<f32> {
        (0..n)
            .map(|_| {
                let mut s = 0.0;
                for _ in 0..12 {
                    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                    s += (*seed >> 11) as f64 / (1u64 << 53) as f64;
                }
                amp * (s - 6.0) as f32
            })
            .collect()
    }

    #[test]
    fn noise_alone_settles_clear_and_a_tone_in_the_channel_holds_it() {
        let rate = 48_000.0;
        let mut r = ShapeReading::for_bandwidth(500.0);
        let mut seed = 1;
        let mut t = 0.0;
        for _ in 0..200 {
            let a = noise(&mut seed, 2400, 0.01);
            t += 0.05;
            r.feed(&a, rate, t);
        }
        assert!(r.settled());
        assert!(!r.busy(t), "noise read busy: {:?}", r.reading());
        for i in 0..100 {
            let mut a = noise(&mut seed, 2400, 0.01);
            for (j, x) in a.iter_mut().enumerate() {
                let s = (i * 2400 + j) as f64 / rate;
                *x += 0.005 * (std::f64::consts::TAU * 1500.0 * s).sin() as f32;
            }
            t += 0.05;
            r.feed(&a, rate, t);
        }
        assert!(r.busy(t), "tone not read: {:?}", r.reading());
        assert!(r.busy(t + HOLD_S - 0.1));
    }

    #[test]
    fn a_gain_cut_across_the_band_is_not_a_signal() {
        let rate = 48_000.0;
        let mut r = ShapeReading::for_bandwidth(500.0);
        let mut seed = 7;
        let mut t = 0.0;
        for _ in 0..200 {
            t += 0.05;
            r.feed(&noise(&mut seed, 2400, 0.01), rate, t);
        }
        for _ in 0..200 {
            t += 0.05;
            r.feed(&noise(&mut seed, 2400, 0.002), rate, t);
        }
        for _ in 0..200 {
            t += 0.05;
            r.feed(&noise(&mut seed, 2400, 0.01), rate, t);
        }
        assert!(!r.busy(t), "gain change read busy: {:?}", r.reading());
    }

    #[test]
    fn a_rise_across_the_band_after_learning_under_a_cut_is_not_a_signal() {
        let rate = 48_000.0;
        for width in [500.0, 2300.0] {
            let mut r = ShapeReading::for_bandwidth(width);
            let mut seed = 11;
            let mut t = 0.0;
            for _ in 0..200 {
                t += 0.05;
                r.feed(&noise(&mut seed, 2400, 0.002), rate, t);
            }
            for _ in 0..300 {
                t += 0.05;
                r.feed(&noise(&mut seed, 2400, 0.01), rate, t);
            }
            assert!(!r.busy(t), "{width} Hz: rise read busy: {:?}", r.reading());
        }
    }
}
