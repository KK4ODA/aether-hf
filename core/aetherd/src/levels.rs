//! The sound card's own volumes, remembered and watched (the roadmap's P10-7).
//!
//! Windows keeps a volume for each sound card apart from the level Aether plays at, and resets
//! a USB codec's to its default after an update or a replug. A station whose drive was right
//! yesterday then transmits several decibels hot or cold, or hears its radio clipped, and the
//! audio does not say why. So the daemon remembers each device's volume at the end of the last
//! good session, reads it again every [`READ_EVERY`], and says when it has moved by
//! [`CHANGE_DB`] or more. It puts a volume back only when the operator asks
//! (`levels.restore`), or takes the new one as right (`levels.keep`).
//!
//! A good session is one that carried data either way, ended without an abort, and whose
//! receive audio was not clipping at its end: the levels then were working.
//!
//! This module holds no clock and does no reading: the run loop reads the volumes on a thread
//! of their own (`aether_volume`, which reads them on Windows only) and hands the readings in.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A volume this far from the remembered one, in either direction, has changed.
pub const CHANGE_DB: f32 = 1.0;
/// How often the volumes are read.
pub const READ_EVERY: Duration = Duration::from_secs(10);
/// The most devices remembered: the oldest is forgotten first.
pub const KEEP_AT_MOST: usize = 16;
/// The file beside the configuration.
pub const FILE: &str = "levels.json";

/// Which side of a sound card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// What the computer plays: the radio's transmit audio.
    Playback,
    /// What the computer records: the radio's receive audio.
    Recording,
}

impl Side {
    /// The side as the volume reader names it.
    #[must_use]
    pub const fn direction(self) -> aether_volume::Direction {
        match self {
            Self::Playback => aether_volume::Direction::Playback,
            Self::Recording => aether_volume::Direction::Recording,
        }
    }

    /// The side in the operator's words.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Playback => "playback",
            Self::Recording => "recording",
        }
    }
}

/// One device's volume as read.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Level {
    /// Windows' slider, 0 to 1.
    pub scalar: f32,
    /// The same, in decibels.
    pub db: f32,
    /// Muted.
    pub muted: bool,
}

impl From<aether_volume::Volume> for Level {
    fn from(volume: aether_volume::Volume) -> Self {
        Self {
            scalar: volume.scalar,
            db: volume.db,
            muted: volume.muted,
        }
    }
}

impl Level {
    /// The slider as Windows shows it, a whole number from 0 to 100.
    #[must_use]
    pub fn shown(&self) -> u32 {
        (f64::from(self.scalar) * 100.0).round().clamp(0.0, 100.0) as u32
    }
}

/// A device's volume at the end of a good session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// Which side.
    pub side: Side,
    /// The device's name, as the station opens it.
    pub device: String,
    /// Its volume then.
    pub level: Level,
    /// When, milliseconds since the Unix epoch.
    pub at_ms: u64,
    /// What made it good: `after a session with WD5EMA`, `kept by the operator`.
    pub why: String,
}

/// A device whose volume is not the one remembered.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Changed {
    /// Which side.
    pub side: Side,
    /// The device.
    pub device: String,
    /// What it was.
    pub was: Level,
    /// What it is.
    pub now: Level,
    /// The change, dB (positive: louder now).
    pub by_db: f32,
    /// When the remembered volume was taken.
    pub kept_at_ms: u64,
    /// Why it was remembered.
    pub why: String,
}

impl Changed {
    /// The sentence the log and the panel say.
    #[must_use]
    pub fn sentence(&self) -> String {
        let mute = match (self.was.muted, self.now.muted) {
            (false, true) => ", and muted",
            (true, false) => ", and unmuted",
            _ => "",
        };
        format!(
            "Windows' {} volume for {} is {} ({:+.1} dB{mute}); it was {} {}",
            self.side.word(),
            self.device,
            self.now.shown(),
            self.by_db,
            self.was.shown(),
            self.why,
        )
    }
}

