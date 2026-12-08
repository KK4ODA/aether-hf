// SPDX-License-Identifier: MIT OR Apache-2.0
//! Whether a 500 Hz session would carry this station's reception better than the 2 300 Hz
//! session it runs (ADR-0147).
//!
//! On 2026-12-07 another station's signal sat at 700–1300 Hz audio while KG9NI and `KK4ODA-1`
//! worked at 2300 Hz on 14.107 MHz. It covered 6 of the 16 tones the fast tone rungs send on and
//! none of the sync blocks the SNR is read from, so the readings said −3 dB while the fast data
//! met about −8: their frames decoded 0 of 10 and 0 of 15. A 500 Hz session sits at 1300–1700 Hz,
//! above the signal, where its rungs 3 and 4 carry 107 to 134 data bit/s against the wide air's 72
//! that got through.
//!
//! The advice needs three things over the last [`WINDOW_S`] of a session:
//!
//! * **the cause:** a run of [`MIN_RUN_BANDS`] or more 100 Hz bands between [`LOW_HZ`] and
//!   [`HIGH_HZ`] whose noise stands over the 500 Hz channel's own band ([`INSIDE_HZ`]): by
//!   [`INTERFERENCE_DB`] in the session's gaps, or by [`UNDER_FRAMES_DB`] under the other
//!   station's fast tone frames (the noise on each of their data tones, §8 and §9);
//! * **the symptom:** the other station's data frames delivering little per second of their air;
//! * **the prediction:** a rate controller of the 500 Hz air, at the same reading and echo,
//!   expecting [`BETTER`] times as much.
//!
//! Each alone has innocent causes: a fading path or an echo fails the fast data with nothing in
//! the gaps, and a quiet signal beside the channel costs a strong path nothing. Step 1 only
//! measures: the station logs and records the advice and tells its programs, and does nothing
//! with it. The module is sans-IO: the station and `aetherd --advice-trace` feed it the same way.

use std::collections::VecDeque;
use std::sync::Arc;

use aether_link::RateController;
use rustfft::{Fft, FftPlanner, num_complex::Complex64};
use serde::Serialize;

/// How far back the evidence reaches, seconds.
pub const WINDOW_S: f64 = 120.0;
/// How long a piece of audio waits before it is judged quiet: until no frame can still be
/// reported over it. A frame is reported once it has ended (a tone frame lasts 5.36 s) and
/// decoded (about 0.2 s).
pub const SETTLE_S: f64 = 8.0;
/// How far clear of a reported frame a quiet piece must be, seconds.
pub const GUARD_S: f64 = 0.2;
/// The samples of one piece: 42.7 ms at 48 kHz, 23.4 Hz between bins.
pub const PIECE: usize = 2048;
/// The width of a band, hertz.
pub const BAND_HZ: f64 = 100.0;
/// The bands start here: below it a radio's hum and its filter's skirt would be read.
pub const LOW_HZ: f64 = 500.0;
/// And end here, for the skirt at the top.
pub const HIGH_HZ: f64 = 2500.0;
/// The bands read.
pub const BANDS: usize = 20;
/// The 500 Hz channel's own band: the tone floor's and the 500 Hz air's tones, where the SNR is
/// read on the tone rungs. The reference every other band is judged against.
pub const INSIDE_HZ: (f64, f64) = (1300.0, 1700.0);
/// How far over the reference a band's noise in the gaps must stand to count as covered.
pub const INTERFERENCE_DB: f64 = 6.0;
/// How far over the reference a band's noise under the other station's fast tone frames must
/// stand (ADR-0147 §9). Each tone's median reads a signal 4 to 8 dB under its power, where the
/// gaps' power mean reads it at its power; clean paths read within 0.5 dB of flat.
pub const UNDER_FRAMES_DB: f64 = 3.0;
/// How many neighbouring bands make a run: 200 Hz.
pub const MIN_RUN_BANDS: usize = 2;
/// The gaps needed in the window, seconds. KG9NI's sessions had 32 to 39 s of gaps in 320 s.
pub const MIN_QUIET_S: f64 = 3.0;
/// The other station's fast tone frames needed in the window to read the noise under them: a
/// frame's tones hold 300 to 440 data symbols each, a reading's scatter about 0.4 dB.
pub const MIN_TONE_FRAMES: usize = 3;
/// The other station's data frames needed in the window.
pub const MIN_DATA_FRAMES: usize = 4;
/// The readings needed in the window.
pub const MIN_READINGS: usize = 3;
/// How much more the 500 Hz air must be expected to carry.
pub const BETTER: f64 = 1.3;
/// The lowest 500 Hz rung worth advising: rungs 0 and 1 are the tone floor's, the same frames
/// on both airs.
pub const LOWEST_RUNG: usize = 2;
/// How often a session's numbers go into the recording, seconds.
pub const READING_EVERY_S: f64 = 30.0;

