//! Aether FM's air (ADR-0112, ADR-0116, ADR-0117, ADR-0119): SC-FDE at 2 000 Bd through a
//! voice radio's audio, one family of frames, the level calibrated by the far station.
//!
//! Every frame, data or control, is one codeword over two SC-FDE blocks behind a preamble and
//! the 64-symbol frame word (`aether_phy_fm`). A call try and an acceptance carry Stage 1's level
//! ladder ahead of their frame (the engine's `lead_s`); the far station finds the ladder before a
//! frame it heard, measures each step's SNDR and puts its judgement in its next control frame.
//! Data frames go ±1.5 dB either side of the level by the parity of the count of frames to
//! follow them (Stage 2's probe); the receiver puts the difference it read in its next control
//! frame, and the sender's loop moves the level by it. The level the engine cuts blocks at
//! ([`Air::data_level_qdb`]) is the loop's.
//!
//! Levels are dB of the station's drive: 0 dB is the audio's RMS the transmit level gives a sine
//! (`tx_level / √2`), and nothing goes above it ([`CEILING_DB`]). The air hears the radio's audio
//! at 48 kHz as it came, with channel sense from a squelch-like level ([`FmSquelch`]): an FM
//! receiver's squelch closes on no carrier, and the busy detector's floor is HF's.

use std::fmt::Write as _;
use std::{any::Any, cell::RefCell, collections::VecDeque, rc::Rc};

use aether_link::{
    BeaconLevels, Container, DataKind, HarqBuffer, HeardLevel, PhyTiming, TxFrame, beacon_code,
    frames::{BEACON_HEARD_MOST, CAP_BANDWIDTH_MASK, FM_PROTOCOL_BASE, decode_data},
};
use aether_phy_fm::{
    Complex64,
    coding::{Codeword, FRAME_BLOCKS, FrameWord, LADDER},
    control::{ControlFrame, ENGINE_BYTES, ENGINE_WIDE_BYTES, LevelReport, MAX_CALLSIGN},
    detect::{self, HOLD_SYMBOLS},
    ladder,
    level::{self, LevelLoop, PROBE_DB, RETRY_UP_DB, STEP_DB, STEPS},
    params::VOICE_FRAMES,
    scfde::{Received, SEARCH_S, ScFde},
};

use super::{
    Air, AirInfo, Arrival, ChannelSense, FrameDecoder, Heard, HeardFrame, HeardPacket, Listening,
    Rendered, RungInfo,
};
use crate::busy::BusyReason;
use crate::station::Biquad;

/// The sound card's rate the FM air runs at.
pub const AUDIO_RATE: usize = 48_000;

/// FM link protocol 3, as the version fields carry it (ADR-0119 §2.4): protocol 2's rooms of up
/// to 22 frames and 24-frame window (ADR-0151), and calls through a digipeater, whose relays
/// send the relay words (ADR-0152 §2.6). FM protocol 1 (33) had HF's six and sixteen.
pub const PROTOCOL: u8 = FM_PROTOCOL_BASE + 3;

/// Each rung's 10 % point in the receiver's SNR reading, slowest first (`fm/air.py`).
pub const THRESHOLD_DB: [f64; 10] = [-3.8, 2.0, 3.7, 7.1, 10.7, 12.0, 16.1, 17.6, 20.8, 22.7];

/// From a frame's last sample to the engine hearing of it (`fm/air.py`'s `DECODE_BUDGET_S`).
pub const DECODE_BUDGET_S: f64 = 0.15;

/// The width an FM frame takes in the audio, hertz: 2 000 Bd with a 0.2 roll-off.
pub const WIDTH_HZ: usize = 2_400;

/// The highest level anything goes at: the operator's drive.
pub const CEILING_DB: f64 = 0.0;

/// Flags ahead of a packet transmission: 300 ms at 1200 Bd, the TXDELAY packet TNCs send by
/// default, so the far radio's squelch has opened before the first frame.
pub const PACKET_PREAMBLE_FLAGS: usize = 45;

/// The flags ahead of a packet transmission when a program asked for `flags_s` of them (KISS
/// `TXDELAY`, less the radio's key lead): never fewer than [`PACKET_PREAMBLE_FLAGS`], since the
/// far squelch and receiver need them whatever the program thinks, and at most 3 s of them.
#[must_use]
pub fn preamble_flags(flags_s: f64) -> usize {
    // a flag is 8 bits at 1200 Bd: 150 a second
    let asked = (flags_s.clamp(0.0, 3.0) * 150.0).ceil() as usize;
    asked.max(PACKET_PREAMBLE_FLAGS)
}

/// Flags after it, so the last frame's closing flag is not the last thing the far radio
/// passes before its squelch tail.
pub const PACKET_POSTAMBLE_FLAGS: usize = 3;

/// Check bytes in each FX.25 block the FM air sends: the smallest of the three FX.25 offers,
/// which still corrects eight bad bytes in a block.
pub const FX25_CHECK_BYTES: usize = 16;

pub use crate::config::PacketFormat;

/// Where the level starts before any calibration, dB of the drive: the ladder around it then
/// spans the 30 dB under the ceiling.
pub const INITIAL_DB: f64 = -6.0;

/// A level ladder answered by no report for this long no longer makes the next one louder.
const RETRY_MEMORY_S: f64 = 60.0;

/// The ladder is taken as present before a frame when its top step correlates this well with
/// the training signal.
const LADDER_FOUND: f64 = 0.5;

/// A ladder whose best step reads under this SNDR, dB, is noise that correlated with the
/// template, not a ladder: refused, so no report is built from it and Stage 2's readings are
/// kept. Phase E's first session (2026-12-12) heard such ladders in 3 of 9 sessions, every step
/// at -14 to -20 dB; the weakest real one read +6.3 dB. -6 dB is under the lowest rung's
/// threshold (-3.8 dB), so any path that carries data has ladders above it.
const LADDER_MIN_SNDR_DB: f64 = -6.0;

/// How many transmissions carry Stage 1's report. The other station takes the first it decodes
/// and ignores the rest, so a lost control frame no longer loses the report (Phase E session 2:
/// the mountain's one copy failed and it never calibrated that session).
const REPORT_SENDS: u8 = 3;

/// How far over the level the ceiling allows the other station's wish must be before the panel
/// says so, dB.
const ASKS_MARGIN_DB: f64 = 1.0;

/// How far either side of where a ladder should be it is searched for, audio samples.
const LADDER_SEARCH: usize = 480;

/// The template the ladder is found by: this many samples of its top step's training signal.
const LADDER_TEMPLATE: usize = 600;

/// Captured audio kept, seconds: a ladder and the frame after it, and some.
const KEEP_S: f64 = 6.0;

/// Detection runs once this much new audio has come in, seconds.
const SCAN_EVERY_S: f64 = 0.1;

/// How long a station heard in a beacon is named in this station's beacons (ADR-0149).
const BEACON_MEMORY_S: f64 = 3600.0;

/// How close a judged ladder's end must sit to a beacon's frame to be that beacon's, seconds.
const BEACON_LADDER_SLACK_S: f64 = 0.1;

/// The engine's numbers for the FM air (`fm/air.py`'s `phy_timing`).
///
/// # Panics
/// If the shipped numerology cannot be built, which a test holds it to.
#[must_use]
pub fn phy_timing() -> PhyTiming {
    let sc = ScFde::new(VOICE_FRAMES).expect("the shipped numerology");
    let frame_s = frame_samples(&sc) as f64 / AUDIO_RATE as f64;
    let p = VOICE_FRAMES;
    PhyTiming {
        data_frame_s: frame_s,
        control_frame_s: frame_s,
        turnaround_s: 0.25,
        detect_latency_s: DECODE_BUDGET_S,
        tx_latency_s: 0.0,
        preamble_detect_s: Some((p.guard + 2 * p.sync + HOLD_SYMBOLS) as f64 / p.rate),
        data_capacity: LADDER
            .iter()
            .map(|&rung| {
                Codeword::frame(rung, p.data())
                    .expect("every rung codes")
                    .payload_bytes()
            })
            .collect(),
        mode_threshold_db: THRESHOLD_DB.to_vec(),
        floor_data_frame_s: None,
        floor_control_frame_s: None,
        floor_modes: 0,
        control_threshold_db: Some([THRESHOLD_DB[0], THRESHOLD_DB[0]]),
        floor_preamble_detect_s: None,
        call_lead_s: level::LADDER_S,
        echo_limit: Vec::new(),
        common_modes: None,
    }
}

/// Audio samples of every FM frame, its filter's tails included.
fn frame_samples(sc: &ScFde) -> usize {
    sc.length(FRAME_BLOCKS)
}

/// Whether a data frame goes at Stage 2's high level: an odd sequence number (ADR-0151 §2.6).
/// A room's new frames alternate, so a room of 22 is 11 high and 11 low, and a block keeps its
/// level through its copies; the receiver reads the same byte from the frame it decoded.
fn probed_high(payload: &[u8]) -> bool {
    payload.get(1).is_some_and(|seq| seq % 2 == 1)
}

/// A level in dB of the drive as an audio RMS.
fn rms_of(level_db: f64) -> f64 {
    std::f64::consts::FRAC_1_SQRT_2 * 10f64.powf(level_db / 20.0)
}

/// The codewords of every rung, shared by the air and its decoder.
struct Codes {
    rungs: Vec<Codeword>,
}

impl Codes {
    fn new() -> Self {
        Self {
            rungs: LADDER
                .iter()
                .map(|&rung| Codeword::frame(rung, VOICE_FRAMES.data()).expect("every rung codes"))
                .collect(),
        }
    }
}

/// A frame as heard: what the decoder combines.
pub struct FmSoft {
    /// A control frame, at the lowest rung under the control word.
    control: bool,
    rung: usize,
    copy: u8,
    symbols: Vec<Complex64>,
    noise: Vec<f64>,
}

/// Decodes the FM air's frames for the link engine: a control frame to the engine's seven
/// bytes, a data frame combined with its earlier copies.
pub struct FmDecoder {
    codes: Rc<Codes>,
}

