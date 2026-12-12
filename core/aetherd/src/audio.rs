//! Sound cards: capture in, playback out, at the waveform's audio rate.
//!
//! The modem is written against [`AudioIo`], not against a sound card, so the run loop is the
//! same whether the samples come from a radio interface, a recording or another process. That
//! is what lets two stations be tested against each other without hardware.
//!
//! # Why there are queues in the middle
//!
//! A sound card's callbacks run on a thread the operating system owns, and that thread must
//! never be made to wait: it has a few milliseconds to produce its next buffer and no more.
//! So the callbacks only move samples in and out of a queue, and the modem — which does the
//! transforms, the decoding and the protocol — runs on its own thread and takes whatever has
//! arrived. The queues are bounded: a modem that has fallen behind must drop old audio rather
//! than grow until the machine runs out of memory, and it says so when it does, because
//! silently losing audio looks exactly like a bad band.
//!
//! # Why the playback queue holds a whole burst
//!
//! The playback callback plays silence when the queue is empty — it has nothing else to
//! play — and a transmission with a hole in it is what that silence is when the transmitter
//! is keyed. The modem thread used to keep a quarter second queued and top it up between
//! blocks, so any single block that cost it more than that — a frame of somebody else's
//! landing in the decoder, a slow disk, the scheduler — put a hole in the burst on the air,
//! and nothing counted it (`field/TX-ONSET-FINDINGS.md`). So the modem now hands the whole
//! rendered burst over as soon as it is rendered, the queue is bounded by the longest
//! transmission rather than by a fraction of a second, and the callback counts every sample
//! of silence it had to play while a burst was supposed to be running. The key is released
//! from the callback's own clock ([`AudioIo::played`]), when the last sample has really
//! left, not when the modem has nothing more to hand over.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

mod half_rate;
use half_rate::HalfRate;

/// How long a sample handed to the sound card is assumed to take to leave it: the card's
/// own buffering, which its playback clock cannot see. The keying tail covers it, the
/// engine's timers are told of it, and the simulated channel delivers what a station plays
/// this much later, as a card would. A quarter second is generous for a USB codec.
///
/// This used to be how much audio the loop kept queued ahead of the card, topping it up
/// between blocks — and a block that cost the receiver more than that put a hole in the
/// burst on the air, uncounted (`field/TX-ONSET-FINDINGS.md`). A whole burst is queued at
/// once now; the constant only names the card's latency.
pub const DEVICE_LATENCY_S: f64 = 0.25;

/// Anything the run loop can take audio from and give audio to.
pub trait AudioIo {
    /// Take whatever has been captured since the last call.
    fn capture(&mut self) -> Vec<f32>;
    /// Captured samples lost just before what the last `capture` returned, since the last
    /// call: a capture queue that falls behind drops its oldest audio, so all of it lies ahead
    /// of the next sample taken. The station's clock moves on by it (`Station::skip_captured`).
    fn capture_gap(&mut self) -> usize {
        0
    }
    /// Queue samples to play.
    fn playback(&mut self, samples: &[f32]);
    /// How many samples are waiting to be played.
    fn queued(&self) -> usize;
    /// Samples dropped because a queue was full, since the device was opened.
    fn dropped(&self) -> usize;
    /// The playback clock: samples the device has consumed since it was opened, whether
    /// they came from the queue or were silence played for want of any. A sample queued
    /// when this reads `n` leaves the device when it reads `n + queued()`.
    fn played(&self) -> u64;
    /// Where the playback clock will stand when everything queued now has left the device:
    /// `played() + queued()`, by the contract above — what the key is released against.
    /// Read here queue first, so a callback that runs between the two readings makes the
    /// answer late, the key held a moment longer, never early; a backend that can read both
    /// at once does so.
    fn drains_at(&self) -> u64 {
        let queued = self.queued() as u64;
        self.played() + queued
    }
    /// Whether the modem still has samples of a burst to hand over, so that silence played
    /// for an empty queue counts as starvation — a hole in the burst — rather than as the
    /// burst's end, or the idle state of a station with nothing to say.
    fn set_playing(&mut self, playing: bool);
    /// Samples of silence the device played while the modem still had samples of a burst
    /// to hand it, since it was opened: every one of them is a hole in a transmission.
    fn starved(&self) -> usize;
    /// Drop whatever is queued for playback, for a transmission cut short.
    fn clear(&mut self);
    /// How long a sample takes from the playback callback to leaving the device, as the
    /// device reports it — the buffering the playback clock cannot see, which the keyed tail
    /// has to cover (ADR-0038). `None` from a backend that cannot say.
    fn output_latency_s(&self) -> Option<f64> {
        None
    }
    /// What the capture stream's own timestamps say it skipped or repeated since the device
    /// was opened ([`CaptureSkips`]). None from a backend that keeps no timestamps.
    fn capture_skips(&self) -> CaptureSkips {
        CaptureSkips::default()
    }
    /// What the playback stream's own timestamps say it skipped or repeated inside
    /// transmissions since the device was opened ([`PlaybackSkips`]). None from a backend that
    /// keeps no timestamps.
    fn playback_skips(&self) -> PlaybackSkips {
        PlaybackSkips::default()
    }
    /// Hold the transmission just handed over to its slot (report 12, change 6): if the sample
    /// that leaves when the clock reads `guard.at` would leave the device after `guard.by`, drop
    /// it and everything queued behind it unplayed, and say so ([`Self::take_onset_drop`]).
    /// The keying gate judged the start before the key; this judges it where the first sample
    /// that radiates leaves, so a card that stalls after the key cannot put it on the air past
    /// its limit. A backend whose clock is not the wall's has nothing to hold it to.
    fn guard_onset(&mut self, _guard: OnsetGuard) {}
    /// How many seconds past its limit the guarded sample would have left, when the device
    /// dropped a transmission for it since the last call ([`Self::guard_onset`]).
    fn take_onset_drop(&mut self) -> Option<f64> {
        None
    }
    /// An account of the transmission whose samples are queued next (one line of JSON,
    /// `Station::take_tags`): a harness's channel server puts it on the air beside them, so a
    /// collision can be put down to its two transmissions (ADR-0069 §5). A sound card has
    /// nowhere to put it.
    fn annotate(&mut self, _tag: &str) {}

    /// What a card that can go and come back is doing (ADR-0137): `None` for one that cannot.
    fn card_state(&self) -> Option<crate::card::CardState> {
        None
    }
}

/// Anything that went wrong with a sound card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AudioError {
    /// No device of that name, or no default.
    NoDevice(String),
    /// The device will not run at the rate and format the modem needs.
    Unsupported(String),
    /// The stream could not be built or started.
    Stream(String),
}

impl core::fmt::Display for AudioError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NoDevice(name) if name.starts_with("default ") => write!(
                f,
                "this machine has no {name} device. Plug the radio interface in, or name a \
                 device in [audio]; `aetherd --list-devices` shows what is there"
            ),
            Self::NoDevice(name) if name.starts_with(SERVER_PREFIX) => write!(
                f,
                "the sound server lists no device named {:?}. Check its name in `wpctl status` \
                 (PipeWire) or `pactl list short sinks` and `pactl list short sources` \
                 (PulseAudio); a name set in WirePlumber is the device's description. Aether has \
                 to run as the user whose desktop runs the sound server, and the radio's \
                 interface has to be plugged in",
                &name[SERVER_PREFIX.len()..]
            ),
            Self::NoDevice(name) => {
                write!(
                    f,
                    "there is no audio device named {name:?}. The name has to match exactly what \
                     `aetherd --list-devices` prints; if the interface was unplugged, plug it \
                     back in and start again"
                )?;
                // ALSA lists only a device it can open, so one another program holds is
                // missing from the list too (cpal opens each to list it): KG9NI's modems
                // shared a SignaLink that Aether, named at its hardware, could not open
                if cfg!(target_os = "linux") {
                    write!(
                        f,
                        ". On Linux a device another program holds is not listed either: when \
                         several modems share the interface, every one of them has to open the \
                         same shared device (PipeWire or PulseAudio, or `default:CARD=…`, which \
                         is ALSA's dmix and dsnoop), never `hw:` or `plughw:`"
                    )?;
                }
                Ok(())
            }
            Self::Unsupported(detail) => write!(
                f,
                "{detail}. On Windows: Settings > System > Sound > the device > Advanced, set \
                 the format to 48000 Hz; on Linux the card's rate is whatever ALSA or \
                 PipeWire is configured for"
            ),
            Self::Stream(detail) => write!(
                f,
                "the audio stream failed: {detail}. Another program may have exclusive use of \
                 the device"
            ),
        }
    }
}

impl core::error::Error for AudioError {}

/// A jump in the capture timestamps smaller than this is their own jitter, not audio: a
/// quarter of a tone symbol. The losses that made a tone frame slip at the mini PC on
/// 2026-10-14 were 35 and 40 ms.
pub const SKIP_MIN_S: f64 = 0.01;
/// The longest skip put back as silence. The largest the mini PC has reported is 148 ms; a
/// jump of more than this is more likely a clock that stepped than audio lost, and silence
/// put in for it would move the station's clock ahead of the air by as much.
pub const PAD_MAX_S: f64 = 0.5;

/// What a capture stream's own timestamps say of the audio between its callbacks
/// (ADR-0071 §3; 11-step-4-first-air.md §4.4 and §12, change 2).
///
/// Each callback says when its first sample was captured. The next one's should be that
/// much later again as the samples it held last time take; a later one means the device's
/// clock moved past audio that never arrived, an earlier one audio delivered twice. The queue
/// cannot see either — it counts only what it drops itself — and the receiver heard the audio
/// either side spliced together: on 2026-10-14 a tone frame lost that way was never decoded,
/// and nothing said why. A forward jump of [`SKIP_MIN_S`] to [`PAD_MAX_S`] is put back as
/// silence where it happened, before the callback's samples (ADR-0089): on 2026-10-21 two of
/// them inside a frame were real losses, the other station's recording agreeing, and the
/// silence put back there decoded the frame (14-wc4y-beta118.md §5). The station's clock then
/// stays on the air's. A jump back stays a report.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct CaptureSkips {
    /// Jumps forward: audio the device's clock moved past that never arrived.
    pub lost: usize,
    /// What they came to, in seconds.
    pub lost_s: f64,
    /// The largest of them, in seconds.
    pub largest_s: f64,
    /// Of those, the ones put back as silence: all but any longer than [`PAD_MAX_S`].
    pub padded: usize,
    /// What they came to, in seconds.
    pub padded_s: f64,
    /// Jumps back: audio delivered twice over, or a clock that stepped back.
    pub repeated: usize,
    /// What they came to, in seconds.
    pub repeated_s: f64,
    /// The time the timestamps covered between callbacks, in seconds: what [`Self::small_s`]
    /// is measured against.
    pub span_s: f64,
    /// The jumps under [`SKIP_MIN_S`] each way, added up with their signs, in seconds: audio the
    /// clock moved past in pieces too small to tell from jitter (report 19 §6). Jitter cancels
    /// over time, a late callback followed by an early one; losses do not, so a steady rise is
    /// audio missing. A sound card's clock off its nominal rate rises steadily too, by its
    /// error: tens of parts per million, where the house's 153 ms in five minutes was 500.
    /// Counted only, never put back.
    pub small_s: f64,
}