/// The devices' volumes remembered, the last reading of each, and what has changed.
#[derive(Debug, Default)]
pub struct LevelGuard {
    path: Option<PathBuf>,
    kept: Vec<Kept>,
    /// The last reading of each device in use.
    now: Vec<(Side, String, Level)>,
    /// The changes already said, so each is said once.
    said: Vec<(Side, String, i32)>,
    /// Why the volumes cannot be read, once said.
    unreadable: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct File {
    kept: Vec<Kept>,
    /// The changes already said, kept across a restart: K2MO's log said one volume again at
    /// each of six starts of the daemon (2026-12-27). Absent in a file written before.
    #[serde(default)]
    said: Vec<(Side, String, i32)>,
}

impl LevelGuard {
    /// The remembered volumes in `path` (none when it is absent or unreadable).
    #[must_use]
    pub fn open(path: Option<PathBuf>) -> Self {
        let kept = path
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str::<File>(&text).ok())
            .map(|file| (file.kept, file.said))
            .unwrap_or_default();
        let (kept, said) = kept;
        Self {
            path,
            kept,
            said,
            ..Self::default()
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        let text = serde_json::to_string_pretty(&File {
            kept: self.kept.clone(),
            said: self.said.clone(),
        })
        .map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    /// The remembered volume of a device.
    #[must_use]
    pub fn kept(&self, side: Side, device: &str) -> Option<&Kept> {
        self.kept
            .iter()
            .find(|kept| kept.side == side && kept.device == device)
    }

    /// The last reading of a device.
    #[must_use]
    pub fn now(&self, side: Side, device: &str) -> Option<Level> {
        self.now
            .iter()
            .find(|(s, d, _)| *s == side && d == device)
            .map(|(_, _, level)| *level)
    }

    /// The devices in use are these: readings of any other are dropped.
    pub fn in_use(&mut self, devices: &[(Side, String)]) {
        self.now
            .retain(|(side, device, _)| devices.iter().any(|(s, d)| s == side && d == device));
    }

    /// Take a reading. Returns a change to say, the first time it is seen.
    pub fn read(&mut self, side: Side, device: &str, level: Level) -> Option<Changed> {
        self.unreadable = None;
        match self
            .now
            .iter_mut()
            .find(|(s, d, _)| *s == side && d == device)
        {
            Some(entry) => entry.2 = level,
            None => self.now.push((side, device.to_owned(), level)),
        }
        let change = self.change(side, device)?;
        // said once for each value it moves to, to the tenth of a decibel
        let mark = (
            side,
            device.to_owned(),
            (change.now.db * 10.0).round() as i32,
        );
        if self.said.contains(&mark) {
            return None;
        }
        self.said.retain(|(s, d, _)| !(*s == side && d == device));
        self.said.push(mark);
        // a write that fails only means the change may be said again after a restart
        let _ = self.save();
        Some(change)
    }

    /// A reading failed. Returns the reason to say, the first time.
    pub fn unreadable(&mut self, why: &str) -> Option<String> {
        if self.unreadable.as_deref() == Some(why) {
            return None;
        }
        self.unreadable = Some(why.to_owned());
        Some(why.to_owned())
    }

    fn change(&self, side: Side, device: &str) -> Option<Changed> {
        let kept = self.kept(side, device)?;
        let now = self.now(side, device)?;
        let by_db = now.db - kept.level.db;
        if by_db.abs() < CHANGE_DB && now.muted == kept.level.muted {
            return None;
        }
        Some(Changed {
            side,
            device: device.to_owned(),
            was: kept.level,
            now,
            by_db,
            kept_at_ms: kept.at_ms,
            why: kept.why.clone(),
        })
    }

    /// Every device in use whose volume is not the one remembered.
    #[must_use]
    pub fn changed(&self) -> Vec<Changed> {
        self.now
            .iter()
            .filter_map(|(side, device, _)| self.change(*side, device))
            .collect()
    }

    /// Remember the volumes read now, as `why` says, for every device in use (or only `side`).
    /// Returns how many were remembered.
    ///
    /// # Errors
    /// When the file cannot be written; the volumes are remembered for this run anyway.
    pub fn remember(
        &mut self,
        side: Option<Side>,
        at_ms: u64,
        why: &str,
    ) -> std::io::Result<usize> {
        let mut count = 0;
        for (s, device, level) in self.now.clone() {
            if side.is_some_and(|wanted| wanted != s) {
                continue;
            }
            self.kept
                .retain(|kept| !(kept.side == s && kept.device == device));
            self.kept.push(Kept {
                side: s,
                device: device.clone(),
                level,
                at_ms,
                why: why.to_owned(),
            });
            self.said
                .retain(|(said, d, _)| !(*said == s && *d == device));
            count += 1;
        }
        // the newest last: the oldest go first
        self.kept.sort_by_key(|kept| kept.at_ms);
        let over = self.kept.len().saturating_sub(KEEP_AT_MOST);
        self.kept.drain(..over);
        if count > 0 {
            self.save()?;
        }
        Ok(count)
    }

    /// What `status.levels` says: whether volumes are read here, each device in use with its
    /// volume and the one remembered, and what changed.
    #[must_use]
    pub fn status(&self) -> Value {
        let devices: Vec<Value> = self
            .now
            .iter()
            .map(|(side, device, level)| {
                json!({
                    "side": side,
                    "device": device,
                    "now": level,
                    "shown": level.shown(),
                    "kept": self.kept(*side, device),
                })
            })
            .collect();
        json!({
            "supported": aether_volume::supported(),
            "devices": devices,
            "changed": self.changed(),
            "unreadable": self.unreadable,
        })
    }
}

/// One device's reading: its volume, or why it could not be read.
pub type Reading = (Side, String, Result<Level, String>);

/// The volumes read on a thread of their own, every [`READ_EVERY`]: a read goes through the
/// platform's audio service, which the run loop must never wait on.
#[derive(Debug, Default)]
pub struct Reads {
    due: Option<std::time::Instant>,
    waiting: Option<std::sync::mpsc::Receiver<Vec<Reading>>>,
}

impl Reads {
    /// Start a read of `devices` when one is due, and hand back the last one when it has
    /// finished. Nothing is read where the volumes cannot be (off Windows).
    pub fn poll(
        &mut self,
        now: std::time::Instant,
        devices: &[(Side, String)],
    ) -> Option<Vec<Reading>> {
        if let Some(waiting) = &self.waiting {
            return match waiting.try_recv() {
                Ok(readings) => {
                    self.waiting = None;
                    Some(readings)
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.waiting = None;
                    None
                }
            };
        }
        if !aether_volume::supported()
            || devices.is_empty()
            || self.due.is_some_and(|due| now < due)
        {
            return None;
        }
        self.due = Some(now + READ_EVERY);
        let devices = devices.to_vec();
        let (tell, hear) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("levels".into())
            .spawn(move || {
                let readings = devices
                    .into_iter()
                    .map(|(side, device)| {
                        let read = aether_volume::read(&device, side.direction())
                            .map(Level::from)
                            .map_err(|error| error.to_string());
                        (side, device, read)
                    })
                    .collect();
                tell.send(readings).ok();
            });
        if spawned.is_ok() {
            self.waiting = Some(hear);
        }
        None
    }