impl FrameDecoder for FmDecoder {
    fn decode(
        &mut self,
        frame: &dyn Any,
        buffer: Option<&HarqBuffer>,
    ) -> (Option<Vec<u8>>, HarqBuffer) {
        let Some(frame) = frame.downcast_ref::<FmSoft>() else {
            return (None, Vec::new());
        };
        let code = &self.codes.rungs[frame.rung];
        // a buffer of another length is another frame's: start afresh
        let buffer = buffer.filter(|b| !frame.control && !b.is_empty());
        let Ok(full) = code.soft(
            &frame.symbols,
            &frame.noise,
            0,
            frame.copy,
            buffer.map(Vec::as_slice),
        ) else {
            return (None, Vec::new());
        };
        let payload = code.decode_soft(&full).ok().flatten();
        let payload = if frame.control {
            payload.and_then(|p| ControlFrame::decode(&p).ok().map(|c| c.engine))
        } else {
            payload
        };
        (payload, full)
    }
}

/// Channel sense from the level against the receive audio's own floor (ADR-0120). A receiver
/// whose squelch is shut gives silence with no carrier; one whose squelch is open, or a radio
/// with none (Gate 2's FTM-6000 to the D710), gives its noise, and the recorded mountain card
/// alone sat at -32 dBFS. So the floor is learned: it falls at once to a quieter block and
/// rises [`FmSquelch::RISE_DB_S`] a second, and audio [`FmSquelch::MARGIN_DB`] over it is
/// someone on the frequency. A frame read holds it a moment more. An FM signal quiets an open
/// receiver's noise, so a carrier with little audio can read as nothing here: the frames
/// decoded say what the level cannot.
///
/// An open squelch's noise is never someone on the frequency (Phase E, 2026-12-13). A carrier
/// quiets it, the floor learns the quiet, and the noise coming back read busy for 7 to 20 s
/// after each of a gateway's bursts, holding Aether's KISS answers. FM noise keeps much of its
/// power above the voice band, where a station's audio has little: on the recordings the
/// open-squelch noise read -13 to -1 dB above [`ReceiverNoise::FROM_HZ`] against the
/// 300-2700 Hz band, the stations' signals -16 to -40. So a block whose share up there is over
/// [`ReceiverNoise::SHARE_DB`] is noise and is never busy. A radio whose audio is cut above
/// the voice band never reads as noise, and is sensed by level alone, as before.
pub struct FmSquelch {
    level_db: f64,
    floor_db: f64,
    heard_s: f64,
    busy_until: f64,
    /// The end of the last block loud enough to be someone on the frequency.
    loud_until: f64,
    /// The last moment anyone else was heard: a loud block, or a frame acquired.
    heard_until: f64,
    /// A packet frame decoded and its audio not yet stopped: what follows the frame (FX.25's
    /// check bytes, the closing flags) is its tail, not someone else.
    packet_tail: bool,
    reason: Option<BusyReason>,
    /// Whether a block is a receiver's noise.
    noise: ReceiverNoise,
}

/// Whether a block of an FM receiver's audio is its noise (an open squelch's), by the share of
/// its power above [`ReceiverNoise::FROM_HZ`] against 300-2700 Hz: on the Phase E recordings
/// open-squelch noise read -13 to -1 dB, the stations' signals -16 to -40. A shut squelch's
/// audio, a sound card's hiss under a closed squelch, and a signal are not. The filters' state
/// runs on from block to block, at [`AUDIO_RATE`].
#[derive(Debug, Clone)]
pub struct ReceiverNoise {
    /// Above [`ReceiverNoise::FROM_HZ`].
    top: [Biquad; 2],
    /// 300-2700 Hz.
    voice: [Biquad; 4],
}

impl ReceiverNoise {
    /// Where a receiver's noise is measured, above every signal Aether FM and packet send.
    pub const FROM_HZ: f64 = 10_000.0;
    /// The share above [`Self::FROM_HZ`] against 300-2700 Hz, in dB, over which a block is
    /// noise.
    pub const SHARE_DB: f64 = -14.0;

    /// The filters, at [`AUDIO_RATE`].
    #[must_use]
    pub fn new() -> Self {
        // a second-order Butterworth section has the quality 1/sqrt(2)
        let q = std::f64::consts::FRAC_1_SQRT_2;
        let rate = AUDIO_RATE as f64;
        Self {
            top: [
                Biquad::new(rate, Self::FROM_HZ, q, true),
                Biquad::new(rate, Self::FROM_HZ, q, true),
            ],
            voice: [
                Biquad::new(rate, 300.0, q, true),
                Biquad::new(rate, 300.0, q, true),
                Biquad::new(rate, 2700.0, q, false),
                Biquad::new(rate, 2700.0, q, false),
            ],
        }
    }

    /// The block's power, and whether it is a receiver's noise.
    pub fn hear(&mut self, audio: &[f32]) -> (f64, bool) {
        let n = audio.len().max(1) as f64;
        let (mut power, mut top, mut voice) = (0.0, 0.0, 0.0);
        for &s in audio {
            let x = f64::from(s);
            power += x * x;
            let t = self.top.iter_mut().fold(x, |y, f| f.filter(y));
            let v = self.voice.iter_mut().fold(x, |y, f| f.filter(y));
            top += t * t;
            voice += v * v;
        }
        let noise = voice > 0.0 && 10.0 * (top / voice).log10() > Self::SHARE_DB;
        (power / n, noise)
    }
}

impl Default for ReceiverNoise {
    fn default() -> Self {
        Self::new()
    }
}

impl FmSquelch {
    const HANG_S: f64 = 0.5;
    /// How fast the floor follows the audio up.
    const RISE_DB_S: f64 = 1.0;
    /// Audio over the floor by this much is someone on the frequency.
    const MARGIN_DB: f64 = 8.0;
    /// The quietest floor counted: a shut squelch's digital silence.
    const LOWEST_DB: f64 = -90.0;

    fn new() -> Self {
        Self {
            level_db: f64::NEG_INFINITY,
            floor_db: f64::INFINITY,
            heard_s: 0.0,
            busy_until: f64::NEG_INFINITY,
            loud_until: f64::NEG_INFINITY,
            heard_until: f64::NEG_INFINITY,
            packet_tail: false,
            reason: None,
            noise: ReceiverNoise::new(),
        }
    }

    /// Hear a block of receive audio that ends at `now`.
    fn hear(&mut self, audio: &[f32], now: f64) {
        let (power, noise) = self.noise.hear(audio);
        self.heard(power, noise, now, audio.len() as f64 / AUDIO_RATE as f64);
    }

    /// One block's power, and whether its spectrum is a receiver's noise.
    fn heard(&mut self, power: f64, noise: bool, now: f64, seconds: f64) {
        self.level_db = 10.0 * power.max(1e-12).log10();
        self.heard_s += seconds;
        let level = self.level_db.max(Self::LOWEST_DB);
        self.floor_db = if level < self.floor_db {
            level
        } else {
            (self.floor_db + Self::RISE_DB_S * seconds).min(level)
        };
        if level > self.floor_db + Self::MARGIN_DB && !noise {
            self.loud_until = now;
            self.heard_until = self.heard_until.max(now);
            let hang = if self.packet_tail {
                Self::PACKET_HANG_S
            } else {
                Self::HANG_S
            };
            self.busy_until = self.busy_until.max(now + hang);
            self.reason = Some(BusyReason::Level {
                level_db: self.level_db,
                floor_db: self.floor_db,
            });
        } else {
            self.packet_tail = false;
        }
    }
}

impl FmSquelch {
    /// The hang after a packet frame the station decoded: its end is known, so the channel is
    /// clear once its audio has stopped (P2, 12-packet-ports.md §6: the half second of
    /// [`Self::HANG_S`] put a TNC's answer past Winlink Express's 2 s FRACK).
    const PACKET_HANG_S: f64 = 0.1;

    /// How long the channel must have been quiet before this station starts an exchange of its
    /// own. The hangs above are short so that an answer and a TNC's next frame go in their
    /// turn; another exchange's turnaround is longer (an AX.25 station answers 0.2-2 s after a
    /// frame, a FRACK retry comes 4-6 s after it on the harness), and a call keyed into it
    /// lands on the next frame: 18 of 19 draws of I6's packet exchange (ADR-0168 §8). Eight
    /// seconds is the author's line for a free channel (00-brief.md, 2026-12-26), the HF
    /// candidate's hold.
    const START_QUIET_S: f64 = 8.0;

    /// A packet frame decoded, ending at `end_s`. Unless an Aether FM frame holds the channel,
    /// the hang after the audio that follows it (FX.25's check bytes, the closing flags) lasts
    /// [`Self::PACKET_HANG_S`]: 0.6 to 0.7 s of it followed each frame on the harness.
    fn packet_ended(&mut self, end_s: f64) {
        // a native frame's hold (mark_frame) is the Aether FM link's, and stays as it is
        let by_level = matches!(self.reason, Some(BusyReason::Level { .. }));
        if by_level {
            // the audio still sounding is the frame's tail; once it stops, the short hang
            self.packet_tail = true;
            self.busy_until = self
                .busy_until
                .min(self.loud_until.max(end_s) + Self::PACKET_HANG_S);
        }
    }
}

impl ChannelSense for FmSquelch {
    fn busy(&self, now: f64) -> bool {
        now < self.busy_until
    }

    fn settled(&self) -> bool {
        self.heard_s >= 1.0
    }

    fn reason(&self) -> Option<BusyReason> {
        self.reason
    }

    fn level_db(&self) -> f64 {
        self.level_db
    }

    fn floor_db(&self) -> Option<f64> {
        self.floor_db.is_finite().then_some(self.floor_db)
    }

    fn quiet_for_start(&self, now: f64) -> bool {
        now >= self.heard_until + Self::START_QUIET_S
    }

    fn mark_frame(&mut self, now: f64, detect_confidence: f64) {
        self.heard_until = self.heard_until.max(now);
        self.busy_until = self.busy_until.max(now + Self::HANG_S);
        self.reason = Some(BusyReason::Frame { detect_confidence });
    }
}

/// A preamble found, its frame still to be received.
#[derive(Debug, Clone, Copy)]
struct Found {
    /// Where its audio began, in the station's audio count.
    start: f64,
    rho2: f64,
}

