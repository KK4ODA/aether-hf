//! Session recordings: the audio the radio delivered, and what the modem made of it.
//!
//! Field validation (roadmap Phase 6) is built on recorded sessions. A recording is two
//! files with one name: a mono 16-bit WAV of everything the sound card captured — the
//! channel as this station heard it, at the modem's own 48 kHz — and a JSON sidecar saying
//! what the modem did with it: every frame it found, with mode, SNR, offset and whether it
//! decoded; every session event; when the transmitter was keyed; the counters at the end;
//! and whatever the operator wrote down about the band and the other station.
//!
//! What is *not* recorded is the audio this station played. The WAV is for replaying the
//! receiver, and the sidecar says what was sent and when; a stereo capture-and-playback
//! file would double the size for an analysis nobody has asked for yet.
//!
//! The WAV's header is patched every few seconds so a daemon that dies mid-session leaves a
//! file that plays, and the sidecar is rewritten on the same schedule so the story survives
//! the same failure. A thread of its own does the writing ([`crate::record_writer`], ADR-0168):
//! the run loop never waits for the disk.

use std::{
    io::Write as _,
    path::{Path, PathBuf},
};

use aether_link::frames::DataKind;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The sidecar's `format` field: bumped when its shape or the meaning of its numbers changes
/// — `/3` since the fast kinds (ADR-0014) put four more rungs on the 2 300 Hz ladder, `/4`
/// since the narrow middle kinds (ADR-0015) put two more on the 500 Hz one, so a mode number
/// means another frame there than in an earlier sidecar, `/5` since tone4x100-93 (ADR-0081)
/// took the 500 Hz rung 4 from QPSK ⅓.
pub const FORMAT: &str = "aether-hf-session/5";

/// The formats the replay reads ([`crate::replay`]): this one, and `/4`, whose only difference
/// is what a 500 Hz rung 4 names — the replay decodes the audio afresh, and a QPSK ⅓ frame, on
/// no rung of the ladder now, replays as the station drops it.
pub const READS: [&str; 2] = [FORMAT, "aether-hf-session/4"];

/// One frame the receiver found, as the sidecar records it.
///
/// Its flags are independent facts a reading of the sidecar asks one at a time.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameRecord {
    /// Seconds since the recording started, by the station's audio clock.
    pub t_s: f64,
    /// `data` or `control`.
    pub kind: String,
    /// The rung of the air's ladder a DATA frame was sent at — the tone floor's two, then
    /// the OFDM modes (ADR-0013) — or 0 for a control frame. A `/1` sidecar numbered the
    /// OFDM modes (`tools/field_ingest.py` maps them onto the ladder).
    pub mode: usize,
    /// Redundancy version.
    pub rv: u8,
    /// Signal to noise, 3 kHz reference.
    pub snr_3k_db: f64,
    /// Carrier offset the receiver removed. `null` when the acquisition was a probable
    /// noise trigger (see `confidence`): its offset would be the correlator on noise.
    #[serde(default)]
    pub cfo_hz: Option<f64>,
    /// Mode-chip confidence of the acquisition; below about 1.3 is a guess, and a
    /// non-decoding frame that low is a noise trigger rather than a real signal. Only a
    /// DATA frame carries chips, so a CONTROL frame always reports 1.0 here.
    #[serde(default)]
    pub confidence: f64,
    /// How far above its acceptance threshold acquisition saw the preamble; 1.0 is exactly
    /// at it. Unlike `confidence` this is defined for a control frame too, so it is what
    /// tells a real connect, poll or acknowledgement from a noise trigger. Absent from a
    /// sidecar written before beta.32, which reads as 0.
    #[serde(default)]
    pub detect_confidence: f64,
    /// Whether the payload came through.
    pub decoded: bool,
    /// Payload length when it did.
    pub bytes: usize,
    /// For a control frame that decoded, what it said — kind, flags, base, bitmap, mode.
    /// Protocol, not traffic: a data frame's payload is never recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<String>,
    /// Where the frame started and ended on the recording's clock — `t_s` is when it was
    /// reported, after its end — so a frame can be placed against the key's release
    /// (`tools/turnaround_plot.py`). Absent from a sidecar written before beta.76.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_s: Option<f64>,
    /// See [`FrameRecord::start_s`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_s: Option<f64>,
    /// How many more frames of its burst an ordinary data frame said follow it (ADR-0041);
    /// absent for control and tone frames, and from a sidecar written before beta.80.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follows: Option<u8>,
    /// The sound card's capture reported skipping audio inside the frame (ADR-0076): written
    /// only when it did.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub capture_skip: bool,
    /// What of the path's echo a tone frame of the floor's own kinds showed (ADR-0087,
    /// `aether_phy::tone::echo_share`); absent for every other frame, and from a sidecar
    /// written before beta.119.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echo: Option<f64>,
    /// A fast tone frame's data tones (ADR-0147 §8): each one's audio frequency as it arrived,
    /// hertz, to a tenth, and the noise per bin read on it, dB, to a hundredth
    /// ([`data_tones`]); absent for every other frame, and from a sidecar written before
    /// beta.196.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_noise: Option<Vec<[f64; 2]>>,
    /// A session data frame's sequence number: its header's when it decoded, the one the engine
    /// gave it by its slot when it did not (what its copies are combined under,
    /// `aether_link::DataHeard`); a measurement frame's index in its transmission. Absent for any
    /// other frame, and from a sidecar written before beta.122 — `tools/rung_reading.py` then
    /// reconstructs it from the sends and the acknowledgements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u8>,
    /// A measurement frame (ADR-0077): written only when it is one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub measure: bool,
    /// The engine combined the frame with copies of its block it held (HARQ): written only when
    /// it did.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub combined: bool,
    /// And the combination decoded — the block came by combining, not by this copy alone, which
    /// `decoded` (the copy's own decode) cannot say: written only when it did.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rescued: bool,
}

/// A fast tone frame's data tones as a sidecar keeps them: each tone's audio frequency, hertz,
/// to a tenth, and its noise per bin, dB, to a hundredth (ADR-0147 §8).
#[must_use]
pub fn data_tones(tones: &[(f64, f64)]) -> Vec<[f64; 2]> {
    tones
        .iter()
        .map(|&(hz, noise)| {
            [
                (hz * 10.0).round() / 10.0,
                (1000.0 * noise.max(1e-30).log10()).round() / 100.0,
            ]
        })
        .collect()
}

impl FrameRecord {
    /// What the engine made of the frame: the sequence number it filed a frame that did not
    /// decode under, and whether copies combined into it.
    pub const fn note_engine(&mut self, heard: aether_link::DataHeard) {
        if self.seq.is_none() {
            self.seq = heard.seq;
        }
        self.combined = heard.combined;
        self.rescued = heard.rescued;
    }
}

/// A session's control frame, read as its session counts: a session of two stations with the
/// dense rungs counts to twelve in the same bits (ADR-0165), and `long` one of R1's rooms reads
/// its last room index as fifteen frames (ADR-0170).
///
/// # Errors
/// If the payload is short.
pub fn decode_control(
    payload: &[u8],
    fast: bool,
    long: bool,
) -> Result<aether_link::GrantFrame, aether_link::frames::FrameError> {
    if fast {
        aether_link::GrantFrame::decode_fast(payload, long)
    } else {
        aether_link::GrantFrame::decode(payload)
    }
}

