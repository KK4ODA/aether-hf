//! Debug mode: the sessions a host program ran, sent to the Aether project (ADR-0050).
//!
//! Field trials through a Winlink gateway on Aether need both sides of every session, and
//! asking a station for its files after the fact found the logs gone (ND1J, 2026-09-29) or
//! cost a PowerShell line in an email (KE4QCM, 2026-10-05). With `record.send_to_project` on
//! — the default during the trials — every session a program runs is recorded, and a
//! minute after it ends the daemon writes one zip of its recording, audio included, the logs
//! and the settings without their secrets, and uploads it to the project's script
//! (`upload::PROJECT_ENDPOINT`) on the upload's own thread.
//!
//! This is the queue that decides *when*: only while the station is idle, never under an
//! upload of the operator's own, a minute after the last session so a gateway's back-to-back
//! sessions go together, and again after half an hour when one fails — three times, then the
//! files stay on this computer and the log says so. Nothing here touches the network; the run
//! loop does what it says.
//!
//! **Offline is not a failure.** A station with no Internet — a mobile in a car — never reaches
//! the upload script at all. That costs no try: the sessions wait at the front and are tried
//! again every [`OFFLINE_RETRY_MS`] for as long as it takes, and the log says so once a spell.
//! And the queue is kept in a file beside the configuration ([`QUEUE_FILE`]), so a restart does
//! not lose it. On 2026-11-18 the mobile's three sessions failed with "No such host is known",
//! waited half an hour for a second try, and were gone when the daemon restarted for a profile
//! switch 21 minutes later; the author sent them by hand that evening (report 19 §0).
//!
//! **Nothing goes before the operator has answered** (ADR-0050 §7, 2026-11-23). Debug mode is
//! on by default, but its first upload waits until someone has been told and chose: the
//! panel's dialog, or `debug.answer` on the control API for a station with no panel. Sessions
//! recorded before then wait in the queue and go once the answer is to keep it on. The answer
//! is kept beside the configuration ([`ANSWER_FILE`]), not in it: it is what the operator was
//! told, not a setting, and an earlier version going back over the folder ignores it. The
//! one-line banner it replaces had been easy to miss, and uploads began whether or not anyone
//! had read it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// How long after the last session ended before its files go: a client that calls again at
/// once (Winlink Express after a failed session) puts both sessions in one zip.
pub const QUIET_MS: u64 = 60_000;

/// How long before a failed upload is tried again, times the tries so far.
pub const RETRY_MS: u64 = 30 * 60_000;

/// Tries before the files are left on this computer.
pub const MAX_TRIES: u32 = 3;

/// How long before an upload that never reached the script is tried again: no try is counted,
/// and it goes on until the Internet is back.
pub const OFFLINE_RETRY_MS: u64 = 10 * 60_000;

/// The file beside the configuration the queue is kept in.
pub const QUEUE_FILE: &str = "debug-waiting.json";

/// The file beside the configuration that says the operator answered debug mode's notice.
pub const ANSWER_FILE: &str = "debug-answered.json";

/// The operator's answer to debug mode's notice, as kept in [`ANSWER_FILE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    /// Whether the sessions are to go to the project.
    pub send: bool,
    /// When the operator answered, milliseconds since the Unix epoch.
    pub at_ms: u64,
}

/// The most sessions in one zip: a gateway's busy evening goes in several.
pub const MAX_PER_ZIP: usize = 6;

/// The most sessions waiting: past it the oldest is left on this computer.
pub const MAX_WAITING: usize = 24;

/// The most audio debug mode sends in a UTC day, in bytes. Past it a zip carries the logs and
/// the session files without the recordings' audio: K3JSJ's bench sent 488 MB in 90 minutes
/// (2026-12-20), and a station on a bench all day would fill the project's folder. The
/// author's choice, 2026-12-21.
pub const AUDIO_PER_DAY: u64 = 250_000_000;

/// Milliseconds in a day: the audio is counted from UTC midnight.
const DAY_MS: u64 = 86_400_000;

