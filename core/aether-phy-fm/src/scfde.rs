//! SC-FDE over an FM radio's audio (ADR-0116 §8.1; the model's `ScFde`).
//!
//! A transmission is the sync's 32-symbol cyclic prefix, the 64-symbol Chu sync twice, a
//! unique word (UW), and each block's 480 data symbols followed by a UW: the UW is each block's
//! cyclic prefix and its pilot. The transmitter shapes the symbols with a root-raised-cosine
//! filter at the audio rate (24 samples a symbol at 2 000 Bd) and mixes them up to the carrier.
//! The receiver mixes down, filters with the same filter and keeps every `decimation`-th
//! sample (4 a symbol at 2 000 Bd). Both ratios are whole numbers, so this port computes the
//! model's filter, not an approximation of it.
//!
//! The receiver finds the sync near where it was told the transmission began, each UW near
//! where a fixed clock puts it and one line through them (timing and the sound cards' clock
//! offset), the carrier's drift from the UWs' phases, the channel and its noise spectrum from
//! the two sync periods, and equalises each block in frequency (MMSE).

use std::f64::consts::PI;
use std::sync::Arc;

use rustfft::{Fft, FftPlanner};

use crate::numeric::{
    chu, fftfreq, interp, median, peak, robust_line, rrc_taps, sinc_interp, smooth_noise, unwrap,
};
use crate::params::ScFdeParams;
use crate::{Complex64, FS};

/// The fewest samples a symbol at which the receiver works.
pub const MIN_SPS: usize = 4;
/// Symbols each side of the root-raised-cosine filter's centre.
pub const SPAN: usize = 12;
/// How far either side of the given start the receiver looks for the sync, seconds.
pub const SEARCH_S: f64 = 0.05;

/// What the receiver hands the decoder for a transmission.
#[derive(Debug, Clone)]
pub struct Received {
    /// Each block's data symbols, equalised (unit mean power where sent).
    pub symbols: Vec<Vec<Complex64>>,
    /// Each block's noise variance (one figure a block).
    pub noise_var: Vec<f64>,
    /// The SNR the receiver read from its pilots, dB.
    pub snr_db: f64,
    /// Where the transmission's audio began, audio samples.
    pub start: f64,
    /// The sound cards' clock offset, parts per million.
    pub clock_ppm: f64,
    /// The frame word's value, when the numerology has a word.
    pub word: Option<usize>,
    /// How far the best word stands above the next, per symbol (1 for a clean word).
    pub word_margin: f64,
}

/// The modem for one numerology.
#[derive(Clone)]
pub struct ScFde {
    p: ScFdeParams,
    uw: Vec<Complex64>,
    sync: Vec<Complex64>,
    audio_sps: usize,
    sps: usize,
    decimation: usize,
    audio_taps: Vec<f64>,
    taps_len: usize,
    fft_sync: Arc<dyn Fft<f64>>,
    ifft_sync: Arc<dyn Fft<f64>>,
    fft_block: Arc<dyn Fft<f64>>,
    ifft_block: Arc<dyn Fft<f64>>,
    words: Vec<Vec<Complex64>>,
    fft_word: Arc<dyn Fft<f64>>,
    ifft_word: Arc<dyn Fft<f64>>,
}

/// The Chu root of a digipeater's relay words (ADR-0152 §2.6; the model's `RELAY_ROOT`).
pub const RELAY_ROOT: u64 = 13;

/// The frame words (ADR-0116 §8.2; the model's `word_codebook`): `8·length` words. Word `k`
/// under `4·length` is the Walsh-Hadamard row `k mod length` turned a quarter `k / length` times,
/// chip by chip times a Chu sequence of root 3; the next `4·length` are the same rows over a Chu
/// sequence of root [`RELAY_ROOT`], a digipeater's relay of word `k − 4·length`.
///
/// # Panics
/// If `length` is not a power of two.
#[must_use]
pub fn word_codebook(length: usize) -> Vec<Vec<Complex64>> {
    assert!(
        length.is_power_of_two(),
        "a frame word's length is a power of two"
    );
    let turns = [
        Complex64::new(1.0, 0.0),
        Complex64::new(0.0, 1.0),
        Complex64::new(-1.0, 0.0),
        Complex64::new(0.0, -1.0),
    ];
    let mut out = Vec::with_capacity(8 * length);
    for root in [3, RELAY_ROOT] {
        let c = chu(length, root);
        for t in turns {
            for row in 0..length {
                out.push(
                    (0..length)
                        .map(|col| {
                            let sign = if (row & col).count_ones() % 2 == 0 {
                                1.0
                            } else {
                                -1.0
                            };
                            t * sign * c[col]
                        })
                        .collect(),
                );
            }
        }
    }
    out
}