/// A decoded control frame in a few words, for the sidecar and the replay listing. `fast` says
/// how its session counts and `long` its rooms ([`decode_control`]).
#[must_use]
pub fn describe_control(payload: &[u8], fast: bool, long: bool) -> Option<String> {
    if let Ok(ident) = aether_link::frames::IdentFrame::decode(payload) {
        // a station's identifier in the data signal (ADR-0127)
        return Some(format!(
            "Ident {}{}",
            ident.text,
            if ident.more { " more" } else { "" }
        ));
    }
    if let Ok(accept) = aether_link::frames::AcceptFrame::decode(payload) {
        // a call's acceptance (protocol 13, ADR-0126)
        return Some(format!(
            "Accept session {} caller {} level {} snr {} bandwidth {} version {}{}",
            accept.session,
            accept.caller,
            accept.level,
            accept.snr_db.map_or("-".to_owned(), |s| format!("{s:.0}")),
            accept.bandwidth,
            accept.version,
            if accept.compression {
                " compression"
            } else {
                ""
            },
        ));
    }
    let frame = decode_control(payload, fast, long).ok()?;
    Some(format!(
        "{:?} session {} count {}{} level {} base {} bitmap {:#06x} missed {} n {}{} snr {}{}{}{}{}",
        frame.kind,
        frame.session,
        frame.count,
        if frame.data_floor {
            " on the floor"
        } else {
            ""
        },
        frame.level,
        frame.base,
        frame.bitmap,
        // frames of the other's last transmission this station never detected (protocol 12,
        // ADR-0099), "-" when it read no count for it
        if frame.missed == aether_link::frames::MISSED_UNKNOWN {
            "-".to_owned()
        } else {
            frame.missed.to_string()
        },
        frame.n,
        if frame.slot_floor { " slot floor" } else { "" },
        frame.snr_db.map_or("-".to_owned(), |s| format!("{s:.0}")),
        if frame.fam { " fam floor" } else { "" },
        if frame.flag { " flag" } else { "" },
        if frame.ident { " ident" } else { "" },
        if frame.measure { " measure" } else { "" },
    ))
}

/// Seconds to the millisecond: four readings a second for an hour, written every five seconds,
/// are no place for seventeen digits each.
fn millis(t: f64) -> f64 {
    (t * 1000.0).round() / 1000.0
}

/// A recording in progress.
#[derive(Debug)]
pub struct Recording {
    wav: PathBuf,
    sidecar: PathBuf,
    writer: crate::record_writer::Writer,
    sample_rate: u32,
    /// Samples the recording holds, silence put in for lost audio included.
    samples: u64,
    /// Samples dropped since the queue was last open to audio, to be written as silence.
    lost: u64,
    /// Where the loss under way began, in samples.
    lost_from: u64,
    /// Every sample lost to a slow disk.
    lost_total: u64,
    /// Samples written at the last header patch.
    patched_at: u64,
    started: String,
    /// The station clock when the recording began, so `t_s` starts at zero.
    t0: f64,
    frames: Vec<FrameRecord>,
    sent: Vec<SentRecord>,
    events: Vec<Value>,
    /// What the radio said of itself while recording: its S-meter, its dial, its settings.
    radio: RadioTrack,
    /// What the busy detector had learned when the recording began ([`crate::busy::BusyState`]).
    busy_state: Option<crate::busy::BusyState>,
    /// What it said four times a second: `[t_s, level, floor, drawn, gain, busy]`.
    busy_readings: Vec<Value>,
    /// The station clock of the next busy reading kept.
    next_busy_reading: f64,
    /// Who and what: callsigns, settings, the operator's notes.
    meta: Value,
}

/// What a recording keeps of the radio's own readings, read in the background while it runs
/// (the busy detector's investigation: the S-meter follows the AGC itself, and a change of
/// dial or setting explains a change of level the audio alone cannot).
#[derive(Debug, Default)]
struct RadioTrack {
    /// The scale the S-meter readings are on.
    meter_scale: Option<&'static str>,
    /// `[t_s, reading]`.
    meter: Vec<[f64; 2]>,
    /// `[t_s, hertz]`, the first reading and every change.
    dial: Vec<(f64, u64)>,
    /// The first reading of each setting and every change.
    settings: Vec<Value>,
}

/// One frame this station put on the air.
///
/// A sidecar recorded only what the station *heard*, which leaves half of a two-sided
/// analysis to guesswork: with both stations' recordings in hand you can see every frame
/// that arrived and none of the frames that were sent, so a burst that decoded nowhere is
/// indistinguishable from a burst that was never transmitted — and the mode it went out on,
/// which is usually the question, is not recoverable at all. OTA-2 turned on exactly that
/// gap (`field/OTA-2-FINDINGS.md`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SentRecord {
    /// Seconds since the recording started, by the station's audio clock.
    pub t_s: f64,
    /// `data` or `control`.
    pub kind: String,
    /// Mode index it was modulated at.
    pub mode: usize,
    /// Redundancy version.
    pub rv: u8,
    /// Whether it went out on the floor family's layout (ADR-0009).
    pub floor: bool,
    /// Payload length.
    pub bytes: usize,
    /// A session data frame's sequence number, or a measurement frame's index in its
    /// transmission: which block a copy is of, which a sidecar written before beta.122 leaves to
    /// be reconstructed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seq: Option<u8>,
    /// A measurement frame (ADR-0077): written only when it is one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub measure: bool,
    /// A piece of its block (ADR-0086): written only when it is one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub piece: bool,
}

impl SentRecord {
    /// What a recording keeps of a frame put on the air at `t_s`.
    #[must_use]
    pub fn of(frame: &aether_link::TxFrame, t_s: f64) -> Self {
        let header = match frame.container {
            aether_link::Container::Data => aether_link::frames::decode_data(&frame.payload)
                .ok()
                .map(|(header, _)| header)
                .filter(|h| matches!(h.kind, DataKind::Data | DataKind::Measure)),
            aether_link::Container::Control => None,
        };
        Self {
            t_s,
            kind: match frame.container {
                aether_link::Container::Data => "data".to_owned(),
                aether_link::Container::Control => "control".to_owned(),
            },
            mode: frame.mode,
            rv: frame.rv,
            floor: frame.floor,
            bytes: frame.payload.len(),
            seq: header.map(|h| h.seq),
            measure: header.is_some_and(|h| h.kind == DataKind::Measure),
            piece: header.is_some_and(|h| h.piece.is_some()),
        }
    }
}

/// A decoded frame's sequence number and whether it is a measurement frame, when it is a session
/// data frame or a measurement frame ([`FrameRecord::seq`]).
#[must_use]
pub fn data_seq(payload: Option<&[u8]>) -> (Option<u8>, bool) {
    payload
        .and_then(|p| aether_link::frames::decode_data(p).ok())
        .filter(|(h, _)| matches!(h.kind, DataKind::Data | DataKind::Measure))
        .map_or((None, false), |(h, _)| {
            (Some(h.seq), h.kind == DataKind::Measure)
        })
}

/// What `stop` reports.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    /// The audio file.
    pub wav: PathBuf,
    /// The sidecar.
    pub sidecar: PathBuf,
    /// Length of the audio.
    pub seconds: f64,
    /// Frames the receiver found.
    pub frames: usize,
    /// Of those, frames that decoded.
    pub decoded: usize,
}