const _: () = assert!(((HIGH_HZ - LOW_HZ) / BAND_HZ) as usize == BANDS);

/// One piece of audio's power in each band.
#[derive(Debug, Clone, Copy)]
struct Piece {
    start: f64,
    end: f64,
    bands: [f64; BANDS],
}

/// One of the other station's fast tone frames: each band's mean noise on the data tones in it
/// over the mean on those in the 500 Hz channel's band; `None` for a band no tone lay in.
#[derive(Debug, Clone, Copy)]
struct ToneFrameNoise {
    t: f64,
    bands: [Option<f64>; BANDS],
}

/// One of the other station's data frames the engine filed.
#[derive(Debug, Clone, Copy)]
struct DataFrame {
    t: f64,
    air_s: f64,
    bytes: f64,
}

/// What the evidence says at one moment.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Judgement {
    /// Seconds of gaps in the window.
    pub quiet_s: f64,
    /// Each band's noise over the 500 Hz channel's, dB; `None` when the gaps were too few.
    pub excess_db: Option<Vec<f64>>,
    /// The covered run in the gaps, if there is one: its low and high edges, hertz, and its mean
    /// excess, dB.
    pub run: Option<(f64, f64, f64)>,
    /// The other station's fast tone frames in the window (§8).
    pub tone_frames: usize,
    /// Each band's noise under those frames' data tones over the 500 Hz channel's, dB; a band
    /// none of their tones lay in is `None`, and all are `None` when the frames were too few.
    pub under_db: Option<Vec<Option<f64>>>,
    /// The covered run under the frames, as [`Self::run`].
    pub under_run: Option<(f64, f64, f64)>,
    /// The other station's data frames in the window.
    pub frames: usize,
    /// What they delivered per second of their air, bit/s.
    pub now_bps: Option<f64>,
    /// The median SNR the other station was read at, dB.
    pub reading_db: Option<f64>,
    /// The rung a 500 Hz session would start at.
    pub rung: Option<usize>,
    /// What that rung is expected to carry per second of its air, bit/s.
    pub predicted_bps: Option<f64>,
    /// Whether the evidence holds.
    pub advise: bool,
}

impl Judgement {
    /// The covered run: the gaps' when they show one, else the frames'.
    #[must_use]
    pub fn covered(&self) -> Option<(f64, f64, f64)> {
        self.run.or(self.under_run)
    }

    /// The covered run's edges in words: `700–1300 Hz`.
    #[must_use]
    pub fn band(&self) -> Option<String> {
        self.covered()
            .map(|(lo, hi, _)| format!("{lo:.0}–{hi:.0} Hz"))
    }

    /// The numbers, for the recording's `advice_reading` event.
    #[must_use]
    pub fn detail(&self) -> String {
        let opt = |v: Option<f64>, digits: usize| {
            v.map_or_else(|| "-".to_owned(), |v| format!("{v:.digits$}"))
        };
        let excess = self.excess_db.as_ref().map_or_else(
            || "-".to_owned(),
            |e| {
                e.iter()
                    .map(|x| format!("{x:+.0}"))
                    .collect::<Vec<_>>()
                    .join(",")
            },
        );
        let under = self.under_db.as_ref().map_or_else(
            || "-".to_owned(),
            |e| {
                e.iter()
                    .map(|x| x.map_or_else(|| ".".to_owned(), |x| format!("{x:+.0}")))
                    .collect::<Vec<_>>()
                    .join(",")
            },
        );
        let run = |run: Option<(f64, f64, f64)>| {
            run.map_or_else(
                || "-".to_owned(),
                |(lo, hi, db)| format!("{lo:.0}-{hi:.0}:{db:+.1}"),
            )
        };
        format!(
            "quiet {:.1} excess {excess} run {} tones {} under {under} under_run {} frames {} now {} reading {} rung {} predicted {} advise {}",
            self.quiet_s,
            run(self.run),
            self.tone_frames,
            run(self.under_run),
            self.frames,
            opt(self.now_bps, 0),
            opt(self.reading_db, 1),
            self.rung.map_or_else(|| "-".to_owned(), |r| r.to_string()),
            opt(self.predicted_bps, 0),
            self.advise,
        )
    }
}