/// What [`ScFde::equalised`] needs of the preamble's channel reading.
struct Channel<'a> {
    h_t: &'a [Complex64],
    xp: &'a [f64],
    fp: &'a [f64],
}

impl std::fmt::Debug for ScFde {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScFde")
            .field("p", &self.p)
            .finish_non_exhaustive()
    }
}

/// A symbol rate that is not a whole number of audio samples.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NotWhole(pub f64);

impl std::fmt::Display for NotWhole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} Bd is not a whole number of samples at 48 kHz",
            self.0
        )
    }
}

impl std::error::Error for NotWhole {}

fn fft_in_place(plan: &Arc<dyn Fft<f64>>, x: &mut [Complex64], scale: f64) {
    plan.process(x);
    for v in x.iter_mut() {
        *v *= scale;
    }
}

impl ScFde {
    /// The modem for `p`.
    ///
    /// # Errors
    /// If the symbol rate is not a whole number of samples at 48 kHz.
    pub fn new(p: ScFdeParams) -> Result<Self, NotWhole> {
        let ratio = FS / p.rate;
        if (ratio - ratio.round()).abs() > 1e-9 {
            return Err(NotWhole(p.rate));
        }
        let audio_sps = ratio.round() as usize;
        let sps = (MIN_SPS..=audio_sps)
            .find(|k| audio_sps % k == 0)
            .unwrap_or(audio_sps);
        let mut planner = FftPlanner::new();
        let word_block = p.word_block().max(1);
        Ok(Self {
            p,
            uw: chu(p.guard, 1),
            sync: chu(p.sync, 1),
            audio_sps,
            sps,
            decimation: audio_sps / sps,
            audio_taps: rrc_taps(p.alpha, audio_sps, SPAN),
            taps_len: 2 * SPAN * sps + 1,
            fft_sync: planner.plan_fft_forward(p.sync),
            ifft_sync: planner.plan_fft_inverse(p.sync),
            fft_block: planner.plan_fft_forward(p.n),
            ifft_block: planner.plan_fft_inverse(p.n),
            words: if p.word == 0 {
                Vec::new()
            } else {
                word_codebook(p.word)
            },
            fft_word: planner.plan_fft_forward(word_block),
            ifft_word: planner.plan_fft_inverse(word_block),
        })
    }

    /// The numerology.
    #[must_use]
    pub fn params(&self) -> &ScFdeParams {
        &self.p
    }

    /// Audio samples a symbol.
    #[must_use]
    pub fn audio_sps(&self) -> usize {
        self.audio_sps
    }

    /// Baseband samples a symbol.
    #[must_use]
    pub fn sps(&self) -> usize {
        self.sps
    }

    /// Audio samples a baseband sample.
    #[must_use]
    pub fn decimation(&self) -> usize {
        self.decimation
    }

    /// The sync sequence.
    #[must_use]
    pub fn sync(&self) -> &[Complex64] {
        &self.sync
    }

    /// Taps of the receive filter at `sps` samples a symbol (the delay is one less).
    #[must_use]
    pub fn taps_len(&self) -> usize {
        self.taps_len
    }

    // transmit

    /// A transmission's symbols: the frame word `word` after the preamble when the numerology
    /// has one.
    ///
    /// # Panics
    /// If a block does not carry [`ScFdeParams::data`] symbols, or `word` is not one of the
    /// numerology's (none when it has none).
    #[must_use]
    pub fn symbols(&self, blocks: &[Vec<Complex64>], word: Option<usize>) -> Vec<Complex64> {
        let p = &self.p;
        let mut out =
            Vec::with_capacity(2 * p.guard + 2 * p.sync + p.word_block() + blocks.len() * p.n);
        out.extend_from_slice(&self.sync[p.sync - p.guard..]);
        out.extend_from_slice(&self.sync);
        out.extend_from_slice(&self.sync);
        out.extend_from_slice(&self.uw);
        match word {
            Some(v) => {
                assert!(v < self.words.len(), "no frame word {v}");
                out.extend_from_slice(&self.words[v]);
                out.extend_from_slice(&self.uw);
            }
            None => assert!(p.word == 0, "this numerology sends a frame word"),
        }
        for b in blocks {
            assert_eq!(b.len(), p.data(), "a block carries {} symbols", p.data());
            out.extend_from_slice(b);
            out.extend_from_slice(&self.uw);
        }
        out
    }