/// How often the header and sidecar are refreshed, in samples (five seconds at 48 kHz).
const PATCH_EVERY: u64 = 5 * 48_000;

impl Recording {
    /// Begin a recording under `dir`, named after the time and the stations.
    ///
    /// `meta` is what the sidecar says about the session besides what the modem observes:
    /// callsigns, the settings that matter, the operator's notes.
    ///
    /// # Errors
    /// If the directory cannot be made or the file cannot be created.
    pub fn start(
        dir: &Path,
        name: &str,
        sample_rate: u32,
        now_s: f64,
        meta: Value,
    ) -> std::io::Result<Self> {
        Self::start_with(
            dir,
            name,
            sample_rate,
            now_s,
            meta,
            crate::record_writer::BUFFER_S,
            None,
        )
    }

    /// [`Recording::start`] with the queue's length in seconds of audio and, for tests, a lock
    /// held around every write that stands for a disk that does not answer. Nothing here
    /// touches the disk: the writer's thread makes the folder and the files, and a failure
    /// shows as a fault on the next [`Recording::captured`].
    ///
    /// # Errors
    /// If the writer's thread cannot be started.
    pub fn start_with(
        dir: &Path,
        name: &str,
        sample_rate: u32,
        now_s: f64,
        meta: Value,
        buffer_s: f64,
        pause: Option<std::sync::Arc<std::sync::Mutex<()>>>,
    ) -> std::io::Result<Self> {
        let wav = dir.join(format!("{name}.wav"));
        let sidecar = dir.join(format!("{name}.json"));
        let limit = (buffer_s * f64::from(sample_rate)) as usize * 2;
        let writer =
            crate::record_writer::Writer::start(dir, &wav, &sidecar, sample_rate, limit, pause)?;
        let recording = Self {
            wav,
            sidecar,
            writer,
            sample_rate,
            samples: 0,
            lost: 0,
            lost_from: 0,
            lost_total: 0,
            patched_at: 0,
            started: crate::log::rfc3339(unix_ms()),
            t0: now_s,
            frames: Vec::new(),
            sent: Vec::new(),
            events: Vec::new(),
            radio: RadioTrack::default(),
            busy_state: None,
            busy_readings: Vec::new(),
            next_busy_reading: f64::NEG_INFINITY,
            meta,
        };
        recording.writer.sidecar(recording.document(None));
        Ok(recording)
    }