/// What the sender keeps of its level (ADR-0117 §2, §8).
struct Sending {
    /// Stage 2's loop: the level now, where Stage 1 put it, the ceiling.
    level: LevelLoop,
    /// The middle step of the last ladder sent, dB, until a report answers it.
    ladder_mid: Option<f64>,
    /// When a ladder was last sent with no report since: the next one goes louder.
    unanswered_since: Option<f64>,
    /// Calibrated by a report since the air started.
    calibrated: bool,
    /// The last calibration came from a beacon, not a session (ADR-0149): a session's report
    /// replaces it, and a beacon's never replaces a session's.
    by_beacon: bool,
    /// The level the other station asked for above the ceiling, dB of the drive: Stage 1's
    /// report past it, or a step over it for each Stage 2 answer asking louder at it. `None`
    /// once an answer is content.
    asks: Option<f64>,
    /// The probed data frames of the last transmission that carried any: the frames the next
    /// Δ heard was measured over (ADR-0151 §2.6).
    probed_frames: usize,
}

/// A station whose beacon ladder this station judged (ADR-0149).
struct HeardBeacon {
    code: u16,
    best_db: f64,
    sndr_db: f64,
    at_s: f64,
}

/// What the receiver keeps for the other station's level.
#[derive(Default)]
struct Hearing {
    /// Stage 1's judgement of the last ladder heard, for the next control frames.
    report: Option<LevelReport>,
    /// How many transmissions have carried `report` so far.
    report_sent: u8,
    /// Stage 2: the SNR of data frames heard high and low since the last control frame sent.
    high: Vec<f64>,
    low: Vec<f64>,
}

/// One piece of a captured block: muted (this station's transmission) or heard from a sample on.
#[derive(Debug, Clone, Copy)]
enum Piece {
    Muted(usize),
    Heard(usize),
}

/// Aether FM's physical layer.
pub struct FmAir {
    sc: ScFde,
    codes: Rc<Codes>,
    decoder: Rc<RefCell<FmDecoder>>,
    callsign: String,
    squelch: FmSquelch,
    /// The training signal the ladder is made of, at unit RMS.
    training: Vec<f64>,
    /// Captured audio kept, and where it starts in the station's audio count.
    buffer: Vec<f64>,
    buffer_start: usize,
    /// Audio samples heard since the station started, lost ones included.
    seen: usize,
    /// Detection is final up to here.
    scanned_to: usize,
    /// Preambles found whose frames are still to be received, and frames already received.
    found: Vec<Found>,
    received: VecDeque<f64>,
    /// The block taken last, and its pieces still to be heard.
    block: Vec<f64>,
    pieces: VecDeque<Piece>,
    sending: Sending,
    hearing: Hearing,
    /// The last ladder judged: where its frame began (seconds), the offset and SNDR found.
    last_ladder: Option<(f64, f64, f64)>,
    /// Stations heard in beacons, newest last (ADR-0149).
    heard_beacons: Vec<HeardBeacon>,
    /// The station's clock at the block taken last, seconds.
    now: f64,
    /// Legacy packet heard on the same audio (ADR-0125 stage P-a), and its frames not yet
    /// taken.
    packet: aether_packet::afsk::Receiver,
    packets: Vec<HeardPacket>,
    /// How packet frames go out.
    packet_format: PacketFormat,
    /// What the level calibration did since the station last asked, for the recording.
    notes: Vec<String>,
}

impl FmAir {
    /// The air for a station of `callsign`, which every control frame carries (ADR-0123).
    ///
    /// # Panics
    /// If the shipped numerology cannot be built.
    #[must_use]
    pub fn new(callsign: &str) -> Self {
        let codes = Rc::new(Codes::new());
        let callsign: String = callsign
            .chars()
            .filter(char::is_ascii)
            .take(MAX_CALLSIGN)
            .collect();
        Self {
            sc: ScFde::new(VOICE_FRAMES).expect("the shipped numerology"),
            decoder: Rc::new(RefCell::new(FmDecoder {
                codes: Rc::clone(&codes),
            })),
            codes,
            callsign,
            squelch: FmSquelch::new(),
            training: ladder::training(ladder::SEED, ladder::ladder_samples()),
            buffer: Vec::new(),
            buffer_start: 0,
            seen: 0,
            scanned_to: 0,
            found: Vec::new(),
            received: VecDeque::new(),
            block: Vec::new(),
            pieces: VecDeque::new(),
            sending: Sending {
                level: LevelLoop::new(INITIAL_DB, INITIAL_DB, CEILING_DB),
                ladder_mid: None,
                unanswered_since: None,
                asks: None,
                calibrated: false,
                by_beacon: false,
                probed_frames: 0,
            },
            hearing: Hearing::default(),
            last_ladder: None,
            heard_beacons: Vec::new(),
            now: 0.0,
            packet: aether_packet::afsk::Receiver::new(AUDIO_RATE as u32)
                .expect("the air's rate is a multiple of the packet receiver's"),
            packets: Vec::new(),
            packet_format: PacketFormat::Fx25,
            notes: Vec::new(),
        }
    }

    /// The level data frames go at now, dB of the drive (before the probe).
    #[must_use]
    pub fn level_db(&self) -> f64 {
        self.sending.level.level
    }

    /// The drive moved by `change_db`: keep the level sent at, under the new ceiling.
    fn rebase(&mut self, change_db: f64) {
        let l = &mut self.sending.level;
        *l = LevelLoop::new(l.level - change_db, l.calibrated - change_db, CEILING_DB);
        if let Some(mid) = self.sending.ladder_mid.as_mut() {
            *mid -= change_db;
        }
        self.sending.asks = self
            .sending
            .asks
            .map(|a| a - change_db)
            .filter(|a| *a > CEILING_DB - PROBE_DB + ASKS_MARGIN_DB);
    }

    /// Whether a ladder's report has set the level.
    #[must_use]
    pub const fn calibrated(&self) -> bool {
        self.sending.calibrated
    }

    fn frame_len(&self) -> usize {
        frame_samples(&self.sc)
    }

    /// One frame's audio at unit RMS.
    fn frame_audio(&self, frame: &TxFrame) -> Result<Vec<f64>, String> {
        let (rung, word, payload) = match frame.container {
            Container::Data => {
                if frame.mode >= LADDER.len() {
                    return Err(format!("no FM rung {}", frame.mode));
                }
                (
                    frame.mode,
                    FrameWord {
                        rung: Some(frame.mode),
                        copy: frame.rv & 3,
                        following: frame.follows.min(3),
                        relay: frame.relay,
                    },
                    frame.payload.clone(),
                )
            }
            Container::Control => {
                let engine = frame.payload.clone();
                if engine.len() != ENGINE_BYTES && engine.len() != ENGINE_BYTES + ENGINE_WIDE_BYTES
                {
                    return Err(format!("a control frame of {} bytes", engine.len()));
                }
                (
                    0,
                    FrameWord {
                        rung: None,
                        copy: 0,
                        following: 0,
                        relay: frame.relay,
                    },
                    engine,
                )
            }
        };
        let code = &self.codes.rungs[rung];
        let payload = if frame.container == Container::Control {
            let engine = payload;
            let delta = level::measure_delta(&self.hearing.high, &self.hearing.low);
            // a relay names the digipeater and says nothing of the levels: what the digipeater
            // hears of a station is no report the other station may act on (ADR-0152 §2.6)
            ControlFrame {
                engine,
                callsign: self.callsign.clone(),
                report: self.hearing.report.filter(|_| !frame.relay),
                delta_db: delta.filter(|_| !frame.relay),
            }
            .encode()
            .map_err(|e| format!("{e:?}"))?
        } else {
            let mut payload = payload;
            payload.resize(code.payload_bytes(), 0);
            payload
        };
        let symbols = code
            .encode_copy(&payload, 0, word.copy)
            .map_err(|e| e.to_string())?;
        let data = VOICE_FRAMES.data();
        let blocks: Vec<Vec<Complex64>> = symbols.chunks(data).map(<[_]>::to_vec).collect();
        Ok(self.sc.audio(&blocks, Some(word.value())))
    }

    /// Append heard audio and run the receiver over what is new.
    fn hear(&mut self, samples: &[f64], heard: &mut Heard) {
        self.hear_packet(samples);
        self.buffer.extend_from_slice(samples);
        self.seen += samples.len();
        let keep = (KEEP_S * AUDIO_RATE as f64) as usize;
        if self.buffer.len() > keep + AUDIO_RATE {
            let drop = self.buffer.len() - keep;
            self.buffer.drain(..drop);
            self.buffer_start += drop;
        }
        let end = self.buffer_start + self.buffer.len();
        if end >= self.scanned_to + (SCAN_EVERY_S * AUDIO_RATE as f64) as usize {
            self.scan(heard);
        }
        self.receive_found(heard);
    }

    /// Run the packet receiver over the same audio; its clock is the station's, since both
    /// count every sample from the start, lost ones as silence.
    fn hear_packet(&mut self, samples: &[f64]) {
        for h in self.packet.push(samples) {
            let end_s = h.end as f64 / AUDIO_RATE as f64;
            self.squelch.packet_ended(end_s);
            self.packets.push(HeardPacket {
                frame: h.frame,
                end_s,
            });
        }
    }

    /// Find preambles in the audio heard since the last scan.
    fn scan(&mut self, heard: &mut Heard) {
        let p = VOICE_FRAMES;
        let sps = self.sc.audio_sps();
        let taps = 2 * aether_phy_fm::scfde::SPAN * sps;
        // a peak is final once the hold past it is in; one at the window's left edge was judged
        // in the window before
        let final_lag = (p.guard + 2 * p.sync + HOLD_SYMBOLS) * sps + taps + sps;
        let edge = HOLD_SYMBOLS * sps + taps;
        let end = self.buffer_start + self.buffer.len();
        let from = self
            .scanned_to
            .saturating_sub(final_lag + edge + sps)
            .max(self.buffer_start);
        if end <= from + final_lag + edge {
            return;
        }
        let window = &self.buffer[from - self.buffer_start..];
        let length = self.frame_len() as f64;
        for d in detect::detect(&self.sc, window, detect::THRESHOLD) {
            if d.start < edge as f64 {
                continue;
            }
            let start = from as f64 + d.start;
            if start + final_lag as f64 > end as f64 {
                continue;
            }
            let known = self
                .found
                .iter()
                .map(|f| f.start)
                .chain(self.received.iter().copied())
                .any(|s| (s - start).abs() < length / 2.0);
            if known {
                continue;
            }
            self.found.push(Found {
                start,
                rho2: d.rho2,
            });
            let rate = AUDIO_RATE as f64;
            heard.arrivals.push(Arrival {
                start_s: start / rate,
                end_s: (start + length) / rate,
                length_s: length / rate,
                floor: false,
                detect_confidence: d.rho2 / detect::THRESHOLD,
            });
        }
        self.scanned_to = end.saturating_sub(final_lag);
    }

