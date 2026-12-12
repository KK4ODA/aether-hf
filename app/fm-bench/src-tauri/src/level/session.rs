//! The level test's two ends, as state machines over the audio a station hears.
//!
//! The **caller** is the station whose transmit level is calibrated. It sends a ladder (Stage 1,
//! ADR-0117 §2.2), waits for the report, moves its level, and goes on with probes (Stage 2,
//! §2.3) for as many exchanges as asked. The **answerer** listens; on a header it waits for the
//! steps after it, measures each, decides, and answers with a report. Neither knows anything of
//! sound cards or keying: the engine feeds them what was captured and plays what they ask.

use serde_json::{Value, json};

use crate::level::{
    decide::{self, Choice, Class, Level},
    frames::{Framer, Listener},
    measure::{self, Reading},
    message::{Header, Message, Report, Stage},
    training::{self, Profile, SplitMix64},
};
use crate::plan::FS;

/// Silence between a header frame and its first step.
pub const GAP_S: f64 = 0.15;
/// How long the caller waits for a report after its transmission ends.
pub const REPORT_WAIT_S: f64 = 12.0;
/// How often a station repeats its Morse ID inside a test: inside the ten minutes of §97.119(a).
pub const ID_EVERY_S: f64 = 540.0;
/// How many times the caller sends an exchange the far station did not answer.
pub const TRIES: u32 = 3;
/// How many times a ladder the far station could not read is sent again: left irregular, a test
/// could only climb at the probes' half a decibel a round, and ended 2.5 dB short (2026-12-11,
/// the mountain's error-0 run).
pub const LADDER_RESENDS: u8 = 2;
/// The header's level never goes over this: a frame's peaks stand higher than the steps'.
const HEADER_MOST_DBFS: f64 = -12.0;
/// The far station searches this far either side of where the steps should begin.
const SEARCH_S: f64 = 0.35;

/// Ladder steps, dB from the level in use (ADR-0117 §2.2: six, 3 dB apart).
pub const LADDER: [f64; 6] = [-7.5, -4.5, -1.5, 1.5, 4.5, 7.5];
/// Probe steps (§2.3: alternating 1.5 dB under and over).
pub const PROBE: [f64; 8] = [-1.5, 1.5, -1.5, 1.5, -1.5, 1.5, -1.5, 1.5];

fn samples(seconds: f64) -> usize {
    (seconds * f64::from(FS)).round() as usize
}

/// What a test end asks of the station.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// Key the radio and play this audio (the engine adds the key-up and the tail).
    Transmit {
        /// The audio.
        audio: Vec<f32>,
        /// What it is, for the status line.
        what: String,
    },
    /// A line for the log.
    Say(String),
    /// One exchange's record, for the session's file.
    Record(Value),
    /// The test is over.
    Finished(String),
}

/// What both ends share: the callsign, the Morse ID and its timing.
#[derive(Debug, Clone)]
pub struct Common {
    /// This station's callsign.
    pub callsign: String,
    /// Its Morse ID's audio.
    pub id_audio: Vec<f32>,
    /// The level its own frames go at, dBFS RMS.
    pub frame_dbfs: f64,
    /// When it last sent its ID, in samples captured; `None` before the first.
    pub last_id: Option<usize>,
    /// It has transmitted since its last ID.
    pub owes_id: bool,
}

impl Common {
    /// The ID goes first, before the frame: the far station times its answer from the frame,
    /// so an ID after it would still be on the air when the answer keys, and the answer would
    /// go out while this station, transmitting, could not hear it (every first report of the
    /// 2026-12-10 session was lost that way).
    fn with_id_if_due(&mut self, audio: Vec<f32>, now: usize) -> Vec<f32> {
        let due = self
            .last_id
            .is_none_or(|at| now.saturating_sub(at) as f64 > ID_EVERY_S * f64::from(FS));
        // what follows an ID still wants one at the end of the test
        self.owes_id = true;
        if due && !self.id_audio.is_empty() {
            let mut first = self.id_audio.clone();
            first.extend(vec![0.0; samples(0.5)]);
            first.extend(audio);
            self.last_id = Some(now);
            return first;
        }
        audio
    }