    /// Audio samples of a transmission of `n_blocks`, the filter's tails included.
    #[must_use]
    pub fn length(&self, n_blocks: usize) -> usize {
        let p = &self.p;
        let n_sym = 2 * p.guard + 2 * p.sync + p.word_block() + n_blocks * p.n;
        n_sym * self.audio_sps + self.audio_taps.len() - 1
    }

    /// The transmission's audio, unit RMS for unit-power symbols (a fixed scale,
    /// `sqrt(2·audio_sps)`, so the level does not depend on what a transmission carries).
    #[must_use]
    ///
    /// # Panics
    /// As [`symbols`](Self::symbols).
    pub fn audio(&self, blocks: &[Vec<Complex64>], word: Option<usize>) -> Vec<f64> {
        let s = self.symbols(blocks, word);
        let len = s.len() * self.audio_sps + self.audio_taps.len() - 1;
        let mut bb = vec![Complex64::new(0.0, 0.0); len];
        for (k, &v) in s.iter().enumerate() {
            let at = k * self.audio_sps;
            for (j, &t) in self.audio_taps.iter().enumerate() {
                bb[at + j] += v * t;
            }
        }
        let scale = (2.0 * self.audio_sps as f64).sqrt();
        let w = 2.0 * PI * self.p.centre_hz / FS;
        bb.iter()
            .enumerate()
            .map(|(n, v)| (v * Complex64::from_polar(1.0, w * n as f64)).re * scale)
            .collect()
    }

    // receive

    /// The audio mixed down, through the matched filter, every `decimation`-th sample:
    /// output `k` is the full-rate filter's output at audio sample `k·decimation`.
    #[must_use]
    pub fn baseband(&self, audio: &[f64]) -> Vec<Complex64> {
        let w = -2.0 * PI * self.p.centre_hz / FS;
        let y: Vec<Complex64> = audio
            .iter()
            .enumerate()
            .map(|(n, &a)| Complex64::from_polar(2.0 * a, w * n as f64))
            .collect();
        let taps = &self.audio_taps;
        let full = y.len() + taps.len() - 1;
        if y.is_empty() {
            return Vec::new();
        }
        (0..full.div_ceil(self.decimation))
            .map(|k| {
                let at = k * self.decimation;
                let lo = (at + 1).saturating_sub(taps.len());
                let hi = at.min(y.len() - 1);
                let mut acc = Complex64::new(0.0, 0.0);
                for i in lo..=hi {
                    acc += y[i] * taps[at - i];
                }
                acc
            })
            .collect()
    }

    /// The transmission whose audio began near `start` (audio samples into `audio`), of
    /// `n_blocks` blocks. `None` when the audio does not hold it.
    #[must_use]
    pub fn receive(&self, audio: &[f64], start: f64, n_blocks: usize) -> Option<Received> {
        self.receive_baseband(&self.baseband(audio), start, n_blocks)
    }