    /// Receive every frame found that is wholly heard.
    fn receive_found(&mut self, heard: &mut Heard) {
        let end = (self.buffer_start + self.buffer.len()) as f64;
        let length = self.frame_len() as f64;
        let rate = AUDIO_RATE as f64;
        let search = SEARCH_S * rate;
        let mut waiting = Vec::new();
        for f in std::mem::take(&mut self.found) {
            if f.start + length + 0.01 * rate > end {
                waiting.push(f);
                continue;
            }
            let lo = (f.start - search - 2.0 * self.sc.audio_sps() as f64)
                .max(self.buffer_start as f64)
                .floor() as usize;
            let slice = &self.buffer[lo - self.buffer_start..];
            let received = self.sc.receive(slice, f.start - lo as f64, FRAME_BLOCKS);
            match received {
                Some(r) => {
                    let at = lo as f64 + r.start;
                    self.received.push_back(at);
                    if let Some(frame) = self.read_out(&r, at, f.rho2) {
                        heard.frames.push(frame);
                    }
                }
                // its tail may still be coming
                None if f.start + length + search > end => waiting.push(f),
                None => {}
            }
        }
        self.found = waiting;
        while self.received.len() > 32 {
            self.received.pop_front();
        }
    }

    /// A frame received, read out for the station: its word, its payload when it decodes, and
    /// what it says of the levels.
    fn read_out(&mut self, r: &Received, at: f64, rho2: f64) -> Option<HeardFrame> {
        let word = FrameWord::of(r.word?)?;
        let control = word.rung.is_none();
        let rung = word.rung.unwrap_or(0);
        let data = VOICE_FRAMES.data();
        let symbols: Vec<Complex64> = r.symbols.concat();
        let noise: Vec<f64> = r
            .noise_var
            .iter()
            .flat_map(|&v| std::iter::repeat_n(v, data))
            .take(symbols.len())
            .collect();
        let soft = FmSoft {
            control,
            rung,
            copy: if control { 0 } else { word.copy },
            symbols,
            noise,
        };
        let code = &self.codes.rungs[rung];
        let decoded = code
            .soft(&soft.symbols, &soft.noise, 0, soft.copy, None)
            .ok()
            .and_then(|full| code.decode_soft(&full).ok().flatten());
        let sndr = if control {
            None
        } else {
            decoded
                .as_ref()
                .and_then(|p| decoded_sndr(code, p, soft.copy, &soft.symbols))
        };
        // a relay's ladder and levels are the digipeater's, not the station's it repeats: nothing
        // of them is reported to that station (ADR-0152 §2.6)
        let ladder = if word.relay {
            None
        } else {
            self.find_ladder(at)
        };
        let payload = if control {
            let frame = decoded.and_then(|p| ControlFrame::decode(&p).ok());
            if let Some(frame) = &frame {
                self.heard_control(frame);
            }
            frame.map(|c| c.engine)
        } else {
            // Stage 2: the probe's two levels, by the parity of the frame's sequence number
            // (ADR-0151 §2.6; the frames to follow, counted to three, put 20 of a room of 22
            // high in F3). Each
            // decoded frame is re-encoded and its SNDR read against what was sent (ADR-0117
            // §2.3), so a limiter's distortion counts; the receiver's SNR reads the noise
            // alone and kept rising past the level that carries the most data.
            if ladder.is_none()
                && !word.relay
                && let Some(sndr) = sndr
            {
                if decoded.as_deref().is_some_and(probed_high) {
                    self.hearing.high.push(sndr);
                } else {
                    self.hearing.low.push(sndr);
                }
            }
            decoded
        };
        let rate = AUDIO_RATE as f64;
        Some(HeardFrame {
            control,
            floor: false,
            rung: (!control).then_some(rung),
            start_s: at / rate,
            length_s: self.frame_len() as f64 / rate,
            rv: soft.copy,
            snr_3k_db: r.snr_db,
            cfo_hz: 0.0,
            mode_confidence: 1.0 + r.word_margin.max(0.0),
            detect_confidence: rho2 / detect::THRESHOLD,
            follows: (!control).then_some(word.following),
            relay: word.relay,
            echo: None,
            data_noise: None,
            symbols: soft.symbols.iter().map(|c| (c.re, c.im)).collect(),
            payload,
            soft: Box::new(soft),
        })
    }

    /// Stage 1 at the receiver: a level ladder ahead of the frame at `at` (a call try, an
    /// acceptance) is measured and judged, and the judgement waits for this station's next
    /// control frame. Returns the judgement when there was a ladder.
    fn find_ladder(&mut self, at: f64) -> Option<level::Judgement> {
        let n = ladder::ladder_samples();
        let step = ladder::step_samples();
        let top = (STEPS - 1) * step;
        let expected = at.round() as i64 - n as i64;
        let lo = expected - LADDER_SEARCH as i64 + top as i64;
        if lo < self.buffer_start as i64 {
            return None;
        }
        let lo = lo as usize - self.buffer_start;
        let template = &self.training[top..top + LADDER_TEMPLATE];
        let (found, rho) = ladder::locate(&self.buffer, template, lo, lo + 2 * LADDER_SEARCH + 1)?;
        if rho < LADDER_FOUND || found < top {
            return None;
        }
        let start = found - top;
        let readings = ladder::measure(
            &self.buffer,
            start,
            &self.training,
            &ladder::steps(),
            ladder::BAND,
        );
        let mid = (STEPS - 1) as f64 / 2.0;
        let levels: Vec<f64> = (0..STEPS).map(|k| (k as f64 - mid) * STEP_DB).collect();
        let sndr: Vec<f64> = readings.iter().map(|r| r.sndr_db).collect();
        let heard: Vec<f64> = readings.iter().map(|r| r.level_db).collect();
        let clipped: Vec<f64> = readings
            .iter()
            .map(|r| if r.clipped { 1.0 } else { 0.0 })
            .collect();
        let judgement = level::judge_ladder(&levels, &sndr, Some(&heard), Some(&clipped));
        if refused(&judgement) {
            self.notes.push(format!(
                "ladder refused sndr {:.2} steps {}",
                judgement.sndr_db,
                list(&sndr)
            ));
            return None;
        }
        self.last_ladder = Some((at / AUDIO_RATE as f64, judgement.level, judgement.sndr_db));
        self.notes.push(format!(
            "ladder heard offset {:.2} sndr {:.2} steps {} heard {} clipped {}",
            judgement.level,
            judgement.sndr_db,
            list(&sndr),
            list(&heard),
            list(&clipped),
        ));
        self.hearing = Hearing {
            report: Some(LevelReport {
                offset_db: judgement.level,
                sndr_db: judgement.sndr_db,
            }),
            ..Hearing::default()
        };
        Some(judgement)
    }

    /// What a control frame heard says of this station's level.
    fn heard_control(&mut self, frame: &ControlFrame) {
        if let (Some(report), Some(mid)) = (frame.report, self.sending.ladder_mid) {
            let wanted = mid + report.offset_db;
            let level = wanted.min(CEILING_DB - PROBE_DB);
            self.sending.asks = (wanted > level + ASKS_MARGIN_DB).then_some(wanted);
            self.sending.level = LevelLoop::new(level, level, CEILING_DB);
            self.sending.ladder_mid = None;
            self.sending.unanswered_since = None;
            self.sending.calibrated = true;
            self.sending.by_beacon = false;
            self.notes.push(format!(
                "report heard offset {:.2} sndr {:.2} mid {mid:.2} level {level:.2}",
                report.offset_db, report.sndr_db
            ));
        }
        if let Some(delta) = frame.delta_db
            && self.sending.calibrated
        {
            let at_ceiling = self.sending.level.level >= CEILING_DB - PROBE_DB - 0.01;
            let frames = self.sending.probed_frames;
            self.sending.level.update_over(Some(delta), false, frames);
            if delta <= self.sending.level.deadband {
                self.sending.asks = None;
            } else if at_ceiling {
                // louder asked at the ceiling: a ladder step over it, or one more
                let top = CEILING_DB - PROBE_DB;
                self.sending.asks = Some(self.sending.asks.unwrap_or(top).max(top + STEP_DB));
            }
            self.notes.push(format!(
                "delta heard {delta:.2} level {:.2}",
                self.sending.level.level
            ));
        }
    }

    /// The middle step of the ladder ahead of a beacon: the level now, the ladder kept under the
    /// ceiling (ADR-0149).
    fn beacon_centre(&self) -> f64 {
        level::ladder_levels(self.sending.level.level, CEILING_DB, STEP_DB)[STEPS / 2]
    }

    /// The ladder ahead of a beacon (ADR-0149): centred on the level now, never louder for a
    /// ladder unanswered, since nobody answers a beacon.
    fn beacon_lead(&self) -> Vec<f64> {
        let levels = level::ladder_levels(self.sending.level.level, CEILING_DB, STEP_DB);
        let mid = levels[STEPS / 2];
        let offsets: Vec<f64> = levels.iter().map(|l| l - mid).collect();
        ladder::ladder_audio(&offsets, rms_of(mid))
    }

    /// The ladder ahead of a call try or an acceptance, and the level its frames go at.
    fn lead(&mut self) -> (Vec<f64>, f64) {
        let louder = self
            .sending
            .unanswered_since
            .is_some_and(|t| self.now - t < RETRY_MEMORY_S);
        let mut centre = self.sending.level.level;
        if louder {
            centre += RETRY_UP_DB;
        }
        let levels = level::ladder_levels(centre, CEILING_DB, STEP_DB);
        let mid = levels[STEPS / 2];
        let offsets: Vec<f64> = levels.iter().map(|l| l - mid).collect();
        self.sending.ladder_mid = Some(mid);
        if self.sending.unanswered_since.is_none() || !louder {
            self.sending.unanswered_since = Some(self.now);
        }
        self.notes.push(format!(
            "ladder sent mid {mid:.2} centre {centre:.2}{}",
            if louder { " louder" } else { "" }
        ));
        let audio = ladder::ladder_audio(&offsets, rms_of(mid));
        (audio, centre.min(CEILING_DB - PROBE_DB))
    }
}