/// The evidence of one contact.
pub struct Advice {
    rate: f64,
    fft: Arc<dyn Fft<f64>>,
    window: Vec<f64>,
    /// Audio not yet a whole piece, and where its first sample was.
    pending: Vec<f32>,
    pending_start: f64,
    /// Pieces waiting for every frame over them to be reported.
    unsettled: VecDeque<Piece>,
    /// The frames reported, as spans.
    spans: Vec<(f64, f64)>,
    /// Pieces of the gaps.
    quiet: VecDeque<Piece>,
    /// The noise under the other station's fast tone frames.
    tones: VecDeque<ToneFrameNoise>,
    data: VecDeque<DataFrame>,
    readings: VecDeque<(f64, f64)>,
    /// Echo readings: when, the share, and the frame's SNR.
    echoes: VecDeque<(f64, f64, f64)>,
    given: bool,
    next_reading: f64,
}

impl std::fmt::Debug for Advice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Advice")
            .field("quiet", &self.quiet.len())
            .field("data", &self.data.len())
            .field("given", &self.given)
            .finish_non_exhaustive()
    }
}

impl Advice {
    /// The evidence for audio at `audio_rate` samples a second.
    #[must_use]
    pub fn new(audio_rate: f64) -> Self {
        let n = PIECE as f64;
        Self {
            rate: audio_rate,
            fft: FftPlanner::new().plan_fft_forward(PIECE),
            window: (0..PIECE)
                .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n).cos())
                .collect(),
            pending: Vec::with_capacity(PIECE),
            pending_start: 0.0,
            unsettled: VecDeque::new(),
            spans: Vec::new(),
            quiet: VecDeque::new(),
            tones: VecDeque::new(),
            data: VecDeque::new(),
            readings: VecDeque::new(),
            echoes: VecDeque::new(),
            given: false,
            next_reading: f64::NEG_INFINITY,
        }
    }

    /// A new contact: nothing of the last one counts.
    pub fn reset(&mut self) {
        self.pending.clear();
        self.unsettled.clear();
        self.spans.clear();
        self.quiet.clear();
        self.tones.clear();
        self.data.clear();
        self.readings.clear();
        self.echoes.clear();
        self.given = false;
        self.next_reading = f64::NEG_INFINITY;
    }

    /// Audio the radio delivered, ending at `end` on the station's clock. `usable` is false while
    /// the station transmits or is deaf to its own tail: such audio is no gap.
    #[allow(clippy::cast_precision_loss)]
    pub fn hear(&mut self, audio: &[f32], end: f64, usable: bool) {
        if usable {
            if self.pending.is_empty() {
                self.pending_start = end - audio.len() as f64 / self.rate;
            }
            self.pending.extend_from_slice(audio);
            while self.pending.len() >= PIECE {
                let start = self.pending_start;
                let piece_end = start + PIECE as f64 / self.rate;
                let bands = self.bands(&self.pending[..PIECE]);
                self.pending.drain(..PIECE);
                self.pending_start = piece_end;
                self.unsettled.push_back(Piece {
                    start,
                    end: piece_end,
                    bands,
                });
            }
        } else {
            self.pending.clear();
        }
        self.settle(end);
    }

    /// A frame the station reported, from anyone: its span is no gap.
    pub fn frame(&mut self, start: f64, end: f64) {
        self.spans.push((start, end));
    }

    /// One of the other station's data frames the engine filed: `bytes` delivered if it decoded,
    /// alone or by combining, none if not.
    pub fn data(&mut self, t: f64, air_s: f64, bytes: f64) {
        self.data.push_back(DataFrame { t, air_s, bytes });
    }

    /// One of the other station's fast tone frames, decoded or not: each data tone's audio
    /// frequency as it arrived, hertz, and the noise per bin read on it (§8). A frame none of
    /// whose tones lay in the 500 Hz channel's band says nothing and is left out.
    #[allow(clippy::cast_precision_loss)]
    pub fn tones(&mut self, t: f64, tones: &[(f64, f64)]) {
        let mut sums = [0.0; BANDS];
        let mut counts = [0usize; BANDS];
        for &(hz, noise) in tones {
            if (LOW_HZ..HIGH_HZ).contains(&hz) && noise.is_finite() && noise > 0.0 {
                let b = ((hz - LOW_HZ) / BAND_HZ) as usize;
                if b < BANDS {
                    sums[b] += noise;
                    counts[b] += 1;
                }
            }
        }
        let (inside, n) = (0..BANDS)
            .filter(|&b| is_inside(b))
            .fold((0.0, 0usize), |(s, n), b| (s + sums[b], n + counts[b]));
        if n == 0 {
            return;
        }
        let reference = inside / n as f64;
        let mut bands = [None; BANDS];
        for (b, band) in bands.iter_mut().enumerate() {
            if counts[b] > 0 {
                *band = Some(sums[b] / counts[b] as f64 / reference);
            }
        }
        self.tones.push_back(ToneFrameNoise { t, bands });
    }

    /// The SNR one of the other station's frames was read at: one that decoded, or that the
    /// receiver trusts.
    pub fn reading(&mut self, t: f64, snr_db: f64) {
        self.readings.push_back((t, snr_db));
    }

    /// An echo reading of a floor frame (ADR-0087), with the frame's SNR.
    pub fn echo(&mut self, t: f64, share: f64, snr_db: f64) {
        self.echoes.push_back((t, share, snr_db));
    }

    /// Whether the advice has been given in this contact.
    #[must_use]
    pub const fn given(&self) -> bool {
        self.given
    }

    /// The evidence at `now`, judged with `narrow`, a rate controller of the 500 Hz air as an
    /// engine starts it ([`aether_link::rate_controller_for`]).
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn judge(&mut self, now: f64, narrow: &RateController) -> Judgement {
        self.forget(now);
        let quiet_s: f64 = self.quiet.iter().map(|p| p.end - p.start).sum();
        let excess_db = (quiet_s >= MIN_QUIET_S).then(|| self.excess());
        let run = excess_db
            .as_deref()
            .and_then(|excess| covered_run(excess, INTERFERENCE_DB));
        let tone_frames = self.tones.len();
        let under_db = (tone_frames >= MIN_TONE_FRAMES).then(|| self.under());
        let under_run = under_db.as_ref().and_then(|under| {
            let read: Vec<f64> = under.iter().map(|x| x.unwrap_or(f64::NAN)).collect();
            covered_run(&read, UNDER_FRAMES_DB)
        });
        let frames = self.data.len();
        let air: f64 = self.data.iter().map(|d| d.air_s).sum();
        let now_bps =
            (air > 0.0).then(|| self.data.iter().map(|d| d.bytes).sum::<f64>() * 8.0 / air);
        let reading_db = (self.readings.len() >= MIN_READINGS).then(|| {
            let mut v: Vec<f64> = self.readings.iter().map(|r| r.1).collect();
            v.sort_by(f64::total_cmp);
            let m = v.len() / 2;
            if v.len() % 2 == 1 {
                v[m]
            } else {
                f64::midpoint(v[m - 1], v[m])
            }
        });
        let (rung, predicted_bps) = reading_db.map_or((None, None), |reading| {
            let mut rc = narrow.clone();
            for &(_, share, snr) in &self.echoes {
                rc.observe_echo(Some(share), snr);
            }
            let rung = rc.safe_first_mode(reading);
            (
                Some(rung),
                Some(rc.lossless(rung) * rc.path_prior(rung, reading) * 8.0),
            )
        });
        let advise = (run.is_some() || under_run.is_some())
            && frames >= MIN_DATA_FRAMES
            && rung.is_some_and(|r| r >= LOWEST_RUNG)
            && match (predicted_bps, now_bps) {
                (Some(p), Some(n)) => p > 0.0 && p >= BETTER * n,
                _ => false,
            };
        Judgement {
            quiet_s,
            excess_db,
            run,
            tone_frames,
            under_db,
            under_run,
            frames,
            now_bps,
            reading_db,
            rung,
            predicted_bps,
            advise,
        }
    }

    /// The judgement at `now` once a contact, the first time the evidence holds.
    pub fn advice(&mut self, now: f64, narrow: &RateController) -> Option<Judgement> {
        if self.given {
            return None;
        }
        let judgement = self.judge(now, narrow);
        if judgement.advise {
            self.given = true;
            return Some(judgement);
        }
        None
    }

    /// Whether the numbers are due in the recording at `now`; the next are due a
    /// [`READING_EVERY_S`] later.
    pub fn reading_due(&mut self, now: f64) -> bool {
        if now < self.next_reading {
            return false;
        }
        self.next_reading = now + READING_EVERY_S;
        true
    }

    fn bands(&self, audio: &[f32]) -> [f64; BANDS] {
        let mut buf: Vec<Complex64> = audio
            .iter()
            .zip(&self.window)
            .map(|(&x, &w)| Complex64::new(f64::from(x) * w, 0.0))
            .collect();
        self.fft.process(&mut buf);
        let mut bands = [0.0; BANDS];
        let bin_hz = self.rate / PIECE as f64;
        for (k, c) in buf.iter().enumerate().take(PIECE / 2) {
            let f = k as f64 * bin_hz;
            if !(LOW_HZ..HIGH_HZ).contains(&f) {
                continue;
            }
            let b = ((f - LOW_HZ) / BAND_HZ) as usize;
            if let Some(slot) = bands.get_mut(b) {
                *slot += c.norm_sqr();
            }
        }
        bands
    }

    /// Pieces no frame can still be reported over are judged: a gap's, or a frame's.
    fn settle(&mut self, now: f64) {
        while let Some(piece) = self.unsettled.front().copied() {
            if piece.end > now - SETTLE_S {
                break;
            }
            self.unsettled.pop_front();
            let covered = self
                .spans
                .iter()
                .any(|&(s, e)| s - GUARD_S < piece.end && piece.start < e + GUARD_S);
            if !covered {
                self.quiet.push_back(piece);
            }
        }
        // a span ending before the oldest piece still to judge can cover nothing more
        let oldest = self.unsettled.front().map_or(now - SETTLE_S, |p| p.start);
        self.spans.retain(|&(_, e)| e + GUARD_S >= oldest);
    }

    fn forget(&mut self, now: f64) {
        let since = now - WINDOW_S;
        while self.quiet.front().is_some_and(|p| p.end < since) {
            self.quiet.pop_front();
        }
        while self.tones.front().is_some_and(|f| f.t < since) {
            self.tones.pop_front();
        }
        while self.data.front().is_some_and(|d| d.t < since) {
            self.data.pop_front();
        }
        while self.readings.front().is_some_and(|r| r.0 < since) {
            self.readings.pop_front();
        }
        while self.echoes.front().is_some_and(|e| e.0 < since) {
            self.echoes.pop_front();
        }
    }

    /// Each band's mean power over the gaps against the 500 Hz channel's band, dB.
    #[allow(clippy::cast_precision_loss)]
    fn excess(&self) -> Vec<f64> {
        let mut sums = [0.0; BANDS];
        for piece in &self.quiet {
            for (sum, p) in sums.iter_mut().zip(piece.bands) {
                *sum += p;
            }
        }
        let inside: Vec<f64> = (0..BANDS)
            .filter(|&b| is_inside(b))
            .map(|b| sums[b])
            .collect();
        let reference = inside.iter().sum::<f64>() / inside.len() as f64;
        sums.iter()
            .map(|&s| 10.0 * ((s + 1e-30) / (reference + 1e-30)).log10())
            .collect()
    }
}