/// Callsigns that stand in for a real one: a bench's, or a program not yet set up. No such
/// station is on the air, so its sessions are not sent (2026-12-20: 25 zips of a bench under
/// N0CALL and N1CALL in one day).
pub const PLACEHOLDERS: [&str; 4] = ["NOCALL", "N0CALL", "N1CALL", "MYCALL"];

/// Whether `callsign` is a placeholder, whatever its SSID, portable part or case.
#[must_use]
pub fn placeholder(callsign: &str) -> bool {
    let call = callsign.trim();
    let call = call.split('-').next().unwrap_or(call);
    let base = call
        .split('/')
        .max_by_key(|part| part.len())
        .unwrap_or(call);
    PLACEHOLDERS.iter().any(|p| p.eq_ignore_ascii_case(base))
}

/// A session whose files are to go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pending {
    /// Its recording, by file stem.
    pub recording: String,
    /// The other station.
    pub remote: String,
    /// When it came up, milliseconds since the Unix epoch.
    pub started_ms: u64,
}

/// The queue, and what became of the last upload.
#[derive(Debug, Clone, Default, Serialize)]
pub struct DebugUploads {
    /// Waiting to go.
    pub waiting: Vec<Pending>,
    /// In the upload under way.
    pub sending: Vec<Pending>,
    /// Sessions sent since the daemon started.
    pub sent: u32,
    /// Why the last upload failed, while it is still to be tried again.
    pub last_error: Option<String>,
    /// Whether the operator has answered debug mode's notice: until then nothing goes.
    pub answered: bool,
    /// When the last session ended.
    #[serde(skip)]
    last_session_ms: u64,
    /// Failed tries of what is waiting at the front.
    #[serde(skip)]
    tries: u32,
    /// Not before this, after a failure.
    #[serde(skip)]
    retry_at_ms: Option<u64>,
    /// Since when the uploads have not reached the script, while they have not.
    #[serde(skip)]
    offline_since_ms: Option<u64>,
    /// Where the queue is kept, when it is.
    #[serde(skip)]
    path: Option<PathBuf>,
    /// Where the answer is kept, when it is.
    #[serde(skip)]
    answer_path: Option<PathBuf>,
    /// What is to go changed since the file was written.
    #[serde(skip)]
    changed: bool,
    /// The file could not be written once already: the log has said so.
    #[serde(skip)]
    save_failed: bool,
    /// The UTC day, counted from the Unix epoch, that `audio_sent` counts.
    #[serde(skip)]
    audio_day: u64,
    /// Audio sent that day, in bytes.
    pub audio_sent: u64,
    /// Audio in the upload under way, in bytes.
    #[serde(skip)]
    sending_audio: u64,
    /// Audio the upload under way left out for the day's limit, in bytes (0: none).
    #[serde(skip)]
    pub audio_left_out: u64,
}

/// The queue's file.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Kept {
    waiting: Vec<Pending>,
    /// The UTC day `audio_sent` counts, and the audio sent that day: kept, so a restart does
    /// not open the day's limit again.
    #[serde(default)]
    audio_day: u64,
    #[serde(default)]
    audio_sent: u64,
}

impl DebugUploads {
    /// The queue kept at `path`, if any: what an earlier run left waiting goes a minute after
    /// `now_ms`, as after a session. The answer to the notice is read from [`ANSWER_FILE`]
    /// beside it.
    #[must_use]
    pub fn open(path: Option<PathBuf>, now_ms: u64) -> Self {
        let kept = path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
            .unwrap_or_default();
        let answer_path = path.as_deref().map(|p| p.with_file_name(ANSWER_FILE));
        let answered = answer_path
            .as_deref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .is_some_and(|text| serde_json::from_str::<Answer>(&text).is_ok());
        Self {
            waiting: kept.waiting,
            audio_day: kept.audio_day,
            audio_sent: kept.audio_sent,
            answered,
            last_session_ms: now_ms,
            path,
            answer_path,
            ..Self::default()
        }
    }