impl Air for FmAir {
    fn name(&self) -> &'static str {
        "fm"
    }
    fn identifies_every_transmission(&self) -> bool {
        true
    }

    fn info(&self) -> AirInfo {
        AirInfo {
            audio_rate: AUDIO_RATE,
            bandwidth_hz: WIDTH_HZ,
            data_frame_s: self.frame_len() as f64 / AUDIO_RATE as f64,
            rungs: LADDER.len(),
        }
    }

    fn timing(&self) -> PhyTiming {
        phy_timing()
    }

    fn ladder(&self) -> Vec<RungInfo> {
        let s = self.frame_len() as f64 / AUDIO_RATE as f64;
        LADDER
            .iter()
            .zip(&self.codes.rungs)
            .map(|(rung, code)| RungInfo {
                name: rung.name(),
                payload_bytes: code.payload_bytes(),
                duration_s: s,
                width_hz: WIDTH_HZ as f64,
            })
            .collect()
    }

    fn take_block(&mut self, audio: &[f32], how: Listening, now: f64) -> Option<f64> {
        self.now = now;
        self.pieces.clear();
        let ended = match how {
            Listening::Transmitting {
                past,
                playback_empty,
            } => {
                let after = past.min(audio.len());
                if after == 0 || !playback_empty {
                    self.pieces.push_back(Piece::Muted(audio.len()));
                    None
                } else {
                    let during = audio.len() - after;
                    self.pieces.push_back(Piece::Muted(during));
                    self.pieces.push_back(Piece::Heard(during));
                    Some(now - after as f64 / AUDIO_RATE as f64)
                }
            }
            Listening::Hearing { sense } => {
                if sense {
                    self.squelch.hear(audio, now);
                }
                self.pieces.push_back(Piece::Heard(0));
                None
            }
        };
        self.block = audio.iter().map(|&s| f64::from(s)).collect();
        ended
    }

    fn listen_next(&mut self) -> Heard {
        let mut heard = Heard {
            frames: Vec::new(),
            arrivals: Vec::new(),
        };
        match self.pieces.pop_front() {
            Some(Piece::Muted(n)) => self.hear(&vec![0.0; n], &mut heard),
            Some(Piece::Heard(from)) => {
                let rest = self.block.get(from..).unwrap_or_default().to_vec();
                self.hear(&rest, &mut heard);
            }
            None => {}
        }
        heard
    }

    fn block_power(&self) -> Option<f64> {
        (!self.block.is_empty())
            .then(|| self.block.iter().map(|s| s * s).sum::<f64>() / self.block.len() as f64)
    }

    fn rung_of(&self, frame: &HeardFrame) -> Option<usize> {
        frame.rung
    }

    fn decoder(&self) -> Rc<RefCell<dyn FrameDecoder>> {
        Rc::clone(&self.decoder) as Rc<RefCell<dyn FrameDecoder>>
    }

    /// The level ladder first when the engine asks for a lead; then each frame at its level:
    /// a control frame, and a data frame cut at no level of its own (a call's), at the level
    /// now, and data at the level its block was cut at, ±[`PROBE_DB`] by the parity of the
    /// frames to follow it.
    fn render(&mut self, frames: &[TxFrame], lead_s: f64) -> Result<Option<Rendered>, String> {
        if frames.is_empty() {
            return Ok(None);
        }
        let mut audio: Vec<f64> = Vec::new();
        let mut level_now = self.sending.level.level;
        let beacon = is_beacon(frames);
        if beacon {
            audio.extend(self.beacon_lead());
        } else if lead_s > 0.0 {
            // a ladder starts a new exchange: a report already sent is the old exchange's
            if self.hearing.report_sent > 0 {
                self.hearing.report = None;
                self.hearing.report_sent = 0;
            }
            let (ladder, level) = self.lead();
            audio.extend(ladder);
            level_now = level;
        }
        let mut first = 0;
        let mut levels = Vec::with_capacity(frames.len());
        let probed = frames
            .iter()
            .filter(|f| f.container == Container::Data)
            .count();
        if probed > 0 && lead_s == 0.0 && !beacon {
            self.sending.probed_frames = probed;
        }
        for frame in frames {
            let mut level = if frame.level_qdb == 0 {
                level_now
            } else {
                f64::from(frame.level_qdb) / 4.0
            };
            if frame.container == Container::Data && lead_s == 0.0 && !beacon {
                level += if probed_high(&frame.payload) {
                    PROBE_DB
                } else {
                    -PROBE_DB
                };
            }
            levels.push(level.min(CEILING_DB));
            let gain = rms_of(level.min(CEILING_DB));
            audio.extend(self.frame_audio(frame)?.iter().map(|s| s * gain));
            if first == 0 {
                first = audio.len();
            }
        }
        let mut note = format!(
            "sent{} levels {}",
            if beacon { " beacon" } else { "" },
            list(&levels)
        );
        // what was owed the other station went in this transmission's control frames
        if frames.iter().any(|f| f.container == Container::Control) {
            if let Some(report) = self.hearing.report {
                let _ = write!(
                    note,
                    " told offset {:.2} sndr {:.2}",
                    report.offset_db, report.sndr_db
                );
                if self.hearing.report_sent > 0 {
                    let _ = write!(note, " again {}", self.hearing.report_sent + 1);
                }
            }
            if let Some(delta) = level::measure_delta(&self.hearing.high, &self.hearing.low) {
                let _ = write!(
                    note,
                    " told delta {delta:.2} from {} high {} low",
                    self.hearing.high.len(),
                    self.hearing.low.len()
                );
            }
            let (report, sent) = (self.hearing.report, self.hearing.report_sent + 1);
            self.hearing = Hearing::default();
            if sent < REPORT_SENDS {
                self.hearing.report = report;
                self.hearing.report_sent = sent;
            }
        }
        self.notes.push(note);
        Ok(Some(Rendered {
            audio: audio.iter().map(|&s| s as f32).collect(),
            first_frame: first,
        }))
    }

    /// A relay at this station's own level: its own ladder in the lead a call's try or an
    /// acceptance had, so the far receivers open as they did for the original; no probe levels,
    /// which are the sender's.
    fn render_relay(
        &mut self,
        relay: &aether_link::digipeater::Relay,
    ) -> Result<Option<Rendered>, String> {
        if relay.frames.is_empty() {
            return Ok(None);
        }
        let rate = AUDIO_RATE as f64;
        let level = self.sending.level.level.min(CEILING_DB - PROBE_DB);
        let gain = rms_of(level);
        let lead = (relay.lead_s * rate).round() as usize;
        let mut audio: Vec<f64> = Vec::new();
        if lead > 0 {
            let levels = level::ladder_levels(level, CEILING_DB, STEP_DB);
            let mid = levels[STEPS / 2];
            let offsets: Vec<f64> = levels.iter().map(|l| l - mid).collect();
            audio = ladder::ladder_audio(&offsets, rms_of(mid));
            audio.resize(lead, 0.0);
        }
        let mut first = 0;
        for (frame, offset) in relay.frames.iter().zip(&relay.offsets) {
            let at = lead + (offset * rate).round() as usize;
            if audio.len() < at {
                audio.resize(at, 0.0);
            }
            audio.extend(self.frame_audio(frame)?.iter().map(|s| s * gain));
            if first == 0 {
                first = audio.len();
            }
        }
        let whole = (relay.duration_s * rate).round() as usize;
        if audio.len() < whole {
            audio.resize(whole, 0.0);
        }
        self.notes.push(format!(
            "relayed {} frames at {level:.2}",
            relay.frames.len()
        ));
        Ok(Some(Rendered {
            audio: audio.iter().map(|&s| s as f32).collect(),
            first_frame: first,
        }))
    }

    fn take_level_notes(&mut self) -> Vec<String> {
        std::mem::take(&mut self.notes)
    }

    fn take_packets(&mut self) -> Vec<HeardPacket> {
        std::mem::take(&mut self.packets)
    }

    fn set_packet_format(&mut self, format: PacketFormat) {
        self.packet_format = format;
    }

    fn packet_format(&self) -> Option<PacketFormat> {
        Some(self.packet_format)
    }

    /// 1200 Bd AFSK at the level this station sends its own data at: the calibrated level is
    /// the best guess there is of the drive the radio takes cleanly, and a packet TNC on the
    /// other end reads any deviation its limiter passes. [`PACKET_PREAMBLE_FLAGS`] of flags
    /// first, for the far squelch and its receiver's clock.
    fn packet_audio(&self, frames: &[Vec<u8>], flags_s: f64) -> Option<Vec<f32>> {
        let preamble = preamble_flags(flags_s);
        // a sine's peak is its RMS times the square root of two
        let amplitude = std::f64::consts::SQRT_2 * rms_of(self.sending.level.level.min(CEILING_DB));
        let rate = AUDIO_RATE as u32;
        let hdlc = || {
            aether_packet::afsk::modulate(frames, rate, preamble, PACKET_POSTAMBLE_FLAGS, amplitude)
        };
        let audio = match self.packet_format {
            PacketFormat::Hdlc => hdlc(),
            PacketFormat::Fx25 => aether_packet::afsk::modulate_fx25(
                frames,
                rate,
                preamble,
                PACKET_POSTAMBLE_FLAGS,
                FX25_CHECK_BYTES,
                amplitude,
            )
            .expect("16 check bytes is an FX.25 offer"),
            // IL2P carries at most 1023 bytes a frame: a longer one goes as plain HDLC
            PacketFormat::Il2p => {
                aether_packet::afsk::modulate_il2p(frames, rate, preamble * 8, false, amplitude)
                    .unwrap_or_else(|_| hdlc())
            }
        };
        Some(audio.iter().map(|&s| s as f32).collect())
    }

    fn sense(&self) -> &dyn ChannelSense {
        &self.squelch
    }

    fn sense_mut(&mut self) -> &mut dyn ChannelSense {
        &mut self.squelch
    }

    fn restart_front_end(&mut self) {}

    fn lose_captured(&mut self, samples: usize) {
        self.hear_packet(&vec![0.0; samples]);
        self.seen += samples;
        self.buffer.clear();
        self.buffer_start = self.seen;
        self.scanned_to = self.seen;
        self.found.clear();
    }

    fn link_protocol(&self) -> Option<u8> {
        Some(PROTOCOL)
    }

    /// 2 000 Bd is code 0 of the symbol rate (ADR-0119 §2.3).
    fn capabilities(&self, offered: u8) -> u8 {
        offered & !CAP_BANDWIDTH_MASK
    }

    fn drive(&self) -> Option<super::DriveReading> {
        Some(super::DriveReading {
            running_db: self.sending.level.level,
            calibrated: self.sending.calibrated,
            asks_db: self.sending.asks,
        })
    }

    fn drive_moved(&mut self, change_db: f64) {
        self.rebase(change_db);
    }

    fn data_level_qdb(&self) -> Option<i16> {
        let q = (self.sending.level.level * 4.0).round() as i16;
        Some(if q == 0 { -1 } else { q })
    }

    fn beacon_levels(&self) -> Option<BeaconLevels> {
        let heard = self
            .heard_beacons
            .iter()
            .rev()
            .filter(|h| self.now - h.at_s < BEACON_MEMORY_S)
            .take(BEACON_HEARD_MOST)
            .map(|h| HeardLevel {
                code: h.code,
                best_db: h.best_db,
                sndr_db: h.sndr_db,
            })
            .collect();
        Some(BeaconLevels {
            centre_db: self.beacon_centre(),
            heard,
        })
    }

    /// The beacon's own ladder, judged as its frame was read, is kept as the level its sender
    /// is heard best at; a beacon naming this station sets this station's level unless a
    /// session has set it.
    fn heard_beacon(&mut self, callsign: &str, start_s: f64, levels: Option<&BeaconLevels>) {
        let Some(levels) = levels else {
            return;
        };
        if let Some((at_s, offset_db, sndr_db)) = self.last_ladder
            && (at_s - start_s).abs() < BEACON_LADDER_SLACK_S
            && let Ok(code) = beacon_code(callsign)
        {
            self.heard_beacons.retain(|h| h.code != code);
            self.heard_beacons.push(HeardBeacon {
                code,
                best_db: levels.centre_db + offset_db,
                sndr_db,
                at_s: start_s,
            });
            if self.heard_beacons.len() > 32 {
                self.heard_beacons.remove(0);
            }
            // the judgement was the beacon's: no control frame owes it to anyone
            self.hearing.report = None;
            self.last_ladder = None;
        }
        let Ok(own) = beacon_code(&self.callsign) else {
            return;
        };
        if let Some(mine) = levels.heard.iter().find(|h| h.code == own)
            && (!self.sending.calibrated || self.sending.by_beacon)
        {
            let level = mine.best_db.min(CEILING_DB - PROBE_DB);
            self.sending.level = LevelLoop::new(level, level, CEILING_DB);
            self.sending.calibrated = true;
            self.sending.by_beacon = true;
        }
    }
}