    fn closing_id(&mut self, now: usize) -> Option<Out> {
        if !self.owes_id || self.id_audio.is_empty() {
            return None;
        }
        self.owes_id = false;
        self.last_id = Some(now);
        Some(Out::Transmit {
            audio: self.id_audio.clone(),
            what: "Morse ID".into(),
        })
    }
}

/// The steps' unit-level signal and where each step lies in it.
fn steps_signal(
    profile: Profile,
    seed: u16,
    step_s: f64,
    count: usize,
) -> (Vec<f32>, Vec<(usize, usize)>) {
    let step = samples(step_s);
    let reference = training::training(profile, u64::from(seed), step * count);
    let ranges = (0..count).map(|i| (i * step, (i + 1) * step)).collect();
    (reference, ranges)
}

/// The caller's settings.
#[derive(Debug, Clone)]
pub struct CallerConfig {
    /// `voice` or `flat`.
    pub profile: String,
    /// Each step's length, seconds (ADR-0117 says about 0.12).
    pub step_s: f64,
    /// The level it starts from, dBFS RMS.
    pub start_dbfs: f64,
    /// How many ladders before the probes.
    pub ladders: usize,
    /// How many probes.
    pub probes: usize,
    /// A seed for the steps' signal.
    pub seed: u64,
}

#[derive(Debug, Clone, PartialEq)]
enum CallerState {
    Sending,
    Waiting { until: usize },
    Closing,
    Done,
}

/// The station whose level is calibrated.
pub struct Caller {
    common: Common,
    config: CallerConfig,
    framer: Framer,
    listener: Listener,
    level: Level,
    profile: Profile,
    round: u8,
    tries: u32,
    resends: u8,
    state: CallerState,
    rng: SplitMix64,
    seed: u16,
    sent_offsets: Vec<f64>,
    heard_to: usize,
}

impl Caller {
    /// A caller, its level ceiling taken from the steps' crest.
    #[must_use]
    pub fn new(common: Common, config: CallerConfig) -> Self {
        let profile = training::profile(&config.profile);
        let crest = training::crest_db(&training::training(profile, 1, samples(2.0)));
        // the highest RMS whose peaks stay under full scale, and the probe's +1.5 dB on top
        let ceiling = -0.5 - crest - 1.5;
        let start = config.start_dbfs.min(ceiling);
        Self {
            level: Level {
                now_dbfs: start,
                calibrated_dbfs: start,
                ceiling_dbfs: ceiling,
            },
            rng: SplitMix64::new(config.seed),
            common,
            framer: Framer::default(),
            listener: Listener::default(),
            profile,
            round: 0,
            tries: 0,
            resends: 0,
            state: CallerState::Sending,
            seed: 0,
            sent_offsets: Vec::new(),
            heard_to: 0,
            config,
        }
    }

    /// The level in use, dBFS RMS.
    #[cfg(test)]
    #[must_use]
    pub fn level(&self) -> Level {
        self.level
    }

    /// The status line's reading.
    #[must_use]
    pub fn detail(&self) -> String {
        format!(
            "Level {:.1} dBFS, exchange {} of {}",
            self.level.now_dbfs,
            self.round,
            self.config.ladders + self.config.probes
        )
    }

    fn stage(&self) -> Stage {
        if usize::from(self.round) <= self.config.ladders {
            Stage::Ladder
        } else {
            Stage::Probe
        }
    }

    fn offsets(&self) -> Vec<f64> {
        match self.stage() {
            Stage::Ladder => {
                // keep the top step under the ceiling, the spacing as it is
                let over =
                    (self.level.now_dbfs + LADDER[5] - (self.level.ceiling_dbfs + 1.5)).max(0.0);
                LADDER.iter().map(|o| o - over).collect()
            }
            Stage::Probe => PROBE.to_vec(),
        }
    }

