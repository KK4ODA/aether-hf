//! 1200 baud AFSK (Bell 202): mark 1200 Hz, space 2200 Hz, NRZI, as AX.25 packet uses it.
//!
//! The port of `aether_model.packet.afsk`. The receiver runs at 12 kHz, ten samples a bit,
//! behind a band filter; each tone's energy over the last bit is compared at several weights of
//! the space tone ([`SLICER_DB`]), each slicer with a clock of its own, and a frame any slicer
//! decodes counts once. [`Receiver`] takes the audio in blocks of any size and finds what the
//! model's batch `demodulate` finds, in the same order.

use std::f64::consts::PI;

use crate::hdlc::{self, Deframer};
use crate::{fx25, il2p};

/// Bits a second.
pub const BAUD: f64 = 1200.0;
/// The mark tone (a 1 level), Hz.
pub const MARK_HZ: f64 = 1200.0;
/// The space tone (a 0 level), Hz.
pub const SPACE_HZ: f64 = 2200.0;
/// The receiver's own rate, ten samples a bit.
pub const DEMOD_RATE: u32 = 12_000;
/// The decimation filter's cutoff at the input rate.
pub const DECIM_CUTOFF_HZ: f64 = 4_500.0;
/// The decimation filter's length.
pub const DECIM_TAPS: usize = 63;
/// The band filter ahead of the tone detectors.
pub const BAND_HZ: (f64, f64) = (900.0, 2_500.0);
/// The band filter's length.
pub const BAND_TAPS: usize = 49;
/// The space tone's weight in each slicer, dB.
pub const SLICER_DB: [f64; 7] = [-6.0, -3.0, 0.0, 3.0, 6.0, 9.0, 12.0];
/// How far a transition pulls a slicer's clock toward it.
pub const PLL_PULL: f64 = 0.3;
/// The samples after which both tones' oscillators repeat at the receiver's rate.
pub const OSC_PERIOD: usize = 60;
/// Frames from two slicers ending within this many receiver samples are one.
pub const SAME_FRAME_SAMPLES: u64 = 40;
/// Samples a bit at the receiver's rate.
const BIT_SAMPLES: usize = 10;
/// The most bits an FX.25 block sends after its frame's closing flag.
const LONGEST_TAIL: u64 = 8 * 255;

/// A Hamming window of `n` points.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn hamming(n: usize) -> Vec<f64> {
    (0..n)
        .map(|k| 0.54 - 0.46 * (2.0 * PI * k as f64 / (n - 1) as f64).cos())
        .collect()
}

#[allow(clippy::cast_precision_loss)]
fn ideal_lowpass(f: f64, rate: f64, n: usize) -> Vec<f64> {
    let fc = f / rate;
    (0..n)
        .map(|k| {
            let m = k as f64 - (n - 1) as f64 / 2.0;
            if m == 0.0 {
                2.0 * fc
            } else {
                (2.0 * PI * fc * m).sin() / (PI * m)
            }
        })
        .collect()
}

/// A windowed-sinc low-pass of `n` taps (odd), unit gain at DC.
#[must_use]
pub fn lowpass_taps(cutoff_hz: f64, rate: f64, n: usize) -> Vec<f64> {
    let h: Vec<f64> = ideal_lowpass(cutoff_hz, rate, n)
        .iter()
        .zip(hamming(n))
        .map(|(a, w)| a * w)
        .collect();
    let sum: f64 = h.iter().sum();
    h.iter().map(|v| v / sum).collect()
}

/// A windowed-sinc band-pass of `n` taps, unit gain at the band's centre.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn bandpass_taps(band: (f64, f64), rate: f64, n: usize) -> Vec<f64> {
    let hi = ideal_lowpass(band.1, rate, n);
    let lo = ideal_lowpass(band.0, rate, n);
    let h: Vec<f64> = hi
        .iter()
        .zip(&lo)
        .zip(hamming(n))
        .map(|((a, b), w)| (a - b) * w)
        .collect();
    let w = 2.0 * PI * (band.0 + band.1) / 2.0 / rate;
    let (re, im) = h.iter().enumerate().fold((0.0, 0.0), |(re, im), (k, v)| {
        let a = w * k as f64;
        (re + v * a.cos(), im - v * a.sin())
    });
    let gain = re.hypot(im);
    h.iter().map(|v| v / gain).collect()
}