/// Whether a transmission is a beacon: one data frame of kind `BEACON` (ADR-0149).
/// Numbers for a `level` note: two decimals, comma-separated, no spaces.
/// A decoded frame's SNDR in dB: its payload re-encoded as `copy` was sent, the received
/// symbols fitted to it by one complex gain, and the rest counted as noise and distortion.
/// `None` when the payload cannot be encoded again or nothing was received.
fn decoded_sndr(
    code: &aether_phy_fm::coding::Codeword,
    payload: &[u8],
    copy: u8,
    received: &[Complex64],
) -> Option<f64> {
    let mut payload = payload.to_vec();
    payload.resize(code.payload_bytes(), 0);
    let sent = code.encode_copy(&payload, 0, copy).ok()?;
    let n = sent.len().min(received.len());
    let (sent, received) = (&sent[..n], &received[..n]);
    let power: f64 = sent.iter().map(Complex64::norm_sqr).sum();
    if n == 0 || power <= 0.0 {
        return None;
    }
    let gain = sent
        .iter()
        .zip(received)
        .map(|(x, y)| y * x.conj())
        .sum::<Complex64>()
        / power;
    let error: f64 = sent
        .iter()
        .zip(received)
        .map(|(x, y)| (y - gain * x).norm_sqr())
        .sum();
    let signal = gain.norm_sqr() * power;
    (error > 0.0 && signal > 0.0).then(|| 10.0 * (signal / error).log10())
}

/// Whether a ladder's judgement is noise rather than a ladder ([`LADDER_MIN_SNDR_DB`]).
fn refused(judgement: &level::Judgement) -> bool {
    judgement.sndr_db.is_nan() || judgement.sndr_db < LADDER_MIN_SNDR_DB
}