    /// Read again at the next pass: after a volume was put back, or a device changed.
    pub fn soon(&mut self) {
        self.due = None;
    }
}

/// Whether a session ended this way leaves the levels as they should be.
#[must_use]
pub fn good_session(session: &crate::sessions::Session, clipping: bool) -> bool {
    let carried = session.bytes_acked > 0 || session.bytes_received > 0;
    carried && !clipping && !session.end.contains("abort")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(scalar: f32, db: f32) -> Level {
        Level {
            scalar,
            db,
            muted: false,
        }
    }

    const CODEC: &str = "Speakers (USB Audio CODEC)";

    #[test]
    fn a_volume_moved_after_a_good_session_is_said_once() {
        let mut guard = LevelGuard::default();
        assert!(
            guard
                .read(Side::Playback, CODEC, level(0.30, -18.6))
                .is_none()
        );
        assert_eq!(
            guard
                .remember(None, 1, "after a session with WD5EMA")
                .expect("no file"),
            1
        );
        // within a decibel: nothing to say
        assert!(
            guard
                .read(Side::Playback, CODEC, level(0.31, -18.0))
                .is_none()
        );
        // Windows reset it to 100
        let change = guard
            .read(Side::Playback, CODEC, level(1.0, 0.0))
            .expect("said");
        assert!((change.by_db - 18.6).abs() < 1e-4);
        assert_eq!(
            change.sentence(),
            "Windows' playback volume for Speakers (USB Audio CODEC) is 100 (+18.6 dB); it was \
             30 after a session with WD5EMA"
        );
        // read again unchanged: said once
        assert!(guard.read(Side::Playback, CODEC, level(1.0, 0.0)).is_none());
        assert_eq!(guard.changed().len(), 1);
        // taken as right: nothing has changed any more
        guard
            .remember(Some(Side::Playback), 2, "kept by the operator")
            .expect("no file");
        assert_eq!(guard.changed(), Vec::new());
    }

    #[test]
    fn a_device_never_remembered_is_never_changed() {
        let mut guard = LevelGuard::default();
        assert!(
            guard
                .read(Side::Recording, CODEC, level(1.0, 0.0))
                .is_none()
        );
        assert_eq!(guard.changed(), Vec::new());
    }

    #[test]
    fn muting_is_a_change() {
        let mut guard = LevelGuard::default();
        guard.read(Side::Recording, CODEC, level(0.3, -10.0));
        guard.remember(None, 1, "after a session").expect("no file");
        let mut muted = level(0.3, -10.0);
        muted.muted = true;
        let change = guard.read(Side::Recording, CODEC, muted).expect("said");
        assert!(
            change
                .sentence()
                .ends_with("(+0.0 dB, and muted); it was 30 after a session")
        );
    }

    #[test]
    fn the_volumes_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("aether-levels-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join(FILE);
        let mut guard = LevelGuard::open(Some(path.clone()));
        guard.read(Side::Playback, CODEC, level(0.30, -18.6));
        guard
            .remember(None, 7, "after a session with WD5EMA")
            .expect("written");
        let mut again = LevelGuard::open(Some(path.clone()));
        assert_eq!(again.kept(Side::Playback, CODEC).map(|k| k.at_ms), Some(7));
        assert!(again.read(Side::Playback, CODEC, level(1.0, 0.0)).is_some());
        // said once across a restart too (K2MO's six starts, 2026-12-27), and again when the
        // volume moves on
        let mut third = LevelGuard::open(Some(path));
        assert!(third.read(Side::Playback, CODEC, level(1.0, 0.0)).is_none());
        assert_eq!(third.changed().len(), 1);
        assert!(
            third
                .read(Side::Playback, CODEC, level(0.5, -6.0))
                .is_some()
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn at_most_sixteen_devices_are_remembered() {
        let mut guard = LevelGuard::default();
        for n in 0..20u64 {
            guard.in_use(&[]);
            guard.read(Side::Playback, &format!("card {n}"), level(0.5, -6.0));
            guard.remember(None, n, "after a session").expect("no file");
        }
        assert_eq!(guard.kept.len(), KEEP_AT_MOST);
        assert!(guard.kept(Side::Playback, "card 3").is_none());
        assert!(guard.kept(Side::Playback, "card 19").is_some());
    }
}