impl Advice {
    /// Each band's mean, over the fast tone frames whose tones lay in it, of its noise against
    /// the 500 Hz channel's band, dB; `None` for a band no frame read.
    #[allow(clippy::cast_precision_loss)]
    fn under(&self) -> Vec<Option<f64>> {
        (0..BANDS)
            .map(|b| {
                let read: Vec<f64> = self.tones.iter().filter_map(|f| f.bands[b]).collect();
                (!read.is_empty())
                    .then(|| 10.0 * (read.iter().sum::<f64>() / read.len() as f64).log10())
            })
            .collect()
    }
}

/// Whether band `b` lies in the 500 Hz channel's band.
#[allow(clippy::cast_precision_loss)]
fn is_inside(b: usize) -> bool {
    let lo = LOW_HZ + b as f64 * BAND_HZ;
    lo >= INSIDE_HZ.0 && lo + BAND_HZ <= INSIDE_HZ.1
}

/// The longest run of bands outside the 500 Hz channel standing `threshold_db` over it, at
/// least [`MIN_RUN_BANDS`] long: its edges and its mean excess.
#[allow(clippy::cast_precision_loss)]
fn covered_run(excess: &[f64], threshold_db: f64) -> Option<(f64, f64, f64)> {
    let mut best: Option<(usize, usize)> = None;
    let mut start: Option<usize> = None;
    for b in 0..=excess.len() {
        let covered = b < excess.len() && !is_inside(b) && excess[b] >= threshold_db;
        match (covered, start) {
            (true, None) => start = Some(b),
            (false, Some(s)) => {
                let longer = best.is_none_or(|(bs, be)| b - s > be - bs);
                if b - s >= MIN_RUN_BANDS && longer {
                    best = Some((s, b));
                }
                start = None;
            }
            _ => {}
        }
    }
    best.map(|(s, e)| {
        let mean = excess[s..e].iter().sum::<f64>() / (e - s) as f64;
        (
            LOW_HZ + s as f64 * BAND_HZ,
            LOW_HZ + e as f64 * BAND_HZ,
            mean,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f64 = 48_000.0;

    /// A narrow air's controller, as the station builds it.
    fn narrow() -> RateController {
        let params = crate::station::params_for(500).expect("500 Hz");
        aether_link::rate_controller_for(&crate::air::hf::phy_timing(params), false)
    }

    /// Deterministic noise: `SplitMix64` to uniforms, twelve of them to a near-Gaussian.
    struct Noise(u64);
    impl Noise {
        fn next(&mut self) -> f64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            (z >> 11) as f64 / (1u64 << 53) as f64
        }
        fn gauss(&mut self) -> f64 {
            (0..12).map(|_| self.next()).sum::<f64>() - 6.0
        }
    }

    /// `seconds` of white noise at `level`, with a signal of sines every 10 Hz over `band` at
    /// `band_db` over the noise in that band when given.
    fn audio(seconds: f64, from: f64, level: f64, band: Option<((f64, f64), f64)>) -> Vec<f32> {
        let n = (seconds * RATE) as usize;
        let mut noise = Noise(7);
        let tones: Vec<f64> = band.map_or_else(Vec::new, |((lo, hi), _)| {
            let mut f = lo + 5.0;
            let mut v = Vec::new();
            while f < hi {
                v.push(f);
                f += 10.0;
            }
            v
        });
        // white noise of variance level² has level²/(RATE/2) a hertz; the tones share
        // `band_db` over that in their band
        let amp = band.map_or(0.0, |((lo, hi), db)| {
            let per_hz = level * level / (RATE / 2.0);
            let power = per_hz * (hi - lo) * 10f64.powf(db / 10.0);
            (2.0 * power / tones.len() as f64).sqrt()
        });
        (0..n)
            .map(|i| {
                let t = from + i as f64 / RATE;
                let s: f64 = tones
                    .iter()
                    .enumerate()
                    .map(|(k, f)| (std::f64::consts::TAU * f * t + k as f64 * 1.7).sin())
                    .sum();
                (level * noise.gauss() + amp * s) as f32
            })
            .collect()
    }

    /// Feed `audio` in 20 ms blocks from `from`, all of it a gap.
    fn feed(advice: &mut Advice, audio: &[f32], from: f64) -> f64 {
        let block = (0.02 * RATE) as usize;
        let mut t = from;
        for chunk in audio.chunks(block) {
            t += chunk.len() as f64 / RATE;
            advice.hear(chunk, t, true);
        }
        t
    }

    /// Frames of the other station: `n` tone frames at rung 4, decoding or not, read at
    /// `snr_db`.
    fn frames(advice: &mut Advice, at: f64, n: usize, decoding: bool, snr_db: f64) {
        for k in 0..n {
            let t = at + k as f64;
            advice.data(t, 5.36, if decoding { 102.0 } else { 0.0 });
            advice.reading(t, snr_db);
        }
    }

    #[test]
    fn a_signal_beside_the_channel_with_the_fast_data_failing_is_advised() {
        let mut advice = Advice::new(RATE);
        let a = audio(12.0, 0.0, 0.01, Some(((700.0, 1300.0), 10.0)));
        let end = feed(&mut advice, &a, 0.0);
        frames(&mut advice, end - 6.0, 6, false, -3.3);
        let judged = advice.judge(end, &narrow());
        let (lo, hi, db) = judged.run.expect("a run");
        assert!(
            (600.0..=800.0).contains(&lo) && (1200.0..=1300.0).contains(&hi),
            "{lo}-{hi}"
        );
        assert!(db > 7.0, "{db}");
        assert!(judged.rung.is_some_and(|r| r >= LOWEST_RUNG), "{judged:?}");
        assert!(judged.advise, "{judged:?}");
        assert!(advice.advice(end, &narrow()).is_some());
        assert!(advice.advice(end, &narrow()).is_none(), "once a contact");
        advice.reset();
        assert!(!advice.given());
    }

    #[test]
    fn flat_gaps_give_no_advice_whatever_the_data_does() {
        let mut advice = Advice::new(RATE);
        let a = audio(12.0, 0.0, 0.01, None);
        let end = feed(&mut advice, &a, 0.0);
        frames(&mut advice, end - 6.0, 6, false, -3.3);
        let judged = advice.judge(end, &narrow());
        let excess = judged.excess_db.clone().expect("gaps read");
        assert!(excess.iter().all(|x| x.abs() < 3.0), "{excess:?}");
        assert!(judged.run.is_none() && !judged.advise, "{judged:?}");
    }

    #[test]
    fn data_that_gets_through_gives_no_advice() {
        let mut advice = Advice::new(RATE);
        let a = audio(12.0, 0.0, 0.01, Some(((700.0, 1300.0), 10.0)));
        let end = feed(&mut advice, &a, 0.0);
        frames(&mut advice, end - 6.0, 6, true, -3.3);
        let judged = advice.judge(end, &narrow());
        assert!(judged.run.is_some(), "{judged:?}");
        assert!(!judged.advise, "{judged:?}");
    }

    #[test]
    fn a_reading_on_the_floor_gives_no_advice() {
        let mut advice = Advice::new(RATE);
        let a = audio(12.0, 0.0, 0.01, Some(((700.0, 1300.0), 10.0)));
        let end = feed(&mut advice, &a, 0.0);
        frames(&mut advice, end - 6.0, 6, false, -16.0);
        let judged = advice.judge(end, &narrow());
        assert!(judged.rung.is_some_and(|r| r < LOWEST_RUNG), "{judged:?}");
        assert!(!judged.advise, "{judged:?}");
    }

    #[test]
    fn audio_under_a_frame_or_while_transmitting_is_no_gap() {
        let mut advice = Advice::new(RATE);
        let block = (0.02 * RATE) as usize;
        let noisy = audio(20.0, 0.0, 0.01, None);
        let mut t = 0.0;
        for (i, chunk) in noisy.chunks(block).enumerate() {
            t += chunk.len() as f64 / RATE;
            // the first 5 s keyed, the next 5 s a frame's, the rest a gap
            advice.hear(chunk, t, i * block >= (5.0 * RATE) as usize);
            if i == 0 {
                advice.frame(5.0, 10.0);
            }
        }
        let judged = advice.judge(t, &narrow());
        // 20 s heard, 8 s still settling, 5 s keyed and 5.4 s under the frame and its guards
        assert!((1.0..2.0).contains(&judged.quiet_s), "{}", judged.quiet_s);
    }

    #[test]
    fn evidence_older_than_the_window_is_forgotten() {
        let mut advice = Advice::new(RATE);
        frames(&mut advice, 0.0, 6, false, -3.3);
        let judged = advice.judge(WINDOW_S + 10.0, &narrow());
        assert_eq!(judged.frames, 0);
        assert!(judged.reading_db.is_none());
    }

    /// A fast tone frame's sixteen data tones, `spacing` hertz apart about 1500 Hz, their noise
    /// `profile(hz)` dB.
    fn tone_frame(spacing: f64, profile: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
        (0..16)
            .map(|k| {
                let hz = 1500.0 + (f64::from(k) - 7.5) * spacing;
                (hz, 10f64.powf(profile(hz) / 10.0))
            })
            .collect()
    }

    #[test]
    fn a_signal_under_the_fast_data_is_read_with_no_gaps() {
        // KG9NI's 20 m sessions (ADR-0147 §8): a signal at 700-1300 Hz under the fast data, and
        // no gap to read it in
        let mut advice = Advice::new(RATE);
        let covered = |hz: f64| {
            if (700.0..1300.0).contains(&hz) {
                8.0
            } else {
                0.0
            }
        };
        for k in 0..4 {
            advice.tones(f64::from(k), &tone_frame(100.0, covered));
        }
        frames(&mut advice, 0.0, 6, false, -3.3);
        let judged = advice.judge(10.0, &narrow());
        assert!(
            judged.excess_db.is_none() && judged.run.is_none(),
            "{judged:?}"
        );
        assert_eq!(judged.tone_frames, 4);
        let (lo, hi, db) = judged.under_run.expect("a run under the frames");
        assert!(
            (lo - 700.0).abs() < 1e-9 && (hi - 1300.0).abs() < 1e-9,
            "{lo}-{hi}"
        );
        assert!((db - 8.0).abs() < 1e-9, "{db}");
        assert_eq!(judged.band().as_deref(), Some("700–1300 Hz"));
        assert!(judged.advise, "{judged:?}");
        assert!(
            judged.detail().contains("under_run 700-1300:+8.0"),
            "{}",
            judged.detail()
        );
        // the field's reading under the frames, 4 dB over (ADR-0147 §9): a run there, none in
        // the gaps at the same excess
        let mut advice = Advice::new(RATE);
        for k in 0..4 {
            advice.tones(
                f64::from(k),
                &tone_frame(100.0, |hz| if hz < 1300.0 { 4.0 } else { 0.0 }),
            );
        }
        frames(&mut advice, 0.0, 6, false, -3.3);
        let judged = advice.judge(10.0, &narrow());
        assert!(judged.under_run.is_some() && judged.advise, "{judged:?}");
    }

    #[test]
    fn the_noise_under_the_frames_needs_a_few_frames_and_a_run_outside_the_channel() {
        let mut advice = Advice::new(RATE);
        let covered = |hz: f64| {
            if (700.0..1300.0).contains(&hz) {
                8.0
            } else {
                0.0
            }
        };
        for k in 0..2 {
            advice.tones(f64::from(k), &tone_frame(100.0, covered));
        }
        frames(&mut advice, 0.0, 6, false, -3.3);
        let judged = advice.judge(10.0, &narrow());
        assert!(judged.under_db.is_none() && !judged.advise, "{judged:?}");
        // a fading path's dome: the edges read lower than the middle, which is the reference
        let dome = |hz: f64| -((hz - 1500.0) / 300.0).powi(2);
        let mut advice = Advice::new(RATE);
        for k in 0..6 {
            advice.tones(f64::from(k), &tone_frame(100.0, dome));
        }
        frames(&mut advice, 0.0, 6, false, -3.3);
        let judged = advice.judge(10.0, &narrow());
        let under = judged.under_db.clone().expect("read");
        assert!(under.iter().flatten().all(|&x| x <= 0.5), "{under:?}");
        assert!(judged.under_run.is_none() && !judged.advise, "{judged:?}");
        // a slow kind's tones, 50 Hz apart, read only the bands they lie in
        let mut advice = Advice::new(RATE);
        for k in 0..3 {
            advice.tones(
                f64::from(k),
                &tone_frame(50.0, |hz| if hz < 1300.0 { 9.0 } else { 0.0 }),
            );
        }
        let under = advice.judge(10.0, &narrow()).under_db.expect("read");
        assert!(under[..6].iter().all(Option::is_none), "{under:?}");
        assert!(
            under[6].is_some_and(|x| (x - 9.0).abs() < 1e-9),
            "{under:?}"
        );
        // a frame none of whose tones lay in the 500 Hz channel's band says nothing
        let mut advice = Advice::new(RATE);
        advice.tones(0.0, &[(800.0, 4.0), (900.0, 4.0), (2000.0, 1.0)]);
        assert_eq!(advice.judge(10.0, &narrow()).tone_frames, 0);
    }

    #[test]
    fn the_run_is_the_longest_beside_the_channel() {
        let mut e = vec![0.0; BANDS];
        // 700-1300 Hz covered; the 500 Hz channel's band is never a run
        for x in &mut e[2..8] {
            *x = 9.0;
        }
        for x in &mut e[8..12] {
            *x = 0.0;
        }
        e[13] = 8.0; // one band alone is no run
        let (lo, hi, db) = covered_run(&e, INTERFERENCE_DB).expect("run");
        assert!((lo - 700.0).abs() < 1e-9 && (hi - 1300.0).abs() < 1e-9 && (db - 9.0).abs() < 1e-9);
        let inside_only: Vec<f64> = (0..BANDS)
            .map(|b| if is_inside(b) { 20.0 } else { 0.0 })
            .collect();
        assert!(covered_run(&inside_only, INTERFERENCE_DB).is_none());
        // the frames' threshold: 4 dB counts under them and not in the gaps, 2 dB in neither
        let four: Vec<f64> = (0..BANDS).map(|b| if b < 6 { 4.0 } else { 0.0 }).collect();
        assert!(covered_run(&four, INTERFERENCE_DB).is_none());
        assert!(covered_run(&four, UNDER_FRAMES_DB).is_some());
        let two: Vec<f64> = four.iter().map(|x| x / 2.0).collect();
        assert!(covered_run(&two, UNDER_FRAMES_DB).is_none());
    }
}