    fn exchange(&mut self, now: usize) -> Vec<Out> {
        self.seed = (self.rng.next_u64() & 0xFFFF) as u16;
        let offsets = self.offsets();
        self.sent_offsets.clone_from(&offsets);
        let header = Message::Header(Header {
            stage: self.stage(),
            round: self.round,
            flat: self.config.profile == "flat",
            seed: self.seed,
            step_10ms: (self.config.step_s * 100.0).round() as u8,
            level_dbfs: self.level.now_dbfs,
            offsets_db: offsets.clone(),
            callsign: self.common.callsign.clone(),
        });
        let size = self.framer.payload_bytes();
        let Some(payload) = header.encode(size) else {
            return vec![Out::Finished("The header would not fit its frame.".into())];
        };
        let frame_level = self.level.now_dbfs.min(HEADER_MOST_DBFS);
        let mut audio = match self.framer.render(&payload, frame_level) {
            Ok(a) => a,
            Err(e) => return vec![Out::Finished(format!("The header would not render: {e}"))],
        };
        audio.extend(vec![0.0; samples(GAP_S)]);
        let (reference, ranges) =
            steps_signal(self.profile, self.seed, self.config.step_s, offsets.len());
        for ((a, b), offset) in ranges.iter().zip(&offsets) {
            let gain = 10f64.powf((self.level.now_dbfs + offset) / 20.0) as f32;
            audio.extend(reference[*a..*b].iter().map(|v| v * gain));
        }
        audio.extend(vec![0.0; samples(0.1)]);
        let audio = self.common.with_id_if_due(audio, now);
        self.state = CallerState::Sending;
        let what = match self.stage() {
            Stage::Ladder => format!("Ladder {}", self.round),
            Stage::Probe => format!("Probe {}", usize::from(self.round) - self.config.ladders),
        };
        vec![
            Out::Say(format!(
                "{what}: level {:.1} dBFS, steps {:+.1} to {:+.1} dB",
                self.level.now_dbfs,
                offsets.first().copied().unwrap_or(0.0),
                offsets.last().copied().unwrap_or(0.0)
            )),
            Out::Transmit { audio, what },
        ]
    }

    /// Begin: the first ladder.
    pub fn start(&mut self, now: usize) -> Vec<Out> {
        self.round = 1;
        self.exchange(now)
    }

    /// Its transmission has left the radio.
    pub fn sent(&mut self, now: usize) -> Vec<Out> {
        match self.state {
            CallerState::Sending => {
                self.state = CallerState::Waiting {
                    until: now + samples(REPORT_WAIT_S),
                };
                Vec::new()
            }
            CallerState::Closing => {
                self.state = CallerState::Done;
                vec![Out::Finished(format!(
                    "Level test done at {:.1} dBFS.",
                    self.level.now_dbfs
                ))]
            }
            _ => Vec::new(),
        }
    }

    /// Stop now: the closing ID if one is owed.
    pub fn stop(&mut self, now: usize) -> Vec<Out> {
        self.state = CallerState::Closing;
        if let Some(out) = self.common.closing_id(now) {
            vec![out]
        } else {
            self.state = CallerState::Done;
            vec![Out::Finished("Level test stopped.".into())]
        }
    }

    fn take_report(&mut self, r: &Report, now: usize) -> Vec<Out> {
        let mut out = Vec::new();
        let before = self.level.now_dbfs;
        let unread = r.stage == Stage::Ladder
            && r.class.unwrap_or(Class::Irregular) == Class::Irregular
            && self.resends < LADDER_RESENDS;
        let moved = match r.stage {
            Stage::Ladder if unread => 0.0,
            Stage::Ladder => self.level.apply_stage1(Choice {
                class: r.class.unwrap_or(Class::Irregular),
                change_db: r.change_db,
            }),
            Stage::Probe => self.level.apply_stage2(r.change_db),
        };
        let readings: Vec<String> = r
            .sndr_db
            .iter()
            .map(|s| {
                if s.is_finite() {
                    format!("{s:.1}")
                } else {
                    "–".into()
                }
            })
            .collect();
        out.push(Out::Say(format!(
            "{} answers round {}: SNDR {} dB; {}{:+.2} dB; level {before:.1} → {:.1} dBFS{}",
            r.callsign,
            r.round,
            readings.join(" "),
            r.class.map_or(String::new(), |c| format!("{c:?}, asked ")),
            r.change_db,
            self.level.now_dbfs,
            if r.clipped {
                "; its sound card clipped"
            } else {
                ""
            }
        )));
        out.push(Out::Record(json!({
            "round": r.round,
            "stage": if r.stage == Stage::Ladder { "ladder" } else { "probe" },
            "level_dbfs": before,
            "offsets_db": self.sent_offsets,
            "seed": self.seed,
            "answerer": r.callsign,
            "class": r.class,
            "asked_db": r.change_db,
            "moved_db": moved,
            "sndr_db": r.sndr_db.iter().map(|s| s.is_finite().then_some(*s)).collect::<Vec<_>>(),
            "far_level_dbfs": r.level_dbfs.iter().map(|s| s.is_finite().then_some(*s)).collect::<Vec<_>>(),
            "far_clipped": r.clipped,
            "heard_at": now,
        })));
        self.tries = 0;
        if unread {
            self.resends += 1;
            out.push(Out::Say(format!(
                "Ladder {} could not be read; sending it again.",
                self.round
            )));
            out.extend(self.exchange(now));
            return out;
        }
        self.resends = 0;
        if usize::from(self.round) >= self.config.ladders + self.config.probes {
            out.extend(self.stop(now));
        } else {
            self.round += 1;
            out.extend(self.exchange(now));
        }
        out
    }

