//! The run thread: plays a plan on the sound card and keys the radio by the card's own clock,
//! or records what the radio hears.
//!
//! One run at a time. The sound card is opened for a run and closed after it, so the station's
//! other programs (the RMS gateway at the mountain) can have it back between tests.

use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

use aetherd::{AudioConfig, AudioIo, Ptt, SerialLine, SerialPtt, SoundCard};
use serde::Serialize;
use serde_json::{Value, json};

use crate::{
    files::{self, WavWriter},
    level::session::Out,
    log::Log,
    plan::{FS, MAX_KEY_S, Plan, phase_at},
    settings::{Keying, Settings},
};

/// What the window shows of the run.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    /// A run is under way.
    pub running: bool,
    /// Which: `send`, `listen`, `key test`, `tone test`.
    pub kind: String,
    /// What is under way within it.
    pub phase: String,
    /// Seconds into it.
    pub elapsed_s: f64,
    /// Its length, seconds.
    pub total_s: f64,
    /// The radio is keyed.
    pub keyed: bool,
    /// The input's level over the last tenth of a second, dBFS RMS.
    pub input_rms_dbfs: f64,
    /// Its loudest sample in that time, dBFS.
    pub input_peak_dbfs: f64,
    /// A run's own reading: the level test's level and exchange.
    pub detail: String,
    /// How the last run ended, in a sentence.
    pub message: String,
    /// It ended badly.
    pub failed: bool,
}

/// The radio's keying line, released when dropped: a run that panics or is stopped never
/// leaves the radio on the air.
pub struct Keyer {
    ptt: Option<Box<dyn Ptt>>,
    keyed: bool,
}

impl Keyer {
    /// The keying the settings name. VOX keys nothing.
    ///
    /// # Errors
    /// The serial port will not open.
    pub fn open(settings: &Settings) -> Result<Self, String> {
        let line = match settings.keying {
            Keying::Vox => {
                return Ok(Self {
                    ptt: None,
                    keyed: false,
                });
            }
            Keying::Rts => SerialLine::Rts,
            Keying::Dtr => SerialLine::Dtr,
        };
        let ptt =
            SerialPtt::open(settings.com_port.trim(), line, false).map_err(|e| e.to_string())?;
        Ok(Self {
            ptt: Some(Box::new(ptt)),
            keyed: false,
        })
    }

    /// A keyer over any [`Ptt`], for the tests.
    #[cfg(test)]
    pub fn over(ptt: Box<dyn Ptt>) -> Self {
        Self {
            ptt: Some(ptt),
            keyed: false,
        }
    }

    fn set(&mut self, keyed: bool) -> Result<(), String> {
        if keyed == self.keyed {
            return Ok(());
        }
        if let Some(ptt) = self.ptt.as_mut() {
            let result = if keyed { ptt.key() } else { ptt.unkey() };
            result.map_err(|e| e.to_string())?;
        }
        self.keyed = keyed;
        Ok(())
    }
}

impl Drop for Keyer {
    fn drop(&mut self) {
        if let Some(ptt) = self.ptt.as_mut() {
            let _ = ptt.unkey();
        }
    }
}

/// How a played plan went.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Played {
    /// Each keying as it happened, in seconds of the plan: key up, key down.
    pub keys: Vec<(f64, f64)>,
    /// The operator stopped it.
    pub stopped: bool,
    /// Why it ended early.
    pub error: Option<String>,
    /// Each time the sound card ran dry while the plan still had samples to play: where, in
    /// seconds of the plan, and how many samples of silence it played. Every one is a hole in
    /// what was sent, and everything after it went out that much later (2026-12-10: holes of
    /// 15–100 ms in the first session on the air, which nothing reported).
    pub starved: Vec<(f64, usize)>,
    /// What the playback stream's own timestamps say it skipped while the plan played.
    pub skipped: aetherd::audio::PlaybackSkips,
}

/// A meter over the input: RMS and peak of the last tenth of a second.
#[derive(Debug, Default)]
struct Meter {
    window: Vec<f32>,
}

impl Meter {
    fn feed(&mut self, x: &[f32]) {
        self.window.extend_from_slice(x);
        let keep = (FS / 10) as usize;
        if self.window.len() > keep {
            let cut = self.window.len() - keep;
            self.window.drain(..cut);
        }
    }