/// The audio of one transmission at `rate`: `preamble` flags, the frames, `postamble` flags,
/// a continuous-phase sine of `amplitude`.
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn modulate(
    frames: &[Vec<u8>],
    rate: u32,
    preamble: usize,
    postamble: usize,
    amplitude: f64,
) -> Vec<f64> {
    tones(
        &hdlc::nrzi_encode(&hdlc::frame_bits(frames, preamble, postamble), 1),
        rate,
        amplitude,
    )
}

/// The audio of one IL2P transmission: `preamble` alternating bits, then each frame's sync word
/// and packet, with the header's Max FEC bit set ([`il2p::encode`]). Mark is 1, with no
/// differential encoding (IL2P draft 0.6).
///
/// # Errors
/// [`il2p::TooLong`] for a frame IL2P cannot carry.
pub fn modulate_il2p(
    frames: &[Vec<u8>],
    rate: u32,
    preamble: usize,
    crc: bool,
    amplitude: f64,
) -> Result<Vec<f64>, il2p::TooLong> {
    Ok(tones(
        &il2p::packet_bits(frames, preamble, crc, true)?,
        rate,
        amplitude,
    ))
}

/// The audio of one FX.25 transmission: as [`modulate`], each frame in an FX.25 block with
/// `check` parity bytes (a frame no block holds goes as plain AX.25).
///
/// # Errors
/// [`fx25::BadCheck`] for a check-byte count other than 16, 32 or 64.
pub fn modulate_fx25(
    frames: &[Vec<u8>],
    rate: u32,
    preamble: usize,
    postamble: usize,
    check: usize,
    amplitude: f64,
) -> Result<Vec<f64>, fx25::BadCheck> {
    Ok(tones(
        &hdlc::nrzi_encode(&fx25::frame_bits(frames, preamble, postamble, check)?, 1),
        rate,
        amplitude,
    ))
}

/// Line levels as Bell 202 tones, mark 1, a continuous-phase sine of `amplitude`.
#[must_use]
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
pub fn tones(levels: &[u8], rate: u32, amplitude: f64) -> Vec<f64> {
    let per_bit = f64::from(rate) / BAUD;
    let total = (levels.len() as f64 * per_bit).ceil() as usize;
    let mut out = Vec::with_capacity(total);
    let mut phase: f64 = 0.0;
    for (i, &level) in levels.iter().enumerate() {
        let tone = if level == 1 { MARK_HZ } else { SPACE_HZ };
        let step = 2.0 * PI * tone / f64::from(rate);
        let end = (((i + 1) as f64) * per_bit).ceil() as usize;
        while out.len() < end && out.len() < total {
            out.push(amplitude * phase.sin());
            phase += step;
            if phase > 2.0 * PI {
                phase -= 2.0 * PI;
            }
        }
    }
    out
}

/// A frame decoded: its bytes without the FCS, and the input sample it ended at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    /// The frame, address field to information, without its FCS.
    pub frame: Vec<u8>,
    /// The input sample (counted from the receiver's start) the frame's last bit was read at.
    pub end: u64,
}

/// A causal FIR filter fed a sample at a time: `y[n] = Σ h[k] x[n−k]`, zero before the start.
#[derive(Debug, Clone)]
struct Fir {
    taps: Vec<f64>,
    // the last `taps.len()` inputs, newest at `pos`
    ring: Vec<f64>,
    pos: usize,
    seen: usize,
}

impl Fir {
    fn new(taps: Vec<f64>) -> Self {
        let n = taps.len();
        Self {
            taps,
            ring: vec![0.0; n],
            pos: n - 1,
            seen: 0,
        }
    }

    /// Takes a sample without computing an output (a decimator's skipped samples).
    fn feed(&mut self, x: f64) {
        self.pos = (self.pos + 1) % self.ring.len();
        self.ring[self.pos] = x;
        self.seen += 1;
    }