    /// Audio captured, starting at sample `at` of the capture.
    pub fn heard(&mut self, block: &[f32], at: usize) -> Vec<Out> {
        let now = at + block.len();
        self.heard_to = now;
        let mut out = Vec::new();
        for frame in self.listener.feed(block) {
            if let Some(Message::Report(r)) = Message::decode(&frame.payload)
                && r.round == self.round
                && matches!(self.state, CallerState::Waiting { .. })
            {
                out.extend(self.take_report(&r, now));
            }
        }
        if let CallerState::Waiting { until } = self.state
            && now > until
        {
            self.tries += 1;
            if self.tries >= TRIES {
                out.push(Out::Say(format!(
                    "No report for round {} after {TRIES} tries.",
                    self.round
                )));
                out.extend(self.stop(now));
            } else {
                out.push(Out::Say(format!(
                    "No report for round {}; sending it again.",
                    self.round
                )));
                out.extend(self.exchange(now));
            }
        }
        out
    }
}

/// A header heard, waiting for its steps to arrive.
#[derive(Debug, Clone)]
struct Pending {
    header: Header,
    /// Where the steps should begin, in samples captured.
    expected: usize,
    /// Every step has arrived once the capture reaches this.
    complete: usize,
}

/// The far station: it measures and answers.
pub struct Answerer {
    common: Common,
    listener: Listener,
    framer: Framer,
    /// The last seconds captured, and the capture sample its first is.
    ring: Vec<f32>,
    ring_at: usize,
    pending: Option<Pending>,
    closing: bool,
    answered: usize,
}

/// How much captured audio the answerer keeps.
const RING_S: f64 = 30.0;

impl Answerer {
    /// An answerer.
    #[must_use]
    pub fn new(common: Common) -> Self {
        Self {
            common,
            listener: Listener::default(),
            framer: Framer::default(),
            ring: Vec::new(),
            ring_at: 0,
            pending: None,
            closing: false,
            answered: 0,
        }
    }

    /// The status line's reading.
    #[must_use]
    pub fn detail(&self) -> String {
        format!("Answered {}", self.answered)
    }

    /// Its transmission has left the radio.
    pub fn sent(&mut self, _now: usize) -> Vec<Out> {
        if self.closing {
            return vec![Out::Finished("Stopped answering.".into())];
        }
        Vec::new()
    }

    /// Stop: the closing ID if one is owed.
    pub fn stop(&mut self, now: usize) -> Vec<Out> {
        self.closing = true;
        match self.common.closing_id(now) {
            Some(out) => vec![out],
            None => vec![Out::Finished("Stopped answering.".into())],
        }
    }