    fn levels(&self) -> (f64, f64) {
        if self.window.is_empty() {
            return (-120.0, -120.0);
        }
        let mean = self
            .window
            .iter()
            .map(|x| f64::from(*x) * f64::from(*x))
            .sum::<f64>()
            / self.window.len() as f64;
        let peak = self.window.iter().fold(0f32, |m, x| m.max(x.abs()));
        (
            10.0 * mean.max(1e-12).log10(),
            20.0 * f64::from(peak).max(1e-6).log10(),
        )
    }
}

/// How far ahead of the card the plan is queued: a second, so a PC that stalls (a remote
/// desktop session, a busy disk) for less than that leaves no hole in what is sent. The key
/// follows the card's clock, not the queue, so a longer queue moves no keying.
const QUEUE_S: f64 = 1.0;

/// A plan being played: what is queued, and whether the key is up, by the card's clock.
pub struct Player {
    plan: Plan,
    base: u64,
    fed: usize,
    margin: usize,
    keyed_at: Option<usize>,
    /// Each keying, in seconds of the plan.
    pub keys: Vec<(f64, f64)>,
}

impl Player {
    /// Queue the plan's start and note where its first sample plays.
    pub fn start(card: &mut dyn AudioIo, plan: Plan) -> Self {
        let fs = f64::from(FS);
        // the key stays up until the last sample has left the card, not just the queue
        let latency = card.output_latency_s().unwrap_or(0.05).clamp(0.0, 0.5);
        let first = ((fs * QUEUE_S) as usize).min(plan.audio.len());
        card.set_playing(true);
        card.playback(&plan.audio[..first]);
        let base = card.drains_at().saturating_sub(first as u64);
        Self {
            plan,
            base,
            fed: first,
            margin: ((latency + 0.06) * fs) as usize,
            keyed_at: None,
            keys: Vec::new(),
        }
    }

    /// The plan's sample now playing.
    #[must_use]
    pub fn position(&self, card: &dyn AudioIo) -> usize {
        card.played().saturating_sub(self.base) as usize
    }

    /// Whether the key is up.
    #[must_use]
    pub fn keyed(&self) -> bool {
        self.keyed_at.is_some()
    }

    /// What is under way.
    #[must_use]
    pub fn phase(&self, card: &dyn AudioIo) -> &str {
        phase_at(&self.plan, self.position(card)).unwrap_or("")
    }

    /// Keep the card fed and the key where the plan wants it. `Ok(true)` once the plan has
    /// played and the key is down.
    ///
    /// # Errors
    /// The radio would not key or unkey, or the key was up too long (it is released).
    pub fn step(&mut self, card: &mut dyn AudioIo, keyer: &mut Keyer) -> Result<bool, String> {
        let fs = f64::from(FS);
        let total = self.plan.audio.len();
        while self.fed < total && (card.queued() as f64) < fs * QUEUE_S {
            let n = (total - self.fed).min(2_400);
            card.playback(&self.plan.audio[self.fed..self.fed + n]);
            self.fed += n;
        }
        if self.fed >= total {
            // the rest is queued: silence after it is the plan's end, not a hole
            card.set_playing(false);
        }
        let now = self.position(card);
        let due = self
            .plan
            .keys
            .iter()
            .any(|k| now >= k.start && now < k.end + self.margin);
        if due && self.keyed_at.is_none() {
            keyer
                .set(true)
                .map_err(|e| format!("The radio would not key: {e}"))?;
            self.keyed_at = Some(now);
        } else if !due && let Some(at) = self.keyed_at {
            keyer
                .set(false)
                .map_err(|e| format!("The radio would not unkey: {e}"))?;
            self.keys.push((at as f64 / fs, now as f64 / fs));
            self.keyed_at = None;
        }
        if let Some(at) = self.keyed_at
            && (now - at) as f64 > MAX_KEY_S * fs
        {
            self.abort(card, keyer);
            return Err(format!(
                "The key was up {MAX_KEY_S} s, the most a run allows; released."
            ));
        }
        Ok(now >= total + self.margin && self.keyed_at.is_none())
    }

    /// Key down now and drop what is queued.
    pub fn abort(&mut self, card: &mut dyn AudioIo, keyer: &mut Keyer) {
        if let Some(at) = self.keyed_at.take() {
            let now = self.position(card);
            let _ = keyer.set(false);
            self.keys
                .push((at as f64 / f64::from(FS), now as f64 / f64::from(FS)));
        }
        card.clear();
    }
}

