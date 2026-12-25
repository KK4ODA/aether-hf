//! Whether the receive audio clips (ADR-0105 §2.2, kept by ADR-0132).
//!
//! The share of the audio heard clipped over the last ten seconds. Clipped audio spreads a
//! strong signal across the band and costs every frame, and the operator fixes it with one knob:
//! the radio's audio output or the sound card's input. Every recording of the mobile's sessions
//! of 2026-11-07 clipped, and nothing on the panel had said so.
//!
//! Clipped audio is not always at full scale. K5DAT's FTDX10 on 2026-12-09 clipped one channel of
//! its stereo USB codec, and `PipeWire`'s mix to the one channel Aether opens halved it: 0.8–6.8 %
//! of every recording sat flat at ±0.50, and a count of samples at full scale read none. So a
//! sample also counts as clipped when it and the two samples before it sit on a plateau: within
//! [`PLATEAU_WIDTH`] of the loudest sample of their block, on the same side, in a block whose
//! peak is the window's and which swings both ways. A sine of 200 Hz or more never holds its
//! peak three samples at 48 kHz, and hum under it does only with no noise at all on it (40 dB
//! down is enough to break it); band noise, a multitone signal and silence never make such runs,
//! and a steady offset does not swing. K5DAT's recordings read the same windows clipped with
//! runs of three as with runs of two, 87 of 118, and KK4ODA-1's none of 49.

use std::collections::VecDeque;

/// A sample this near full scale counts as clipped.
pub const FULL_SCALE: f32 = 0.99;
/// How much of the audio the station listened to clipping is read over, seconds.
pub const CLIP_WINDOW_S: f64 = 10.0;
/// The share of samples clipped over which the audio clips: every one of the mobile's
/// sessions of 2026-11-07 passed it (1.3–1.7 %) and no other recording reached it.
pub const CLIP_SHARE: f64 = 0.001;
/// How close to its block's peak a sample sits on a plateau, as a share of the peak: 8 steps of
/// a 16-bit card at half scale, where K5DAT's plateau spread over 6.
pub const PLATEAU_WIDTH: f32 = 0.0005;
/// The plateau is never narrower than this, a few steps of a 16-bit card.
const PLATEAU_LEAST: f32 = 3.0 / 32768.0;
/// The least peak a plateau is looked for at: silence and a card's own floor are flat too.
pub const PLATEAU_FLOOR: f32 = 0.05;
/// A block on a plateau swings at least this share of its peak to the other side: a steady
/// offset is flat without clipping anything.
const PLATEAU_SWING: f32 = 0.25;

/// What one block of audio holds of clipping.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct BlockClips {
    /// Samples at [`FULL_SCALE`] or beyond.
    pub full: usize,
    /// The block's loudest sample.
    pub peak: f32,
    /// Samples on a plateau at that peak, with the two before them (see the module).
    pub plateau: usize,
    /// Samples in the block.
    pub len: usize,
}

impl BlockClips {
    /// Read a block.
    #[must_use]
    pub fn of(audio: &[f32]) -> Self {
        let mut full = 0;
        let (mut peak, mut high, mut low) = (0.0f32, 0.0f32, 0.0f32);
        for &x in audio {
            if x.abs() >= FULL_SCALE {
                full += 1;
            }
            peak = peak.max(x.abs());
            high = high.max(x);
            low = low.min(x);
        }
        let mut plateau = 0;
        if peak >= PLATEAU_FLOOR && high.min(-low) >= PLATEAU_SWING * peak {
            let edge = peak - plateau_width(peak);
            let on = |x: f32| x.abs() >= edge;
            plateau = audio
                .windows(3)
                .filter(|w| {
                    w.iter().all(|&x| on(x))
                        && (w[0] > 0.0) == (w[1] > 0.0)
                        && (w[1] > 0.0) == (w[2] > 0.0)
                })
                .count();
        }
        Self {
            full,
            peak,
            plateau,
            len: audio.len(),
        }
    }
}

/// How far under `peak` a sample still sits on its plateau.
fn plateau_width(peak: f32) -> f32 {
    (PLATEAU_WIDTH * peak).max(PLATEAU_LEAST)
}

/// The share of the samples of `blocks` clipped: at full scale, or on a plateau at the loudest
/// block's peak, whichever is more.
#[must_use]
pub fn share<'a>(blocks: impl Iterator<Item = &'a BlockClips> + Clone) -> f64 {
    let held: usize = blocks.clone().map(|b| b.len).sum();
    let full: usize = blocks.clone().map(|b| b.full).sum();
    let top = blocks.clone().map(|b| b.peak).fold(0.0f32, f32::max);
    let edge = top - plateau_width(top);
    let plateau: usize = blocks.filter(|b| b.peak >= edge).map(|b| b.plateau).sum();
    full.max(plateau) as f64 / held.max(1) as f64
}

