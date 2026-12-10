//! What a run sends: its audio, sample by sample, and the stretches the radio is keyed.
//!
//! Pure, so the schedule is tested without a sound card or a radio. The engine plays
//! [`Plan::audio`] from its first sample and keys over each [`KeyWindow`] by the sound card's
//! own clock.

use aetherd::cwid::{self, CwId};
use serde::{Deserialize, Serialize};

/// The rate everything here runs at.
pub const FS: u32 = 48_000;

/// Silence at the start of every plan, before the first key: the sound card's stream settles.
const LEAD_S: f64 = 0.5;

/// Silence after the key and before the first audio of a transmission: radios take 50–300 ms
/// to put out a carrier (the sequence's own transmissions open with 0.75 s).
const KEY_UP_S: f64 = 0.5;

/// Silence after the last audio of a transmission, still keyed.
const TAIL_S: f64 = 0.3;

/// Silence between an identification and the transmissions it belongs with.
const ID_GAP_S: f64 = 2.0;

/// The longest any transmission here may hold the key. The sequence's longest is 13.5 s.
pub const MAX_KEY_S: f64 = 30.0;

/// A stretch of the plan, in samples from its start, during which the radio is keyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct KeyWindow {
    /// The first keyed sample.
    pub start: usize,
    /// The first sample after the key goes down. The engine holds the key past it by the
    /// sound card's output latency, so the last audio leaves the card before the release.
    pub end: usize,
}

/// A named stretch of the plan, for the status line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Phase {
    /// From this sample.
    pub start: usize,
    /// To this one.
    pub end: usize,
    /// What the operator reads: "Morse ID", "Transmission 3 of 8".
    pub label: String,
}

/// A run's audio and keying.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// Every sample the run plays, at [`FS`].
    pub audio: Vec<f32>,
    /// When the radio is keyed.
    pub keys: Vec<KeyWindow>,
    /// What is under way when.
    pub phases: Vec<Phase>,
    /// Where the test sequence's own time zero is, in samples, when the plan holds one.
    pub sequence_at: Option<usize>,
}

/// How the station identifies: its callsign in Morse, by audio tone (MCW, which Part 97
/// counts as phone when it identifies a station, §97.3(c)(5)).
#[derive(Debug, Clone, PartialEq)]
pub struct Identity {
    /// The callsign, as the operator wrote it.
    pub callsign: String,
    /// Words per minute.
    pub wpm: f64,
    /// Tone frequency, hertz.
    pub tone_hz: f64,
    /// Sine amplitude as a fraction of full scale.
    pub level: f64,
}

impl Identity {
    /// The identifier's audio: the callsign as `cwid::sent_as` gives it (no SSID).
    #[must_use]
    pub fn audio(&self) -> Vec<f32> {
        CwId {
            wpm: self.wpm,
            tone_hz: self.tone_hz,
            level: self.level,
        }
        .audio(&cwid::sent_as(&self.callsign), f64::from(FS))
    }
}

/// The parts of a sequence manifest (`aether-fm-bench/1`, written by `tools/fm_bench.py
/// make`) that the plan needs: where its transmissions are keyed.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Manifest {
    /// The manifest's format, `aether-fm-bench/1`.
    pub format: String,
    /// `voice` or `flat`.
    pub port: String,
    /// The seed the sequence was made from.
    pub seed: u64,
    /// Its sample rate.
    pub fs: u32,
    /// Its length, seconds.
    pub length_s: f64,
    /// Its transmissions, in seconds from its start.
    pub transmissions: Vec<Transmission>,
}

/// One keyed stretch of the sequence, seconds from its start.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
pub struct Transmission {
    /// The key goes up.
    pub key_s: f64,
    /// The key goes down.
    pub unkey_s: f64,
}

/// The manifest format this app plays.
pub const MANIFEST_FORMAT: &str = "aether-fm-bench/1";

fn samples(seconds: f64) -> usize {
    (seconds * f64::from(FS)).round() as usize
}

/// Builds a plan one piece at a time.
#[derive(Debug, Default)]
struct Builder {
    plan: Plan,
}

impl Builder {
    fn at(&self) -> usize {
        self.plan.audio.len()
    }

    fn silence(&mut self, seconds: f64) {
        let n = samples(seconds);
        self.plan.audio.extend(std::iter::repeat_n(0.0, n));
    }

    fn add(&mut self, audio: &[f32]) {
        self.plan.audio.extend_from_slice(audio);
    }