    /// Audio captured, starting at sample `at` of the capture.
    pub fn heard(&mut self, block: &[f32], at: usize) -> Vec<Out> {
        if self.ring.is_empty() {
            self.ring_at = at;
        }
        self.ring.extend_from_slice(block);
        let keep = samples(RING_S);
        if self.ring.len() > keep {
            let cut = self.ring.len() - keep;
            self.ring.drain(..cut);
            self.ring_at += cut;
        }
        let now = at + block.len();
        let mut out = Vec::new();
        for frame in self.listener.feed(block) {
            if let Some(Message::Header(h)) = Message::decode(&frame.payload) {
                let step = samples(f64::from(h.step_10ms) / 100.0);
                let expected = frame.end + samples(GAP_S);
                out.push(Out::Say(format!(
                    "{} sends {} {} at {:.1} dBFS: {} steps of {} ms",
                    h.callsign,
                    if h.stage == Stage::Ladder {
                        "ladder"
                    } else {
                        "probe"
                    },
                    h.round,
                    h.level_dbfs,
                    h.offsets_db.len(),
                    u32::from(h.step_10ms) * 10
                )));
                self.pending = Some(Pending {
                    complete: expected + step * h.offsets_db.len() + samples(SEARCH_S + 0.2),
                    expected,
                    header: h,
                });
            }
        }
        if let Some(p) = self.pending.clone()
            && now >= p.complete
        {
            self.pending = None;
            out.extend(self.answer(&p, now));
        }
        out
    }