    /// The audio file being written.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.wav
    }

    /// Seconds of audio so far.
    #[must_use]
    pub fn seconds(&self) -> f64 {
        self.samples as f64 / f64::from(self.sample_rate)
    }

    /// Everything the sound card delivered, in order.
    ///
    /// # Errors
    /// If the file cannot be written.
    pub fn captured(&mut self, audio: &[f32]) -> std::io::Result<()> {
        if let Some(fault) = self.writer.fault() {
            return Err(std::io::Error::other(fault));
        }
        let mut bytes = Vec::with_capacity(audio.len() * 2);
        for &sample in audio {
            // symmetric 16-bit: ±1.0 maps to ±32767, and anything beyond is clipped rather
            // than wrapped — a clipped sample is loud, a wrapped one is a click
            let scaled = (f64::from(sample) * 32_767.0)
                .round()
                .clamp(-32_768.0, 32_767.0);
            bytes.extend_from_slice(&(scaled as i16).to_le_bytes());
        }
        self.write_audio(bytes, audio.len() as u64);
        if self.samples - self.patched_at >= PATCH_EVERY {
            self.writer.checkpoint(self.document(None));
            self.patched_at = self.samples;
        }
        Ok(())
    }

    /// Silence for audio the sound card's backend lost, so a replay keeps time.
    ///
    /// # Errors
    /// If the disk failed earlier.
    pub fn silence(&mut self, samples: u64) -> std::io::Result<()> {
        if let Some(fault) = self.writer.fault() {
            return Err(std::io::Error::other(fault));
        }
        self.settle_loss();
        self.writer.silence(samples);
        self.samples += samples;
        Ok(())
    }

    /// Seconds of audio lost to a slow disk so far, put back as silence.
    #[must_use]
    pub fn lost_s(&self) -> f64 {
        (self.lost_total + self.lost) as f64 / f64::from(self.sample_rate)
    }

    /// Hand `bytes` (`samples` of them) to the writer, or, when its queue is full, count them
    /// lost: the radio side never waits for the disk (ADR-0168).
    fn write_audio(&mut self, bytes: Vec<u8>, samples: u64) {
        // the queue only shrinks between the look and the push: the thread alone takes from it
        if self.writer.fits(bytes.len()) {
            self.settle_loss();
            self.writer.audio(bytes);
        } else {
            if self.lost == 0 {
                self.lost_from = self.samples;
            }
            self.lost += samples;
        }
        self.samples += samples;
    }

    /// A loss under way, ended: as much silence in its place, and an event that says so.
    fn settle_loss(&mut self) {
        if self.lost == 0 {
            return;
        }
        let rate = f64::from(self.sample_rate);
        self.writer.silence(self.lost);
        self.events.push(json!({
            "t_s": millis(self.lost_from as f64 / rate),
            "event": "recording_lost",
            "detail": format!(
                "{:.3} s of audio not written: the disk was too slow; silence in its place",
                self.lost as f64 / rate
            ),
            "state": "",
        }));
        self.lost_total += self.lost;
        self.lost = 0;
    }

    /// Put what the station heard just before the recording began at its front: the audio and
    /// the frames found in it, the recording's clock moved back by its length. A recording of a
    /// session starts when the session comes up, so the call that brought it — and a probe
    /// before it — were not in it: WC4Y's probe of 2026-10-10 went unanswered, and neither
    /// station's files could say whether KK4ODA-1 had heard it. Only before any audio.
    ///
    /// # Errors
    /// If the file cannot be written.
    pub fn prepend(&mut self, audio: &[f32], frames: Vec<FrameRecord>) -> std::io::Result<()> {
        if self.samples > 0 || audio.is_empty() {
            return Ok(());
        }
        let seconds = audio.len() as f64 / f64::from(self.sample_rate);
        self.t0 -= seconds;
        self.captured(audio)?;
        for frame in frames {
            if frame.t_s >= self.t0 {
                self.frame(frame);
            }
        }
        if let Value::Object(meta) = &mut self.meta {
            meta.insert(
                "preroll_s".into(),
                json!((seconds * 1000.0).round() / 1000.0),
            );
        }
        self.writer.sidecar(self.document(None));
        Ok(())
    }

    /// A frame the receiver found.
    pub fn frame(&mut self, mut record: FrameRecord) {
        record.t_s -= self.t0;
        record.start_s = record.start_s.map(|t| t - self.t0);
        record.end_s = record.end_s.map(|t| t - self.t0);
        self.frames.push(record);
    }

    /// What the engine made of the frame recorded last ([`aether_link::DataHeard`]): it sees a
    /// frame after the receiver, so the record is kept first and told after.
    pub fn engine_heard(&mut self, heard: aether_link::DataHeard) {
        if let Some(record) = self.frames.last_mut() {
            record.note_engine(heard);
        }
    }

    /// A frame this station transmitted.
    pub fn sent(&mut self, mut record: SentRecord) {
        record.t_s -= self.t0;
        self.sent.push(record);
    }

    /// Put something under `session` in the sidecar — a Test session's report, say —
    /// replacing what was there under that key.
    pub fn set_session_field(&mut self, key: &str, value: Value) {
        if let Some(object) = self.meta.as_object_mut() {
            object.insert(key.to_owned(), value);
        }
    }

    /// Something that happened: a session event, the transmitter keyed or released.
    pub fn event(&mut self, now_s: f64, event: &str, detail: &str, state: &str) {
        self.events.push(json!({
            "t_s": now_s - self.t0,
            "event": event,
            "detail": detail,
            "state": state,
        }));
    }

    /// Seconds into the recording at the station's clock `now_s`.
    #[must_use]
    pub fn time_of(&self, now_s: f64) -> f64 {
        now_s - self.t0
    }

    /// What the busy detector had learned, taken on the station's clock: kept on the
    /// recording's, so `--busy-trace` can start from it (report 14 §7.1).
    pub fn busy_state(&mut self, state: crate::busy::BusyState) {
        self.busy_state = Some(state.shifted(self.t0));
    }

    /// What the busy detector says at `now_s`: kept every [`BUSY_READING_EVERY_S`]. The panel
    /// draws the floor twice a second and the log says only when the state changed; a trace
    /// set beside these says where it parts from the live detector.
    pub fn busy_reading(&mut self, now_s: f64, reading: &crate::busy::BusyReading) {
        if now_s < self.next_busy_reading {
            return;
        }
        // on a beat, so a loop that ticks every 20 ms keeps four a second rather than 3.8; a
        // pause starts the beat again
        self.next_busy_reading = if now_s - self.next_busy_reading > BUSY_READING_EVERY_S {
            now_s + BUSY_READING_EVERY_S
        } else {
            self.next_busy_reading + BUSY_READING_EVERY_S
        };
        let db = |x: Option<f64>| x.map(|v| (v * 100.0).round() / 100.0);
        self.busy_readings.push(json!([
            millis(now_s - self.t0),
            db(reading.level_db),
            db(reading.floor_db),
            db(Some(reading.drawn_db)),
            db(reading.gain_db),
            u8::from(reading.busy),
        ]));
    }

    /// The radio's S-meter at `now_s`, on `scale`.
    pub fn meter(&mut self, now_s: f64, value: f64, scale: &'static str) {
        self.radio.meter_scale.get_or_insert(scale);
        self.radio.meter.push([millis(now_s - self.t0), value]);
    }

    /// How many S-meter readings the recording holds.
    #[must_use]
    pub fn meter_readings(&self) -> usize {
        self.radio.meter.len()
    }

    /// The radio's dial at `now_s`: kept when it is the first or differs from the last.
    pub fn dial(&mut self, now_s: f64, hz: u64) {
        if self.radio.dial.last().is_none_or(|&(_, last)| last != hz) {
            self.radio.dial.push((millis(now_s - self.t0), hz));
        }
    }

    /// One of the radio's settings at `now_s`: kept when it is the first of its name or
    /// differs from the last.
    pub fn setting(&mut self, now_s: f64, name: &str, value: &str) {
        let last = self
            .radio
            .settings
            .iter()
            .rev()
            .find(|s| s["name"] == name)
            .and_then(|s| s["value"].as_str());
        if last != Some(value) {
            self.radio.settings.push(json!({
                "t_s": millis(now_s - self.t0),
                "name": name,
                "value": value,
            }));
        }
    }

    /// Finish: patch the header, write the sidecar with the counters, close, and wait for the
    /// files. For tools and tests; the station closes with [`Recording::close`].
    ///
    /// # Errors
    /// If the files cannot be written.
    pub fn finish(self, counters: &Value) -> std::io::Result<Summary> {
        let (summary, mut closing) = self.close(counters);
        closing
            .wait_for(std::time::Duration::from_secs(3600))
            .unwrap_or(Ok(()))?;
        Ok(summary)
    }

    /// Finish without waiting for the disk: the summary at once, the files written by the
    /// writer's thread, which [`crate::record_writer::Closing`] reports on.
    #[must_use]
    pub fn close(mut self, counters: &Value) -> (Summary, crate::record_writer::Closing) {
        self.settle_loss();
        let summary = Summary {
            wav: self.wav.clone(),
            sidecar: self.sidecar.clone(),
            seconds: self.seconds(),
            frames: self.frames.len(),
            decoded: self.frames.iter().filter(|f| f.decoded).count(),
        };
        let document = self.document(Some(counters));
        let wav = self.wav.clone();
        (summary, self.writer.close(document, &wav))
    }

    /// Drop the recording as a crash would, and wait for the thread to write what it holds.
    #[cfg(test)]
    fn abandon_and_wait(self) {
        self.writer.abandon_and_wait();
    }

    fn document(&self, counters: Option<&Value>) -> Value {
        let ended = counters.is_some().then(|| crate::log::rfc3339(unix_ms()));
        json!({
            "format": FORMAT,
            "version": env!("CARGO_PKG_VERSION"),
            "started": self.started,
            "ended": ended,
            "audio": {
                "file": self.wav.file_name().map(|n| n.to_string_lossy().into_owned()),
                "sample_rate": self.sample_rate,
                "channels": 1,
                "encoding": "pcm16",
                "samples": self.samples,
                "seconds": self.seconds(),
                // audio the disk was too slow for, put back as silence (ADR-0168)
                "lost_samples": self.lost_total + self.lost,
            },
            "session": self.meta,
            "events": self.events,
            "frames": self.frames,
            "sent": self.sent,
            "radio": {
                "meter": {
                    "scale": self.radio.meter_scale,
                    "readings": self.radio.meter,
                },
                "dial": self.radio.dial,
                "settings": self.radio.settings,
            },
            "busy": {
                "state": self.busy_state,
                "readings": self.busy_readings,
            },
            "counters": counters,
        })
    }
}

/// How often a recording keeps what the busy detector says, seconds: four times a second, twice
/// the panel's rate.
const BUSY_READING_EVERY_S: f64 = 0.25;