    /// The operator answered the notice: kept in [`ANSWER_FILE`], and from now on what is
    /// due goes (when the answer is to keep debug mode on; off, the run loop clears the queue).
    ///
    /// # Errors
    /// The file could not be written: the answer holds for this run only.
    pub fn answer(&mut self, send: bool, now_ms: u64) -> std::io::Result<()> {
        self.answered = true;
        let Some(path) = &self.answer_path else {
            return Ok(());
        };
        let text = serde_json::to_string_pretty(&Answer {
            send,
            at_ms: now_ms,
        })
        .map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    /// Keep only what `exists` says is still on this computer; how many were let go.
    pub fn keep(&mut self, exists: impl Fn(&Pending) -> bool) -> usize {
        let before = self.waiting.len();
        self.waiting.retain(|pending| exists(pending));
        let gone = before - self.waiting.len();
        self.changed |= gone > 0;
        gone
    }

    /// Write the queue's file if what is to go changed: what waits and what is on its way, so a
    /// restart in the middle of an upload sends it again.
    ///
    /// # Errors
    /// The file could not be written.
    pub fn save_if_changed(&mut self) -> std::io::Result<()> {
        if !std::mem::take(&mut self.changed) {
            return Ok(());
        }
        let Some(path) = &self.path else {
            return Ok(());
        };
        let kept = Kept {
            waiting: self.sending.iter().chain(&self.waiting).cloned().collect(),
            audio_day: self.audio_day,
            audio_sent: self.audio_sent,
        };
        let text = serde_json::to_string_pretty(&kept).map_err(std::io::Error::other)?;
        let partial = path.with_extension("json.tmp");
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, path)
    }

    /// Whether a failure to write the file is the first: the log says it once.
    pub fn first_save_failure(&mut self) -> bool {
        !std::mem::replace(&mut self.save_failed, true)
    }

    /// A session ended whose files are to go. The oldest waiting goes past the limit — it is
    /// returned, for the log to say so.
    pub fn session_ended(&mut self, pending: Pending, now_ms: u64) -> Option<Pending> {
        self.last_session_ms = now_ms;
        self.waiting.push(pending);
        self.changed = true;
        (self.waiting.len() > MAX_WAITING).then(|| self.waiting.remove(0))
    }

    /// Whether the next zip is due: the operator has answered the notice, something waits,
    /// nothing is on its way, the station is idle and has been quiet a minute, and a failure's
    /// wait is over.
    #[must_use]
    pub fn due(&self, now_ms: u64, idle: bool, uploading: bool) -> bool {
        self.answered
            && !self.waiting.is_empty()
            && self.sending.is_empty()
            && idle
            && !uploading
            && now_ms >= self.last_session_ms.saturating_add(QUIET_MS)
            && self.retry_at_ms.is_none_or(|at| now_ms >= at)
    }

    /// The sessions for the next zip, now on their way.
    pub fn take(&mut self) -> Vec<Pending> {
        let n = self.waiting.len().min(MAX_PER_ZIP);
        self.sending = self.waiting.drain(..n).collect();
        self.sending.clone()
    }

    /// The upload under way is over. Sent, the sessions go; failed, they wait at the front
    /// for another try, unless they have had their tries — then they are returned, left on
    /// this computer.
    pub fn finished(&mut self, error: Option<String>, now_ms: u64) -> Vec<Pending> {
        let sending = std::mem::take(&mut self.sending);
        // the script was reached, whatever it said
        self.offline_since_ms = None;
        match error {
            None => {
                self.roll_day(now_ms);
                self.audio_sent = self
                    .audio_sent
                    .saturating_add(std::mem::take(&mut self.sending_audio));
                self.sent += u32::try_from(sending.len()).unwrap_or(u32::MAX);
                self.tries = 0;
                self.retry_at_ms = None;
                self.last_error = None;
                self.changed = true;
                Vec::new()
            }
            Some(error) => {
                self.sending_audio = 0;
                self.tries += 1;
                if self.tries >= MAX_TRIES {
                    self.tries = 0;
                    self.retry_at_ms = None;
                    self.last_error = Some(error);
                    self.changed = true;
                    return sending;
                }
                self.retry_at_ms = Some(now_ms + RETRY_MS * u64::from(self.tries));
                self.last_error = Some(error);
                let mut waiting = sending;
                waiting.append(&mut self.waiting);
                self.waiting = waiting;
                Vec::new()
            }
        }
    }