    /// The output once `x` is in.
    fn output(&self) -> f64 {
        let n = self.ring.len();
        let mut acc = 0.0;
        for k in 0..n.min(self.seen) {
            acc += self.taps[k] * self.ring[(self.pos + n - k) % n];
        }
        acc
    }
}

/// One tone's envelope: the signal mixed down, summed over a bit, its magnitude.
#[derive(Debug, Clone)]
struct Tone {
    cos: [f64; OSC_PERIOD],
    sin: [f64; OSC_PERIOD],
    i: Fir,
    q: Fir,
}

impl Tone {
    #[allow(clippy::cast_precision_loss)]
    fn new(hz: f64) -> Self {
        let w = 2.0 * PI * hz / f64::from(DEMOD_RATE);
        let mut cos = [0.0; OSC_PERIOD];
        let mut sin = [0.0; OSC_PERIOD];
        for m in 0..OSC_PERIOD {
            cos[m] = (w * m as f64).cos();
            sin[m] = (w * m as f64).sin();
        }
        Self {
            cos,
            sin,
            i: Fir::new(vec![1.0; BIT_SAMPLES]),
            q: Fir::new(vec![1.0; BIT_SAMPLES]),
        }
    }

    #[allow(clippy::many_single_char_names)] // the model's names
    fn push(&mut self, x: f64, n: u64) -> f64 {
        #[allow(clippy::cast_possible_truncation)]
        let m = (n % OSC_PERIOD as u64) as usize;
        self.i.feed(x * self.cos[m]);
        self.q.feed(x * self.sin[m]);
        let (i, q) = (self.i.output(), self.q.output());
        (i * i + q * q).sqrt()
    }
}

/// One slicer: a weight of the space tone, a clock, NRZI and a deframer.
#[derive(Debug, Clone)]
struct Slicer {
    gain: f64,
    phase: f64,
    prev: f64,
    last_level: u8,
    deframer: Deframer,
    fx25: fx25::Deframer,
    il2p: il2p::Deframer,
}

impl Slicer {
    fn new(db: f64) -> Self {
        Self {
            gain: 10f64.powf(db / 20.0),
            phase: 0.0,
            prev: 0.0,
            last_level: 1,
            deframer: Deframer::new(),
            fx25: fx25::Deframer::new(),
            il2p: il2p::Deframer::new(),
        }
    }

    /// The decision at receiver sample `n`; the line level, when one is read there.
    fn level(&mut self, v: f64, n: u64) -> Option<u8> {
        let step = BAUD / f64::from(DEMOD_RATE);
        let before = self.phase;
        self.phase += step;
        if (v > 0.0) != (self.prev > 0.0) && n > 0 {
            #[allow(clippy::float_cmp)]
            let frac = if self.prev == v {
                0.5
            } else {
                self.prev / (self.prev - v)
            };
            let at = before + step * frac;
            let err = if at >= 0.5 { at - 1.0 } else { at };
            self.phase -= PLL_PULL * err;
        }
        let mut out = None;
        if before < 0.5 && 0.5 <= self.phase {
            out = Some(u8::from(v > 0.0));
        }
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        self.prev = v;
        out
    }
}

/// The readings at one receiver sample, for [`Receiver::trace`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trace {
    /// The band filter's output.
    pub front_end: f64,
    /// The mark tone's envelope.
    pub mark: f64,
    /// The space tone's envelope.
    pub space: f64,
}

/// The 1200 baud receiver, fed audio in blocks of any size.
#[derive(Debug, Clone)]
pub struct Receiver {
    decim: u64,
    decimator: Option<Fir>,
    input: u64,
    band: Fir,
    n: u64,
    mark: Tone,
    space: Tone,
    slicers: Vec<Slicer>,
    recent: Vec<Heard>,
    traced: Option<Vec<(Trace, Vec<Option<u8>>)>>,
}

/// The receiver was asked for a rate it does not take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateError(pub u32);

impl std::fmt::Display for RateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the receiver takes a multiple of {DEMOD_RATE} Hz, not {}",
            self.0
        )
    }
}

impl std::error::Error for RateError {}