/// A canonical 44-byte header for mono 16-bit PCM.
pub(crate) fn wav_header(sample_rate: u32, samples: u64) -> [u8; 44] {
    let data_bytes = u32::try_from(samples * 2).unwrap_or(u32::MAX);
    let mut header = [0u8; 44];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&(36 + data_bytes).to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&16u32.to_le_bytes());
    header[20..22].copy_from_slice(&1u16.to_le_bytes()); // PCM
    header[22..24].copy_from_slice(&1u16.to_le_bytes()); // mono
    header[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    header[28..32].copy_from_slice(&(sample_rate * 2).to_le_bytes());
    header[32..34].copy_from_slice(&2u16.to_le_bytes());
    header[34..36].copy_from_slice(&16u16.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    header
}

/// The exact audio of one transmission, as the station handed it to the sound card — the
/// transmit level applied, the keying lead and tail included — kept while it plays and
/// written when the key is released (`[record] tx_audio`).
///
/// This is the one end of the chain that can be captured without a radio: what the modem
/// sent. Held against a receiver's recording of the same burst, or against the rig's own
/// scope, it says at which point an envelope went wrong — in the modem, at the sound card,
/// in the transmitter, or only in the receiver's AGC. The sidecar carries the envelope of
/// the first half second at ten-millisecond resolution, where a transmitter's ALC, a
/// keying relay and a receiver's AGC all do their work, and any hole in the audio, which
/// a rendered burst never has: a hole found on the air and not here is downstream.
#[derive(Debug)]
pub struct TxCapture {
    sample_rate: u32,
    tx_level: f64,
    lead_s: f64,
    tail_s: f64,
    frames: Vec<SentRecord>,
    keyed_at_s: Option<f64>,
    samples: Vec<f32>,
}

/// Envelope resolution of the sidecar's onset record, in seconds.
const ENVELOPE_STEP_S: f64 = 0.01;
/// How much of the onset the sidecar records at that resolution, in seconds.
const ENVELOPE_SPAN_S: f64 = 0.5;
/// Below this, a stretch of audio counts as a hole, in dBFS.
const HOLE_DBFS: f64 = -50.0;
/// A hole shorter than this is a zero crossing, not a hole, in seconds.
const HOLE_MIN_S: f64 = 0.005;

impl TxCapture {
    /// Start keeping a transmission's audio, before its first sample is handed over.
    #[must_use]
    pub fn begin(
        sample_rate: u32,
        tx_level: f64,
        lead_s: f64,
        tail_s: f64,
        frames: &[aether_link::TxFrame],
    ) -> Self {
        Self {
            sample_rate,
            tx_level,
            lead_s,
            tail_s,
            frames: frames
                .iter()
                .map(|frame| SentRecord::of(frame, 0.0))
                .collect(),
            keyed_at_s: None,
            samples: Vec::new(),
        }
    }

    /// The station clock at which the radio was keyed.
    pub fn keyed(&mut self, now_s: f64) {
        self.keyed_at_s = Some(now_s);
    }

    /// Samples as handed to the sound card, level applied.
    pub fn push(&mut self, samples: &[f32]) {
        self.samples.extend_from_slice(samples);
    }

    /// What the capture holds, for the summary and the sidecar.
    #[must_use]
    pub fn analyse(&self) -> Value {
        let rate = f64::from(self.sample_rate);
        let n = self.samples.len();
        let peak = self.samples.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
        let power: f64 = self
            .samples
            .iter()
            .map(|&x| f64::from(x) * f64::from(x))
            .sum();
        let rms = if n == 0 {
            0.0
        } else {
            (power / n as f64).sqrt()
        };
        let dbfs = |x: f64| {
            if x > 0.0 {
                20.0 * x.log10()
            } else {
                f64::NEG_INFINITY
            }
        };
        let clipped = self.samples.iter().filter(|&&x| x.abs() >= 1.0).count();
        // the onset: the first sample above the hole threshold, and the last
        let audible = |x: f32| dbfs(f64::from(x.abs())) > HOLE_DBFS;
        let first = self.samples.iter().position(|&x| audible(x));
        let last = self.samples.iter().rposition(|&x| audible(x));
        let step = (ENVELOPE_STEP_S * rate) as usize;
        let mut envelope = Vec::new();
        if let Some(first) = first {
            let until = (first + (ENVELOPE_SPAN_S * rate) as usize).min(n);
            for chunk in self.samples[first..until].chunks(step.max(1)) {
                let peak = chunk.iter().fold(0.0f32, |m, &x| m.max(x.abs()));
                let power: f64 = chunk.iter().map(|&x| f64::from(x) * f64::from(x)).sum();
                let rms = (power / chunk.len() as f64).sqrt();
                envelope.push(json!({
                    "rms_dbfs": round1(dbfs(rms)),
                    "peak_dbfs": round1(dbfs(f64::from(peak))),
                }));
            }
        }
        // holes: stretches under the threshold between the first and the last audible
        // sample, at least HOLE_MIN_S long — a rendered burst has none, so any found on
        // the air and not here were put in downstream of the modem
        let mut holes = Vec::new();
        if let (Some(first), Some(last)) = (first, last) {
            let block = (HOLE_MIN_S * rate).max(1.0) as usize;
            let mut quiet_since: Option<usize> = None;
            let mut at = first;
            while at + block <= last {
                let loud = self.samples[at..at + block].iter().any(|&x| audible(x));
                match (loud, quiet_since) {
                    (false, None) => quiet_since = Some(at),
                    (true, Some(since)) => {
                        holes.push(json!({
                            "at_s": round3((since - first) as f64 / rate),
                            "length_s": round3((at - since) as f64 / rate),
                        }));
                        quiet_since = None;
                    }
                    _ => {}
                }
                at += block;
            }
        }
        json!({
            "sample_rate": self.sample_rate,
            "tx_level": self.tx_level,
            "lead_s": self.lead_s,
            "tail_s": self.tail_s,
            "keyed_at_s": self.keyed_at_s,
            "samples": n,
            "seconds": round3(n as f64 / rate),
            "frames": self.frames,
            "peak_dbfs": round1(dbfs(f64::from(peak))),
            "rms_dbfs": round1(dbfs(rms)),
            "crest_db": round1(dbfs(f64::from(peak)) - dbfs(rms)),
            "clipped_samples": clipped,
            "onset_s": first.map(|i| round3(i as f64 / rate)),
            "signal_end_s": last.map(|i| round3((i + 1) as f64 / rate)),
            "envelope_step_s": ENVELOPE_STEP_S,
            "envelope": envelope,
            "holes": holes,
        })
    }

    /// Write the audio and its sidecar under `tx/` in `dir`, and return the one-line
    /// summary for the log. Without a directory, the summary alone.
    ///
    /// # Errors
    /// If the files cannot be written.
    pub fn finish(self, dir: Option<&Path>) -> std::io::Result<String> {
        let (summary, write) = self.finish_in_background(dir);
        if let Some(write) = write {
            write
                .join()
                .map_err(|_| std::io::Error::other("the writer panicked"))??;
        }
        Ok(summary)
    }

    /// [`TxCapture::finish`] with the files written on a thread of their own: the summary at
    /// once, and the thread to ask how the writing went (ADR-0168).
    #[must_use]
    pub fn finish_in_background(
        self,
        dir: Option<&Path>,
    ) -> (String, Option<std::thread::JoinHandle<std::io::Result<()>>>) {
        let analysis = self.analyse();
        let summary = format!(
            "{} frames, {:.2} s, peak {} dBFS, rms {} dBFS, crest {} dB, {} clipped, onset {} s, {} hole(s)",
            self.frames.len(),
            analysis["seconds"].as_f64().unwrap_or(0.0),
            analysis["peak_dbfs"],
            analysis["rms_dbfs"],
            analysis["crest_db"],
            analysis["clipped_samples"],
            analysis["onset_s"],
            analysis["holes"].as_array().map_or(0, Vec::len),
        );
        let Some(dir) = dir else {
            return (summary, None);
        };
        let dir = dir.join("tx");
        let stamp = crate::log::rfc3339(unix_ms())
            .replace([':', '-'], "")
            .replace('T', "-");
        let stamp = stamp.get(..15).unwrap_or(&stamp).to_owned();
        let wav = dir.join(format!("{stamp}_tx.wav"));
        let line = format!("{summary} -> {}", wav.display());
        let sample_rate = self.sample_rate;
        let samples = self.samples;
        let write = move || -> std::io::Result<()> {
            std::fs::create_dir_all(&dir)?;
            let mut file = std::io::BufWriter::new(std::fs::File::create(&wav)?);
            file.write_all(&float_wav_header(sample_rate, samples.len()))?;
            let mut bytes = Vec::with_capacity(samples.len() * 4);
            for &sample in &samples {
                bytes.extend_from_slice(&sample.to_le_bytes());
            }
            file.write_all(&bytes)?;
            file.flush()?;
            let mut document = analysis;
            document["format"] = json!("aether-hf-tx/1");
            document["wav"] = json!(wav.file_name().and_then(|n| n.to_str()).unwrap_or(""));
            std::fs::write(
                dir.join(format!("{stamp}_tx.json")),
                serde_json::to_string_pretty(&document)?,
            )
        };
        let handle = std::thread::Builder::new()
            .name("tx-capture".into())
            .spawn(write)
            .ok();
        (line, handle)
    }
}

fn round1(x: f64) -> Value {
    if x.is_finite() {
        json!((x * 10.0).round() / 10.0)
    } else {
        Value::Null
    }
}

fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// A WAV header for 32-bit float mono: the samples exactly as the sound card was given
/// them, with no 16-bit rounding between the modem and the analysis.
fn float_wav_header(sample_rate: u32, samples: usize) -> [u8; 44] {
    let data_bytes = u32::try_from(samples * 4).unwrap_or(u32::MAX);
    let mut header = [0u8; 44];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&(36 + data_bytes).to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&16u32.to_le_bytes());
    header[20..22].copy_from_slice(&3u16.to_le_bytes()); // IEEE float
    header[22..24].copy_from_slice(&1u16.to_le_bytes()); // mono
    header[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    header[28..32].copy_from_slice(&(sample_rate * 4).to_le_bytes());
    header[32..34].copy_from_slice(&4u16.to_le_bytes());
    header[34..36].copy_from_slice(&32u16.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    header
}

/// The name a recording gets: when, who, and with whom.
#[must_use]
pub fn session_name(callsign: &str, remote: Option<&str>) -> String {
    let stamp = crate::log::rfc3339(unix_ms());
    // 2026-09-14T12:34:56.789Z -> 20260914-123456
    let compact: String = stamp
        .chars()
        .take(19)
        .filter(|c| c.is_ascii_digit() || *c == 'T')
        .collect::<String>()
        .replace('T', "-");
    let clean = |call: &str| call.replace(['/', '\\', ':'], "-");
    match remote {
        Some(remote) => format!("{compact}_{}_{}", clean(callsign), clean(remote)),
        None => format!("{compact}_{}_listen", clean(callsign)),
    }
}

/// A recorded WAV read back: the samples, and the rate they were taken at.
#[derive(Debug, Clone, PartialEq)]
pub struct Wav {
    /// Samples per second.
    pub sample_rate: u32,
    /// Mono samples, ±1.0.
    pub samples: Vec<f32>,
}

/// Read a mono or multi-channel PCM WAV (16-bit, or 32-bit float), taking the first channel.
///
/// Enough of the format for what this project writes and what a sound-card recorder or the
/// reference model produces; not a general WAV reader. A truncated `data` length — a daemon
/// that died before its last header patch — is taken as "to the end of the file".
///
/// # Errors
/// If the file cannot be read or is not a PCM WAV this can use.
pub fn read_wav(path: &Path) -> std::io::Result<Wav> {
    let bytes = std::fs::read(path)?;
    let bad = |what: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, what.to_owned());
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad("not a RIFF/WAVE file"));
    }
    let mut pos = 12;
    let mut format: Option<(u16, u16, u32, u16)> = None; // tag, channels, rate, bits
    let mut data: Option<(usize, usize)> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let body = pos + 8;
        if id == b"fmt " && body + 16 <= bytes.len() {
            let tag = u16::from_le_bytes([bytes[body], bytes[body + 1]]);
            let channels = u16::from_le_bytes([bytes[body + 2], bytes[body + 3]]);
            let rate = u32::from_le_bytes([
                bytes[body + 4],
                bytes[body + 5],
                bytes[body + 6],
                bytes[body + 7],
            ]);
            let bits = u16::from_le_bytes([bytes[body + 14], bytes[body + 15]]);
            format = Some((tag, channels, rate, bits));
        } else if id == b"data" {
            let declared = body.saturating_add(size).min(bytes.len());
            // A header that says less than the file holds is a recording whose writer died
            // between header patches: the audio runs to the end of the file, unless what
            // follows the declared end is another chunk, in which case the header is right.
            let end = if declared < bytes.len() && !looks_like_chunk(&bytes[declared..]) {
                bytes.len()
            } else {
                declared
            };
            data = Some((body, end));
            break;
        }
        pos = body + size + (size % 2);
    }
    let (tag, channels, rate, bits) = format.ok_or_else(|| bad("no fmt chunk"))?;
    let (start, end) = data.ok_or_else(|| bad("no data chunk"))?;
    let channels = usize::from(channels.max(1));
    let samples = match (tag, bits) {
        (1, 16) => bytes[start..end]
            .chunks_exact(2 * channels)
            .map(|frame| f32::from(i16::from_le_bytes([frame[0], frame[1]])) / 32_768.0)
            .collect(),
        (3, 32) => bytes[start..end]
            .chunks_exact(4 * channels)
            .map(|frame| f32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]))
            .collect(),
        _ => return Err(bad("only 16-bit PCM and 32-bit float WAV are read")),
    };
    Ok(Wav {
        sample_rate: rate,
        samples,
    })
}