/// Play `plan` and key over its windows, by the card's clock. `wait` passes a few
/// milliseconds; the tests make it move a simulated card.
pub fn play_plan(
    card: &mut dyn AudioIo,
    keyer: &mut Keyer,
    plan: &Plan,
    stop: &AtomicBool,
    status: &Mutex<Status>,
    wait: &mut dyn FnMut(),
) -> Played {
    let mut outcome = Played::default();
    let mut meter = Meter::default();
    let mut player = Player::start(card, plan.clone());
    let mut starved = card.starved();
    loop {
        if stop.load(Ordering::SeqCst) {
            player.abort(card, keyer);
            outcome.stopped = true;
            break;
        }
        let progress = player.step(card, keyer);
        let now = card.starved();
        if now > starved {
            let at = player.position(card) as f64 / f64::from(FS);
            outcome.starved.push((at, now - starved));
            starved = now;
        }
        meter.feed(&card.capture());
        let _ = card.capture_gap();
        if let Ok(mut s) = status.lock() {
            s.elapsed_s = player.position(card) as f64 / f64::from(FS);
            s.keyed = player.keyed();
            player.phase(card).clone_into(&mut s.phase);
            (s.input_rms_dbfs, s.input_peak_dbfs) = meter.levels();
        }
        match progress {
            Ok(true) => break,
            Ok(false) => {}
            Err(e) => {
                player.abort(card, keyer);
                outcome.error = Some(e);
                break;
            }
        }
        wait();
    }
    outcome.keys = player.keys;
    outcome.skipped = card.playback_skips();
    card.set_playing(false);
    card.clear();
    outcome
}

/// What to run.
pub enum Job {
    /// Play a plan; the JSON is what the run's note file says about it.
    Plan {
        /// `send`, `key test`, `tone test`.
        kind: String,
        /// The plan.
        plan: Plan,
        /// The note's fields.
        note: Value,
        /// The note's file name, or none for a test that leaves no file.
        name: Option<String>,
    },
    /// The level test, at either end: it records everything it hears.
    Level {
        /// The caller or the answerer.
        role: Box<Role>,
        /// The recording's and the record's name, without the extension.
        name: String,
        /// The record's fields.
        note: Value,
    },
    /// Record what the radio hears for this many seconds, or until stopped.
    Listen {
        /// Seconds.
        seconds: f64,
        /// The recording's name, without the extension.
        name: String,
        /// The note's fields.
        note: Value,
    },
}