    /// The upload under way never reached the script: no Internet, or nothing on the way to
    /// it answered. No try is counted; the sessions wait at the front and go again after
    /// [`OFFLINE_RETRY_MS`]. Whether this begins a spell offline, for the log to say once.
    pub fn unreached(&mut self, error: String, now_ms: u64) -> bool {
        self.sending_audio = 0;
        let mut waiting = std::mem::take(&mut self.sending);
        waiting.append(&mut self.waiting);
        self.waiting = waiting;
        self.retry_at_ms = Some(now_ms + OFFLINE_RETRY_MS);
        self.last_error = Some(error);
        let began = self.offline_since_ms.is_none();
        self.offline_since_ms.get_or_insert(now_ms);
        began
    }

    /// Whether `bytes` of audio may go in the next zip: the day's audio and it within
    /// [`AUDIO_PER_DAY`].
    #[must_use]
    pub fn audio_fits(&self, bytes: u64, now_ms: u64) -> bool {
        let sent = if now_ms / DAY_MS == self.audio_day {
            self.audio_sent
        } else {
            0
        };
        sent.saturating_add(bytes) <= AUDIO_PER_DAY
    }

    /// The upload just started carries `bytes` of audio and left `left_out` bytes out for
    /// the limit.
    pub fn sending_with_audio(&mut self, bytes: u64, left_out: u64) {
        self.sending_audio = bytes;
        self.audio_left_out = left_out;
    }

    /// A new UTC day starts the count again.
    fn roll_day(&mut self, now_ms: u64) {
        let day = now_ms / DAY_MS;
        if day != self.audio_day {
            self.audio_day = day;
            self.audio_sent = 0;
        }
    }

    /// Whether an upload of the queue's is under way.
    #[must_use]
    pub fn sending(&self) -> bool {
        !self.sending.is_empty()
    }