impl CaptureSkips {
    /// A callback whose first sample was captured `elapsed_s` after the previous callback's,
    /// which held `frames` frames at `rate` Hz. Returns how many frames of silence to put in
    /// before its samples: the skip, when it is one put back.
    pub fn note(&mut self, elapsed_s: f64, frames: usize, rate: f64) -> usize {
        if !elapsed_s.is_finite() || rate <= 0.0 {
            return 0;
        }
        let jump = elapsed_s - frames as f64 / rate;
        self.span_s += elapsed_s.max(0.0);
        if jump >= SKIP_MIN_S {
            self.lost += 1;
            self.lost_s += jump;
            self.largest_s = self.largest_s.max(jump);
            if jump <= PAD_MAX_S {
                let pad = (jump * rate).round() as usize;
                self.padded += 1;
                self.padded_s += pad as f64 / rate;
                return pad;
            }
        } else if jump <= -SKIP_MIN_S {
            self.repeated += 1;
            self.repeated_s -= jump;
        } else {
            self.small_s += jump;
        }
        0
    }

    /// [`Self::small_s`] in parts per million of the time covered: what a sound card's clock
    /// error would read as, so a steady few tens is the clock and hundreds are audio lost.
    #[must_use]
    pub fn small_ppm(&self) -> f64 {
        if self.span_s > 0.0 {
            self.small_s / self.span_s * 1e6
        } else {
            0.0
        }
    }
}

/// What a playback stream's own timestamps say of the audio between its callbacks while a
/// transmission plays: the playback side of [`CaptureSkips`], and a report only.
///
/// Each callback says when its first sample will leave the device. The next one's should be
/// as much later as the samples this one took; a later one means the device's clock moved on
/// without them — a hole in what went on the air, or the rest of the transmission played late
/// — and an earlier one samples it never played. On 2026-11-02 the house station's sound card
/// stalled for about 20 ms inside an acceptance it was sending (its capture skipped at the same
/// instant); the truck received the acceptance at +12 dB with the hole in it and could not
/// decode it, and nothing at the house said so. Counted only while the modem has a
/// transmission to play: a skip in the silence between them puts nothing on the air.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct PlaybackSkips {
    /// Jumps forward inside a transmission.
    pub skipped: usize,
    /// What they came to, in seconds.
    pub skipped_s: f64,
    /// The largest of them, in seconds.
    pub largest_s: f64,
    /// Jumps back: samples the device's clock says it never played.
    pub repeated: usize,
    /// What they came to, in seconds.
    pub repeated_s: f64,
}

impl PlaybackSkips {
    /// A callback whose first sample leaves the device `elapsed_s` after the previous
    /// callback's, which held `frames` frames at `rate` Hz.
    pub fn note(&mut self, elapsed_s: f64, frames: usize, rate: f64) {
        if !elapsed_s.is_finite() || rate <= 0.0 {
            return;
        }
        let jump = elapsed_s - frames as f64 / rate;
        if jump >= SKIP_MIN_S {
            self.skipped += 1;
            self.skipped_s += jump;
            self.largest_s = self.largest_s.max(jump);
        } else if jump <= -SKIP_MIN_S {
            self.repeated += 1;
            self.repeated_s -= jump;
        }
    }
}

/// One playback callback's timestamps: noted against the last when a transmission is playing.
/// `since_last` is how long after the last callback's first sample this one's leaves, and how
/// many frames the last took. Kept apart from the callback so it can be tested without a card.
fn note_playback(shared: &mut Shared, since_last: Option<(f64, usize)>, rate: f64) {
    if shared.playing
        && let Some((elapsed, frames)) = since_last
    {
        shared.played_skips.note(elapsed, frames, rate);
    }
}

/// Seconds from `earlier` to `later`, negative if `later` is the earlier of the two.
fn seconds_between(earlier: cpal::StreamInstant, later: cpal::StreamInstant) -> f64 {
    later.checked_duration_since(earlier).map_or_else(
        || {
            -earlier
                .checked_duration_since(later)
                .map_or(0.0, |d| d.as_secs_f64())
        },
        |d| d.as_secs_f64(),
    )
}

/// Where a transmission's first radiating sample sits on the playback clock, and the latest
/// moment it may leave the device: the keying gate's limit (`not_after`) as the wall clock
/// reads it ([`AudioIo::guard_onset`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnsetGuard {
    /// The playback clock's reading when the sample leaves the callback.
    pub at: u64,
    /// The latest it may leave the device.
    pub by: Instant,
}

/// A bounded queue shared with a sound-card callback.
#[derive(Debug, Default)]
struct Shared {
    samples: VecDeque<f32>,
    dropped: usize,
    /// Frames the playback device has consumed, from the queue or as silence.
    played: u64,
    /// Whether the modem says it still has samples of a burst to hand over.
    playing: bool,
    /// Frames of silence played for an empty queue while it did.
    starved: usize,
    /// The longest callback-to-device delay the device has reported, in seconds.
    latency_s: Option<f64>,
    /// What the capture stream's timestamps said it skipped (the capture queue only).
    skips: CaptureSkips,
    /// What the playback stream's timestamps said it skipped inside transmissions (the
    /// playback queue only).
    played_skips: PlaybackSkips,
    /// The transmission queued now, held to its slot (the playback queue only).
    onset: Option<OnsetGuard>,
    /// How late the guarded sample would have left, when the callback dropped its
    /// transmission for it, until the modem asks.
    onset_late_s: Option<f64>,
    /// Playback conversion state, under the queue's lock so aborts discard its tail too.
    half_rate: Option<HalfRate>,
}

type Queue = Arc<Mutex<Shared>>;

/// Fill one playback callback's buffer from the queue: the same sample on every channel,
/// silence when the queue is empty, and the accounting the modem reads back. `first_leaves`
/// is when the buffer's first frame leaves the device, as the callback's timestamps say, and
/// `rate` the device's frames a second: what a guarded transmission is held to.
///
/// Kept apart from the callback so it can be tested without a sound card.
fn fill_playback(
    shared: &mut Shared,
    data: &mut [f32],
    channels: usize,
    first_leaves: Instant,
    rate: f64,
) {
    let frames = data.len().div_ceil(channels.max(1));
    let factor = if shared.half_rate.is_some() { 2 } else { 1 };
    let delay = if factor == 2 { half_rate::DELAY_S } else { 0.0 };
    hold_to_onset(
        shared,
        frames * factor,
        first_leaves + Duration::from_secs_f64(delay),
        rate * factor as f64,
    );
    for frame in data.chunks_mut(channels.max(1)) {
        let mut pair = [0.0; 2];
        for sample in &mut pair[..factor] {
            *sample = shared.samples.pop_front().unwrap_or_else(|| {
                if shared.playing {
                    shared.starved += 1;
                }
                0.0
            });
        }
        let sample = shared
            .half_rate
            .as_mut()
            .map_or(pair[0], |filter| filter.down(pair));
        frame.fill(sample);
        // Public clocks and queues always count 48 kHz modem samples, even at 24 kHz.
        shared.played += factor as u64;
    }
}

/// The keying gate's last word (report 12, change 6): when the guarded sample is in this
/// buffer and would leave the device after its limit, the transmission goes unplayed. The
/// samples ahead of it in the buffer are the keying's lead, silence, so nothing of it has
/// radiated; the queue is emptied and the modem told.
fn hold_to_onset(shared: &mut Shared, frames: usize, first_leaves: Instant, rate: f64) {
    let Some(guard) = shared.onset else {
        return;
    };
    if guard.at >= shared.played + frames as u64 {
        return; // in a later buffer
    }
    shared.onset = None;
    if guard.at < shared.played || rate.is_nan() || rate <= 0.0 {
        return; // it left before the guard arrived: nothing left to judge
    }
    let offset = Duration::from_secs_f64((guard.at - shared.played) as f64 / rate);
    let leaves = first_leaves + offset;
    if leaves > guard.by {
        clear_playback(shared);
        shared.onset_late_s = Some(leaves.duration_since(guard.by).as_secs_f64());
    }
}

fn clear_playback(shared: &mut Shared) {
    shared.samples.clear();
    shared.onset = None;
    if let Some(filter) = &mut shared.half_rate {
        filter.reset();
    }
}

fn push_bounded(queue: &Queue, samples: &[f32], limit: usize) {
    let Ok(mut shared) = queue.lock() else { return };
    push_into(&mut shared, samples, limit);
}

/// One capture callback into the queue: silence first for what its timestamps say the device
/// skipped since the last one (`since_last`: how long after the last callback's first sample
/// its own was captured, and how many frames the last held), then its samples.
fn capture_into(
    shared: &mut Shared,
    mono: &[f32],
    since_last: Option<(f64, usize)>,
    rate: f64,
    limit: usize,
) {
    if let Some((elapsed, frames)) = since_last {
        let pad = shared.skips.note(elapsed, frames, rate);
        if pad > 0 {
            push_into(shared, &vec![0.0; pad], limit);
        }
    }
    push_into(shared, mono, limit);
}

/// Timestamp gaps are measured at the device rate; both padding and audio enter the
/// modem queue at 48 kHz. Filtering the padding preserves continuity after a device skip.
fn capture_half_rate(
    shared: &mut Shared,
    filter: &mut HalfRate,
    mono: &[f32],
    since_last: Option<(f64, usize)>,
    rate: f64,
    limit: usize,
) {
    let pad = since_last.map_or(0, |(elapsed, frames)| {
        shared.skips.note(elapsed, frames, rate)
    });
    for sample in std::iter::repeat_n(0.0, pad).chain(mono.iter().copied()) {
        push_into(shared, &filter.up(sample), limit);
    }
}

fn push_into(shared: &mut Shared, samples: &[f32], limit: usize) {
    shared.samples.extend(samples);
    if shared.samples.len() > limit {
        let excess = shared.samples.len() - limit;
        shared.samples.drain(..excess);
        shared.dropped += excess;
    }
}