/// The share of the audio clipped over the last [`CLIP_WINDOW_S`] heard. While it is over
/// [`CLIP_SHARE`] the audio clips.
#[derive(Debug, Clone, Default)]
pub struct Clipping {
    /// Per block, oldest first.
    blocks: VecDeque<BlockClips>,
    held: usize,
    window: usize,
}

impl Clipping {
    /// A fresh reading at `rate` samples a second.
    #[must_use]
    pub fn new(rate: f64) -> Self {
        Self {
            window: (rate * CLIP_WINDOW_S) as usize,
            ..Self::default()
        }
    }

    /// A block of audio the station heard.
    pub fn hear(&mut self, audio: &[f32]) {
        let block = BlockClips::of(audio);
        self.held += block.len;
        self.blocks.push_back(block);
        while self.held > self.window
            && let Some(old) = self.blocks.pop_front()
        {
            self.held -= old.len;
        }
    }

    /// The share of the samples held clipped.
    #[must_use]
    pub fn share(&self) -> f64 {
        share(self.blocks.iter())
    }

    /// Whether the audio clips now.
    #[must_use]
    pub fn clips(&self) -> bool {
        self.share() > CLIP_SHARE
    }

    /// About how far to turn the audio down to stop clipping, whole decibels, while it clips.
    #[must_use]
    pub fn turn_down_db(&self) -> Option<u32> {
        self.clips().then(|| turn_down_db(self.share()))
    }
}

/// The share clipped that a level turned down far enough leaves: a hundredth of
/// [`CLIP_SHARE`].
pub const CLIP_TARGET: f64 = CLIP_SHARE / 100.0;

/// About how many decibels to turn the audio down so that a `share` of it clipped falls to
/// [`CLIP_TARGET`], rounded up, at least 1.
///
/// Receive audio full of noise and other stations' signals is close to Gaussian: a share `p`
/// of its samples past full scale puts full scale `z(p)` standard deviations up, where
/// `p = erfc(z / √2)`. The level that leaves [`CLIP_TARGET`] has full scale `z(target)` up, and
/// the step between them is `20 log10(z(target) / z(p))`. A clipped share of 0.1 % gives 3 dB,
/// 1.5 % 6 dB, 7 % 8 dB. Audio that is one strong steady signal (a tone frame on FM) clips
/// all at once rather than in a tail, and the step it reads is too large: "about" says so.
#[must_use]
pub fn turn_down_db(share: f64) -> u32 {
    let share = share.clamp(1e-12, 0.999);
    let db = 20.0 * (sigmas(CLIP_TARGET) / sigmas(share)).log10();
    (db.ceil().max(1.0)) as u32
}

/// How many standard deviations up a Gaussian's two tails together hold `p`: `erfc(z/√2) = p`,
/// found by bisection.
fn sigmas(p: f64) -> f64 {
    let (mut low, mut high) = (0.0f64, 40.0f64);
    for _ in 0..100 {
        let mid = f64::midpoint(low, high);
        if erfc(mid / std::f64::consts::SQRT_2) > p {
            low = mid;
        } else {
            high = mid;
        }
    }
    f64::midpoint(low, high)
}