    fn phase(&mut self, start: usize, label: impl Into<String>) {
        let end = self.at();
        self.plan.phases.push(Phase {
            start,
            end,
            label: label.into(),
        });
    }

    /// A transmission of its own: key, silence while the radio comes up, `audio`, a tail.
    fn transmission(&mut self, label: &str, audio: &[f32]) {
        let start = self.at();
        self.silence(KEY_UP_S);
        self.add(audio);
        self.silence(TAIL_S);
        self.plan.keys.push(KeyWindow {
            start,
            end: self.at(),
        });
        self.phase(start, label);
    }

    fn identify(&mut self, id: &Identity) {
        self.transmission("Morse ID", &id.audio());
    }

    fn finish(mut self) -> Plan {
        // a little silence after the last release, so the card has played it all
        self.silence(0.3);
        self.plan
    }
}

/// The test sequence between two identifications: the ID, two seconds, the sequence with its
/// own eight transmissions keyed as its manifest says, two seconds, the ID again.
///
/// `gain_db` scales the sequence (not the ID): the drive steps already span 34.5 dB, so 0 dB is
/// right unless the radio's data input is far more or less sensitive than usual.
///
/// # Errors
/// The manifest is not one this app plays, or does not fit the audio.
pub fn send(
    id: &Identity,
    manifest: &Manifest,
    sequence: &[f32],
    gain_db: f64,
) -> Result<Plan, String> {
    if manifest.format != MANIFEST_FORMAT {
        return Err(format!(
            "the sequence's manifest is {}, not {MANIFEST_FORMAT}",
            manifest.format
        ));
    }
    if manifest.fs != FS {
        return Err(format!("the sequence is at {} Hz, not {FS}", manifest.fs));
    }
    let length = samples(manifest.length_s);
    if sequence.len() + 1 < length || sequence.len() > length + 1 {
        return Err(format!(
            "the sequence's audio is {} samples and its manifest says {length}",
            sequence.len()
        ));
    }
    let gain = 10f64.powf(gain_db / 20.0) as f32;
    let mut b = Builder::default();
    b.silence(LEAD_S);
    b.identify(id);
    b.silence(ID_GAP_S);
    let zero = b.at();
    b.plan.sequence_at = Some(zero);
    b.plan
        .audio
        .extend(sequence.iter().map(|x| (x * gain).clamp(-1.0, 1.0)));
    let count = manifest.transmissions.len();
    for (index, t) in manifest.transmissions.iter().enumerate() {
        let window = KeyWindow {
            start: zero + samples(t.key_s),
            end: zero + samples(t.unkey_s),
        };
        b.plan.keys.push(window);
        b.plan.phases.push(Phase {
            start: window.start,
            end: window.end,
            label: format!("Sequence, transmission {} of {count}", index + 1),
        });
    }
    b.silence(ID_GAP_S);
    b.identify(id);
    Ok(b.finish())
}

/// A carrier with no audio for `seconds`, then the ID, in one transmission: does the keying
/// line key the radio, and does the radio come back to receive.
#[must_use]
pub fn key_test(id: &Identity, seconds: f64) -> Plan {
    let mut b = Builder::default();
    b.silence(LEAD_S);
    let start = b.at();
    let mut audio = vec![0.0; samples(seconds)];
    audio.extend(vec![0.0; samples(0.3)]);
    audio.extend(id.audio());
    b.transmission("Key test", &audio);
    b.phase(start, "Key test");
    b.finish()
}

/// A steady tone at `dbfs` RMS for `seconds`, then the ID, in one transmission: the far
/// station hears whether the audio reaches the radio, and at what level.
#[must_use]
pub fn tone_test(id: &Identity, tone_hz: f64, dbfs: f64, seconds: f64) -> Plan {
    let amplitude = 10f64.powf(dbfs / 20.0) * std::f64::consts::SQRT_2;
    let n = samples(seconds);
    let ramp = samples(0.01).max(1);
    let mut audio: Vec<f32> = (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(FS);
            let edge = (i.min(n - 1 - i) as f64 / ramp as f64).min(1.0);
            let shape = 0.5 - 0.5 * (std::f64::consts::PI * edge).cos();
            (amplitude * shape * (std::f64::consts::TAU * tone_hz * t).sin()) as f32
        })
        .collect();
    audio.extend(vec![0.0; samples(0.5)]);
    audio.extend(id.audio());
    let mut b = Builder::default();
    b.silence(LEAD_S);
    b.transmission("Tone test", &audio);
    b.finish()
}