/// What a station asks of a sound card.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioConfig {
    /// Capture device name, or `None` for the system default.
    pub input: Option<String>,
    /// Playback device name, or `None` for the system default.
    pub output: Option<String>,
    /// Sample rate. Must match the waveform's audio rate.
    pub sample_rate: u32,
    /// Longest backlog the capture queue may hold, in seconds. Past this, old audio is
    /// dropped: a modem that has fallen behind cannot catch up by buffering, and unbounded
    /// queues turn a slow machine into a crash.
    pub max_backlog_s: f64,
    /// Longest the playback queue may hold, in seconds: a whole transmission, since the
    /// modem hands a burst over in one piece (see the module notes). Past this the oldest
    /// audio is dropped, which is the *start* of a burst — so this must exceed the longest
    /// transmission the station is allowed to make.
    pub max_playback_s: f64,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            input: None,
            output: None,
            sample_rate: 48_000,
            max_backlog_s: 2.0,
            max_playback_s: 40.0,
        }
    }
}

/// A device the system offers, and the sample rates it will run at.
///
/// The rates are the point. On Windows a USB radio codec runs at whatever its "default
/// format" is set to in Sound settings, and 44.1 kHz is a common factory setting; the modem
/// runs internally at 48 kHz, with conversion for a device that offers only 24 kHz.
/// Other rates still need to be changed in the device's settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// What to put in the configuration file.
    pub name: String,
    /// Whether it can capture.
    pub input: bool,
    /// Whether it can play.
    pub output: bool,
    /// Sample rates it captures at, in Hz. Empty when it cannot capture, or will not say.
    pub input_rates: Vec<u32>,
    /// Sample rates it plays at, in Hz.
    pub output_rates: Vec<u32>,
}

/// The rate the modem runs at, which a device's list of rates is read for.
const MODEM_RATE: u32 = 48_000;

/// The distinct sample rates a set of stream configurations covers.
///
/// A range is reported as its two ends: a shared-mode Windows device has one rate and
/// reports it twice; ALSA and a sound server report a real span, `pipewire` and `default`
/// 1 to 384000 Hz. A span with the modem's rate inside it names that rate too: the panel
/// looks for 48000 in the list, and had warned of such a device that it does not run at it.
fn rates_of<I>(ranges: I) -> Vec<u32>
where
    I: IntoIterator<Item = cpal::SupportedStreamConfigRange>,
{
    let mut rates: Vec<u32> = ranges
        .into_iter()
        .flat_map(|range| {
            let (low, high) = (range.min_sample_rate(), range.max_sample_rate());
            let inside = (low < MODEM_RATE && MODEM_RATE < high).then_some(MODEM_RATE);
            [Some(low), inside, Some(high)].into_iter().flatten()
        })
        .collect();
    rates.sort_unstable();
    rates.dedup();
    rates
}

/// The sample rates a device runs at, capturing (`input`) or playing.
///
/// On Windows that is its default format's rate and no other: cpal opens a stream in shared
/// mode, where the audio engine takes the default format's rate alone. Asking for the
/// supported formats gets the same answer by trying some sixty rate-and-sample-format pairs
/// through the audio engine one at a time — 0.1 s to 11 s a device, 16.6 s for the twelve on
/// the author's machine, where the default takes a millisecond. The daemon lists devices at
/// every profile switch, so that was a switch that took seconds (2026-09-26).
fn rates(device: &cpal::Device, input: bool) -> Vec<u32> {
    #[cfg(windows)]
    {
        let default = if input {
            device.default_input_config()
        } else {
            device.default_output_config()
        };
        default
            .map(|config| vec![config.sample_rate()])
            .unwrap_or_default()
    }
    #[cfg(not(windows))]
    {
        if input {
            device
                .supported_input_configs()
                .map(rates_of)
                .unwrap_or_default()
        } else {
            device
                .supported_output_configs()
                .map(rates_of)
                .unwrap_or_default()
        }
    }
}

/// What marks one of the sound server's own devices in `[audio]` and in the device lists, on
/// Linux: the device's description follows it, as the sound server gives it (`PipeWire`'s
/// `node.description`, which a `WirePlumber` rule can set; `PulseAudio`'s description).
///
/// ALSA's names reach `PipeWire` only as `pipewire`, `pulse` and `default`, which go to the
/// desktop's default device, so with two radios on identical codecs an operator could pick
/// neither through `PipeWire`; the others (`hw:`, `plughw:` and the like) open the card without
/// the sound server and take it from every other modem (issue #26). VARA under Wine and
/// Qt programs ask the sound server for its devices, and so does Aether now. The prefix keeps
/// a server's name apart from ALSA's, whose names never carry it.
pub const SERVER_PREFIX: &str = "sound server: ";

/// A device and the name it goes by in `[audio]`.
struct Named {
    name: String,
    device: cpal::Device,
    /// Whether it is one of the sound server's.
    server: bool,
}

/// The machine's own audio: WASAPI on Windows, Core Audio on macOS, ALSA on Linux. On Linux
/// cpal would otherwise pick the sound server first, and every name an operator has in
/// `[audio]` is ALSA's.
#[cfg_attr(not(target_os = "linux"), allow(clippy::unnecessary_wraps))]
fn system_host() -> Result<cpal::Host, AudioError> {
    #[cfg(target_os = "linux")]
    {
        cpal::host_from_id(cpal::HostId::Alsa)
            .map_err(|e| AudioError::Stream(format!("cannot reach ALSA: {e}")))
    }
    #[cfg(not(target_os = "linux"))]
    {
        Ok(cpal::default_host())
    }
}

/// The name a device of the machine's own audio goes by, the same as cpal 0.15 gave it, so
/// the names in every `[audio]` written before still match: ALSA's PCM name (`hw:CARD=CODEC`,
/// `default`, a name of the operator's own in `~/.asoundrc`), and elsewhere the name the
/// system shows (Windows' friendly name, `Speakers (USB Audio CODEC)`; Core Audio's).
fn system_name(device: &cpal::Device) -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        device.id().ok().map(|id| id.id().to_owned())
    }
    #[cfg(not(target_os = "linux"))]
    {
        device.description().ok().map(|d| d.name().to_owned())
    }
}

/// ALSA's numbered names for a card, `hw:CARD=1,DEV=0` and `plughw:CARD=1,DEV=0`, which cpal
/// 0.18 adds beside the names ALSA itself lists (`hw:CARD=CODEC,DEV=0`). cpal 0.15 never
/// listed them, a card's number can change when another is plugged in, and both open the
/// card without the sound server: left out of the lists, as before.
fn numbered_alias(name: &str) -> bool {
    let Some(rest) = name
        .strip_prefix("hw:CARD=")
        .or_else(|| name.strip_prefix("plughw:CARD="))
    else {
        return false;
    };
    rest.split(',')
        .next()
        .is_some_and(|card| !card.is_empty() && card.bytes().all(|b| b.is_ascii_digit()))
}

/// Every device of the machine's own audio, by name.
fn system_devices() -> Result<Vec<Named>, AudioError> {
    let host = system_host()?;
    let devices = host
        .devices()
        .map_err(|e| AudioError::Stream(format!("cannot enumerate devices: {e}")))?;
    Ok(devices
        .filter_map(|device| {
            let name = system_name(&device)?;
            // ALSA's `null` takes audio and gives silence: cpal 0.15 left it out
            (name != "null" && !numbered_alias(&name)).then_some(Named {
                name,
                device,
                server: false,
            })
        })
        .collect())
}

/// The names the sound server's devices go by: [`SERVER_PREFIX`] and the description, or the
/// server's own name for the device (`node.name`) where two devices of one kind share a
/// description — two identical codecs nobody has renamed. A monitor (what a sink plays,
/// `<sink>.monitor`) is no radio's audio and is left out.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn server_names(entries: &[(String, String, bool)]) -> Vec<Option<String>> {
    entries
        .iter()
        .map(|(id, description, input)| {
            if id.ends_with(".monitor") {
                return None;
            }
            let shared = entries
                .iter()
                .filter(|(other, d, i)| {
                    d == description && i == input && !other.ends_with(".monitor")
                })
                .count()
                > 1;
            let shown = if shared || description.trim().is_empty() {
                id
            } else {
                description
            };
            Some(format!("{SERVER_PREFIX}{shown}"))
        })
        .collect()
}

/// The sound server's devices, on Linux with one running (`PipeWire` through pipewire-pulse,
/// or `PulseAudio`): none elsewhere, and none when it cannot be reached — the machine's own
/// devices are listed whatever the server does.
fn server_devices() -> Vec<Named> {
    #[cfg(target_os = "linux")]
    {
        let Some(devices) = server::devices() else {
            return Vec::new();
        };
        let entries: Vec<(String, String, bool)> = devices
            .iter()
            .map(|device| {
                let id = device.id().map(|id| id.id().to_owned()).unwrap_or_default();
                let description = device
                    .description()
                    .map(|d| d.name().to_owned())
                    .unwrap_or_default();
                (id, description, device.supports_input())
            })
            .collect();
        server_names(&entries)
            .into_iter()
            .zip(devices)
            .filter_map(|(name, device)| {
                Some(Named {
                    name: name?,
                    device,
                    server: true,
                })
            })
            .collect()
    }
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
}

/// The sound server, reached once and kept: reaching it is a handshake on its socket, and the
/// card's retry asks for the names every second while it is down (ADR-0137).
#[cfg(target_os = "linux")]
mod server {
    use std::sync::Mutex;

    use cpal::traits::HostTrait;

    static HOST: Mutex<Option<cpal::Host>> = Mutex::new(None);

    /// The sound server's sinks and sources, if one runs for this user. What was kept and
    /// stopped answering (the server restarted) is reached afresh the next time.
    pub(super) fn devices() -> Option<Vec<cpal::Device>> {
        if !cpal::available_hosts().contains(&cpal::HostId::PulseAudio) {
            return None;
        }
        let mut kept = HOST.lock().ok()?;
        if kept.is_none() {
            *kept = cpal::host_from_id(cpal::HostId::PulseAudio).ok();
        }
        if let Ok(devices) = kept.as_ref()?.devices() {
            Some(devices.collect())
        } else {
            *kept = None;
            None
        }
    }
}

/// Every device: the sound server's first, since they are what a desktop's radio wants, then
/// the machine's own.
fn named_devices() -> Result<Vec<Named>, AudioError> {
    let mut devices = server_devices();
    devices.extend(system_devices()?);
    Ok(devices)
}

/// Whether listing may open a device of the machine's own audio to learn what it does. ALSA's
/// `jack` plugin is opened only while a JACK server runs and `oss` only where `/dev/dsp` exists:
/// opened without them they fail, as they always had here, but libjack first tries to start a
/// server, which would take the sound card, and writes five lines on standard error, and `oss`
/// one. K5DAT's log of 2026-12-08 had them at every listing, 209 lines at each start. Not opened,
/// they are listed as neither input nor output, which is what the failed opening gave.
fn probed(name: &str, server: bool) -> bool {
    #[cfg(target_os = "linux")]
    {
        server
            || match name {
                "jack" | "oss" => reaches(
                    name,
                    jack_server_runs(),
                    std::path::Path::new("/dev/dsp").exists(),
                ),
                _ => true,
            }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (name, server);
        true
    }
}