    /// [`receive`](Self::receive) from the baseband [`baseband`](Self::baseband) made.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn receive_baseband(
        &self,
        z: &[Complex64],
        start: f64,
        n_blocks: usize,
    ) -> Option<Received> {
        let p = &self.p;
        let sps = self.sps;
        let delay = (self.taps_len - 1) as f64;
        let nominal = start / self.decimation as f64 + delay;
        // timing: the two sync sequences, searched around where they should be
        let ref_len = 2 * p.sync * sps;
        let first_sync = nominal + (p.guard * sps) as f64;
        let span = (SEARCH_S * p.rate * sps as f64) as i64;
        let fs_i = first_sync as i64;
        let lo = (fs_i - span).max(0);
        let hi = (z.len() as i64 - ref_len as i64).min(fs_i + span);
        if hi < lo {
            return None;
        }
        let (lo, hi) = (lo as usize, hi as usize);
        let c: Vec<f64> = (lo..=hi)
            .map(|d| {
                let mut acc = Complex64::new(0.0, 0.0);
                for k in 0..2 * p.sync {
                    acc += z[d + k * sps] * self.sync[k % p.sync].conj();
                }
                acc.norm()
            })
            .collect();
        let t_sync = lo as f64 + peak(&c);
        // the UWs: each found near where a fixed clock puts it, then one line through them
        let base = p.guard + 2 * p.sync;
        let wb = p.word_block();
        let mut uw_at: Vec<f64> = Vec::with_capacity(n_blocks + 2);
        if wb > 0 {
            uw_at.push(base as f64);
        }
        uw_at.extend((0..=n_blocks).map(|i| (base + wb + i * p.n) as f64));
        let origin = t_sync - (p.guard * sps) as f64;
        let uw_len = p.guard * sps;
        let mut slope = sps as f64;
        let mut icept = origin;
        let mut found: Vec<Option<f64>> = Vec::with_capacity(uw_at.len());
        for (i, &k) in uw_at.iter().enumerate() {
            let guess = icept + slope * k;
            let a = guess.round_ties_even() as i64 - 2 * sps as i64;
            if a < 0 || a as usize + uw_len + 4 * sps > z.len() {
                found.push(None);
                continue;
            }
            let a = a as usize;
            let cc: Vec<f64> = (0..=4 * sps)
                .map(|d| {
                    let mut acc = Complex64::new(0.0, 0.0);
                    for (j, u) in self.uw.iter().enumerate() {
                        acc += z[a + d + j * sps] * u.conj();
                    }
                    acc.norm()
                })
                .collect();
            found.push(Some(a as f64 + peak(&cc)));
            if i >= 3 {
                let (xs, ys) = kept(&uw_at[..=i], &found);
                (slope, icept) = robust_line(&xs, &ys, 1.0);
            }
        }
        let (mut anchors, mut values) = kept(&uw_at, &found);
        anchors.insert(0, p.guard as f64);
        values.insert(0, t_sync);
        (slope, icept) = robust_line(&anchors, &values, 1.0);
        let n_sym = 2 * p.guard + 2 * p.sync + wb + n_blocks * p.n;
        let positions: Vec<f64> = (0..n_sym).map(|k| icept + slope * k as f64).collect();
        let mut r = sinc_interp(z, &positions);
        // a clock off by ε moves the carrier by ε·fc: the UWs' phases, one line through them
        let uw_ph: Vec<f64> = uw_at
            .iter()
            .map(|&k| {
                let kk = k as usize;
                r[kk..kk + p.guard]
                    .iter()
                    .zip(&self.uw)
                    .map(|(a, b)| a * b.conj())
                    .sum::<Complex64>()
                    .arg()
            })
            .collect();
        if uw_ph.len() >= 2 {
            let ph = unwrap(&uw_ph);
            let (w_slope, _) = robust_line(&uw_at, &ph, 0.5);
            for (k, v) in r.iter_mut().enumerate() {
                *v *= Complex64::from_polar(1.0, -w_slope * k as f64);
            }
        }
        // channel and noise from the two sync periods, at symbol spacing
        let ns = p.sync;
        let ortho_s = 1.0 / (ns as f64).sqrt();
        let s0 = p.guard;
        let mut y1 = r[s0..s0 + ns].to_vec();
        let mut y2 = r[s0 + ns..s0 + 2 * ns].to_vec();
        let mut sf = self.sync.clone();
        fft_in_place(&self.fft_sync, &mut y1, ortho_s);
        fft_in_place(&self.fft_sync, &mut y2, ortho_s);
        fft_in_place(&self.fft_sync, &mut sf, ortho_s);
        let mut h_s: Vec<Complex64> = (0..ns).map(|k| (y1[k] + y2[k]) / 2.0 / sf[k]).collect();
        let noise_s: Vec<f64> = (0..ns)
            .map(|k| (y1[k] - y2[k]).norm_sqr() / 2.0 / sf[k].norm_sqr())
            .collect();
        // the impulse response, kept inside a window as long as the guard and a half
        fft_in_place(&self.ifft_sync, &mut h_s, 1.0 / ns as f64);
        let f_s = fftfreq(ns);
        let weight: Vec<f64> = sf.iter().map(|v| v.norm()).collect();
        let level = smooth_noise(&noise_s, &f_s, Some(&weight));
        let mut order: Vec<usize> = (0..ns).collect();
        order.sort_by(|&a, &b| f_s[a].total_cmp(&f_s[b]));
        let xp: Vec<f64> = order.iter().map(|&k| f_s[k]).collect();
        let fp: Vec<f64> = order.iter().map(|&k| level[k]).collect();
        let channel = Channel {
            h_t: &h_s,
            xp: &xp,
            fp: &fp,
        };
        let (mut word, mut word_margin) = (None, 0.0);
        if wb > 0 {
            let (x, _, _) = self.equalised(
                &r[base + p.guard..base + p.guard + wb],
                &channel,
                &self.fft_word,
                &self.ifft_word,
            )?;
            let mut scores: Vec<(f64, usize)> = self
                .words
                .iter()
                .enumerate()
                .map(|(k, c)| {
                    let s = c
                        .iter()
                        .zip(&x[..p.word])
                        .map(|(a, b)| (a.conj() * b).re)
                        .sum::<f64>();
                    (s / p.word as f64, k)
                })
                .collect();
            scores.sort_by(|a, b| b.0.total_cmp(&a.0));
            word = Some(scores[0].1);
            word_margin = scores[0].0 - scores[1].0;
        }
        let mut symbols = Vec::with_capacity(n_blocks);
        let mut errs = Vec::with_capacity(n_blocks);
        let mut model = 0.0;
        for b in 0..n_blocks {
            let a = base + p.guard + wb + b * p.n;
            let (mut y, err, m) =
                self.equalised(&r[a..a + p.n], &channel, &self.fft_block, &self.ifft_block)?;
            model = m;
            errs.push(err);
            y.truncate(p.data());
            symbols.push(y);
        }
        // the UW's error is read from 32 symbols: one scale for the transmission from the
        // median block, and a block's own only where it stands well above it (a click)
        let ratios: Vec<f64> = errs.iter().map(|e| e / model).collect();
        let scale = median(&ratios).max(1.0);
        let noise_var = errs
            .iter()
            .map(|&e| {
                let v = model * scale;
                if e > 4.0 * v { e } else { v }
            })
            .collect();
        let snr_db = -10.0 * (model * scale).max(1e-12).log10();
        let start_s = (icept - delay) * self.decimation as f64;
        Some(Received {
            symbols,
            noise_var,
            snr_db,
            start: start_s,
            clock_ppm: (slope / sps as f64 - 1.0) * 1e6,
            word,
            word_margin,
        })
    }

    /// The symbols of one block `seg` (its last `guard` the unique word), equalised by MMSE with
    /// the preamble's channel and turned by the unique word's gain; with the unique word's
    /// error and the MMSE's own noise, `(1 − μ)/μ`. `None` when the channel carries nothing
    /// (silence, a closed squelch).
    fn equalised(
        &self,
        seg: &[Complex64],
        channel: &Channel<'_>,
        fft: &Arc<dyn Fft<f64>>,
        ifft: &Arc<dyn Fft<f64>>,
    ) -> Option<(Vec<Complex64>, f64, f64)> {
        let p = &self.p;
        let m = seg.len();
        let ns = p.sync;
        let (pre, post) = (p.guard / 4, p.guard + p.guard / 4);
        let mut h = vec![Complex64::new(0.0, 0.0); m];
        h[..post].copy_from_slice(&channel.h_t[..post]);
        h[m - pre..].copy_from_slice(&channel.h_t[ns - pre..]);
        fft.process(&mut h);
        let noise: Vec<f64> = fftfreq(m)
            .iter()
            .map(|&f| interp(f, channel.xp, channel.fp))
            .collect();
        let w: Vec<Complex64> = h
            .iter()
            .zip(&noise)
            .map(|(hk, nk)| hk.conj() / (hk.norm_sqr() + nk))
            .collect();
        let mu = w.iter().zip(&h).map(|(a, b)| (a * b).re).sum::<f64>() / m as f64;
        if mu.is_nan() || mu <= 1e-12 {
            return None;
        }
        let ortho = 1.0 / (m as f64).sqrt();
        let mut y = seg.to_vec();
        fft_in_place(fft, &mut y, ortho);
        for (v, wk) in y.iter_mut().zip(&w) {
            *v *= wk;
        }
        fft_in_place(ifft, &mut y, ortho / mu);
        let g = y[m - p.guard..]
            .iter()
            .zip(&self.uw)
            .map(|(x, u)| x * u.conj())
            .sum::<Complex64>()
            / p.guard as f64;
        for v in &mut y {
            *v /= g;
        }
        let err = y[m - p.guard..]
            .iter()
            .zip(&self.uw)
            .map(|(x, u)| (x - u).norm_sqr())
            .sum::<f64>()
            / p.guard as f64;
        Some((y, err, (1.0 - mu) / mu))
    }
}

fn kept(x: &[f64], found: &[Option<f64>]) -> (Vec<f64>, Vec<f64>) {
    x.iter()
        .zip(found)
        .filter_map(|(&a, f)| f.map(|v| (a, v)))
        .unzip()
}