/// The run thread's owner.
#[derive(Default)]
pub struct Engine {
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Engine {
    /// The status as it stands.
    #[must_use]
    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Whether a run is under way.
    #[must_use]
    pub fn running(&self) -> bool {
        self.status().running
    }

    /// Ask the run to stop. The key goes down at once.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Start `job` on a thread of its own.
    ///
    /// # Errors
    /// A run is already under way.
    pub fn start(
        &self,
        job: Job,
        settings: Settings,
        dir: PathBuf,
        log: Log,
    ) -> Result<(), String> {
        let mut thread = self
            .thread
            .lock()
            .map_err(|_| "The run's state is unreadable.")?;
        if self.running() {
            return Err("A run is under way. Stop it first.".into());
        }
        if let Some(old) = thread.take() {
            let _ = old.join();
        }
        self.stop.store(false, Ordering::SeqCst);
        let (kind, total) = match &job {
            Job::Plan { kind, plan, .. } => (kind.clone(), plan.audio.len() as f64 / f64::from(FS)),
            Job::Listen { seconds, .. } => ("listen".to_owned(), *seconds),
            Job::Level { role, .. } => (role.kind().to_owned(), 0.0),
        };
        if let Ok(mut s) = self.status.lock() {
            *s = Status {
                running: true,
                kind,
                total_s: total,
                phase: "Opening the sound card".into(),
                input_rms_dbfs: -120.0,
                input_peak_dbfs: -120.0,
                ..Status::default()
            };
        }
        let status = Arc::clone(&self.status);
        let stop = Arc::clone(&self.stop);
        *thread = Some(
            std::thread::Builder::new()
                .name("run".into())
                .spawn(move || {
                    let (message, failed) = run(job, &settings, &dir, &log, &status, &stop);
                    log.say(&message);
                    if let Ok(mut s) = status.lock() {
                        s.running = false;
                        s.keyed = false;
                        s.phase.clear();
                        s.message = message;
                        s.failed = failed;
                    }
                })
                .map_err(|e| format!("The run would not start: {e}"))?,
        );
        Ok(())
    }
}

fn open_card(settings: &Settings) -> Result<SoundCard, String> {
    SoundCard::open(&AudioConfig {
        input: settings.input.clone(),
        output: settings.output.clone(),
        sample_rate: FS,
        max_backlog_s: 10.0,
        max_playback_s: 5.0,
    })
    .map_err(|e| format!("The sound card would not open: {e}"))
}

fn run(
    job: Job,
    settings: &Settings,
    dir: &std::path::Path,
    log: &Log,
    status: &Mutex<Status>,
    stop: &AtomicBool,
) -> (String, bool) {
    let mut card = match open_card(settings) {
        Ok(card) => card,
        Err(e) => return (e, true),
    };
    log.say(format!("sound card: {}", card.description));
    match job {
        Job::Plan {
            kind,
            plan,
            note,
            name,
        } => {
            let mut keyer = match Keyer::open(settings) {
                Ok(k) => k,
                Err(e) => return (format!("The keying line would not open: {e}"), true),
            };
            log.say(format!(
                "{kind}: started, {:.1} s",
                plan.audio.len() as f64 / f64::from(FS)
            ));
            let started = files::rfc3339_now();
            let played = play_plan(&mut card, &mut keyer, &plan, stop, status, &mut || {
                std::thread::sleep(Duration::from_millis(4));
            });
            drop(keyer);
            for (on, off) in &played.keys {
                log.say(format!(
                    "{kind}: keyed {on:.3} to {off:.3} s ({:.2} s)",
                    off - on
                ));
            }
            if let Some(name) = name {
                let zero = plan.sequence_at.map(|z| z as f64 / f64::from(FS));
                let sequence_keys: Vec<Value> = zero.map_or_else(Vec::new, |z| {
                    played
                        .keys
                        .iter()
                        .filter(|(on, _)| *on >= z - 1.0)
                        .map(|(on, off)| json!({"key_s": on - z, "unkey_s": off - z}))
                        .collect()
                });
                let mut doc = note;
                doc["started"] = json!(started);
                doc["output_latency_s"] = json!(card.output_latency_s());
                doc["keys_s"] = json!(played.keys);
                doc["sequence_at_s"] = json!(zero);
                doc["transmissions"] = json!(sequence_keys);
                doc["stopped"] = json!(played.stopped);
                doc["error"] = json!(played.error);
                doc["starved"] = json!(starved_json(&played.starved, zero));
                doc["starved_ms"] = json!(starved_ms(&played.starved));
                doc["playback_skips"] = json!({
                    "skipped": played.skipped.skipped,
                    "skipped_s": played.skipped.skipped_s,
                    "largest_s": played.skipped.largest_s,
                    "repeated": played.skipped.repeated,
                    "repeated_s": played.skipped.repeated_s,
                });
                if let Err(e) = files::write_json(&dir.join(format!("{name}.json")), &doc) {
                    return (format!("The run's note would not save: {e}"), true);
                }
            }
            let dry = dry_note(&played.starved);
            if !dry.is_empty() {
                log.say(format!("{kind}:{dry}"));
            }
            match (&played.error, played.stopped) {
                (Some(e), _) => (e.clone(), true),
                (None, true) => (format!("{kind}: stopped; the key is down.{dry}"), false),
                (None, false) => (format!("{kind}: done.{dry}"), false),
            }
        }
        Job::Listen {
            seconds,
            name,
            note,
        } => listen(&mut card, seconds, dir, &name, note, status, stop),
        Job::Level { role, name, note } => {
            let mut keyer = match Keyer::open(settings) {
                Ok(k) => k,
                Err(e) => return (format!("The keying line would not open: {e}"), true),
            };
            let mut role = *role;
            level_test(
                &mut card, &mut keyer, &mut role, dir, &name, note, log, status, stop,
            )
        }
    }
}

/// The holes as the run's note keeps them: in seconds of the sequence when there is one (of the
/// plan otherwise), and milliseconds.
fn starved_json(starved: &[(f64, usize)], zero: Option<f64>) -> Vec<Value> {
    starved
        .iter()
        .map(|(at, n)| {
            json!({
                "at_s": at - zero.unwrap_or(0.0),
                "ms": *n as f64 * 1000.0 / f64::from(FS),
            })
        })
        .collect()
}

fn starved_ms(starved: &[(f64, usize)]) -> f64 {
    starved.iter().map(|(_, n)| *n as f64).sum::<f64>() * 1000.0 / f64::from(FS)
}

/// What the operator is told about holes, after the run's own sentence; empty for none.
fn dry_note(starved: &[(f64, usize)]) -> String {
    match starved.len() {
        0 => String::new(),
        n => format!(
            " The sound card ran dry {n} time{} ({:.0} ms of silence in what was sent): \
             leave this PC alone while a run plays.",
            if n == 1 { "" } else { "s" },
            starved_ms(starved)
        ),
    }
}

/// A level test's end, either one.
pub enum Role {
    /// The station whose level is calibrated.
    Caller(crate::level::session::Caller),
    /// The far station.
    Answerer(crate::level::session::Answerer),
}

impl Role {
    fn kind(&self) -> &'static str {
        match self {
            Self::Caller(_) => "level test",
            Self::Answerer(_) => "answering level tests",
        }
    }