/// Whether an ALSA name reaches something, given whether a JACK server runs and `/dev/dsp`
/// exists: every name but `jack` and `oss` is opened to see.
#[cfg(target_os = "linux")]
fn reaches(name: &str, jack: bool, dsp: bool) -> bool {
    match name {
        "jack" => jack,
        "oss" => dsp,
        _ => true,
    }
}

/// Whether a JACK server runs for anyone: JACK 2 keeps its server's socket in `/dev/shm`, named
/// `jack_<server>_<uid>_0` (the one libjack failed to reach in K5DAT's log, "Cannot connect to
/// server socket"). A server through `PipeWire`'s JACK library has no such socket, and its
/// devices are the sound server's in these lists.
#[cfg(target_os = "linux")]
fn jack_server_runs() -> bool {
    std::fs::read_dir("/dev/shm").is_ok_and(|entries| {
        entries.flatten().any(|entry| {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            name.starts_with("jack_") && name.ends_with("_0")
        })
    })
}

/// Whether a device takes input and gives output: opened to see, or neither when [`probed`]
/// says it is not to be opened.
fn directions(named: &Named) -> (bool, bool) {
    if probed(&named.name, named.server) {
        (
            named.device.default_input_config().is_ok(),
            named.device.default_output_config().is_ok(),
        )
    } else {
        (false, false)
    }
}

/// Run `probe` on a thread of its own whose libasound messages go into a buffer that goes
/// with it: opening every device to list it makes ALSA say on standard error what it cannot
/// open (a `dmix` or `dsnoop` whose card `PipeWire` holds: "unable to open slave"), and the
/// shell writes standard error into the log. The card the station runs on is opened on
/// other threads, where ALSA still says what goes wrong.
#[cfg(target_os = "linux")]
fn quietly<T: Send>(probe: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                // the handler stays set for this thread's life, and the thread ends here
                let _buffer = alsa::Output::local_error_handler();
                probe()
            })
            .join()
    })
    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

#[cfg(not(target_os = "linux"))]
fn quietly<T: Send>(probe: impl FnOnce() -> T + Send) -> T {
    probe()
}

/// Every audio device the system offers, for an operator choosing one.
///
/// # Errors
/// If the audio host cannot be queried at all.
pub fn list_devices() -> Result<Vec<DeviceInfo>, AudioError> {
    quietly(|| {
        Ok(named_devices()?
            .into_iter()
            .map(|named| {
                let (input, output) = directions(&named);
                let probe = probed(&named.name, named.server);
                DeviceInfo {
                    input_rates: if probe {
                        rates(&named.device, true)
                    } else {
                        Vec::new()
                    },
                    output_rates: if probe {
                        rates(&named.device, false)
                    } else {
                        Vec::new()
                    },
                    name: named.name,
                    input,
                    output,
                }
            })
            .collect())
    })
}

/// The machine's capture and playback device names, without their rates: what
/// [`crate::card::ResilientCard`] asks at every try, cheaply.
///
/// # Errors
/// If the audio host cannot be queried at all.
pub fn device_names() -> Result<(Vec<String>, Vec<String>), AudioError> {
    quietly(|| {
        let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
        for named in named_devices()? {
            let (input, output) = directions(&named);
            if input {
                inputs.push(named.name.clone());
            }
            if output {
                outputs.push(named.name);
            }
        }
        Ok((inputs, outputs))
    })
}

/// Why a stream stopped, as its error callback said: set from the audio threads.
type Failure = Arc<Mutex<Option<String>>>;

/// A stream's error, kept when it means the device has gone.
///
/// cpal reports a device that went away as `DeviceNotAvailable` (WASAPI's
/// `AUDCLNT_E_DEVICE_INVALIDATED`, ALSA's `ENODEV`), and a stream that cannot go on as
/// `StreamInvalidated` (the sound server restarted, Core Audio's rate changed under it): the
/// card is opened again for either. Other errors are said on standard error as before: a card
/// that has really stopped after one also stops delivering audio, which
/// [`crate::card::STALL`] catches. An xrun is not said: cpal 0.18 reports each one, 0.15 none,
/// and what it cost shows in the capture and playback timestamps ([`CaptureSkips`]).
fn note_stream_error(failure: &Failure, side: &str, error: &cpal::Error) {
    if error.kind() == cpal::ErrorKind::Xrun {
        return;
    }
    eprintln!("aetherd: {side} stream: {error}");
    if matches!(
        error.kind(),
        cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::StreamInvalidated
    ) && let Ok(mut failed) = failure.lock()
        && failed.is_none()
    {
        *failed = Some(format!("the {side} device went away ({error})"));
    }
}

/// A pair of live sound-card streams.
///
/// The streams stop when this is dropped.
pub struct SoundCard {
    captured: Queue,
    /// The capture queue's drops already counted into a gap (`capture_gap`).
    capture_dropped: usize,
    /// Captured samples lost ahead of what `capture` returned, not yet taken.
    gap: usize,
    to_play: Queue,
    playback_limit: usize,
    /// The capture stream. Held so it keeps running; cpal stops a stream when it is dropped.
    _input: cpal::Stream,
    /// The playback stream.
    _output: cpal::Stream,
    /// What the streams are, for a log line.
    pub description: String,
    /// Why a stream stopped, when its device went away.
    failure: Failure,
}

impl std::fmt::Debug for SoundCard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoundCard")
            .field("description", &self.description)
            .field("queued", &self.queued())
            .field("dropped", &self.dropped())
            .finish_non_exhaustive()
    }
}

impl SoundCard {
    /// Open the capture and playback streams.
    ///
    /// Multi-channel devices are handled by taking the first channel on capture and writing
    /// the same samples to every channel on playback — a radio interface is mono, and a
    /// device that only offers stereo should not be a reason the modem will not start.
    ///
    /// # Errors
    /// If a named device does not exist, will not run at the configured rate, or the streams
    /// cannot be built or started.
    pub fn open(config: &AudioConfig) -> Result<Self, AudioError> {
        let input_device = pick(config.input.as_deref(), true)?;
        let output_device = pick(config.output.as_deref(), false)?;
        let limit = (config.max_backlog_s * f64::from(config.sample_rate)) as usize;
        let playback_limit = (config.max_playback_s * f64::from(config.sample_rate)) as usize;

        let in_name = input_device.name.clone();
        let out_name = output_device.name.clone();

        let in_config = stream_config(&input_device, config.sample_rate, true)?;
        let out_config = stream_config(&output_device, config.sample_rate, false)?;
        let in_channels = in_config.channels as usize;
        let out_channels = out_config.channels as usize;
        let mut capture_filter = (in_config.sample_rate == 24_000).then(HalfRate::new);

        let captured: Queue = Arc::new(Mutex::new(Shared::default()));
        let to_play: Queue = Arc::new(Mutex::new(Shared {
            half_rate: (out_config.sample_rate == 24_000).then(HalfRate::new),
            ..Shared::default()
        }));
        let failure: Failure = Arc::new(Mutex::new(None));
        let (in_failure, out_failure) = (Arc::clone(&failure), Arc::clone(&failure));

        let capture_queue = Arc::clone(&captured);
        let in_rate = f64::from(in_config.sample_rate);
        // when the last callback's first sample was captured, and how many it held
        let mut last: Option<(cpal::StreamInstant, usize)> = None;
        let in_stamped = input_device.timestamps_tell_skips();
        let input = input_device
            .device
            .build_input_stream(
                in_config,
                move |data: &[f32], info: &cpal::InputCallbackInfo| {
                    // one channel is all a radio gives; taking the first is honest and cheap
                    let mono: Vec<f32> = data.iter().step_by(in_channels).copied().collect();
                    let Ok(mut shared) = capture_queue.lock() else {
                        return;
                    };
                    let captured_at = info.timestamp().capture;
                    let since_last = last
                        .filter(|_| in_stamped)
                        .map(|(at, frames)| (seconds_between(at, captured_at), frames));
                    last = Some((captured_at, mono.len()));
                    if let Some(filter) = &mut capture_filter {
                        capture_half_rate(&mut shared, filter, &mono, since_last, in_rate, limit);
                    } else {
                        capture_into(&mut shared, &mono, since_last, in_rate, limit);
                    }
                },
                move |error| note_stream_error(&in_failure, "capture", &error),
                input_device.build_timeout(),
            )
            .map_err(|e| AudioError::Stream(format!("input: {e}")))?;

        let play_queue = Arc::clone(&to_play);
        let out_rate = f64::from(out_config.sample_rate);
        // when the last callback's first sample left the device, and how many frames it took
        let mut last_out: Option<(cpal::StreamInstant, usize)> = None;
        let out_stamped = output_device.timestamps_tell_skips();
        let output = output_device
            .device
            .build_output_stream(
                out_config,
                move |data: &mut [f32], info: &cpal::OutputCallbackInfo| {
                    // a poisoned queue means the modem thread panicked; play silence rather
                    // than join it, so the radio is not left with a stuck carrier
                    let Ok(mut shared) = play_queue.lock() else {
                        data.fill(0.0);
                        return;
                    };
                    // when this callback's first sample will leave the device (ADR-0038)
                    let stamp = info.timestamp();
                    let delay = stamp.playback.checked_duration_since(stamp.callback);
                    if let Some(delay) = delay {
                        let seconds = delay.as_secs_f64();
                        shared.latency_s =
                            Some(shared.latency_s.map_or(seconds, |s| s.max(seconds)));
                    }
                    let first_leaves = Instant::now() + delay.unwrap_or_default();
                    let since_last = last_out
                        .filter(|_| out_stamped)
                        .map(|(at, frames)| (seconds_between(at, stamp.playback), frames));
                    last_out = Some((stamp.playback, data.len() / out_channels.max(1)));
                    note_playback(&mut shared, since_last, out_rate);
                    fill_playback(&mut shared, data, out_channels, first_leaves, out_rate);
                },
                move |error| note_stream_error(&out_failure, "playback", &error),
                output_device.build_timeout(),
            )
            .map_err(|e| AudioError::Stream(format!("output: {e}")))?;

        input
            .play()
            .map_err(|e| AudioError::Stream(format!("start input: {e}")))?;
        output
            .play()
            .map_err(|e| AudioError::Stream(format!("start output: {e}")))?;

        Ok(Self {
            captured,
            capture_dropped: 0,
            gap: 0,
            to_play,
            playback_limit,
            _input: input,
            _output: output,
            description: format!(
                "in {in_name} ({in_channels} ch, {in_rate} Hz), \
                 out {out_name} ({out_channels} ch, {out_rate} Hz), modem {} Hz",
                config.sample_rate
            ),
            failure,
        })
    }