    /// Forget what waits: debug mode was turned off.
    pub fn clear(&mut self) {
        self.waiting.clear();
        self.tries = 0;
        self.retry_at_ms = None;
        self.last_error = None;
        self.offline_since_ms = None;
        self.changed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A queue whose operator has answered the notice, keeping debug mode on.
    fn answered() -> DebugUploads {
        DebugUploads {
            answered: true,
            ..DebugUploads::default()
        }
    }

    fn session(call: &str, at: u64) -> Pending {
        Pending {
            recording: format!("rec-{call}-{at}"),
            remote: call.into(),
            started_ms: at,
        }
    }

    #[test]
    fn a_placeholder_callsign_is_known_whatever_its_ssid_or_case() {
        for call in ["N0CALL", "n1call-2", "NOCALL/P", "MYCALL-1-T", "W4/N0CALL"] {
            assert!(placeholder(call), "{call}");
        }
        for call in ["KK4ODA", "N0CALLS", "KN0CAL", "", "W8BOC-1"] {
            assert!(!placeholder(call), "{call}");
        }
    }

    #[test]
    fn a_session_goes_a_minute_after_the_last_one_and_only_while_idle() {
        let mut queue = answered();
        assert!(!queue.due(0, true, false), "nothing waits");
        queue.session_ended(session("W4TGA", 0), 1_000);
        assert!(!queue.due(30_000, true, false), "too soon after it ended");
        // another session at once: both wait for the quiet after the second
        queue.session_ended(session("ND1J", 40_000), 50_000);
        assert!(!queue.due(1_000 + QUIET_MS, true, false));
        let later = 50_000 + QUIET_MS;
        assert!(!queue.due(later, false, false), "not during a session");
        assert!(
            !queue.due(later, true, true),
            "not over the operator's own upload"
        );
        assert!(queue.due(later, true, false));
        let taken = queue.take();
        assert_eq!(taken.len(), 2);
        assert!(!queue.due(later, true, false), "one upload at a time");
        let left = queue.finished(None, later);
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(queue.sent, 2);
        assert!(queue.waiting.is_empty() && !queue.sending());
    }

    #[test]
    fn a_failure_waits_longer_each_time_and_then_leaves_the_files_here() {
        let mut queue = answered();
        queue.session_ended(session("KE4QCM", 0), 0);
        let mut now = QUIET_MS;
        for tries in 1..MAX_TRIES {
            assert!(queue.due(now, true, false));
            queue.take();
            let left = queue.finished(Some("offline".into()), now);
            assert!(left.is_empty(), "{left:?}");
            assert_eq!(queue.last_error.as_deref(), Some("offline"));
            let wait = RETRY_MS * u64::from(tries);
            assert!(!queue.due(now + wait - 1, true, false));
            now += wait;
        }
        assert!(queue.due(now, true, false));
        queue.take();
        let left = queue.finished(Some("offline".into()), now);
        assert_eq!(left, [session("KE4QCM", 0)]);
        assert!(queue.waiting.is_empty(), "{:?}", queue.waiting);
        // a new session starts afresh
        queue.session_ended(session("ND1J", now), now);
        assert!(queue.due(now + QUIET_MS, true, false));
    }

    #[test]
    fn offline_costs_no_try_and_the_sessions_wait_until_the_internet_is_back() {
        // 2026-11-18: the mobile had no Internet ("No such host is known"); its sessions are
        // tried every ten minutes for as long as that lasts, and the log speaks once
        let mut queue = answered();
        queue.session_ended(session("KK4ODA", 0), 0);
        let mut now = QUIET_MS;
        for spell in 0..(MAX_TRIES * 4) {
            assert!(queue.due(now, true, false), "try {spell}");
            queue.take();
            let began = queue.unreached("No such host is known".into(), now);
            assert_eq!(began, spell == 0, "said once a spell");
            assert_eq!(queue.waiting, [session("KK4ODA", 0)]);
            assert!(!queue.due(now + OFFLINE_RETRY_MS - 1, true, false));
            now += OFFLINE_RETRY_MS;
        }
        // back online: it goes, and a later spell is said again
        queue.take();
        let left = queue.finished(None, now);
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(queue.sent, 1);
        queue.session_ended(session("WD5EMA", now), now);
        now += QUIET_MS;
        queue.take();
        assert!(queue.unreached("offline".into(), now));
        // a failure that reached the script counts its tries as before, from none
        now += OFFLINE_RETRY_MS;
        queue.take();
        let left = queue.finished(Some("refused".into()), now);
        assert!(left.is_empty(), "{left:?}");
        assert_eq!(queue.tries, 1);
    }

    #[test]
    fn the_queue_outlives_a_restart() {
        // the mobile's daemon restarted for a profile switch 21 minutes after its first failed
        // upload, and what waited was gone
        let dir = std::env::temp_dir().join(format!("aether-debug-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(QUEUE_FILE);
        let mut queue = DebugUploads::open(Some(path.clone()), 0);
        assert!(queue.waiting.is_empty(), "no file yet");
        queue.answer(true, 0).expect("answer kept");
        queue.session_ended(session("KK4ODA", 0), 0);
        queue.session_ended(session("WD5EMA", 1), 1);
        queue.save_if_changed().expect("saved");
        // one on its way when the daemon stops goes again after the restart
        queue.take();
        queue.session_ended(session("N0CALL", 2), 2);
        queue.save_if_changed().expect("saved");
        let mut again = DebugUploads::open(Some(path.clone()), 1_000);
        assert_eq!(
            again.waiting,
            [
                session("KK4ODA", 0),
                session("WD5EMA", 1),
                session("N0CALL", 2)
            ]
        );
        assert!(
            !again.due(1_000 + QUIET_MS - 1, true, false),
            "a minute after the start"
        );
        assert!(again.due(1_000 + QUIET_MS, true, false));
        // a recording gone from this computer is let go
        assert_eq!(again.keep(|p| p.remote != "WD5EMA"), 1);
        again.save_if_changed().expect("saved");
        // sent, nothing is kept
        again.take();
        again.finished(None, 2_000);
        again.save_if_changed().expect("saved");
        let reopened = DebugUploads::open(Some(path), 3_000);
        assert!(reopened.waiting.is_empty(), "{:?}", reopened.waiting);
        assert!(reopened.answered, "the answer outlives a restart too");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_goes_before_the_notice_is_answered() {
        // 2026-11-23: two stations' sessions went to the project before anyone there need have
        // read the one-line banner; now the queue holds them until the operator has chosen
        let dir = std::env::temp_dir().join(format!("aether-debug-answer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(QUEUE_FILE);
        let mut queue = DebugUploads::open(Some(path.clone()), 0);
        assert!(
            !queue.answered,
            "a new station, or one that had only the banner, is asked"
        );
        queue.session_ended(session("N0CALL", 0), 0);
        queue.session_ended(session("N0CALL", 1), 1);
        let later = 10 * QUIET_MS;
        assert!(
            !queue.due(later, true, false),
            "recorded and kept, not sent"
        );
        assert_eq!(queue.waiting.len(), 2);
        // answered: what waited goes, and the answer is kept for the next start
        queue.answer(true, later).expect("answer kept");
        assert!(queue.due(later, true, false));
        let kept: Answer = serde_json::from_str(
            &std::fs::read_to_string(dir.join(ANSWER_FILE)).expect("answer file"),
        )
        .expect("answer");
        assert_eq!(
            kept,
            Answer {
                send: true,
                at_ms: later
            }
        );
        assert!(DebugUploads::open(Some(path.clone()), later).answered);
        // an answer to turn it off is an answer too: the setting, not the queue, says no
        queue.answer(false, later + 1).expect("answer kept");
        assert!(DebugUploads::open(Some(path), later).answered);
        // a queue with nowhere to keep its answer holds it for the run
        let mut bare = DebugUploads::default();
        bare.answer(true, 0).expect("nothing to write");
        assert!(bare.answered);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_busy_gateway_sends_in_several_zips_and_keeps_a_bounded_queue() {
        let mut queue = answered();
        let mut dropped = Vec::new();
        for i in 0..(MAX_WAITING as u64 + 2) {
            dropped.extend(queue.session_ended(session("N0CALL", i), i));
        }
        assert_eq!(dropped, [session("N0CALL", 0), session("N0CALL", 1)]);
        assert_eq!(queue.take().len(), MAX_PER_ZIP);
        assert_eq!(queue.waiting.len(), MAX_WAITING - MAX_PER_ZIP);
    }

    #[test]
    fn audio_past_the_days_limit_is_left_out_until_the_next_utc_day() {
        let mut uploads = answered();
        let noon = 20_000 * DAY_MS + DAY_MS / 2;
        assert!(uploads.audio_fits(AUDIO_PER_DAY, noon));
        uploads.session_ended(session("KK4ODA", noon), noon);
        uploads.take();
        uploads.sending_with_audio(200_000_000, 0);
        uploads.finished(None, noon);
        assert_eq!(uploads.audio_sent, 200_000_000);
        assert!(uploads.audio_fits(50_000_000, noon + 1));
        assert!(!uploads.audio_fits(50_000_001, noon + 1));
        // a failed upload counts nothing
        uploads.session_ended(session("KK4ODA", noon), noon);
        uploads.take();
        uploads.sending_with_audio(40_000_000, 0);
        uploads.finished(Some("refused".into()), noon + 2);
        assert_eq!(uploads.audio_sent, 200_000_000);
        // the next day starts again
        assert!(uploads.audio_fits(AUDIO_PER_DAY, noon + DAY_MS));
    }

    #[test]
    fn the_days_audio_outlives_a_restart() {
        let dir = std::env::temp_dir().join(format!("aether-debug-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join(QUEUE_FILE);
        let noon = 20_000 * DAY_MS + DAY_MS / 2;
        let mut uploads = DebugUploads::open(Some(path.clone()), noon);
        uploads.answer(true, noon).expect("answer");
        uploads.session_ended(session("KK4ODA", noon), noon);
        uploads.take();
        uploads.sending_with_audio(240_000_000, 0);
        uploads.finished(None, noon);
        uploads.save_if_changed().expect("save");
        let again = DebugUploads::open(Some(path), noon + 60_000);
        assert!(!again.audio_fits(20_000_000, noon + 60_000));
        std::fs::remove_dir_all(&dir).ok();
    }
}