/// What is under way at sample `at`, if anything.
#[must_use]
pub fn phase_at(plan: &Plan, at: usize) -> Option<&str> {
    plan.phases
        .iter()
        .find(|p| p.start <= at && at < p.end)
        .map(|p| p.label.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> Identity {
        Identity {
            callsign: "KK4ODA-1".into(),
            wpm: 20.0,
            tone_hz: 1200.0,
            level: 0.2,
        }
    }

    fn manifest() -> Manifest {
        Manifest {
            format: MANIFEST_FORMAT.into(),
            port: "voice".into(),
            seed: 1,
            fs: FS,
            length_s: 10.0,
            transmissions: vec![
                Transmission {
                    key_s: 2.0,
                    unkey_s: 4.0,
                },
                Transmission {
                    key_s: 6.0,
                    unkey_s: 9.0,
                },
            ],
        }
    }

    #[test]
    fn the_sequence_sits_between_two_identifications_keyed_as_its_manifest_says() {
        let sequence = vec![0.1f32; samples(10.0)];
        let plan = send(&id(), &manifest(), &sequence, 0.0).unwrap();
        let zero = plan.sequence_at.unwrap();
        assert_eq!(plan.keys.len(), 4, "two IDs and two transmissions");
        assert_eq!(plan.keys[1].start, zero + samples(2.0));
        assert_eq!(plan.keys[2].end, zero + samples(9.0));
        // the sequence's audio is where its zero says, untouched at 0 dB
        assert!((plan.audio[zero + 100] - 0.1).abs() < 1e-6);
        // the IDs come before and after, each keyed around its own audio
        assert!(plan.keys[0].end < zero);
        assert!(plan.keys[3].start > zero + samples(10.0));
        let id_audio = id().audio();
        assert!(
            id_audio.len() > 1_000,
            "the ID has {} samples",
            id_audio.len()
        );
        let first_id = plan.keys[0];
        assert!(first_id.end - first_id.start > id_audio.len());
        // nothing is keyed for longer than the limit
        for k in &plan.keys {
            assert!(((k.end - k.start) as f64) < MAX_KEY_S * f64::from(FS));
        }
    }

    #[test]
    fn the_gain_scales_the_sequence_and_clips_at_full_scale() {
        let sequence = vec![0.5f32; samples(10.0)];
        let plan = send(&id(), &manifest(), &sequence, 6.0).unwrap();
        let zero = plan.sequence_at.unwrap();
        assert!((plan.audio[zero] - 0.997).abs() < 0.01);
        let plan = send(&id(), &manifest(), &sequence, 12.0).unwrap();
        assert!((plan.audio[zero] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_foreign_or_mismatched_sequence_is_refused() {
        let sequence = vec![0.0f32; samples(10.0)];
        let mut m = manifest();
        m.format = "something/2".into();
        assert!(send(&id(), &m, &sequence, 0.0).is_err());
        let short = vec![0.0f32; samples(5.0)];
        assert!(send(&id(), &manifest(), &short, 0.0).is_err());
        let mut m = manifest();
        m.fs = 44_100;
        assert!(send(&id(), &m, &sequence, 0.0).is_err());
    }

    #[test]
    fn the_tests_are_one_transmission_each_with_the_id_inside() {
        for plan in [key_test(&id(), 2.0), tone_test(&id(), 1000.0, -20.0, 5.0)] {
            assert_eq!(plan.keys.len(), 1);
            let k = plan.keys[0];
            assert!(k.end <= plan.audio.len());
            // the identifier's last tone is inside the key
            let last_sound = plan.audio.iter().rposition(|x| x.abs() > 1e-4).unwrap();
            assert!(last_sound < k.end && last_sound > k.start);
        }
        let tone = tone_test(&id(), 1000.0, -20.0, 5.0);
        let k = tone.keys[0];
        let middle = &tone.audio[k.start + samples(2.0)..k.start + samples(3.0)];
        let rms = (middle.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / middle.len() as f64)
            .sqrt();
        assert!((20.0 * rms.log10() + 20.0).abs() < 0.1, "{rms}");
    }

    #[test]
    fn the_status_names_what_is_under_way() {
        let sequence = vec![0.0f32; samples(10.0)];
        let plan = send(&id(), &manifest(), &sequence, 0.0).unwrap();
        let zero = plan.sequence_at.unwrap();
        assert_eq!(phase_at(&plan, plan.keys[0].start + 10), Some("Morse ID"));
        assert_eq!(
            phase_at(&plan, zero + samples(7.0)),
            Some("Sequence, transmission 2 of 2")
        );
        assert_eq!(phase_at(&plan, zero + samples(5.0)), None);
    }
}