    /// Why the card has stopped, when a stream has said its device went away.
    #[must_use]
    pub fn failure(&self) -> Option<String> {
        self.failure.lock().ok().and_then(|failed| failed.clone())
    }
}

impl AudioIo for SoundCard {
    fn capture(&mut self) -> Vec<f32> {
        let Ok(mut shared) = self.captured.lock() else {
            return Vec::new();
        };
        // under the one lock: what the queue dropped came before what it holds
        self.gap += shared.dropped - self.capture_dropped;
        self.capture_dropped = shared.dropped;
        shared.samples.drain(..).collect()
    }

    fn capture_gap(&mut self) -> usize {
        std::mem::take(&mut self.gap)
    }

    fn playback(&mut self, samples: &[f32]) {
        push_bounded(&self.to_play, samples, self.playback_limit);
    }

    fn queued(&self) -> usize {
        self.to_play.lock().map_or(0, |shared| shared.samples.len())
    }

    fn dropped(&self) -> usize {
        let captured = self.captured.lock().map_or(0, |shared| shared.dropped);
        let played = self.to_play.lock().map_or(0, |shared| shared.dropped);
        captured + played
    }

    fn played(&self) -> u64 {
        self.to_play.lock().map_or(0, |shared| shared.played)
    }

    fn output_latency_s(&self) -> Option<f64> {
        self.to_play.lock().ok().and_then(|shared| {
            if shared.half_rate.is_some() {
                // A drained input queue still has a FIR tail to play. Include its entire
                // support plus the odd-pair rounding frame, conservatively, in the keyed
                // tail. Until timestamps arrive retain the normal device-latency fallback.
                Some(
                    shared.latency_s.unwrap_or(DEVICE_LATENCY_S)
                        + half_rate::TAIL_S
                        + 1.0 / f64::from(MODEM_RATE),
                )
            } else {
                shared.latency_s
            }
        })
    }

    fn capture_skips(&self) -> CaptureSkips {
        self.captured
            .lock()
            .map_or_else(|_| CaptureSkips::default(), |shared| shared.skips)
    }

    fn playback_skips(&self) -> PlaybackSkips {
        self.to_play
            .lock()
            .map_or_else(|_| PlaybackSkips::default(), |shared| shared.played_skips)
    }

    fn drains_at(&self) -> u64 {
        // under one lock: no callback runs between the clock and the queue
        self.to_play
            .lock()
            .map_or(0, |shared| shared.played + shared.samples.len() as u64)
    }

    fn set_playing(&mut self, playing: bool) {
        if let Ok(mut shared) = self.to_play.lock() {
            shared.playing = playing;
        }
    }

    fn starved(&self) -> usize {
        self.to_play.lock().map_or(0, |shared| shared.starved)
    }

    fn clear(&mut self) {
        if let Ok(mut shared) = self.to_play.lock() {
            clear_playback(&mut shared);
        }
    }

    fn guard_onset(&mut self, guard: OnsetGuard) {
        if let Ok(mut shared) = self.to_play.lock() {
            shared.onset = Some(guard);
        }
    }

    fn take_onset_drop(&mut self) -> Option<f64> {
        self.to_play
            .lock()
            .ok()
            .and_then(|mut shared| shared.onset_late_s.take())
    }
}

/// The device a configured name opens, `None` being the system's default.
fn pick(name: Option<&str>, input: bool) -> Result<Named, AudioError> {
    let Some(wanted) = name else {
        let host = system_host()?;
        let device = if input {
            host.default_input_device()
        } else {
            host.default_output_device()
        };
        let device = device.ok_or_else(|| {
            AudioError::NoDevice(
                if input {
                    "default input"
                } else {
                    "default output"
                }
                .into(),
            )
        })?;
        return Ok(Named {
            name: system_name(&device).unwrap_or_else(|| "default".to_owned()),
            device,
            server: false,
        });
    };
    let devices = if wanted.starts_with(SERVER_PREFIX) {
        server_devices()
    } else {
        system_devices()?
    };
    devices
        .into_iter()
        .filter(|named| named.name == wanted)
        .find(|named| {
            if input {
                named.device.default_input_config().is_ok()
            } else {
                named.device.default_output_config().is_ok()
            }
        })
        .ok_or_else(|| AudioError::NoDevice(wanted.to_owned()))
}

impl Named {
    /// Whether a jump in the stream's timestamps means audio skipped ([`CaptureSkips`],
    /// [`PlaybackSkips`]). Not on a sound server's device: cpal stamps those callbacks with the
    /// wall clock at the call, less the server's last reported latency, so they jitter by a
    /// callback's length while the server delivers every sample. Through `PipeWire` in a test,
    /// 125 jumps of up to 23 ms in 40 s were taken for audio lost and 2.5 s of silence put in,
    /// where every sample had arrived: the loop through the server, steady at 43 ms by ALSA's
    /// `pipewire` device, grew by 120 ms every two seconds.
    fn timestamps_tell_skips(&self) -> bool {
        !self.server
    }

    /// How long a stream may take to start: the sound server's are bounded, since a server
    /// that hangs would hold the stream's creation for ever; the machine's own audio waits as
    /// it always has.
    fn build_timeout(&self) -> Option<Duration> {
        self.server.then_some(SERVER_START_WAIT)
    }
}

/// The longest a sound server is given to start a stream.
const SERVER_START_WAIT: Duration = Duration::from_secs(5);

/// The frames a sound server's stream moves at a time: 20 ms at 48 kHz. cpal asks the server
/// for its own default otherwise, which is two seconds either way (`PulseAudio`'s, and
/// pipewire-pulse's `pulse.default.frag` and `pulse.default.tlength`): a receiver that hears
/// two seconds late and a key that comes up two seconds before the audio.
pub const SERVER_PERIOD_FRAMES: u32 = 960;

/// A stream configuration at the rate the modem needs.
///
/// Prefer the modem's 48 kHz rate; a 24 kHz-only device is converted in the callbacks.
/// On Windows use the device's default format's rate alone, both ways, rather than asking
/// the Windows audio engine to resample arbitrary rates for playback.
fn stream_config(named: &Named, rate: u32, input: bool) -> Result<cpal::StreamConfig, AudioError> {
    let device = &named.device;
    let supported = if input {
        device.supported_input_configs().map(Iterator::collect)
    } else {
        device.supported_output_configs().map(Iterator::collect)
    };
    let supported: Vec<cpal::SupportedStreamConfigRange> =
        supported.map_err(|e| AudioError::Unsupported(format!("{e}")))?;

    let unsupported = |offered: Vec<u32>| {
        // Say what the device *does* offer: "44100" is the whole diagnosis, and the
        // fix is one setting away
        let direction = if input { "capture" } else { "playback" };
        let name = &named.name;
        AudioError::Unsupported(if offered.is_empty() {
            format!("{direction} on {name:?} offers no format the modem can use")
        } else {
            format!(
                "{direction} on {name:?} runs at {} Hz, and the modem needs {rate} Hz",
                offered
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(" or ")
            )
        })
    };
    #[cfg(windows)]
    let allowed = Some(rates(device, input));
    #[cfg(not(windows))]
    let allowed: Option<Vec<u32>> = None;
    let mut config = preferred_stream_config(&supported, rate, allowed.as_deref())
        .ok_or_else(|| unsupported(rates_of(supported.iter().copied())))?;
    if named.server {
        config.buffer_size = cpal::BufferSize::Fixed(SERVER_PERIOD_FRAMES);
    }
    Ok(config)
}

fn preferred_stream_config(
    supported: &[cpal::SupportedStreamConfigRange],
    modem_rate: u32,
    allowed: Option<&[u32]>,
) -> Option<cpal::StreamConfig> {
    // Deliberately bounded support: changing the modem rate is never a device workaround.
    if modem_rate != MODEM_RATE {
        return None;
    }
    [MODEM_RATE, 24_000].into_iter().find_map(|rate| {
        if allowed.is_some_and(|rates| !rates.contains(&rate)) {
            return None;
        }
        supported
            .iter()
            .find(|range| {
                range.sample_format() == cpal::SampleFormat::F32
                    && range.min_sample_rate() <= rate
                    && rate <= range.max_sample_rate()
            })
            .map(|range| (*range).with_sample_rate(rate).config())
    })
}

/// An [`AudioIo`] with no hardware: what is played comes straight back as what is captured.
///
/// For tests, for a dry run, and for an operator checking their configuration without keying
/// a radio.
#[derive(Debug, Default)]
pub struct Loopback {
    queue: VecDeque<f32>,
    /// Attenuation applied on the way round, so a test can set a signal-to-noise ratio.
    pub gain: f32,
    /// Samples handed back so far: the loopback's playback clock.
    played: u64,
}

impl Loopback {
    /// A loopback at unity gain.
    #[must_use]
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
            gain: 1.0,
            played: 0,
        }
    }
}

impl AudioIo for Loopback {
    fn capture(&mut self) -> Vec<f32> {
        self.played += self.queue.len() as u64;
        self.queue.drain(..).map(|x| x * self.gain).collect()
    }

    fn playback(&mut self, samples: &[f32]) {
        self.queue.extend(samples);
    }

    fn queued(&self) -> usize {
        self.queue.len()
    }

    fn dropped(&self) -> usize {
        0
    }

    fn played(&self) -> u64 {
        self.played
    }

    fn set_playing(&mut self, _playing: bool) {}

    fn starved(&self) -> usize {
        0
    }

    fn clear(&mut self) {
        self.queue.clear();
    }
}

/// A sound card that could not be opened, kept so the daemon can start anyway.
///
/// It delivers silence and discards what is played, but it does so *on the clock*: the
/// station's sense of time comes from the samples it is handed, so a backend that
/// returned nothing would freeze the modem rather than run it quietly. Silence paced
/// like a real card leaves the panel live, the log ticking and Setup reachable, which
/// is the whole point — the screen that names the sound card is served by the daemon a
/// missing sound card would otherwise stop.
#[derive(Debug)]
pub struct Silence {
    rate: f64,
    started: std::time::Instant,
    delivered: u64,
}

impl Silence {
    /// A silent card at the modem's sample rate.
    #[must_use]
    pub fn new(rate: u32) -> Self {
        Self::starting_at(rate, Instant::now())
    }

    /// A silent card whose clock starts at `started`. For an owner that keeps the time
    /// itself: [`crate::card::ResilientCard`] runs its silence on its own clock, which a test
    /// holds still.
    #[must_use]
    pub fn starting_at(rate: u32, started: Instant) -> Self {
        Self {
            rate: f64::from(rate),
            started,
            delivered: 0,
        }
    }

    /// What would have played by `now`.
    #[must_use]
    pub fn played_at(&self, now: Instant) -> u64 {
        (now.saturating_duration_since(self.started).as_secs_f64() * self.rate) as u64
    }