    fn heard(&mut self, block: &[f32], at: usize) -> Vec<Out> {
        match self {
            Self::Caller(c) => c.heard(block, at),
            Self::Answerer(a) => a.heard(block, at),
        }
    }

    fn sent(&mut self, now: usize) -> Vec<Out> {
        match self {
            Self::Caller(c) => c.sent(now),
            Self::Answerer(a) => a.sent(now),
        }
    }

    fn stop(&mut self, now: usize) -> Vec<Out> {
        match self {
            Self::Caller(c) => c.stop(now),
            Self::Answerer(a) => a.stop(now),
        }
    }

    fn detail(&self) -> String {
        match self {
            Self::Caller(c) => c.detail(),
            Self::Answerer(a) => a.detail(),
        }
    }
}

/// Key-up silence before a level test's transmission, and the tail after it.
const LEVEL_KEY_UP_S: f64 = 0.5;
const LEVEL_TAIL_S: f64 = 0.3;

fn transmission(audio: &[f32], what: &str) -> Plan {
    let up = (LEVEL_KEY_UP_S * f64::from(FS)) as usize;
    let tail = (LEVEL_TAIL_S * f64::from(FS)) as usize;
    let mut all = vec![0.0; up];
    all.extend_from_slice(audio);
    all.extend(vec![0.0; tail]);
    let end = all.len();
    all.extend(vec![0.0; (0.2 * f64::from(FS)) as usize]);
    Plan {
        audio: all,
        keys: vec![crate::plan::KeyWindow { start: 0, end }],
        phases: vec![crate::plan::Phase {
            start: 0,
            end,
            label: what.to_owned(),
        }],
        sequence_at: None,
    }
}