    fn answer(&mut self, p: &Pending, now: usize) -> Vec<Out> {
        let h = &p.header;
        let profile = if h.flat {
            training::FLAT
        } else {
            training::VOICE
        };
        let step_s = f64::from(h.step_10ms) / 100.0;
        let (reference, ranges) = steps_signal(profile, h.seed, step_s, h.offsets_db.len());
        let search = samples(SEARCH_S);
        let from = p
            .expected
            .saturating_sub(search)
            .saturating_sub(self.ring_at);
        let to = (p.expected + search).saturating_sub(self.ring_at);
        let template = &reference[..reference.len().min(samples(0.25))];
        let located = measure::locate(&self.ring, template, from, to);
        let readings: Vec<Reading> = located.map_or_else(Vec::new, |(start, _)| {
            measure::measure(&self.ring, start, &reference, &ranges, profile.band)
        });
        let sndr: Vec<f64> = readings.iter().map(|r| r.sndr_db).collect();
        let (class, change) = match h.stage {
            Stage::Ladder => {
                let c = decide::stage1(&h.offsets_db, &sndr);
                (Some(c.class), c.change_db)
            }
            Stage::Probe => (None, decide::stage2(&h.offsets_db, &sndr).unwrap_or(0.0)),
        };
        let clipped = readings.iter().any(|r| r.clipped);
        let report = Report {
            round: h.round,
            stage: h.stage,
            class,
            change_db: change,
            clipped,
            sndr_db: if sndr.is_empty() {
                vec![f64::NAN; h.offsets_db.len()]
            } else {
                sndr.clone()
            },
            level_dbfs: if readings.is_empty() {
                vec![f64::NAN; h.offsets_db.len()]
            } else {
                readings.iter().map(|r| r.level_dbfs).collect()
            },
            callsign: self.common.callsign.clone(),
        };
        let mut out = vec![Out::Record(json!({
            "round": h.round,
            "stage": if h.stage == Stage::Ladder { "ladder" } else { "probe" },
            "caller": h.callsign,
            "caller_level_dbfs": h.level_dbfs,
            "offsets_db": h.offsets_db,
            "seed": h.seed,
            "step_s": step_s,
            "profile": if h.flat { "flat" } else { "voice" },
            "located": located.map(|(at, corr)| json!({"at": at + self.ring_at, "correlation": corr})),
            "expected_at": p.expected,
            "sndr_db": sndr.iter().map(|s| s.is_finite().then_some(*s)).collect::<Vec<_>>(),
            "level_dbfs": readings.iter().map(|r| r.level_dbfs).collect::<Vec<_>>(),
            "clipped": clipped,
            "class": class,
            "change_db": change,
        }))];
        let size = self.framer.payload_bytes();
        let Some(payload) = Message::Report(report).encode(size) else {
            out.push(Out::Say("The report would not fit its frame.".into()));
            return out;
        };
        match self.framer.render(&payload, self.common.frame_dbfs) {
            Ok(audio) => {
                let audio = self.common.with_id_if_due(audio, now);
                out.push(Out::Say(format!(
                    "Answering {} round {}: SNDR {} dB{}",
                    h.callsign,
                    h.round,
                    sndr.iter()
                        .map(|s| if s.is_finite() {
                            format!("{s:.1}")
                        } else {
                            "–".into()
                        })
                        .collect::<Vec<_>>()
                        .join(" "),
                    match class {
                        Some(c) => format!(", {c:?}, change {change:+.1} dB"),
                        None => format!(", Δ {change:+.2} dB"),
                    }
                )));
                self.answered += 1;
                out.push(Out::Transmit {
                    audio,
                    what: format!("Report {}", h.round),
                });
            }
            Err(e) => out.push(Out::Say(format!("The report would not render: {e}"))),
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One station on the simulated air: its role and what it is sending.
    enum Role {
        Caller(Caller),
        Answerer(Answerer),
    }

    struct Station {
        role: Role,
        sending: Vec<f32>,
        sent: usize,
        heard: usize,
    }

    impl Station {
        fn take(&mut self, outs: Vec<Out>, log: &mut Vec<String>) -> Option<String> {
            let mut finished = None;
            for o in outs {
                match o {
                    Out::Transmit { audio, .. } => {
                        // key-up and tail, as the engine plays them
                        let mut a = vec![0.0; samples(0.5)];
                        a.extend(audio);
                        a.extend(vec![0.0; samples(0.3)]);
                        self.sending = a;
                        self.sent = 0;
                    }
                    Out::Say(s) => log.push(s),
                    Out::Record(_) => {}
                    Out::Finished(s) => finished = Some(s),
                }
            }
            finished
        }
    }

    /// An FM-ish path: a soft limiter at `limit` (full-scale fraction), white noise.
    fn path(x: &[f32], limit: f32, noise: &mut SplitMix64, noise_rms: f64) -> Vec<f32> {
        x.iter()
            .map(|v| {
                let s: f64 = (0..12)
                    .map(|_| (noise.next_u64() >> 11) as f64 / (1u64 << 53) as f64)
                    .sum();
                limit * (v / limit).tanh() + ((s - 6.0) * noise_rms) as f32
            })
            .collect()
    }

    fn common(call: &str) -> Common {
        // a Morse ID's length of tone: three seconds, as a seven-character call at 20 wpm
        let id_audio = (0..samples(3.0))
            .map(|i| 0.1 * (std::f32::consts::TAU * 700.0 * i as f32 / FS as f32).sin())
            .collect();
        Common {
            callsign: call.into(),
            id_audio,
            frame_dbfs: -20.0,
            last_id: None,
            owes_id: false,
        }
    }

    fn run(start_dbfs: f64) -> (Level, Vec<String>) {
        let caller = Caller::new(
            common("KK4ODA"),
            CallerConfig {
                profile: "voice".into(),
                step_s: 0.25,
                start_dbfs,
                ladders: 2,
                probes: 4,
                seed: 9,
            },
        );
        let mut a = Station {
            role: Role::Caller(caller),
            sending: Vec::new(),
            sent: 0,
            heard: 0,
        };
        let mut b = Station {
            role: Role::Answerer(Answerer::new(common("W4MTN"))),
            sending: Vec::new(),
            sent: 0,
            heard: 0,
        };
        let mut log = Vec::new();
        let mut noise = SplitMix64::new(3);
        if let Role::Caller(c) = &mut a.role {
            let outs = c.start(0);
            a.take(outs, &mut log);
        }
        let block = 960;
        for _ in 0..(400 * 50) {
            // each side sends a block (or silence) and hears the other's through the path
            // a station keyed hears nothing of the other: the radios are half duplex
            let emit = |s: &mut Station| -> (Vec<f32>, bool, bool) {
                if s.sent < s.sending.len() {
                    let end = (s.sent + block).min(s.sending.len());
                    let mut out = s.sending[s.sent..end].to_vec();
                    out.resize(block, 0.0);
                    s.sent = end;
                    (out, s.sent >= s.sending.len(), true)
                } else {
                    (vec![0.0; block], false, false)
                }
            };
            let (from_a, a_done, a_keyed) = emit(&mut a);
            let (from_b, b_done, b_keyed) = emit(&mut b);
            let deaf = |heard: Vec<f32>, keyed: bool| if keyed { vec![0.0; block] } else { heard };
            let to_b = deaf(path(&from_a, 0.3, &mut noise, 0.004), b_keyed);
            let to_a = deaf(path(&from_b, 0.3, &mut noise, 0.004), a_keyed);
            let (ha, hb) = (a.heard, b.heard);
            a.heard += block;
            b.heard += block;
            let mut outs_a = match &mut a.role {
                Role::Caller(c) => c.heard(&to_a, ha),
                Role::Answerer(r) => r.heard(&to_a, ha),
            };
            if a_done && let Role::Caller(c) = &mut a.role {
                outs_a.extend(c.sent(a.heard));
            }
            let mut outs_b = match &mut b.role {
                Role::Answerer(r) => r.heard(&to_b, hb),
                Role::Caller(c) => c.heard(&to_b, hb),
            };
            if b_done && let Role::Answerer(r) = &mut b.role {
                outs_b.extend(r.sent(b.heard));
            }
            b.take(outs_b, &mut log);
            if a.take(outs_a, &mut log).is_some() {
                break;
            }
        }
        let Role::Caller(c) = &a.role else {
            unreachable!()
        };
        (c.level(), log)
    }

    #[test]
    fn an_unread_ladder_is_sent_again_twice_at_most() {
        let mut caller = Caller::new(
            common("KK4ODA"),
            CallerConfig {
                profile: "voice".into(),
                step_s: 0.25,
                start_dbfs: -25.0,
                ladders: 2,
                probes: 4,
                seed: 9,
            },
        );
        caller.start(0);
        let report = |class| Report {
            round: 1,
            stage: Stage::Ladder,
            class: Some(class),
            change_db: 3.0,
            clipped: false,
            sndr_db: vec![11.0; 6],
            level_dbfs: vec![-30.0; 6],
            callsign: "W4MTN".into(),
        };
        let said = |outs: &[Out]| {
            outs.iter()
                .any(|o| matches!(o, Out::Say(t) if t.contains("could not be read")))
        };
        for _ in 0..LADDER_RESENDS {
            let outs = caller.take_report(&report(Class::Irregular), 0);
            assert!(said(&outs));
            assert_eq!(caller.round, 1);
            assert!(
                (caller.level().now_dbfs + 25.0).abs() < 1e-9,
                "the level is kept"
            );
        }
        // the third unread ladder is taken as it is, and the test goes on
        let outs = caller.take_report(&report(Class::Irregular), 0);
        assert!(!said(&outs));
        assert_eq!(caller.round, 2);
        // a readable ladder is taken at once, and the count starts again
        let mut r = report(Class::Rising);
        r.round = 2;
        caller.take_report(&r, 0);
        assert_eq!(caller.round, 3);
        assert_eq!(caller.resends, 0);
    }

    #[test]
    fn two_stations_find_the_same_level_from_far_apart_starts() {
        let (low, log_low) = run(-38.0);
        let (high, log_high) = run(-14.0);
        let note = format!("{}\n---\n{}", log_low.join("\n"), log_high.join("\n"));
        eprintln!("{note}");
        // every exchange was answered: 2 ladders and 4 probes, from either start
        for log in [&log_low, &log_high] {
            let answered = log
                .iter()
                .filter(|l| l.starts_with("W4MTN answers"))
                .count();
            assert_eq!(answered, 6, "{note}");
            // and at its first try: the IDs both ends owe at the start cost no exchange
            assert!(!log.iter().any(|l| l.starts_with("No report")), "{note}");
        }
        // the limiter's knee is near 0.3 of full scale: an RMS a crest under it, about
        // −20 dBFS. Both starts end within 3 dB of each other and of that
        assert!(
            (low.now_dbfs - high.now_dbfs).abs() < 3.0,
            "{} {}\n{note}",
            low.now_dbfs,
            high.now_dbfs
        );
        for l in [low, high] {
            assert!(
                (-27.0..=-15.0).contains(&l.now_dbfs),
                "{}\n{note}",
                l.now_dbfs
            );
        }
    }
}