    /// What has come due since the last capture, at `now`.
    pub fn capture_at(&mut self, now: Instant) -> Vec<f32> {
        let due = self.played_at(now);
        let owed = usize::try_from(due.saturating_sub(self.delivered)).unwrap_or(0);
        self.delivered = due;
        vec![0.0; owed]
    }
}

impl AudioIo for Silence {
    fn capture(&mut self) -> Vec<f32> {
        // however long has really passed, that many samples — no more, so the modem
        // does not race ahead of the clock, and no fewer, so it does not stall
        self.capture_at(Instant::now())
    }

    fn playback(&mut self, _samples: &[f32]) {}

    fn queued(&self) -> usize {
        0
    }

    fn dropped(&self) -> usize {
        0
    }

    fn played(&self) -> u64 {
        // what would have played by now: the same clock the capture side runs on
        self.played_at(Instant::now())
    }

    fn set_playing(&mut self, _playing: bool) {}

    fn starved(&self) -> usize {
        0
    }

    fn clear(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_in_the_capture_timestamps_is_audio_lost_and_jitter_is_not() {
        // the mini PC of 2026-10-14 (11-step-4-first-air.md §4.4): 10 ms callbacks at 48 kHz,
        // then 35 ms of audio gone between two of them, and later 40 ms
        let rate = 48_000.0;
        let mut skips = CaptureSkips::default();
        for elapsed in [0.010, 0.0103, 0.0097, 0.012, 0.008] {
            skips.note(elapsed, 480, rate);
        }
        assert_eq!(
            (skips.lost, skips.repeated),
            (0, 0),
            "jitter counted: {skips:?}"
        );
        assert!(
            skips.small_s.abs() < 1e-9,
            "jitter that cancels left {skips:?}"
        );
        skips.note(0.045, 480, rate);
        skips.note(0.050, 480, rate);
        assert_eq!(skips.lost, 2);
        assert!((skips.lost_s - 0.075).abs() < 1e-9, "{skips:?}");
        assert!((skips.largest_s - 0.040).abs() < 1e-9, "{skips:?}");
        // audio delivered twice: the next callback's first sample was captured before the end
        // of the last one's
        skips.note(-0.010, 480, rate);
        assert_eq!(skips.repeated, 1);
        assert!((skips.repeated_s - 0.020).abs() < 1e-9, "{skips:?}");
        // a backend's nonsense is no evidence
        skips.note(f64::NAN, 480, rate);
        assert_eq!((skips.lost, skips.repeated), (2, 1));
        // both losses were put back; a jump of a second is a clock, not audio, and is not
        assert_eq!(skips.padded, 2);
        assert_eq!(skips.note(1.01, 480, rate), 0);
        assert_eq!((skips.lost, skips.padded), (3, 2));
    }

    #[test]
    fn small_losses_add_up_where_jitter_cancels() {
        // report 19 §6: the house's recording came out 153 ms short of the five minutes it
        // covered, in pieces under 10 ms that were neither reported nor put back
        let rate = 48_000.0;
        let mut jitter = CaptureSkips::default();
        let mut losing = CaptureSkips::default();
        for i in 0..30_000 {
            // 10 ms callbacks, their timestamps a millisecond either way
            let wobble = if i % 2 == 0 { 0.001 } else { -0.001 };
            jitter.note(0.010 + wobble, 480, rate);
            // and every 1000th callback 5 ms of audio missing: 150 ms in five minutes
            let lost = if i % 1000 == 0 { 0.005 } else { 0.0 };
            losing.note(0.010 + wobble + lost, 480, rate);
        }
        assert_eq!(
            (jitter.lost, losing.lost),
            (0, 0),
            "a small piece counted as a skip"
        );
        assert!(jitter.small_s.abs() < 1e-6, "{jitter:?}");
        assert!(jitter.small_ppm().abs() < 1.0, "{}", jitter.small_ppm());
        assert!((losing.small_s - 0.150).abs() < 1e-6, "{losing:?}");
        assert!(losing.small_ppm() > 400.0, "{}", losing.small_ppm());
        assert_eq!(losing.padded, 0, "a small piece was put back");
    }

    #[test]
    fn a_jump_in_the_playback_timestamps_inside_a_transmission_is_a_skip_on_the_air() {
        // the house station of 2026-11-02: its sound card stalled about 20 ms inside an
        // acceptance it was sending; 10 ms callbacks at 48 kHz
        let rate = 48_000.0;
        let mut shared = Shared::default();
        // between transmissions a stall plays nothing on the air: not counted
        note_playback(&mut shared, Some((0.030, 480)), rate);
        assert_eq!(shared.played_skips, PlaybackSkips::default());
        shared.playing = true;
        for elapsed in [0.010, 0.0103, 0.0097] {
            note_playback(&mut shared, Some((elapsed, 480)), rate);
        }
        assert_eq!(
            shared.played_skips,
            PlaybackSkips::default(),
            "jitter counted"
        );
        note_playback(&mut shared, Some((0.030, 480)), rate);
        assert_eq!(shared.played_skips.skipped, 1);
        assert!((shared.played_skips.skipped_s - 0.020).abs() < 1e-9);
        assert!((shared.played_skips.largest_s - 0.020).abs() < 1e-9);
        note_playback(&mut shared, Some((-0.010, 480)), rate);
        assert_eq!(shared.played_skips.repeated, 1);
        // the first callback has nothing to be judged against
        note_playback(&mut shared, None, rate);
        assert_eq!(shared.played_skips.skipped, 1);
    }

    #[test]
    fn a_capture_skip_is_put_back_as_silence_where_the_timestamps_jumped() {
        // 14-wc4y-beta118.md §5: the gap lies just before the first sample of the callback whose
        // timestamp jumped, and silence there keeps every later sample where the air put it
        let rate = 48_000.0;
        let mut shared = Shared::default();
        let block = |v: f32| vec![v; 480];
        capture_into(&mut shared, &block(0.1), None, rate, usize::MAX);
        capture_into(
            &mut shared,
            &block(0.2),
            Some((0.010, 480)),
            rate,
            usize::MAX,
        );
        // 28 ms lost between the second callback and the third
        capture_into(
            &mut shared,
            &block(0.3),
            Some((0.038, 480)),
            rate,
            usize::MAX,
        );
        let queued: Vec<f32> = shared.samples.iter().copied().collect();
        assert_eq!(queued.len(), 3 * 480 + 1344);
        let all = |range: &[f32], v: f32| range.iter().all(|&x| (x - v).abs() < 1e-9);
        assert!(all(&queued[..480], 0.1));
        assert!(all(&queued[480..960], 0.2));
        assert!(all(&queued[960..960 + 1344], 0.0));
        assert!(all(&queued[960 + 1344..], 0.3));
        assert_eq!((shared.skips.lost, shared.skips.padded), (1, 1));
        assert!((shared.skips.padded_s - 0.028).abs() < 1e-9);
        // audio delivered twice is reported and nothing is taken out
        capture_into(
            &mut shared,
            &block(0.4),
            Some((-0.005, 480)),
            rate,
            usize::MAX,
        );
        assert_eq!(shared.samples.len(), 4 * 480 + 1344);
        assert_eq!(shared.skips.repeated, 1);
    }

    /// A 500 Hz rung-4 frame (tone4x100-93) as the radio's audio, at `snr_db` against a 3 kHz
    /// noise bandwidth, between a second of noise either side: the audio, and where the frame
    /// begins and how long it is, in samples.
    fn rung_four_audio(snr_db: f64) -> (Vec<f32>, usize, usize) {
        let narrow = aether_phy::waveform::NARROW_500;
        let mut modem = aether_phy::Modem::new(narrow, false);
        let bytes = modem.air().ladder()[4].payload_bytes();
        let payload: Vec<u8> = (0..bytes).map(|i| (i * 13 % 256) as u8).collect();
        let frame = modem.rung_burst(&payload, 4, 0).expect("a rung-4 frame");
        let mut to_audio = aether_phy::BasebandToAudio::new(narrow);
        let rate = narrow.audio_rate;
        let mut signal = vec![0.0f32; rate];
        signal.extend(to_audio.process(&frame));
        signal.extend(to_audio.flush());
        let length = signal.len() - rate;
        signal.extend(vec![0.0f32; rate]);
        let power = signal.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / length as f64;
        // white noise whose 3 kHz share is `snr_db` under the frame's power
        let sigma = (power / 10f64.powf(snr_db / 10.0) * (rate as f64 / 2.0) / 3000.0).sqrt();
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut uniform = || {
            state ^= state >> 12;
            state ^= state << 25;
            state ^= state >> 27;
            ((state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 + 0.5) / (1u64 << 53) as f64
        };
        let audio = signal
            .iter()
            .map(|&x| {
                let g =
                    (-2.0 * uniform().ln()).sqrt() * (2.0 * std::f64::consts::PI * uniform()).cos();
                (0.2 * (f64::from(x) + sigma * g)) as f32
            })
            .collect();
        (audio, rate, length)
    }

    /// What a station's capture queue holds after a device that delivers `audio` in 10 ms
    /// callbacks loses 28 ms between two of them, a third and two thirds into the frame, with
    /// timestamps that say so (`timestamps`) or a backend that keeps none.
    fn captured_with_losses(
        audio: &[f32],
        start: usize,
        length: usize,
        timestamps: bool,
    ) -> Vec<f32> {
        let rate = 48_000.0;
        let (per_callback, gap) = (480, 1344);
        let lose = [
            (start + length / 3) / per_callback,
            (start + 2 * length / 3) / per_callback,
        ];
        let mut shared = Shared::default();
        let (mut cursor, mut count) = (0usize, 0usize);
        let mut last: Option<(usize, usize)> = None;
        while cursor + per_callback <= audio.len() {
            if lose.contains(&count) {
                // the device's clock moves past these samples; none of them arrives
                cursor += gap;
            }
            let Some(samples) = audio.get(cursor..cursor + per_callback) else {
                break;
            };
            let since_last = last.map(|(at, frames)| {
                let elapsed = if timestamps { cursor - at } else { frames };
                (elapsed as f64 / rate, frames)
            });
            last = Some((cursor, samples.len()));
            capture_into(&mut shared, samples, since_last, rate, usize::MAX);
            cursor += per_callback;
            count += 1;
        }
        shared.samples.into_iter().collect()
    }

    #[test]
    fn a_frame_with_audio_lost_inside_it_decodes_once_the_silence_is_put_back() {
        // 14-wc4y-beta118.md §5: KK4ODA-1's capture lost 28 ms twice inside a rung-4 frame; the
        // receiver heard the audio either side spliced together and never detected it. The
        // callbacks after each gap say where it was, and silence there decodes the frame
        let narrow = aether_phy::waveform::NARROW_500;
        let (audio, start, length) = rung_four_audio(0.0);
        let decoded = |heard: &[f32]| {
            crate::replay::run(heard, narrow, &[])
                .iter()
                .filter(|f| f.decoded && f.mode == 4)
                .count()
        };
        assert_eq!(decoded(&audio), 1, "the frame does not decode whole");
        let spliced = captured_with_losses(&audio, start, length, false);
        assert_eq!(
            decoded(&spliced),
            0,
            "the frame decoded spliced: the test does not tell"
        );
        let padded = captured_with_losses(&audio, start, length, true);
        // every sample stands where the air put it: only the last callback's worth is missing
        assert!(audio.len() - padded.len() < 480, "the clock fell behind");
        assert_eq!(
            decoded(&padded),
            1,
            "the frame did not decode with the silence put back"
        );
    }

    #[test]
    fn the_playback_callback_counts_its_clock_and_the_silence_it_had_to_play() {
        // the queue holds four samples and the device asks for six frames of stereo: it
        // plays the four, then two frames of silence — which only count as starvation
        // while the modem says a burst is in flight
        let mut shared = Shared::default();
        shared.samples.extend([0.1, 0.2, 0.3, 0.4]);
        let mut data = [9.0f32; 12];
        fill_playback(&mut shared, &mut data, 2, Instant::now(), 48_000.0);
        assert_eq!(
            &data[..4],
            &[0.1, 0.1, 0.2, 0.2],
            "the same sample on both channels"
        );
        assert_eq!(
            &data[8..],
            &[0.0; 4],
            "silence for want of anything to play"
        );
        assert_eq!(
            shared.played, 6,
            "the clock counts frames, played or silent"
        );
        assert_eq!(shared.starved, 0, "an idle station is not starving");

        shared.playing = true;
        let mut data = [9.0f32; 6];
        fill_playback(&mut shared, &mut data, 2, Instant::now(), 48_000.0);
        assert_eq!(shared.played, 9);
        assert_eq!(shared.starved, 3, "every silent frame in a burst is a hole");
    }

    #[test]
    fn a_transmission_whose_first_radiating_sample_would_leave_past_its_limit_goes_unplayed() {
        // report 12, change 6: the keying gate judged the start before the key, and a card
        // that stalls after it is held to the limit where the first radiating sample leaves
        let rate = 48_000.0;
        let lead = 4800; // 100 ms of the keying's silence, then the frames
        let at = 1_000 + lead as u64;
        let queue = || {
            let mut shared = Shared {
                played: 1_000,
                ..Shared::default()
            };
            shared.samples.extend(std::iter::repeat_n(0.0, lead));
            shared.samples.extend(std::iter::repeat_n(0.5, 9_600));
            shared
        };
        // 10 ms buffers, each leaving the device 10 ms after the last; the guarded sample is
        // the first of the eleventh, 100 ms after the key, against a limit of 150 ms
        let t0 = Instant::now();
        let limit = t0 + Duration::from_millis(150);
        let buffer = |i: u64| t0 + Duration::from_millis(10 * i);
        let mut data = vec![9.0f32; 480];
        let mut shared = queue();
        shared.onset = Some(OnsetGuard { at, by: limit });
        for i in 0..10 {
            fill_playback(&mut shared, &mut data, 1, buffer(i), rate);
        }
        assert_eq!(
            shared.onset,
            Some(OnsetGuard { at, by: limit }),
            "not reached yet"
        );
        fill_playback(&mut shared, &mut data, 1, buffer(10), rate);
        assert_eq!(shared.onset, None, "judged once, where it leaves");
        assert_eq!(shared.onset_late_s, None, "on time");
        assert!(
            data.iter().all(|&x| (x - 0.5).abs() < 1e-6),
            "the frames play"
        );
        // the card stalled 80 ms after the key: the buffer that holds it leaves that much late
        let mut shared = queue();
        shared.onset = Some(OnsetGuard { at, by: limit });
        for i in 0..10 {
            fill_playback(&mut shared, &mut data, 1, buffer(i), rate);
        }
        fill_playback(&mut shared, &mut data, 1, buffer(18), rate);
        assert!(data.iter().all(|&x| x == 0.0), "nothing of it radiated");
        assert!(
            shared.samples.is_empty(),
            "the transmission is dropped whole"
        );
        let past = shared.onset_late_s.expect("the modem is told");
        assert!((past - 0.030).abs() < 1e-3, "{past}");
        // a guarded sample inside a buffer is judged where it is in it
        let mut shared = queue();
        shared.played -= 240;
        shared.onset = Some(OnsetGuard { at, by: limit });
        for i in 0..10 {
            fill_playback(&mut shared, &mut data, 1, buffer(i), rate);
        }
        // the buffer leaves at 148 ms, inside the limit, and the sample 5 ms into it, past it
        fill_playback(
            &mut shared,
            &mut data,
            1,
            buffer(10) + Duration::from_millis(48),
            rate,
        );
        let past = shared.onset_late_s.expect("judged where the sample is");
        assert!((past - 0.003).abs() < 1e-4, "{past}");
        // a guard that arrives once the sample has left judges nothing
        let mut shared = queue();
        shared.played = at + 1;
        shared.onset = Some(OnsetGuard { at, by: t0 });
        fill_playback(&mut shared, &mut data, 1, buffer(18), rate);
        assert_eq!((shared.onset, shared.onset_late_s), (None, None));
    }

    #[test]
    fn the_loopback_clock_follows_what_it_handed_back_and_a_clear_empties_it() {
        let mut audio = Loopback::new();
        audio.playback(&[0.5; 100]);
        assert_eq!(audio.played(), 0, "nothing has left until it is captured");
        assert_eq!(audio.capture().len(), 100);
        assert_eq!(audio.played(), 100);
        audio.playback(&[0.5; 50]);
        audio.clear();
        assert_eq!(audio.queued(), 0);
        let unexpected = audio.capture();
        assert!(unexpected.is_empty(), "{unexpected:?}");
        assert_eq!(audio.played(), 100, "cleared audio never played");
    }

    #[test]
    fn silence_keeps_the_clock_rather_than_stopping_it() {
        let mut audio = Silence::new(48_000);
        // nothing is owed the instant it opens, and what it hands over follows the clock
        assert!(audio.capture().len() < 4_800);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let block = audio.capture();
        assert!(
            block.len() >= 1_200 && block.len() <= 12_000,
            "50 ms of 48 kHz silence, got {}",
            block.len()
        );
        assert!(block.iter().all(|&x| x == 0.0), "it is silence");
        audio.playback(&[0.5; 128]);
        assert_eq!(audio.queued(), 0, "what is played goes nowhere");
    }

    #[test]
    fn loopback_returns_what_was_played() {
        let mut audio = Loopback::new();
        let unexpected = audio.capture();
        assert!(unexpected.is_empty(), "{unexpected:?}");
        audio.playback(&[0.1, 0.2, 0.3]);
        assert_eq!(audio.queued(), 3);
        assert_eq!(audio.capture(), vec![0.1, 0.2, 0.3]);
        assert!(
            audio.capture().is_empty(),
            "it handed the same audio back twice"
        );
    }

    #[test]
    fn a_bounded_queue_drops_the_oldest_audio_and_counts_it() {
        // a modem that has fallen behind cannot catch up by buffering; what it must not do is
        // grow until the machine gives out, and it must be able to say that it lost audio
        let queue: Queue = Arc::new(Mutex::new(Shared::default()));
        let samples: Vec<f32> = (0..100).map(|i| i as f32).collect();
        push_bounded(&queue, &samples, 40);
        let shared = queue.lock().expect("lock");
        assert_eq!(shared.samples.len(), 40);
        assert_eq!(shared.dropped, 60);
        assert!(
            (shared.samples[0] - 60.0).abs() < 1e-9,
            "it dropped the newest audio rather than the oldest"
        );
    }

    #[test]
    fn enumerating_devices_does_not_fail_on_a_machine_without_any() {
        // CI has no sound card; the modem must still start and say so rather than panic
        match list_devices() {
            Ok(devices) => {
                for device in devices {
                    assert!(!device.name.is_empty(), "device.name is empty");
                }
            }
            Err(error) => {
                // an error is a legitimate answer here, as long as it is an error
                assert!(!error.to_string().is_empty(), "error.to_string() is empty");
            }
        }
    }

    #[test]
    fn the_sound_servers_devices_go_by_their_description_and_monitors_are_left_out() {
        // issue #26: two identical codecs, renamed in WirePlumber, and the monitors of both
        let entry = |id: &str, description: &str, input: bool| {
            (id.to_owned(), description.to_owned(), input)
        };
        let names = server_names(&[
            entry("alsa_output.usb-CODEC-00.analog-stereo", "FTDX10", false),
            entry(
                "alsa_output.usb-CODEC-00.analog-stereo.2",
                "SignaLink",
                false,
            ),
            entry(
                "alsa_output.usb-CODEC-00.analog-stereo.monitor",
                "Monitor of FTDX10",
                true,
            ),
            entry("alsa_input.usb-CODEC-00.analog-mono", "FTDX10", true),
            entry("alsa_input.usb-CODEC-00.analog-mono.2", "SignaLink", true),
        ]);
        assert_eq!(
            names,
            vec![
                Some("sound server: FTDX10".to_owned()),
                Some("sound server: SignaLink".to_owned()),
                None,
                Some("sound server: FTDX10".to_owned()),
                Some("sound server: SignaLink".to_owned()),
            ],
            "a sink and a source may share a description; a monitor is no radio"
        );
    }

    #[test]
    fn two_of_the_servers_devices_one_way_with_one_description_go_by_the_servers_own_names() {
        // two identical codecs nobody renamed: the description cannot tell them apart
        let names = server_names(&[
            (
                "alsa_input.usb-CODEC-00.analog-mono".to_owned(),
                "USB Audio CODEC Mono".to_owned(),
                true,
            ),
            (
                "alsa_input.usb-CODEC-00.analog-mono.2".to_owned(),
                "USB Audio CODEC Mono".to_owned(),
                true,
            ),
            ("unnamed".to_owned(), "   ".to_owned(), true),
        ]);
        assert_eq!(
            names,
            vec![
                Some("sound server: alsa_input.usb-CODEC-00.analog-mono".to_owned()),
                Some("sound server: alsa_input.usb-CODEC-00.analog-mono.2".to_owned()),
                Some("sound server: unnamed".to_owned()),
            ]
        );
    }

    #[test]
    fn alsas_numbered_names_for_a_card_are_left_out_and_its_own_names_kept() {
        for name in ["hw:CARD=1,DEV=0", "plughw:CARD=0,DEV=0", "hw:CARD=12,DEV=3"] {
            assert!(numbered_alias(name), "{name} kept");
        }
        for name in [
            "hw:CARD=CODEC,DEV=0",
            "plughw:CARD=CODEC_1,DEV=0",
            "default",
            "pipewire",
            "sysdefault:CARD=CODEC",
            "hw:CARD=,DEV=0",
        ] {
            assert!(!numbered_alias(name), "{name} left out");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn alsas_jack_and_oss_plugins_are_opened_only_where_they_reach_something() {
        // K5DAT's log, 2026-12-08: four opens of each at every listing, 209 lines a start
        assert!(!reaches("jack", false, true));
        assert!(reaches("jack", true, false));
        assert!(!reaches("oss", true, false));
        assert!(reaches("oss", false, true));
        for name in [
            "default",
            "pipewire",
            "dmix:CARD=CODEC,DEV=0",
            "hw:CARD=CODEC,DEV=0",
        ] {
            assert!(reaches(name, false, false), "{name} not opened");
        }
        // a sound server's device of that name is the server's, opened as any other
        assert!(probed("jack", true));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn what_alsa_says_while_devices_are_listed_stays_on_their_thread() {
        // the handler goes with the listing's thread: this one still has none
        let here = std::thread::current().id();
        let there = quietly(|| std::thread::current().id());
        assert_ne!(here, there);
        assert_eq!(quietly(|| 7), 7);
    }

    #[test]
    fn a_span_of_rates_with_the_modems_inside_it_names_the_modems_rate() {
        let range = |low: u32, high: u32| {
            cpal::SupportedStreamConfigRange::new(
                1,
                low,
                high,
                cpal::SupportedBufferSize::Unknown,
                cpal::SampleFormat::F32,
            )
        };
        assert_eq!(rates_of([range(1, 384_000)]), vec![1, 48_000, 384_000]);
        assert_eq!(rates_of([range(44_100, 44_100)]), vec![44_100]);
        assert_eq!(rates_of([range(8_000, 44_100)]), vec![8_000, 44_100]);
        assert_eq!(
            rates_of([range(44_100, 44_100), range(48_000, 48_000)]),
            vec![44_100, 48_000]
        );
    }

    #[test]
    fn device_rates_prefer_native_48k_and_fall_back_only_to_24k() {
        let range = |low, high, format| {
            cpal::SupportedStreamConfigRange::new(
                2,
                low,
                high,
                cpal::SupportedBufferSize::Unknown,
                format,
            )
        };
        let dax = range(24_000, 24_000, cpal::SampleFormat::F32);
        let native = range(48_000, 48_000, cpal::SampleFormat::F32);
        let choose = |ranges: &[cpal::SupportedStreamConfigRange], allowed: Option<&[u32]>| {
            preferred_stream_config(ranges, MODEM_RATE, allowed).map(|c| c.sample_rate)
        };
        assert_eq!(choose(&[dax, native], None), Some(48_000));
        assert_eq!(choose(&[dax], None), Some(24_000));
        assert_eq!(
            choose(&[range(1, 96_000, cpal::SampleFormat::F32)], None),
            Some(48_000)
        );
        assert_eq!(
            choose(&[range(44_100, 44_100, cpal::SampleFormat::F32)], None),
            None
        );
        assert_eq!(
            choose(&[range(24_000, 24_000, cpal::SampleFormat::I16)], None),
            None
        );
        // Windows' broad supported-output range must not bypass its default format.
        let broad = [range(1, 96_000, cpal::SampleFormat::F32)];
        assert_eq!(choose(&broad, Some(&[24_000])), Some(24_000));
        assert_eq!(choose(&broad, Some(&[44_100])), None);
        assert!(preferred_stream_config(&[dax], 24_000, None).is_none());
    }

    #[test]
    fn dax_capture_padding_and_queue_drops_use_the_modem_clock() {
        let mut shared = Shared::default();
        let mut filter = HalfRate::new();
        capture_half_rate(&mut shared, &mut filter, &[0.0; 240], None, 24_000.0, 4800);
        assert_eq!(shared.samples.len(), 480);
        // 20 ms between callbacks holding 10 ms: pad 240 device frames = 480 modem samples.
        capture_half_rate(
            &mut shared,
            &mut filter,
            &[0.0; 240],
            Some((0.02, 240)),
            24_000.0,
            4800,
        );
        assert_eq!(shared.samples.len(), 1440);
        assert!((shared.skips.padded_s - 0.01).abs() < 1e-9);
        capture_half_rate(&mut shared, &mut filter, &[0.0; 240], None, 24_000.0, 1500);
        assert_eq!(shared.samples.len(), 1500);
        assert_eq!(shared.dropped, 420);
    }

    #[test]
    fn dax_playback_clock_queue_stereo_and_odd_writes_are_continuous() {
        let samples: Vec<_> = (0..1001).map(|i| (i as f32 * 0.1).sin()).collect();
        let mut shared = Shared {
            half_rate: Some(HalfRate::new()),
            ..Shared::default()
        };
        let mut reference = HalfRate::new();
        let mut expected = Vec::new();
        for pair in samples
            .iter()
            .copied()
            .chain([0.0])
            .collect::<Vec<_>>()
            .chunks_exact(2)
        {
            expected.push(reference.down([pair[0], pair[1]]));
        }
        // The producer's odd block boundary must not insert a zero between writes.
        push_into(&mut shared, &samples[..333], 2000);
        push_into(&mut shared, &samples[333..], 2000);
        let end = shared.played + shared.samples.len() as u64;
        let mut actual = Vec::new();
        for frames in [17, 113, 371] {
            let mut stereo = vec![0.0; frames * 2];
            fill_playback(&mut shared, &mut stereo, 2, Instant::now(), 24_000.0);
            for frame in stereo.chunks_exact(2) {
                assert_eq!(frame[0].to_bits(), frame[1].to_bits());
                actual.push(frame[0]);
            }
        }
        assert_eq!(actual, expected);
        assert_eq!(end, 1001);
        assert_eq!(shared.played, 1002);
        assert!(shared.samples.is_empty());
        clear_playback(&mut shared);
        let mut silence = [1.0; 256];
        fill_playback(&mut shared, &mut silence, 1, Instant::now(), 24_000.0);
        assert!(
            silence.iter().all(|&x| x == 0.0),
            "aborted filter tail leaked"
        );
    }

    #[test]
    fn dax_onset_guard_includes_filter_delay_and_discards_filter_history() {
        let now = Instant::now();
        let mut shared = Shared {
            half_rate: Some(HalfRate::new()),
            ..Shared::default()
        };
        // Seed history from an earlier burst, then give the new burst a deadline that
        // would pass without conversion but is missed after the FIR's group delay.
        shared.half_rate.as_mut().unwrap().down([1.0, 1.0]);
        shared.samples.extend([1.0; 100]);
        shared.onset = Some(OnsetGuard {
            at: 0,
            by: now + Duration::from_micros(500),
        });
        let mut data = [1.0; 48];
        fill_playback(&mut shared, &mut data, 1, now, 24_000.0);
        assert!(shared.onset_late_s.is_some());
        assert!(shared.samples.is_empty());
        assert!(data.iter().all(|&x| x == 0.0));
    }

    #[test]
    fn dax_filter_tail_is_emitted_after_the_input_queue_drains() {
        let mut shared = Shared {
            half_rate: Some(HalfRate::new()),
            ..Shared::default()
        };
        shared.samples.extend([1.0, 0.0]);
        let now = Instant::now();
        fill_playback(&mut shared, &mut [0.0; 1], 1, now, 24_000.0);
        assert!(shared.samples.is_empty());
        let mut tail = [0.0; 64];
        fill_playback(&mut shared, &mut tail, 1, now, 24_000.0);
        assert!(tail.iter().any(|&x| x.abs() > 0.001));
        let mut after = [1.0; 16];
        fill_playback(&mut shared, &mut after, 1, now, 24_000.0);
        assert!(after.iter().all(|&x| x == 0.0));
        assert!(half_rate::TAIL_S >= tail.len() as f64 / 24_000.0);
    }

    #[test]
    fn dax_round_trip_decodes_tone_and_ofdm_frames_through_device_callbacks() {
        use aether_phy::waveform::{NARROW_500, WIDE_2300};
        // These are the two implemented air interfaces; 2750 remains a reserved option.
        for params in [NARROW_500, WIDE_2300] {
            let mut modem = aether_phy::Modem::new(params, false);
            for rung in [4, modem.air().ladder().len() - 1] {
                let bytes = modem.air().ladder()[rung].payload_bytes();
                let payload: Vec<_> = (0..bytes).map(|i| (i * 13 % 256) as u8).collect();
                let baseband = modem.rung_burst(&payload, rung, 0).unwrap();
                let mut to_audio = aether_phy::BasebandToAudio::new(params);
                let mut audio = vec![0.0; 4800];
                audio.extend(to_audio.process(&baseband));
                audio.extend(to_audio.flush());
                audio.extend(std::iter::repeat_n(0.0, 4800));
                let mut tx = Shared {
                    half_rate: Some(HalfRate::new()),
                    ..Shared::default()
                };
                for chunk in audio.chunks(333) {
                    push_into(&mut tx, chunk, usize::MAX);
                }
                let mut rx = Shared::default();
                let mut filter = HalfRate::new();
                let mut callback = 0;
                while !tx.samples.is_empty() {
                    let frames = [17, 241, 512][callback % 3];
                    let mut device = vec![0.0; frames * 2];
                    fill_playback(&mut tx, &mut device, 2, Instant::now(), 24_000.0);
                    let mono: Vec<_> = device.iter().step_by(2).copied().collect();
                    capture_half_rate(&mut rx, &mut filter, &mono, None, 24_000.0, usize::MAX);
                    callback += 1;
                }
                let heard: Vec<_> = rx.samples.into_iter().collect();
                let frames = crate::replay::run(&heard, params, &[]);
                assert!(
                    frames.iter().any(|f| f.decoded && f.mode == rung),
                    "{} Hz rung {rung} did not decode",
                    params.bandwidth.hz()
                );
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "requires installed AetherSDR DAX devices; opens silent streams, never keys"]
    fn dax_native_devices_open_with_a_48k_modem_clock() {
        let mut card = SoundCard::open(&AudioConfig {
            input: Some("AetherSDR DAX 1".into()),
            output: Some("AetherSDR TX".into()),
            ..AudioConfig::default()
        })
        .expect("DAX streams");
        assert!(
            card.description.contains("24000 Hz"),
            "{}",
            card.description
        );
        assert!(card.description.contains("modem 48000 Hz"));
        std::thread::sleep(Duration::from_millis(250));
        let captured = card.capture();
        assert!(
            (4800..48_000).contains(&captured.len()),
            "{} captured",
            captured.len()
        );
        assert!(
            (4800..48_000).contains(&card.played()),
            "{} played",
            card.played()
        );
        assert!(card.failure().is_none());
        assert!(card.output_latency_s().unwrap() >= half_rate::TAIL_S);
        assert_eq!(card.starved(), 0);
        assert_eq!(card.dropped(), 0);
    }
}