/// The complementary error function, to a fractional error under 1.2e-7 everywhere
/// (the Chebyshev fit of Press et al., *Numerical Recipes*, §6.2).
fn erfc(x: f64) -> f64 {
    let z = x.abs();
    let t = 1.0 / (1.0 + 0.5 * z);
    let poly = -z * z - 1.265_512_23
        + t * (1.000_023_68
            + t * (0.374_091_96
                + t * (0.096_784_18
                    + t * (-0.186_288_06
                        + t * (0.278_868_07
                            + t * (-1.135_203_98
                                + t * (1.488_515_87 + t * (-0.822_152_23 + t * 0.170_872_77))))))));
    let value = t * poly.exp();
    if x >= 0.0 { value } else { 2.0 - value }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_step_down_grows_with_the_share_clipped() {
        assert_eq!(super::turn_down_db(0.0011), 3);
        assert_eq!(super::turn_down_db(0.015), 6);
        assert_eq!(super::turn_down_db(0.07), 8);
        // noise at a known level, clipped: the step brings it back under the target
        let sigma: f64 = 0.4; // full scale 2.5 sigma up: 1.2 % clipped
        let p = super::erfc(1.0 / sigma / std::f64::consts::SQRT_2);
        let down = f64::from(super::turn_down_db(p));
        let after =
            super::erfc(1.0 / (sigma * 10f64.powf(-down / 20.0)) / std::f64::consts::SQRT_2);
        assert!(after <= super::CLIP_TARGET, "{p} {down} {after}");
    }

    use super::*;

    #[test]
    fn clipping_is_read_over_the_last_ten_seconds() {
        let rate = 1000.0;
        let mut c = Clipping::new(rate);
        let mut block = vec![0.1f32; 100];
        block[0] = 1.0;
        block[1] = -0.995;
        c.hear(&block);
        assert!(c.clips(), "{}", c.share());
        for _ in 0..100 {
            c.hear(&[0.1f32; 100]);
        }
        assert!(c.share() < f64::EPSILON, "{}", c.share());
        assert!(!c.clips());
    }

    /// `seconds` of `signal(t)` at 48 kHz through a fresh reading, in 20 ms blocks.
    fn heard(seconds: f64, signal: impl Fn(f64) -> f32) -> Clipping {
        let rate = 48_000.0;
        let mut c = Clipping::new(rate);
        let n = (seconds * rate) as usize;
        let audio: Vec<f32> = (0..n).map(|i| signal(i as f64 / rate)).collect();
        for block in audio.chunks(960) {
            c.hear(block);
        }
        c
    }

    /// Noise of unit power, from a fixed seed (`SplitMix64`, two uniforms a sample: Box–Muller).
    fn noise(i: u64) -> f64 {
        let mix = |mut z: u64| {
            z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        };
        let (u, v) = (mix(2 * i).max(1e-300), mix(2 * i + 1));
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }

    fn at(t: f64) -> u64 {
        (t * 48_000.0).round() as u64
    }

    /// Forty carriers across the passband, as an OFDM frame: 0.07 RMS, peaks near 0.15.
    fn carriers(t: f64) -> f64 {
        let x: f64 = (0..40_u32)
            .map(|k| {
                let hz = 500.0 + 40.0 * f64::from(k);
                (std::f64::consts::TAU * hz * t + f64::from(k * k)).cos()
            })
            .sum();
        0.6 * x / 40.0
    }

    #[test]
    fn a_clip_halved_on_its_way_to_the_modem_clips() {
        // K5DAT, 2026-12-09: one channel of the codec clipped, mixed to mono at half: flat at
        // ±0.50, every sample under full scale. The other channel's small signal spreads the
        // plateau a step or two of the card.
        let c = heard(10.0, |t| {
            let left = (8.0 * carriers(t)).clamp(-1.0, 1.0);
            let right = 0.00003 * noise(at(t));
            f64::midpoint(left, right) as f32
        });
        assert!(c.clips(), "{}", c.share());
        assert!(c.share() > 10.0 * CLIP_SHARE, "{}", c.share());
        // and at full scale, as before
        let c = heard(10.0, |t| (0.6 * noise(at(t))).clamp(-1.0, 1.0) as f32);
        assert!(c.clips(), "{}", c.share());
    }

    #[test]
    fn what_does_not_clip_is_not_a_plateau() {
        // band noise, near full scale but under it
        let c = heard(10.0, |t| (0.2 * noise(at(t))) as f32);
        assert!(!c.clips(), "noise {}", c.share());
        // steady sines across the passband, with and without a little noise
        for hz in [200.0, 310.0, 470.0, 1000.0, 1234.5, 2200.0] {
            for n in [0.0, 0.0005] {
                let c = heard(5.0, |t| {
                    (0.5 * (std::f64::consts::TAU * hz * t + 0.3).sin() + n * noise(at(t))) as f32
                });
                assert!(
                    c.share() < f64::EPSILON,
                    "{hz} Hz, noise {n}: {}",
                    c.share()
                );
            }
        }
        // forty carriers, as an OFDM frame, with the band's noise and without
        let c = heard(5.0, |t| carriers(t) as f32);
        assert!(c.share() < f64::EPSILON, "carriers {}", c.share());
        let c = heard(5.0, |t| (carriers(t) + 0.01 * noise(at(t))) as f32);
        assert!(c.share() < f64::EPSILON, "carriers and noise {}", c.share());
        // hum with the band's noise 40 dB under it
        let c = heard(5.0, |t| {
            (0.5 * (std::f64::consts::TAU * 60.0 * t).sin() + 0.005 * noise(at(t))) as f32
        });
        assert!(c.share() < f64::EPSILON, "hum {}", c.share());
        // silence, and a card stuck at an offset
        assert!(!heard(5.0, |_| 0.0).clips());
        assert!(!heard(5.0, |_| 0.2).clips());
    }
}