/// Run a level test's end until it finishes or is stopped: everything it hears goes to a WAV,
/// every exchange to its record.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
fn level_test(
    card: &mut SoundCard,
    keyer: &mut Keyer,
    role: &mut Role,
    dir: &std::path::Path,
    name: &str,
    note: Value,
    log: &Log,
    status: &Mutex<Status>,
    stop: &AtomicBool,
) -> (String, bool) {
    let mut writer = match WavWriter::create(&dir.join(format!("{name}.wav")), FS) {
        Ok(w) => w,
        Err(e) => return (format!("The recording would not open: {e}"), true),
    };
    let started = files::rfc3339_now();
    let mut meter = Meter::default();
    let mut captured = 0usize;
    let mut records: Vec<Value> = Vec::new();
    let mut queue: std::collections::VecDeque<(Vec<f32>, String)> =
        std::collections::VecDeque::new();
    let mut player: Option<(Player, String)> = None;
    let mut finished: Option<String> = None;
    let mut stopping = false;
    let mut error: Option<String> = None;
    let mut outs: Vec<Out> = match role {
        Role::Caller(c) => c.start(0),
        Role::Answerer(_) => Vec::new(),
    };
    let mut dry_before = card.starved();
    let mut holes: Vec<Value> = Vec::new();
    loop {
        if stop.load(Ordering::SeqCst) && !stopping {
            // the first Stop ends the test and sends the closing ID; a second ends it at once
            stopping = true;
            stop.store(false, Ordering::SeqCst);
            if let Some((mut p, _)) = player.take() {
                p.abort(card, keyer);
            }
            queue.clear();
            outs.extend(role.stop(captured));
        } else if stop.load(Ordering::SeqCst) {
            if let Some((mut p, _)) = player.take() {
                p.abort(card, keyer);
            }
            finished.get_or_insert_with(|| "Stopped; the key is down.".into());
            break;
        }
        let x = card.capture();
        let gap = card.capture_gap();
        let mut block = vec![0.0f32; gap];
        block.extend(&x);
        if let Err(e) = writer.write(&block) {
            error = Some(format!("The recording stopped: {e}"));
            break;
        }
        meter.feed(&x);
        outs.extend(role.heard(&block, captured));
        captured += block.len();
        for out in outs.drain(..) {
            match out {
                Out::Transmit { audio, what } => queue.push_back((audio, what)),
                Out::Say(text) => log.say(text),
                Out::Record(mut value) => {
                    value["recording_at_s"] = json!(captured as f64 / f64::from(FS));
                    records.push(value);
                }
                Out::Finished(text) => finished = Some(text),
            }
        }
        if player.is_none()
            && let Some((audio, what)) = queue.pop_front()
        {
            player = Some((Player::start(card, transmission(&audio, &what)), what));
        }
        if let Some((p, what)) = player.as_mut() {
            let stepped = p.step(card, keyer);
            // a hole in what this station sends spoils the step the far station measures
            let now = card.starved();
            if now > dry_before {
                let ms = (now - dry_before) as f64 * 1000.0 / f64::from(FS);
                log.say(format!(
                    "The sound card ran dry during {what}: {ms:.0} ms of silence sent."
                ));
                holes.push(json!({
                    "at_s": captured as f64 / f64::from(FS),
                    "ms": ms,
                    "during": what.clone(),
                }));
                dry_before = now;
            }
            match stepped {
                Ok(true) => {
                    player = None;
                    outs.extend(role.sent(captured));
                }
                Ok(false) => {}
                Err(e) => {
                    error = Some(e);
                    break;
                }
            }
        }
        if let Some(failure) = card.failure() {
            error = Some(failure);
            break;
        }
        if let Ok(mut s) = status.lock() {
            s.elapsed_s = captured as f64 / f64::from(FS);
            s.keyed = player.as_ref().is_some_and(|(p, _)| p.keyed());
            s.phase = player
                .as_ref()
                .map_or_else(|| "Listening".to_owned(), |(_, what)| what.clone());
            s.detail = role.detail();
            (s.input_rms_dbfs, s.input_peak_dbfs) = meter.levels();
        }
        if finished.is_some() && player.is_none() && queue.is_empty() && outs.is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    if let Some((mut p, _)) = player.take() {
        p.abort(card, keyer);
    }
    let seconds = writer.seconds(FS);
    if let Err(e) = writer.finish(FS) {
        error.get_or_insert(format!("The recording did not close: {e}"));
    }
    let mut doc = note;
    doc["started"] = json!(started);
    doc["seconds"] = json!(seconds);
    doc["exchanges"] = json!(records);
    doc["starved"] = json!(holes);
    let skips = card.capture_skips();
    doc["capture_skips"] = json!({
        "lost": skips.lost, "lost_s": skips.lost_s, "largest_s": skips.largest_s,
        "padded": skips.padded, "padded_s": skips.padded_s,
    });
    doc["outcome"] = json!(error.clone().or_else(|| finished.clone()));
    if let Err(e) = files::write_json(&dir.join(format!("{name}.json")), &doc) {
        error.get_or_insert(format!("The record would not save: {e}"));
    }
    match error {
        Some(e) => (e, true),
        None => (
            finished.unwrap_or_else(|| "Level test ended.".into()),
            false,
        ),
    }
}

fn listen(
    card: &mut SoundCard,
    seconds: f64,
    dir: &std::path::Path,
    name: &str,
    note: Value,
    status: &Mutex<Status>,
    stop: &AtomicBool,
) -> (String, bool) {
    let wav = dir.join(format!("{name}.wav"));
    let mut writer = match WavWriter::create(&wav, FS) {
        Ok(w) => w,
        Err(e) => return (format!("The recording would not open: {e}"), true),
    };
    let started = files::rfc3339_now();
    let mut meter = Meter::default();
    let mut lost = 0usize;
    let mut error = None;
    if let Ok(mut s) = status.lock() {
        "Recording".clone_into(&mut s.phase);
    }
    while writer.seconds(FS) < seconds && !stop.load(Ordering::SeqCst) {
        let x = card.capture();
        let gap = card.capture_gap();
        if gap > 0 {
            lost += gap;
            if let Err(e) = writer.write(&vec![0.0; gap]) {
                error = Some(e);
                break;
            }
        }
        if let Err(e) = writer.write(&x) {
            error = Some(e);
            break;
        }
        meter.feed(&x);
        if let Some(failure) = card.failure() {
            error = Some(std::io::Error::other(failure));
            break;
        }
        if let Ok(mut s) = status.lock() {
            s.elapsed_s = writer.seconds(FS);
            (s.input_rms_dbfs, s.input_peak_dbfs) = meter.levels();
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let recorded = writer.seconds(FS);
    let (peak, rms) = writer.levels_dbfs();
    if let Err(e) = writer.finish(FS) {
        error.get_or_insert(e);
    }
    let mut doc = note;
    doc["started"] = json!(started);
    doc["seconds"] = json!(recorded);
    doc["peak_dbfs"] = json!(peak);
    doc["rms_dbfs"] = json!(rms);
    doc["lost_samples"] = json!(lost);
    let skips = card.capture_skips();
    doc["capture_skips"] = json!({
        "lost": skips.lost,
        "lost_s": skips.lost_s,
        "largest_s": skips.largest_s,
        "padded": skips.padded,
        "padded_s": skips.padded_s,
        "repeated": skips.repeated,
        "repeated_s": skips.repeated_s,
        "small_s": skips.small_s,
    });
    if let Err(e) = files::write_json(&dir.join(format!("{name}.json")), &doc) {
        error.get_or_insert(e);
    }
    match error {
        Some(e) => (format!("The recording stopped: {e}"), true),
        None => (
            format!(
                "Recorded {recorded:.0} s to {name}.wav: peak {peak:.1} dBFS{}.",
                if peak > -0.5 {
                    ", clipping: turn the receive audio down"
                } else {
                    ""
                }
            ),
            false,
        ),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use aetherd::PttError;

    use super::*;
    use crate::plan::{KeyWindow, Phase};

    /// A sound card whose clock moves only when the test says.
    #[derive(Default)]
    struct Fake {
        queue: VecDeque<f32>,
        played: u64,
        heard: Vec<f32>,
        changes: Vec<(bool, u64)>,
        playing: bool,
        starved: usize,
    }

    type Shared = Arc<Mutex<Fake>>;

    struct Card(Shared);

    impl AudioIo for Card {
        fn capture(&mut self) -> Vec<f32> {
            Vec::new()
        }
        fn playback(&mut self, samples: &[f32]) {
            self.0.lock().unwrap().queue.extend(samples);
        }
        fn queued(&self) -> usize {
            self.0.lock().unwrap().queue.len()
        }
        fn dropped(&self) -> usize {
            0
        }
        fn played(&self) -> u64 {
            self.0.lock().unwrap().played
        }
        fn drains_at(&self) -> u64 {
            let f = self.0.lock().unwrap();
            f.played + f.queue.len() as u64
        }
        fn output_latency_s(&self) -> Option<f64> {
            Some(0.02)
        }
        fn set_playing(&mut self, playing: bool) {
            self.0.lock().unwrap().playing = playing;
        }
        fn starved(&self) -> usize {
            self.0.lock().unwrap().starved
        }
        fn clear(&mut self) {
            self.0.lock().unwrap().queue.clear();
        }
    }

    /// Keying that writes down the card's clock at each change.
    struct Line(Shared);

    impl Ptt for Line {
        fn key(&mut self) -> Result<(), PttError> {
            let mut f = self.0.lock().unwrap();
            let at = f.played;
            f.changes.push((true, at));
            Ok(())
        }
        fn unkey(&mut self) -> Result<(), PttError> {
            let mut f = self.0.lock().unwrap();
            let at = f.played;
            f.changes.push((false, at));
            Ok(())
        }
        fn describe(&self) -> String {
            "test".into()
        }
    }

    /// The card plays `n` samples of whatever is queued, silence when nothing is.
    fn advance(fake: &Shared, n: usize) {
        let mut f = fake.lock().unwrap();
        for _ in 0..n {
            let x = if let Some(x) = f.queue.pop_front() {
                x
            } else {
                if f.playing {
                    f.starved += 1;
                }
                0.0
            };
            f.heard.push(x);
            f.played += 1;
        }
    }

    fn plan() -> Plan {
        let n = FS as usize * 3;
        Plan {
            audio: (0..n)
                .map(|i| if i % 2 == 0 { 0.1 } else { -0.1 })
                .collect(),
            keys: vec![
                KeyWindow {
                    start: 24_000,
                    end: 48_000,
                },
                KeyWindow {
                    start: 72_000,
                    end: 120_000,
                },
            ],
            phases: vec![Phase {
                start: 24_000,
                end: 48_000,
                label: "one".into(),
            }],
            sequence_at: None,
        }
    }

    #[test]
    fn the_key_follows_the_cards_clock_and_outlasts_its_latency() {
        let fake: Shared = Arc::new(Mutex::new(Fake {
            played: 1_000,
            ..Fake::default()
        }));
        let mut card = Card(Arc::clone(&fake));
        let mut keyer = Keyer::over(Box::new(Line(Arc::clone(&fake))));
        let status = Mutex::new(Status::default());
        let stop = AtomicBool::new(false);
        let clock = Arc::clone(&fake);
        let mut wait = move || advance(&clock, 120);
        let p = plan();
        let played = play_plan(&mut card, &mut keyer, &p, &stop, &status, &mut wait);
        drop(keyer);
        assert_eq!(played.error, None);
        assert_eq!(played.keys.len(), 2);
        let f = fake.lock().unwrap();
        // the keyer's drop releases once more; the first four changes are the run's
        let changes = &f.changes;
        let base = 1_000u64;
        // keyed within one step of the window's start, released after its end plus latency
        assert!(changes[0].0 && changes[0].1 >= base + 24_000 && changes[0].1 < base + 24_200);
        let margin = ((0.02 + 0.06) * 48_000.0) as u64;
        assert!(!changes[1].0 && changes[1].1 >= base + 48_000 + margin);
        assert!(changes[1].1 < base + 48_000 + margin + 200);
        assert!(changes[2].0 && changes[2].1 >= base + 72_000);
        // every sample of the plan was played, in order
        assert_eq!(
            f.heard.iter().filter(|x| x.abs() > 0.05).count(),
            p.audio.len()
        );
    }

    #[test]
    fn a_card_that_runs_dry_is_reported_where_and_for_how_long() {
        let fake: Shared = Arc::new(Mutex::new(Fake::default()));
        let mut card = Card(Arc::clone(&fake));
        let mut keyer = Keyer::over(Box::new(Line(Arc::clone(&fake))));
        let status = Mutex::new(Status::default());
        let stop = AtomicBool::new(false);
        let clock = Arc::clone(&fake);
        let mut steps = 0;
        // the PC stalls once, a second into the plan, for what is queued and 30 ms more
        let mut wait = move || {
            steps += 1;
            let n = if steps == 400 {
                clock.lock().unwrap().queue.len() + (f64::from(FS) * 0.03) as usize
            } else {
                120
            };
            advance(&clock, n);
        };
        let played = play_plan(&mut card, &mut keyer, &plan(), &stop, &status, &mut wait);
        assert_eq!(played.error, None);
        assert_eq!(played.starved.len(), 1, "{:?}", played.starved);
        let (at, n) = played.starved[0];
        assert_eq!(n, (f64::from(FS) * 0.03) as usize);
        assert!((at - 1.0).abs() < 0.1 + QUEUE_S + 0.03, "{at}");
        // the silence after the last sample is the plan's end, not a hole
        assert!(!fake.lock().unwrap().playing);
        assert!(dry_note(&played.starved).contains("ran dry 1 time (30 ms"));
    }

    #[test]
    fn a_clean_run_reports_no_hole() {
        let fake: Shared = Arc::new(Mutex::new(Fake::default()));
        let mut card = Card(Arc::clone(&fake));
        let mut keyer = Keyer::over(Box::new(Line(Arc::clone(&fake))));
        let status = Mutex::new(Status::default());
        let stop = AtomicBool::new(false);
        let clock = Arc::clone(&fake);
        let mut wait = move || advance(&clock, 120);
        let played = play_plan(&mut card, &mut keyer, &plan(), &stop, &status, &mut wait);
        assert!(played.starved.is_empty(), "{:?}", played.starved);
        assert_eq!(dry_note(&played.starved), "");
    }

    #[test]
    fn a_stopped_run_takes_the_key_down() {
        let fake: Shared = Arc::new(Mutex::new(Fake::default()));
        let mut card = Card(Arc::clone(&fake));
        let mut keyer = Keyer::over(Box::new(Line(Arc::clone(&fake))));
        let status = Mutex::new(Status::default());
        let stop = Arc::new(AtomicBool::new(false));
        let clock = Arc::clone(&fake);
        let stopper = Arc::clone(&stop);
        let mut wait = move || {
            advance(&clock, 480);
            if clock.lock().unwrap().played > 30_000 {
                stopper.store(true, Ordering::SeqCst);
            }
        };
        let played = play_plan(&mut card, &mut keyer, &plan(), &stop, &status, &mut wait);
        assert!(played.stopped);
        assert_eq!(played.keys.len(), 1);
        let f = fake.lock().unwrap();
        assert_eq!(
            f.changes.last().map(|c| c.0),
            Some(false),
            "{:?}",
            f.changes
        );
    }
}