/// Whether bytes begin with a RIFF chunk header: four printable ASCII characters and a size.
fn looks_like_chunk(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && bytes[..4].iter().all(|b| (b' '..=b'~').contains(b))
}

fn unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transmission_capture_measures_its_onset_its_crest_and_any_hole() {
        // lead silence, a 0.5 s tone at 0.5, a 40 ms hole, another 0.5 s of tone, tail silence
        let rate = 48_000u32;
        let mut capture = TxCapture::begin(rate, 0.5, 0.1, 0.05, &[]);
        capture.keyed(12.5);
        let tone = |n: usize| -> Vec<f32> {
            (0..n)
                .map(|i| 0.5 * (2.0 * std::f32::consts::PI * 1500.0 * i as f32 / rate as f32).sin())
                .collect()
        };
        capture.push(&vec![0.0; 4800]);
        capture.push(&tone(24_000));
        capture.push(&vec![0.0; 1920]);
        capture.push(&tone(24_000));
        capture.push(&vec![0.0; 2400]);
        let analysis = capture.analyse();
        assert_eq!(analysis["keyed_at_s"], 12.5);
        assert_eq!(
            analysis["onset_s"], 0.1,
            "the first audible sample follows the lead"
        );
        assert!((analysis["peak_dbfs"].as_f64().unwrap() - (-6.0)).abs() < 0.2);
        // a sine's crest factor is 3 dB, spread over the silence in the rms: more than 3
        assert!(analysis["crest_db"].as_f64().unwrap() > 3.0);
        assert_eq!(analysis["clipped_samples"], 0);
        let holes = analysis["holes"].as_array().expect("holes");
        assert_eq!(holes.len(), 1, "{holes:?}");
        assert!((holes[0]["at_s"].as_f64().unwrap() - 0.5).abs() < 0.01);
        assert!((holes[0]["length_s"].as_f64().unwrap() - 0.04).abs() < 0.01);
        let envelope = analysis["envelope"].as_array().expect("envelope");
        assert_eq!(envelope.len(), 50, "half a second at ten milliseconds");
        assert!((envelope[0]["peak_dbfs"].as_f64().unwrap() - (-6.0)).abs() < 0.2);
        let summary = capture.finish(None).expect("no files");
        assert!(summary.contains("1 hole(s)"), "{summary}");
    }

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("aether-rec-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn a_recording_round_trips_through_the_wav_it_writes() {
        let dir = temp_dir("roundtrip");
        let audio: Vec<f32> = (0..96_000).map(|i| 0.5 * (i as f32 * 0.05).sin()).collect();
        let mut recording =
            Recording::start(&dir, "test", 48_000, 10.0, json!({"callsign": "W4ODA"}))
                .expect("start");
        for block in audio.chunks(4_096) {
            recording.captured(block).expect("write");
        }
        recording.frame(FrameRecord {
            t_s: 11.5,
            start_s: None,
            end_s: None,
            follows: None,
            kind: "data".into(),
            mode: 4,
            rv: 0,
            snr_3k_db: 7.25,
            cfo_hz: Some(-3.0),
            confidence: 2.4,
            detect_confidence: 3.1,
            decoded: true,
            bytes: 144,
            control: None,
            capture_skip: false,
            echo: None,
            data_noise: None,
            seq: Some(5),
            measure: false,
            combined: true,
            rescued: true,
        });
        recording.sent(SentRecord {
            t_s: 11.8,
            kind: "data".into(),
            mode: 9,
            rv: 1,
            floor: false,
            bytes: 96,
            seq: Some(7),
            measure: false,
            piece: false,
        });
        recording.event(12.0, "connected", "W4XYZ", "Connected");
        let summary = recording
            .finish(&json!({"frames_sent": 3}))
            .expect("finish");
        assert!((summary.seconds - 2.0).abs() < 1e-9);
        assert_eq!(summary.frames, 1);
        assert_eq!(summary.decoded, 1);

        let back = read_wav(&summary.wav).expect("read");
        assert_eq!(back.sample_rate, 48_000);
        assert_eq!(back.samples.len(), audio.len());
        let worst = back
            .samples
            .iter()
            .zip(&audio)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 1.0 / 32_000.0,
            "16-bit round trip is off by {worst}"
        );

        let sidecar: Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.sidecar).expect("sidecar"))
                .expect("json");
        assert_eq!(sidecar["format"], FORMAT);
        assert_eq!(sidecar["audio"]["samples"], 96_000);
        assert_eq!(sidecar["session"]["callsign"], "W4ODA");
        // times are relative to the start of the recording
        assert!((sidecar["frames"][0]["t_s"].as_f64().unwrap() - 1.5).abs() < 1e-9);
        // what the station sent is kept beside what it heard: the mode a burst went out on
        // is the first question a failure raises and it is nowhere else in the recording
        assert!((sidecar["sent"][0]["t_s"].as_f64().unwrap() - 1.8).abs() < 1e-9);
        assert_eq!(sidecar["sent"][0]["mode"], 9);
        assert_eq!(sidecar["sent"][0]["rv"], 1);
        assert_eq!(sidecar["sent"][0]["kind"], "data");
        assert_eq!(sidecar["sent"][0]["floor"], false);
        assert_eq!(sidecar["sent"][0]["bytes"], 96);
        // which block each copy is of, and whether copies combined into it: what a two-sided
        // reading had to reconstruct (the rate controller's review, 01-evidence.md §8)
        assert_eq!(sidecar["sent"][0]["seq"], 7);
        assert!(
            sidecar["sent"][0].get("measure").is_none(),
            "written only when true"
        );
        assert_eq!(sidecar["frames"][0]["seq"], 5);
        assert_eq!(sidecar["frames"][0]["combined"], true);
        assert_eq!(sidecar["frames"][0]["rescued"], true);
        assert!((sidecar["events"][0]["t_s"].as_f64().unwrap() - 2.0).abs() < 1e-9);
        assert_eq!(sidecar["counters"]["frames_sent"], 3);
        assert!(sidecar["ended"].is_string());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_busy_detector_is_kept_four_times_a_second_with_its_state_at_the_start() {
        let dir = temp_dir("busy");
        let mut recording =
            Recording::start(&dir, "busy", 48_000, 100.0, json!({})).expect("start");
        let detector = crate::busy::BusyDetector::new(crate::busy::BusyConfig::default());
        recording.busy_state(detector.state(100.0));
        for tick in 1..=100 {
            let now = 100.0 + f64::from(tick) * 0.02;
            recording.busy_reading(now, &detector.reading(now));
        }
        let summary = recording.finish(&json!({})).expect("finish");
        let sidecar: Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.sidecar).expect("sidecar"))
                .expect("json");
        let readings = sidecar["busy"]["readings"].as_array().expect("readings");
        assert_eq!(readings.len(), 8, "{readings:?}");
        assert_eq!(
            readings[1][0], 0.28,
            "on the recording's clock, a quarter second apart"
        );
        let state: crate::busy::BusyState =
            serde_json::from_value(sidecar["busy"]["state"].clone()).expect("state");
        assert!(
            state.at_s.abs() < 1e-9,
            "the state is kept on the recording's clock: {}",
            state.at_s
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_radios_readings_keep_every_meter_and_only_changes_of_dial_and_setting() {
        let dir = temp_dir("radio");
        let mut recording =
            Recording::start(&dir, "radio", 48_000, 100.0, json!({})).expect("start");
        for (i, t) in [100.25, 100.5, 100.75].into_iter().enumerate() {
            recording.meter(t, 120.0 + i as f64, "Yaesu SM0, 0-255");
        }
        recording.dial(100.3, 3_590_000);
        recording.dial(101.3, 3_590_000);
        recording.dial(102.3, 7_082_000);
        recording.setting(100.4, "agc", "AUTO-MID");
        recording.setting(105.4, "agc", "AUTO-MID");
        recording.setting(105.4, "rf_gain", "255");
        recording.setting(110.4, "agc", "SLOW");
        assert_eq!(recording.meter_readings(), 3);
        assert!((recording.time_of(102.5) - 2.5).abs() < 1e-9);
        let summary = recording.finish(&json!({})).expect("finish");
        let sidecar: Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.sidecar).expect("sidecar"))
                .expect("json");
        let radio = &sidecar["radio"];
        assert_eq!(radio["meter"]["scale"], "Yaesu SM0, 0-255");
        assert_eq!(
            radio["meter"]["readings"],
            json!([[0.25, 120.0], [0.5, 121.0], [0.75, 122.0]])
        );
        assert_eq!(radio["dial"], json!([[0.3, 3_590_000], [2.3, 7_082_000]]));
        let settings: Vec<(String, String)> = radio["settings"]
            .as_array()
            .expect("settings")
            .iter()
            .map(|s| (s["name"].to_string(), s["value"].to_string()))
            .collect();
        assert_eq!(
            settings,
            [
                ("\"agc\"".to_owned(), "\"AUTO-MID\"".to_owned()),
                ("\"rf_gain\"".to_owned(), "\"255\"".to_owned()),
                ("\"agc\"".to_owned(), "\"SLOW\"".to_owned()),
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The pass line of ADR-0168: with the disk held for 15 s of audio, no 20 ms block waits for
    /// it, nothing is lost, and the files are whole once it answers.
    #[test]
    fn a_disk_that_does_not_answer_for_fifteen_seconds_holds_up_nothing() {
        let dir = temp_dir("held");
        let disk = std::sync::Arc::new(std::sync::Mutex::new(()));
        let held = disk.lock().expect("hold");
        let mut recording = Recording::start_with(
            &dir,
            "held",
            48_000,
            0.0,
            json!({}),
            crate::record_writer::BUFFER_S,
            Some(std::sync::Arc::clone(&disk)),
        )
        .expect("start");
        let block = vec![0.25f32; 960];
        let mut longest = std::time::Duration::ZERO;
        for _ in 0..(15 * 50) {
            let began = std::time::Instant::now();
            recording.captured(&block).expect("write");
            longest = longest.max(began.elapsed());
        }
        // KK4ODA-1's loop waited 11.8 s here on 2026-12-26
        assert!(
            longest < std::time::Duration::from_millis(50),
            "a block waited {longest:?} for the disk"
        );
        assert!(
            (recording.lost_s()).abs() < 1e-9,
            "audio lost under the buffer"
        );
        drop(held);
        let summary = recording.finish(&json!({})).expect("finish");
        let back = read_wav(&summary.wav).expect("read");
        assert_eq!(back.samples.len(), 15 * 48_000);
        let sidecar: Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.sidecar).expect("sidecar"))
                .expect("json");
        assert_eq!(sidecar["audio"]["lost_samples"], 0);
        assert!(!sidecar["ended"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Past the buffer the radio side wins: the audio that does not fit is dropped, silence of
    /// its length keeps the recording's time, and the sidecar says what was lost.
    #[test]
    fn audio_past_the_buffer_is_lost_as_silence_and_said() {
        let dir = temp_dir("full");
        let disk = std::sync::Arc::new(std::sync::Mutex::new(()));
        let held = disk.lock().expect("hold");
        // two seconds of buffer, five of audio while the disk is held, then one after
        let mut recording = Recording::start_with(
            &dir,
            "full",
            48_000,
            0.0,
            json!({}),
            2.0,
            Some(std::sync::Arc::clone(&disk)),
        )
        .expect("start");
        for _ in 0..(5 * 50) {
            recording.captured(&vec![0.25f32; 960]).expect("write");
        }
        assert!(
            (recording.lost_s() - 3.0).abs() < 0.03,
            "{}",
            recording.lost_s()
        );
        drop(held);
        // the queue drains, the next block settles the loss
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !recording.writer.fits(2 * 48_000 * 2) {
            assert!(
                std::time::Instant::now() < deadline,
                "the queue never drained"
            );
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        for _ in 0..50 {
            recording.captured(&vec![0.5f32; 960]).expect("write");
        }
        let summary = recording.finish(&json!({})).expect("finish");
        let back = read_wav(&summary.wav).expect("read");
        assert_eq!(
            back.samples.len(),
            6 * 48_000,
            "the recording kept its time"
        );
        let first_loud = back
            .samples
            .iter()
            .position(|&x| x > 0.4)
            .expect("the last second");
        assert_eq!(
            first_loud,
            5 * 48_000,
            "silence stood where the audio was lost"
        );
        let silent = back.samples[..first_loud]
            .iter()
            .filter(|x| x.abs() < 1e-6)
            .count();
        assert!((silent as f64 / 48_000.0 - 3.0).abs() < 0.03, "{silent}");
        let sidecar: Value =
            serde_json::from_str(&std::fs::read_to_string(&summary.sidecar).expect("sidecar"))
                .expect("json");
        let lost = sidecar["audio"]["lost_samples"].as_u64().expect("lost");
        assert!((lost as f64 / 48_000.0 - 3.0).abs() < 0.03, "{lost}");
        let said = sidecar["events"]
            .as_array()
            .expect("events")
            .iter()
            .find(|e| e["event"] == "recording_lost")
            .expect("the loss was said");
        assert!(
            (said["t_s"].as_f64().expect("t") - 2.0).abs() < 0.03,
            "{said}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A disk that refuses (no folder can be made) stops the recording, never the caller.
    #[test]
    fn a_disk_that_refuses_is_a_fault_on_the_next_block() {
        let dir = temp_dir("refused");
        let blocker = dir.join("file");
        std::fs::write(&blocker, b"x").expect("write");
        let mut recording =
            Recording::start(&blocker.join("sub"), "r", 48_000, 0.0, json!({})).expect("start");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            if recording.captured(&[0.0; 960]).is_err() {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "no fault came");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_recording_cut_short_still_plays_to_where_it_got() {
        // the header is patched every five seconds; a daemon that died a second after the
        // last patch leaves a file whose declared length is short — and the reader takes
        // the data that is actually there, not the header's word for it
        let dir = temp_dir("short");
        let mut recording = Recording::start(&dir, "short", 48_000, 0.0, json!({})).expect("start");
        for _ in 0..7 {
            recording.captured(&vec![0.25f32; 48_000]).expect("write");
        }
        // no finish: drop it as a crash would
        let wav = recording.path().to_path_buf();
        recording.abandon_and_wait();
        let back = read_wav(&wav).expect("read");
        assert_eq!(
            back.samples.len(),
            7 * 48_000,
            "the un-patched tail was dropped"
        );
        // and the sidecar written at the last patch is a complete document
        let sidecar: Value = serde_json::from_str(
            &std::fs::read_to_string(wav.with_extension("json")).expect("sidecar"),
        )
        .expect("json");
        assert_eq!(sidecar["audio"]["samples"], 5 * 48_000);
        assert!(sidecar["ended"].is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_reader_takes_the_first_channel_of_a_float_file() {
        // what the reference model's HAL and most recorders write: stereo 32-bit float
        let dir = temp_dir("float");
        let path = dir.join("stereo.wav");
        let mut bytes = Vec::new();
        let frames = 100u32;
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + frames * 8).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&3u16.to_le_bytes()); // float
        bytes.extend_from_slice(&2u16.to_le_bytes()); // stereo
        bytes.extend_from_slice(&48_000u32.to_le_bytes());
        bytes.extend_from_slice(&(48_000u32 * 8).to_le_bytes());
        bytes.extend_from_slice(&8u16.to_le_bytes());
        bytes.extend_from_slice(&32u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&(frames * 8).to_le_bytes());
        for i in 0..frames {
            bytes.extend_from_slice(&(i as f32 / 100.0).to_le_bytes());
            bytes.extend_from_slice(&(-1.0f32).to_le_bytes());
        }
        std::fs::write(&path, bytes).expect("write");
        let back = read_wav(&path).expect("read");
        assert_eq!(back.samples.len(), 100);
        assert!((back.samples[42] - 0.42).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_names_are_sortable_and_safe_for_a_file_system() {
        let name = session_name("KK4ODA/M", Some("W4XYZ"));
        assert!(name.ends_with("_KK4ODA-M_W4XYZ"), "{name}");
        assert_eq!(
            name.len(),
            "20260914-123456".len() + "_KK4ODA-M_W4XYZ".len(),
            "{name}"
        );
        assert!(
            name.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        );
        assert!(session_name("W4ODA", None).ends_with("_W4ODA_listen"));
    }
}