impl Receiver {
    /// A receiver for audio at `rate`, a multiple of [`DEMOD_RATE`].
    ///
    /// # Errors
    /// [`RateError`] for any other rate.
    pub fn new(rate: u32) -> Result<Self, RateError> {
        if rate == 0 || rate % DEMOD_RATE != 0 {
            return Err(RateError(rate));
        }
        let decim = rate / DEMOD_RATE;
        Ok(Self {
            decim: u64::from(decim),
            decimator: (decim > 1)
                .then(|| Fir::new(lowpass_taps(DECIM_CUTOFF_HZ, f64::from(rate), DECIM_TAPS))),
            input: 0,
            band: Fir::new(bandpass_taps(BAND_HZ, f64::from(DEMOD_RATE), BAND_TAPS)),
            n: 0,
            mark: Tone::new(MARK_HZ),
            space: Tone::new(SPACE_HZ),
            slicers: SLICER_DB.iter().map(|&db| Slicer::new(db)).collect(),
            recent: Vec::new(),
            traced: None,
        })
    }

    /// Keeps every receiver sample's readings and each slicer's bit, for tests.
    #[must_use]
    pub fn traced(mut self) -> Self {
        self.traced = Some(Vec::new());
        self
    }

    /// What was traced so far: each receiver sample's readings and each slicer's bit there.
    #[must_use]
    pub fn trace(&self) -> &[(Trace, Vec<Option<u8>>)] {
        self.traced.as_deref().unwrap_or(&[])
    }

    /// Input samples taken so far.
    #[must_use]
    pub fn position(&self) -> u64 {
        self.input
    }

    /// Takes a block of audio; returns the frames that ended in it, in the order they ended.
    pub fn push(&mut self, audio: &[f64]) -> Vec<Heard> {
        let mut out = Vec::new();
        for &x in audio {
            let index = self.input;
            self.input += 1;
            let y = match &mut self.decimator {
                Some(fir) => {
                    fir.feed(x);
                    if index % self.decim != 0 {
                        continue;
                    }
                    fir.output()
                }
                None => x,
            };
            self.sample(y, &mut out);
        }
        out
    }

    fn sample(&mut self, y: f64, out: &mut Vec<Heard>) {
        let n = self.n;
        self.n += 1;
        self.band.feed(y);
        let x = self.band.output();
        let mark = self.mark.push(x, n);
        let space = self.space.push(x, n);
        let end = n * self.decim;
        let same = SAME_FRAME_SAMPLES * self.decim;
        let per_bit = BIT_SAMPLES as u64 * self.decim;
        self.recent
            .retain(|h| end - h.end <= same + LONGEST_TAIL * per_bit);
        let mut bits = Vec::new();
        for k in 0..self.slicers.len() {
            let slicer = &mut self.slicers[k];
            let level = slicer.level(mark - slicer.gain * space, n);
            let bit = level.map(|level| {
                let bit = u8::from(level == slicer.last_level);
                slicer.last_level = level;
                bit
            });
            if self.traced.is_some() {
                bits.push(bit);
            }
            let (Some(level), Some(bit)) = (level, bit) else {
                continue;
            };
            // an FX.25 copy may match a plain copy that ended its block's tail sooner
            let plain = slicer.deframer.push(bit);
            let block = slicer.fx25.push(bit);
            let tail = slicer.fx25.tail() as u64;
            let frames = [(plain, 0), (block, tail), (slicer.il2p.push(level), 0)];
            for (frame, tail) in frames {
                let Some(frame) = frame else { continue };
                let window = same + tail * per_bit;
                if self
                    .recent
                    .iter()
                    .any(|h| h.frame == frame && end - h.end <= window)
                {
                    continue;
                }
                let heard = Heard { frame, end };
                self.recent.push(heard.clone());
                out.push(heard);
            }
        }
        if let Some(trace) = &mut self.traced {
            trace.push((
                Trace {
                    front_end: x,
                    mark,
                    space,
                },
                bits,
            ));
        }
    }
}

/// Every frame in `audio` at `rate`, once each, in the order they ended.
///
/// # Errors
/// [`RateError`] for a rate the receiver does not take.
pub fn demodulate(audio: &[f64], rate: u32) -> Result<Vec<Heard>, RateError> {
    Ok(Receiver::new(rate)?.push(audio))
}