fn list(values: &[f64]) -> String {
    values
        .iter()
        .map(|v| format!("{v:.2}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn is_beacon(frames: &[TxFrame]) -> bool {
    matches!(frames, [f] if f.container == Container::Data
        && decode_data(&f.payload).is_ok_and(|(h, _)| h.kind == DataKind::Beacon))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timing_is_the_models() {
        let t = phy_timing();
        // fm/air.py: 0.668 s a frame, the ladder 2.75 s, 27 bytes at the lowest rung
        assert!((t.data_frame_s - 0.668).abs() < 0.001, "{}", t.data_frame_s);
        assert!((t.call_lead_s - 2.75).abs() < 1e-12);
        assert_eq!(
            t.data_capacity,
            vec![27, 117, 157, 237, 357, 397, 537, 597, 717, 797]
        );
    }

    /// Stage 2's reading counts distortion: a frame whose symbols are squashed toward the
    /// circle (as a limiter does) reads lower, though its noise is the same.
    #[test]
    fn a_decoded_frames_sndr_counts_its_distortion() {
        let codes = &FmAir::new("W4ODA").codes;
        let code = &codes.rungs[4];
        let payload: Vec<u8> = (0..code.payload_bytes())
            .map(|k| (k * 37 % 251) as u8)
            .collect();
        let sent = code.encode_copy(&payload, 0, 1).expect("encodes");
        let power = sent.iter().map(Complex64::norm_sqr).sum::<f64>() / sent.len() as f64;
        // a fixed, deterministic error 20 dB under the signal
        let noise: Vec<Complex64> = (0..sent.len())
            .map(|k| Complex64::from_polar((power * 0.01).sqrt(), k as f64 * 2.399))
            .collect();
        let clean: Vec<Complex64> = sent
            .iter()
            .zip(&noise)
            .map(|(x, n)| 0.5 * x + 0.5 * n)
            .collect();
        let read = decoded_sndr(code, &payload, 1, &clean).expect("reads");
        assert!((read - 20.0).abs() < 0.5, "{read}");
        let squashed: Vec<Complex64> = clean
            .iter()
            .map(|y| {
                Complex64::from_polar(y.norm().sqrt() * power.powf(0.25) * 0.5f64.sqrt(), y.arg())
            })
            .collect();
        let read_squashed = decoded_sndr(code, &payload, 1, &squashed).expect("reads");
        assert!(read_squashed < read - 3.0, "{read_squashed} against {read}");
        // the wrong copy reads as noise
        let wrong = decoded_sndr(code, &payload, 0, &clean).expect("reads");
        assert!(wrong < 3.0, "{wrong}");
    }

    /// A control frame and a data frame rendered, heard through a quiet channel, and decoded.
    #[test]
    fn frames_rendered_are_heard_and_decode() {
        let mut tx = FmAir::new("W4ODA");
        let mut rx = FmAir::new("KK4XYZ");
        let control = TxFrame {
            container: Container::Control,
            payload: vec![1, 2, 3, 4, 5, 6, 7],
            mode: 0,
            rv: 0,
            floor: false,
            follows: 1,
            level_qdb: 0,
            relay: false,
        };
        let data = TxFrame {
            container: Container::Data,
            payload: (0..117).map(|i| (i * 7 % 251) as u8).collect(),
            mode: 1,
            rv: 0,
            floor: false,
            follows: 0,
            level_qdb: -40,
            relay: false,
        };
        let audio = tx
            .render(&[control.clone(), data.clone()], 0.0)
            .expect("renders")
            .expect("frames")
            .audio;
        let mut heard = vec![0.0f32; AUDIO_RATE / 2];
        heard.extend(&audio);
        heard.extend(vec![0.0f32; AUDIO_RATE / 2]);
        let mut frames = Vec::new();
        for chunk in heard.chunks(960) {
            rx.take_block(chunk, Listening::Hearing { sense: true }, 0.0);
            frames.extend(rx.listen_next().frames);
        }
        assert_eq!(frames.len(), 2);
        assert!(frames[0].control);
        assert_eq!(frames[0].payload.as_deref(), Some(&control.payload[..]));
        assert_eq!(frames[1].rung, Some(1));
        assert_eq!(frames[1].payload.as_deref(), Some(&data.payload[..]));
        let (payload, _) = rx
            .decoder()
            .borrow_mut()
            .decode(frames[1].soft.as_ref(), None);
        assert_eq!(payload.as_deref(), Some(&data.payload[..]));
        assert!(
            (frames[0].start_s - 0.5).abs() < 0.002,
            "{}",
            frames[0].start_s
        );
    }

    /// A call's ladder heard through a channel that limits the audio: the far station's
    /// report, carried in its next control frame, puts the sender under the limit.
    #[test]
    fn a_ladder_heard_through_a_limiter_sets_the_senders_level() {
        let mut a = FmAir::new("W4ODA");
        let mut b = FmAir::new("KK4XYZ");
        let call = TxFrame {
            container: Container::Data,
            payload: vec![9; 27],
            mode: 0,
            rv: 0,
            floor: false,
            follows: 0,
            level_qdb: 0,
            relay: false,
        };
        let audio = a
            .render(&[call], level::LADDER_S)
            .expect("renders")
            .expect("frames")
            .audio;
        // a hard limit at -12 dB of the drive's sine, and a little noise
        let limit = (10f64.powf(-12.0 / 20.0)) as f32;
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut noise = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 11) as f64 / (1u64 << 53) as f64 - 0.5) as f32 * 0.002
        };
        let mut heard = vec![0.0f32; AUDIO_RATE / 2];
        heard.extend(audio.iter().map(|s| s.clamp(-limit, limit)));
        heard.extend(vec![0.0f32; AUDIO_RATE / 2]);
        let heard: Vec<f32> = heard.iter().map(|s| s + noise()).collect();
        for chunk in heard.chunks(960) {
            b.take_block(chunk, Listening::Hearing { sense: true }, 0.0);
            let _ = b.listen_next();
        }
        let report = b.hearing.report.expect("a ladder judged");
        // the acceptance
        let accept = TxFrame {
            container: Container::Control,
            payload: vec![7; 7],
            mode: 0,
            rv: 0,
            floor: false,
            follows: 0,
            level_qdb: 0,
            relay: false,
        };
        let audio = b
            .render(&[accept], level::LADDER_S)
            .expect("renders")
            .expect("frames")
            .audio;
        let mut heard = vec![0.0f32; AUDIO_RATE / 2];
        heard.extend(&audio);
        heard.extend(vec![0.0f32; AUDIO_RATE / 2]);
        let mut decoded = 0;
        for chunk in heard.chunks(960) {
            a.take_block(chunk, Listening::Hearing { sense: true }, 0.0);
            decoded += a.listen_next().frames.iter().filter(|f| f.ok()).count();
        }
        assert_eq!(decoded, 1);
        assert!(a.calibrated(), "report {report:?}");
        // the frames' RMS under the limit's: a sine at -12 dB is the limit, a frame's peaks
        // stand some 8 dB over its RMS
        assert!(
            a.level_db() < -14.0 && a.level_db() > -30.0,
            "level {} from {report:?}",
            a.level_db()
        );
        // the recording's account of it: the caller's ladder and levels, the called station's
        // judgement and what it told, and the report heard back
        let a_notes = a.take_level_notes();
        let b_notes = b.take_level_notes();
        let has = |notes: &[String], start: &str| notes.iter().any(|n| n.starts_with(start));
        assert!(has(&a_notes, "ladder sent mid "), "{a_notes:?}");
        assert!(has(&a_notes, "sent levels "), "{a_notes:?}");
        assert!(has(&a_notes, "report heard offset "), "{a_notes:?}");
        assert!(has(&b_notes, "ladder heard offset "), "{b_notes:?}");
        let told = format!("told offset {:.2}", report.offset_db);
        assert!(b_notes.iter().any(|n| n.contains(&told)), "{b_notes:?}");
        assert!(a.take_level_notes().is_empty(), "taken once");
    }

    /// A report past the ceiling is the panel's hint; raising the slider keeps the level sent
    /// at and clears it once the wish fits.
    #[test]
    fn a_wish_above_the_ceiling_is_kept_until_the_slider_makes_room() {
        let mut a = FmAir::new("W4ODA");
        a.sending.ladder_mid = Some(-15.0);
        let frame = |report, delta_db| ControlFrame {
            engine: vec![0; ENGINE_BYTES],
            callsign: "KK4XYZ".into(),
            report,
            delta_db,
        };
        a.heard_control(&frame(
            Some(LevelReport {
                offset_db: 20.0,
                sndr_db: 15.0,
            }),
            None,
        ));
        let d = a.drive().expect("FM reads its level");
        assert!(
            (d.running_db - (CEILING_DB - PROBE_DB)).abs() < 1e-9,
            "{d:?}"
        );
        assert_eq!(d.asks_db, Some(5.0));
        // a Stage 2 answer asking louder at the ceiling keeps it
        a.heard_control(&frame(None, Some(2.0)));
        assert_eq!(a.drive().and_then(|d| d.asks_db), Some(5.0));
        // the operator raises the slider 10 dB: the same level goes out, now under the ceiling
        a.drive_moved(10.0);
        let d = a.drive().expect("FM reads its level");
        assert!((d.running_db - (-11.5)).abs() < 1e-9, "{d:?}");
        assert_eq!(d.asks_db, None);
        // a content answer clears a wish
        a.sending.asks = Some(3.0);
        a.heard_control(&frame(None, Some(0.0)));
        assert_eq!(a.drive().and_then(|d| d.asks_db), None);
    }

    /// Stage 2's probe splits a room of 22 frames evenly by sequence number (ADR-0151 §2.6):
    /// counted by the frames to follow, capped at three, F3's rooms went 20 high and 2 low.
    #[test]
    fn a_room_of_22_is_probed_half_high_and_half_low() {
        let mut a = FmAir::new("W4ODA");
        let frames: Vec<TxFrame> = (0..22u8)
            .map(|seq| {
                let mut payload = vec![0; 24];
                payload[1] = seq;
                TxFrame {
                    container: Container::Data,
                    payload,
                    mode: 0,
                    rv: 0,
                    floor: false,
                    follows: (21 - seq).min(3),
                    level_qdb: 0,
                    relay: false,
                }
            })
            .collect();
        a.render(&frames, 0.0).expect("renders").expect("frames");
        assert_eq!(a.sending.probed_frames, 22);
        let base = a.sending.level.level;
        let notes = a.take_level_notes();
        let sent = notes
            .iter()
            .find_map(|n| n.strip_prefix("sent levels "))
            .expect("levels noted");
        let levels: Vec<f64> = sent
            .split(',')
            .map(|l| l.trim().parse().expect("a level"))
            .collect();
        let high = levels.iter().filter(|&&l| l > base).count();
        let low = levels.iter().filter(|&&l| l < base).count();
        assert_eq!((high, low), (11, 11), "{levels:?}");
    }

    /// A Δ measured over a room of 22 frames moves the level four steps' worth (ADR-0151 §2.6):
    /// at 0.5 dB an exchange of ~17 s, a level 4 dB low outlasted F3's 50 kB file.
    #[test]
    fn a_delta_over_a_long_room_moves_the_level_further() {
        let frame = |delta_db| ControlFrame {
            engine: vec![0; ENGINE_BYTES],
            callsign: "KK4XYZ".into(),
            report: None,
            delta_db: Some(delta_db),
        };
        let start = CEILING_DB - 12.0;
        let fresh = || {
            let mut a = FmAir::new("W4ODA");
            a.sending.level = LevelLoop::new(start, start, CEILING_DB);
            a.sending.calibrated = true;
            a
        };
        let mut short = fresh();
        short.sending.probed_frames = 6;
        short.heard_control(&frame(4.0));
        assert!((short.sending.level.level - (start + 0.5)).abs() < 1e-9);
        let mut long = fresh();
        long.sending.probed_frames = 22;
        long.heard_control(&frame(4.0));
        assert!((long.sending.level.level - (start + 2.0)).abs() < 1e-9);
    }

    /// Stage 1's report goes in the next transmissions too, so one lost control frame does not
    /// lose it, and it stops after `REPORT_SENDS`.
    #[test]
    fn a_report_lost_once_is_heard_in_the_next_transmission() {
        let mut a = FmAir::new("W4ODA");
        let mut b = FmAir::new("KK4XYZ");
        let call = TxFrame {
            container: Container::Data,
            payload: vec![9; 27],
            mode: 0,
            rv: 0,
            floor: false,
            follows: 0,
            level_qdb: 0,
            relay: false,
        };
        let audio = a
            .render(&[call], level::LADDER_S)
            .expect("renders")
            .expect("frames")
            .audio;
        // a hard limit at -12 dB of the drive's sine, and a little noise
        let limit = (10f64.powf(-12.0 / 20.0)) as f32;
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut noise = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            ((state >> 11) as f64 / (1u64 << 53) as f64 - 0.5) as f32 * 0.002
        };
        let mut heard = vec![0.0f32; AUDIO_RATE / 2];
        heard.extend(audio.iter().map(|s| s.clamp(-limit, limit)));
        heard.extend(vec![0.0f32; AUDIO_RATE / 2]);
        let heard: Vec<f32> = heard.iter().map(|s| s + noise()).collect();
        for chunk in heard.chunks(960) {
            b.take_block(chunk, Listening::Hearing { sense: true }, 0.0);
            let _ = b.listen_next();
        }
        assert!(b.hearing.report.is_some(), "a ladder judged");
        let control = || TxFrame {
            container: Container::Control,
            payload: vec![7; 7],
            mode: 0,
            rv: 0,
            floor: false,
            follows: 0,
            level_qdb: 0,
            relay: false,
        };
        // the acceptance with its report is lost on the air
        let _lost = b.render(&[control()], level::LADDER_S).expect("renders");
        assert!(b.hearing.report.is_some(), "sent again");
        let audio = b
            .render(&[control()], 0.0)
            .expect("renders")
            .expect("frames")
            .audio;
        let mut heard = vec![0.0f32; AUDIO_RATE / 2];
        heard.extend(&audio);
        heard.extend(vec![0.0f32; AUDIO_RATE / 2]);
        for chunk in heard.chunks(960) {
            a.take_block(chunk, Listening::Hearing { sense: true }, 0.0);
            let _ = a.listen_next();
        }
        assert!(a.calibrated(), "the second copy calibrates");
        let notes = b.take_level_notes();
        assert!(notes.iter().any(|n| n.contains(" again 2")), "{notes:?}");
        let _ = b.render(&[control()], 0.0).expect("renders");
        assert!(b.hearing.report.is_none(), "three transmissions carried it");
    }

    /// Ladders read off the air in Phase E's first session (2026-12-12): the three found in
    /// the middle of a session, in noise, are refused, and the weakest and strongest real ones
    /// are kept.
    #[test]
    fn a_ladder_read_in_noise_is_refused() {
        let mid = (STEPS - 1) as f64 / 2.0;
        let levels: Vec<f64> = (0..STEPS).map(|k| (k as f64 - mid) * STEP_DB).collect();
        let judged = |sndr: &[f64]| level::judge_ladder(&levels, sndr, None, None);
        let noise = [
            [
                -14.48,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
                -19.42,
                -18.43,
                -14.39,
                -16.33,
                -18.04,
                -15.35,
                -14.73,
                -20.27,
            ],
            [
                -16.88, -16.54, -17.02, -17.89, -16.32, -16.68, -15.51, -16.08, -14.94, -19.66,
                -19.55,
            ],
            [
                -17.45, -14.88, -16.64, -18.03, -17.54, -16.82, -19.77, -19.63, -17.84, -16.78,
                -15.31,
            ],
        ];
        for sndr in &noise {
            assert!(refused(&judged(sndr)), "{sndr:?}");
        }
        let real = [
            [
                -14.21, -15.84, -15.40, -12.13, -12.86, -9.71, -7.23, -4.48, -2.26, 2.92, 6.34,
            ],
            [
                -4.96, -2.94, -0.34, 4.30, 7.68, 7.75, 8.52, 15.18, 18.16, 21.42, 17.42,
            ],
        ];
        for sndr in &real {
            assert!(!refused(&judged(sndr)), "{sndr:?}");
        }
    }

    #[test]
    fn every_packet_format_the_air_sends_is_heard_by_a_packet_receiver() {
        let frame = aether_packet::ax25::ui_frame("KK4ODA-9", "APRS", b"!3349.00N/08423.00W-", &[])
            .expect("a frame");
        let mut tx = FmAir::new("KK4ODA");
        assert_eq!(tx.packet_format(), Some(PacketFormat::Fx25));
        let mut lengths = Vec::new();
        for format in [PacketFormat::Hdlc, PacketFormat::Fx25, PacketFormat::Il2p] {
            tx.set_packet_format(format);
            let audio = tx
                .packet_audio(std::slice::from_ref(&frame), 0.0)
                .expect("the FM air sends packet");
            lengths.push(audio.len());
            let mut rx = FmAir::new("W4ODA");
            let mut heard: Vec<f32> = vec![0.0; AUDIO_RATE / 2];
            heard.extend(&audio);
            heard.extend(vec![0.0f32; AUDIO_RATE / 2]);
            let mut packets = Vec::new();
            for chunk in heard.chunks(960) {
                rx.take_block(chunk, Listening::Hearing { sense: true }, 0.0);
                let _ = rx.listen_next();
                packets.extend(rx.take_packets());
            }
            // an FX.25 block holds a plain AX.25 frame too: heard once, not twice
            assert_eq!(packets.len(), 1, "{format:?}: {} frames", packets.len());
            assert_eq!(packets[0].frame, frame, "{format:?}");
        }
        // FX.25 adds its correlation tag and check bytes; IL2P is another line code
        assert!(
            lengths[1] > lengths[0],
            "FX.25 {} vs HDLC {}",
            lengths[1],
            lengths[0]
        );
        assert_ne!(lengths[2], lengths[0]);
    }

    #[test]
    fn the_channel_clears_soon_after_a_decoded_packet_frame() {
        let frame = aether_packet::ax25::ui_frame("KK4ODA-9", "APRS", b"!3349.00N/08423.00W-", &[])
            .expect("a frame");
        let mut tx = FmAir::new("KK4ODA");
        tx.set_packet_format(PacketFormat::Fx25);
        let audio = tx
            .packet_audio(std::slice::from_ref(&frame), 0.0)
            .expect("the FM air sends packet");
        let mut rx = FmAir::new("W4ODA");
        let mut heard: Vec<f32> = vec![0.0; AUDIO_RATE * 2];
        heard.extend(&audio);
        let end = heard.len() as f64 / AUDIO_RATE as f64;
        heard.extend(vec![0.0f32; AUDIO_RATE]);
        let mut clear_at = None;
        let mut decoded = false;
        for (i, chunk) in heard.chunks(960).enumerate() {
            let now = (i + 1) as f64 * 960.0 / AUDIO_RATE as f64;
            rx.take_block(chunk, Listening::Hearing { sense: true }, now);
            let _ = rx.listen_next();
            decoded |= !rx.take_packets().is_empty();
            if now > end && clear_at.is_none() && !rx.squelch.busy(now) {
                clear_at = Some(now);
            }
        }
        assert!(decoded);
        let after = clear_at.expect("clear") - end;
        assert!(after < 0.2, "clear {after:.3} s after the frame's audio");
    }

    #[test]
    fn legacy_packet_on_the_same_audio_is_heard_and_timed() {
        let mut rx = FmAir::new("KK4ODA");
        let frame = aether_packet::ax25::ui_frame("KK4ODA-9", "APRS", b"!3349.00N/08423.00W-", &[])
            .expect("a frame");
        let afsk = aether_packet::afsk::modulate(
            std::slice::from_ref(&frame),
            AUDIO_RATE as u32,
            16,
            2,
            0.3,
        );
        let mut heard: Vec<f32> = vec![0.0; AUDIO_RATE];
        heard.extend(afsk.iter().map(|&s| s as f32));
        heard.extend(vec![0.0f32; AUDIO_RATE / 2]);
        let mut packets = Vec::new();
        for (i, chunk) in heard.chunks(960).enumerate() {
            if i == 10 {
                // a capture gap keeps the packet receiver on the station's clock
                rx.lose_captured(480);
            }
            rx.take_block(chunk, Listening::Hearing { sense: true }, 0.0);
            let _ = rx.listen_next();
            packets.extend(rx.take_packets());
        }
        assert_eq!(packets.len(), 1);
        assert_eq!(packets[0].frame, frame);
        let end = 1.0 + 480.0 / AUDIO_RATE as f64 + afsk.len() as f64 / AUDIO_RATE as f64;
        // the frame's last bit is read a couple of flags before the audio ends
        assert!(
            packets[0].end_s < end && packets[0].end_s > end - 0.03,
            "ended at {} s, audio to {end} s",
            packets[0].end_s
        );
    }

    /// White noise at `db` dBFS (a receiver's noise, flat to 24 kHz), `n` samples.
    fn hiss(seed: &mut u64, db: f64, n: usize) -> Vec<f32> {
        let scale = 10f64.powf(db / 20.0) * 3f64.sqrt();
        (0..n)
            .map(|_| {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 7;
                *seed ^= *seed << 17;
                ((*seed >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0) as f32 * scale as f32
            })
            .collect()
    }

    /// A 1500 Hz tone at `db` dBFS: a station's audio, in the voice band.
    fn tone(db: f64, from: usize, n: usize) -> Vec<f32> {
        let peak = 10f64.powf(db / 20.0) * 2f64.sqrt();
        (from..from + n)
            .map(|k| {
                (peak * (std::f64::consts::TAU * 1500.0 * k as f64 / AUDIO_RATE as f64).sin())
                    as f32
            })
            .collect()
    }

    #[test]
    fn a_decoded_packet_frame_ends_the_hang_sooner() {
        let quiet = 10f64.powf(-9.0);
        let loud = 10f64.powf(-3.0);
        let at = |k: i32| f64::from(k) * 0.02;
        let mut sense = FmSquelch::new();
        for k in 0..50 {
            sense.heard(quiet, false, at(k), 0.02);
        }
        // a frame from 1.0 s, decoded at 1.5 s, its tail sounding to 2.2 s, then quiet
        for k in 50..75 {
            sense.heard(loud, false, at(k), 0.02);
        }
        sense.packet_ended(1.49);
        for k in 75..110 {
            sense.heard(loud, false, at(k), 0.02);
        }
        sense.heard(quiet, false, at(110), 0.02);
        assert!(sense.busy(2.25));
        assert!(
            !sense.busy(2.3),
            "clear 0.1 s after the frame's audio stopped"
        );

        // once the tail has stopped, the next station's audio has the plain hang
        for k in 111..130 {
            sense.heard(loud, false, at(k), 0.02);
        }
        sense.heard(quiet, false, at(130), 0.02);
        assert!(sense.busy(2.7), "another station: the plain hang");

        // an Aether FM frame's hold is the link's and stays
        let mut sense = FmSquelch::new();
        sense.mark_frame(1.5, 3.0);
        sense.packet_ended(1.49);
        assert!(sense.busy(1.9));
    }

    #[test]
    fn a_start_of_ones_own_waits_eight_seconds_of_quiet() {
        let quiet = 10f64.powf(-9.0);
        let loud = 10f64.powf(-3.0);
        let at = |k: i32| f64::from(k) * 0.02;
        let mut sense = FmSquelch::new();
        assert!(sense.quiet_for_start(0.0), "nothing heard yet");
        for k in 0..50 {
            sense.heard(quiet, false, at(k), 0.02);
        }
        // a packet frame from 1.0 s, decoded at 1.5 s, quiet from 2.0 s
        for k in 50..100 {
            sense.heard(loud, false, at(k), 0.02);
        }
        sense.packet_ended(1.49);
        sense.heard(quiet, false, at(100), 0.02);
        assert!(!sense.busy(2.2), "an answer may go 0.1 s after the frame");
        assert!(!sense.quiet_for_start(2.2), "a call may not");
        assert!(!sense.quiet_for_start(9.9));
        assert!(sense.quiet_for_start(10.0), "8 s after the last loud block");

        let mut sense = FmSquelch::new();
        sense.mark_frame(3.0, 3.0);
        assert!(!sense.quiet_for_start(10.9));
        assert!(
            sense.quiet_for_start(11.0),
            "a decoded frame counts as heard"
        );
    }

    #[test]
    fn the_squelch_learns_an_open_receivers_noise() {
        const BLOCK: usize = 960;
        let mut seed = 0x9e37_79b9_7f4a_7c15;
        let mut sense = FmSquelch::new();
        let at = |k: usize| (k + 1) as f64 * BLOCK as f64 / AUDIO_RATE as f64;
        // an open receiver's noise at -32 dBFS, a block every 20 ms for 5 s: never busy
        for k in 0..250 {
            sense.hear(&hiss(&mut seed, -32.0, BLOCK), at(k));
        }
        assert!(
            !sense.busy(at(250)),
            "noise read as a station: {:?}",
            sense.reason()
        );
        // audio 12 dB over it is someone on the frequency
        sense.hear(&tone(-20.0, 0, BLOCK), at(250));
        assert!(sense.busy(at(250) + 0.01));
        // a shut squelch's silence, then a quiet signal: busy
        let mut shut = FmSquelch::new();
        for k in 0..50 {
            shut.hear(&[0.0; BLOCK], at(k));
        }
        assert!(!shut.busy(at(50)));
        shut.hear(&tone(-60.0, 0, BLOCK), at(50));
        assert!(shut.busy(at(50) + 0.01));
    }

    #[test]
    fn noise_coming_back_after_a_carrier_is_not_a_station() {
        const BLOCK: usize = 960;
        let mut seed = 0x2545_f491_4f6c_dd1d;
        let mut sense = FmSquelch::new();
        let at = |k: usize| (k + 1) as f64 * BLOCK as f64 / AUDIO_RATE as f64;
        let mut k = 0;
        // an open squelch's noise for 2 s
        while k < 100 {
            sense.hear(&hiss(&mut seed, -35.0, BLOCK), at(k));
            k += 1;
        }
        // a carrier with no audio quiets it 20 dB for 3 s, and the floor learns the quiet
        while k < 250 {
            sense.hear(&hiss(&mut seed, -55.0, BLOCK), at(k));
            k += 1;
        }
        // the carrier drops and the noise comes back, 20 dB over the floor: still not busy
        while k < 400 {
            sense.hear(&hiss(&mut seed, -35.0, BLOCK), at(k));
            assert!(
                !sense.busy(at(k)),
                "the noise read busy {:.2} s after it came back: {:?}",
                at(k) - at(250),
                sense.reason()
            );
            k += 1;
        }
    }
}
