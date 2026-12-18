// SPDX-License-Identifier: MIT OR Apache-2.0
//! Aether Chat's journal (ADR-0157 §2.2): every message sent and received, kept beside the
//! configuration so that nothing unsent is lost to a restart.
//!
//! A folder `chat/` beside the configuration holds `store.json` (this station's store number,
//! drawn once, and whether chat's automatic transmissions are suspended) and one file of JSON
//! lines a station talked to. Each line is a message as it now stands, or what this station
//! holds of the other's store; a later line for the same message replaces an earlier one, so a
//! change is one line appended, never the file written again. A file that has grown to more
//! than twice its messages is written again whole when it is opened.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The folder beside the configuration.
pub const DIR: &str = "chat";

/// The file that holds the store number and the suspend switch.
const STORE_FILE: &str = "store.json";

/// Longest callsign a conversation is kept under.
const CALLSIGN_MAX: usize = 20;

/// Which way a message went.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Dir {
    /// Sent by this station.
    Out,
    /// Received from the other station.
    In,
}

/// What became of a message (ADR-0157 §2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageState {
    /// Waiting for a session with its station.
    Queued,
    /// Handed to the session up, not yet acknowledged by the link.
    Sending,
    /// The link says the other station has all of it: its modem holds it.
    Delivered,
    /// The other station's chat says it holds it (a greeting's or a receipt's "up to").
    Received,
    /// A person at the other station acknowledged it.
    Acknowledged,
    /// It will not go: cancelled by the operator.
    Failed,
    /// A datagram on the air that nobody confirms: a broadcast, or an answer to a roll call
    /// (ADR-0158).
    Sent,
    /// A datagram to one station that brought no receipt in the time asked: it goes in the
    /// next session with that station (ADR-0158).
    Unanswered,
}

/// How a message went or came: as Aether Chat's records, or as a line of plain text to or
/// from a station that does not speak chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Via {
    /// A text record (`docs/spec/chat-protocol.md` §4).
    Records,
    /// A line of text ended by a line feed.
    Text,
    /// Records in a chat datagram, outside any session (ADR-0158).
    Datagram,
}

/// What a message is (`docs/spec/chat-protocol.md` §4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageKind {
    /// Words (kind 1), or a line of plain text.
    #[default]
    Text,
    /// A person's acknowledgement of a message (kind 3): `refers`, `code` and the comment in
    /// `text`.
    Ack,
    /// A form (kind 4): `RadioPost`'s template by fingerprint and its values in `form`; `text`
    /// is the form as text.
    Form,
    /// A roll call (kind 13): the stations named in `roll`, each with its answer.
    #[serde(rename = "rollcall")]
    RollCall,
    /// A check-in (kind 11): the answer to a roll call names it in `refers`.
    #[serde(rename = "checkin")]
    CheckIn,
    /// A file offered (kind 5), and what became of its bytes in `file` (ADR-0159).
    File,
    /// A station's status (kind 10): the code in `code` (1 available … 6 closing), the words
    /// in `text` (ADR-0161).
    Status,
    /// A task (kind 12): its state in `code` (1 assigned … 5 unable), its words in `text`; a
    /// change to a task names it in `refers`, and `assigner` says whose counter that is
    /// (ADR-0161).
    Task,
}

/// Where a file stands (ADR-0159). The message's own state says where its offer stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileState {
    /// Offered; the receiver has not said it wants it.
    Offered,
    /// The receiver wants it: its bytes go, or wait for the next session.
    Accepted,
    /// It came whole and its SHA-256 matched.
    Complete,
    /// The receiver said no.
    Refused,
    /// The sender took it back.
    Cancelled,
    /// It came whole twice and its SHA-256 matched neither time: it is not kept.
    Corrupt,
}

/// A file's part of a message (ADR-0159): what was offered and what became of its bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileInfo {
    /// Its name as the sender gave it. Never used as a path.
    pub name: String,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256, in hex.
    pub sha256: String,
    /// Its media type, as the sender said it.
    pub media: String,
    /// Where it stands.
    pub state: FileState,
    /// Bytes handed to the link (sent) or held (received). Not written on each piece: a
    /// received file's length on disk says it again after a restart.
    #[serde(default)]
    pub done: u64,
    /// Where its bytes are kept, under `chat/files/`: the sender's copy, or the file received
    /// once whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The sender's store (a file received): a want names the offer by its counter there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<u32>,
    /// A want waits to go: the receiver's acceptance, or its word that the file came whole.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub want_due: bool,
    /// A file's end waits to go: 1 cancelled (the sender's), 2 refused (the receiver's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_due: Option<u8>,
    /// Times it came whole with a SHA-256 that did not match.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub mismatches: u8,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde's skip_serializing_if takes a reference
const fn is_zero(n: &u8) -> bool {
    *n == 0
}

/// A roll call's stations and what each answered (ADR-0158).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Roll {
    /// The silence before the first answer, in tenths of a second.
    pub gap_ds: u8,
    /// Each answer's slot, in tenths of a second.
    pub slot_ds: u8,
    /// The stations, in the order they answer.
    pub stations: Vec<RollEntry>,
    /// Every slot has passed: a station with no answer is marked missing.
    #[serde(default)]
    pub over: bool,
}

/// One station of a roll call.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RollEntry {
    /// The station named.
    pub callsign: String,
    /// When its check-in was heard, in milliseconds since 1970.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered_ms: Option<u64>,
    /// The SNR its check-in was heard at, in whole decibels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snr_db: Option<i16>,
    /// The words its check-in carried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remark: Option<String>,
}

/// One message, as the journal keeps it and the API shows it.
#[allow(clippy::struct_excessive_bools)] // each flag is a field of the record or the API
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// The other station.
    pub callsign: String,
    /// Which way it went.
    pub dir: Dir,
    /// Its number in this conversation and direction, from 1: what names it in the API.
    pub id: u32,
    /// Its counter on the air: an outgoing message's is its id; an incoming one's is the
    /// sender's counter, or 0 for a line of plain text.
    pub counter: u32,
    /// The words.
    pub text: String,
    /// When it was written or received, in milliseconds since 1970.
    pub at_ms: u64,
    /// What became of it.
    pub state: MessageState,
    /// When it last changed state.
    #[serde(default)]
    pub state_ms: u64,
    /// Its precedence: 0 routine, 1 welfare, 2 priority, 3 emergency.
    #[serde(default)]
    pub precedence: u8,
    /// Whether an acknowledgement by a person is asked.
    #[serde(default)]
    pub ack: bool,
    /// How it went or came, once it has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<Via>,
    /// Why it is in its state, when that needs saying.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What it is.
    #[serde(default)]
    pub kind: MessageKind,
    /// The counter of the other station's message it refers to (an acknowledgement's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refers: Option<u32>,
    /// An acknowledgement's code: 1 received, 2 understood, 3 will do, 4 unable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<u8>,
    /// On a message received: the code of the acknowledgement this station's operator gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answered: Option<u8>,
    /// A form's record payload in hex: the template's fingerprint and the values (`forms`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form: Option<String>,
    /// The incident this station worked when the message was written or received.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incident: Option<String>,
    /// Whether this station was in an exercise then: the log marks it EXERCISE.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exercise: bool,
    /// A broadcast received: the station that sent it (the conversation is [`ALL`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// A broadcast received: the sender's store, which with `from` and `counter` names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store: Option<u32>,
    /// A roll call's stations and their answers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roll: Option<Roll>,
    /// A file offered: what it is and what became of its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<FileInfo>,
    /// An acknowledgement of a broadcast (ADR-0161): `refers` names the broadcast by its
    /// counter in [`ALL`] (an outgoing one's: the other station's broadcast; an incoming
    /// one's: this station's).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub of_broadcast: bool,
    /// A task record whose sender assigned the task (ADR-0161): a new task, or the assigner's
    /// change to it (its `refers` then is the sender's own counter).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assigner: bool,
}

/// The conversation broadcasts are kept in, sent and received: every station's.
pub const ALL: &str = "ALL";

/// The incident or net this station works, its tactical call, and whether it is an exercise
/// (chat-protocol.md §4.1's greeting items). Kept beside the store number, over a restart.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Incident {
    /// The incident or net, as its people name it; empty for none.
    #[serde(default)]
    pub name: String,
    /// This station's tactical call (EOC, SHELTER-2); empty for none.
    #[serde(default)]
    pub tactical: String,
    /// An exercise: everything is marked EXERCISE on screen, in the greeting and in the log.
    #[serde(default)]
    pub exercise: bool,
    /// The net's stations, in their roll call order (ADR-0161): the rows of the net control
    /// table. Empty for no net list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net: Vec<String>,
}

impl Incident {
    /// What the incident stamps on a message: its name, if any.
    #[must_use]
    pub fn name(&self) -> Option<String> {
        (!self.name.is_empty()).then(|| self.name.clone())
    }
}

/// What an outgoing message is, beyond its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Written {
    /// Words.
    Words,
    /// A person's acknowledgement of the other station's message `refers` with `code`.
    Ack {
        /// The other station's counter for the message answered.
        refers: u32,
        /// 1 received, 2 understood, 3 will do, 4 unable.
        code: u8,
        /// The message answered is the other station's broadcast (ADR-0161).
        of_broadcast: bool,
    },
    /// This station's status, its code 1 available … 6 closing (ADR-0161).
    Status {
        /// The status code.
        code: u8,
    },
    /// A task: a new one (`refers` none), or a change to one (ADR-0161).
    Task {
        /// 1 assigned, 2 accepted, 3 done, 4 cancelled, 5 unable.
        state: u8,
        /// The task changed, by its counter.
        refers: Option<u32>,
        /// This station assigned the task: a new task, or the assigner's change to it.
        assigner: bool,
    },
    /// A form: its record payload in hex.
    Form(String),
    /// A check-in answering the roll call with counter `refers` in the other's broadcasts.
    CheckIn {
        /// The roll call's counter.
        refers: u32,
    },
    /// A roll call.
    RollCall(Roll),
    /// A file offered.
    File(FileInfo),
}

/// What this station holds of the other station's store.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    /// The other station's store number, once a greeting has said it.
    #[serde(default)]
    pub store: Option<u32>,
    /// The highest counter of that store held, with nothing missing below it.
    #[serde(default)]
    pub up_to: u32,
    /// Counters held above `up_to`: a message of higher precedence goes before older ones
    /// (§7 rule 5), so counters can arrive with a gap below them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub above: Vec<u32>,
    /// Messages received up to this time have been seen by the operator.
    #[serde(default)]
    pub read_ms: u64,
    /// The tactical call its last greeting gave.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tactical: Option<String>,
    /// The incident or net its last greeting named.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub incident: Option<String>,
    /// Its last greeting said it is in an exercise (the name, or empty).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exercise: Option<String>,
}

impl Peer {
    /// Whether the message with `counter` is held already.
    #[must_use]
    pub fn holds(&self, counter: u32) -> bool {
        counter <= self.up_to || self.above.contains(&counter)
    }

    /// The message with `counter` is now held: `up_to` moves over every counter held without a
    /// gap. Whether it was new.
    pub fn hold(&mut self, counter: u32) -> bool {
        if self.holds(counter) {
            return false;
        }
        self.above.push(counter);
        self.above.sort_unstable();
        while self.above.first() == Some(&(self.up_to + 1)) {
            self.above.remove(0);
            self.up_to += 1;
        }
        true
    }
}

/// One line of a conversation's file.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Line {
    Message(Box<Message>),
    Peer(Peer),
}

/// What the journal knows of one station.
#[derive(Debug, Clone, Default)]
pub struct Conversation {
    /// The messages, in the order they were written or received.
    pub messages: Vec<Message>,
    /// What is held of the other station's store.
    pub peer: Peer,
}

impl Conversation {
    /// The next id for a message going `dir`.
    fn next_id(&self, dir: Dir) -> u32 {
        self.messages
            .iter()
            .filter(|m| m.dir == dir)
            .map(|m| m.id)
            .max()
            .unwrap_or(0)
            + 1
    }

    /// A message by direction and id.
    #[must_use]
    pub fn message(&self, dir: Dir, id: u32) -> Option<&Message> {
        self.messages.iter().find(|m| m.dir == dir && m.id == id)
    }

    fn message_mut(&mut self, dir: Dir, id: u32) -> Option<&mut Message> {
        self.messages
            .iter_mut()
            .find(|m| m.dir == dir && m.id == id)
    }

    /// Messages received since the operator last read the conversation.
    #[must_use]
    pub fn unread(&self) -> usize {
        self.messages
            .iter()
            .filter(|m| m.dir == Dir::In && m.at_ms > self.peer.read_ms)
            .count()
    }
}

/// The store file.
#[derive(Debug, Serialize, Deserialize)]
struct StoreFile {
    store: u32,
    #[serde(default)]
    suspended: bool,
    #[serde(default)]
    incident: Incident,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    accept_files_from: Vec<String>,
}

/// How a received message came: its counter, precedence and ack request when it came as a
/// record, and which way it came.
#[derive(Debug, Clone)]
pub struct Heard {
    /// The sender's counter (0 for a plain line of text).
    pub counter: u32,
    /// Its precedence, 0 routine to 3 emergency.
    pub precedence: u8,
    /// The sender asked for a human acknowledgement.
    pub ack: bool,
    /// Records or plain text.
    pub via: Via,
    /// What it is.
    pub kind: MessageKind,
    /// The message it refers to (an acknowledgement's).
    pub refers: Option<u32>,
    /// An acknowledgement's code.
    pub code: Option<u8>,
    /// A form's record payload in hex.
    pub form: Option<String>,
    /// A broadcast's sender and store.
    pub from: Option<(String, u32)>,
    /// A roll call's stations.
    pub roll: Option<Roll>,
    /// A file offered.
    pub file: Option<FileInfo>,
    /// The record's leading byte had its top bit (ADR-0161): an acknowledgement of a broadcast,
    /// or a task's change by its assigner.
    pub flagged: bool,
}

impl Heard {
    /// A plain line of text: no counter, routine, no acknowledgement asked.
    #[must_use]
    pub fn text() -> Self {
        Self {
            counter: 0,
            precedence: 0,
            ack: false,
            via: Via::Text,
            kind: MessageKind::Text,
            refers: None,
            code: None,
            form: None,
            from: None,
            roll: None,
            file: None,
            flagged: false,
        }
    }
}

/// The journal: every conversation, the store number and the suspend switch.
#[derive(Debug)]
pub struct Journal {
    dir: Option<PathBuf>,
    store: u32,
    suspended: bool,
    incident: Incident,
    accept_files_from: Vec<String>,
    conversations: BTreeMap<String, Conversation>,
    /// Why the last write failed, if one did.
    fault: Option<String>,
    /// Whether the store file holds the store number: written with the first message, so a
    /// daemon that never chats leaves no folder behind.
    store_saved: bool,
}

/// A callsign as conversations are kept under it: upper case, letters, digits, `-` and `/`.
///
/// # Errors
/// When it is empty, too long or holds anything else.
pub fn normalise(callsign: &str) -> Result<String, &'static str> {
    let call = callsign.trim().to_ascii_uppercase();
    if call.is_empty() || call.len() > CALLSIGN_MAX {
        return Err("a callsign is 1 to 20 characters");
    }
    if !call
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'/')
    {
        return Err("a callsign is letters, digits, - and /");
    }
    Ok(call)
}

/// The file a conversation is kept in: `/` cannot be in a file's name.
fn file_name(callsign: &str) -> String {
    format!("{}.jsonl", callsign.replace('/', "_"))
}

/// A store number drawn at random: the standard library's hasher is seeded from the system's
/// randomness, which is all a store number needs (it tells two journals apart, nothing more).
fn draw_store() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    hasher.write_u32(std::process::id());
    let drawn = hasher.finish();
    // never 0: it reads as "no store" to a person looking at a greeting
    u32::try_from(drawn & 0xFFFF_FFFF).unwrap_or(1).max(1)
}

impl Journal {
    /// A journal kept nowhere: the tests', and a daemon's with no file.
    #[must_use]
    pub fn in_memory(store: u32) -> Self {
        Self {
            dir: None,
            store,
            suspended: false,
            incident: Incident::default(),
            accept_files_from: Vec::new(),
            conversations: BTreeMap::new(),
            fault: None,
            store_saved: false,
        }
    }

    /// The journal in `dir`, made if it is not there. A message left `sending` by a daemon
    /// that stopped mid-session is queued again: the session it went in is gone.
    #[must_use]
    pub fn open(dir: &Path) -> Self {
        let mut journal = Self::in_memory(0);
        let store_path = dir.join(STORE_FILE);
        match std::fs::read_to_string(&store_path)
            .ok()
            .and_then(|text| serde_json::from_str::<StoreFile>(&text).ok())
        {
            Some(file) => {
                journal.store = file.store;
                journal.suspended = file.suspended;
                journal.incident = file.incident;
                journal.accept_files_from = file.accept_files_from;
                journal.store_saved = true;
            }
            None => journal.store = draw_store(),
        }
        journal.dir = Some(dir.to_path_buf());
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
                    journal.load(&path);
                }
            }
        }
        journal
    }

    /// Read one conversation's file, and write it again whole when it has grown.
    fn load(&mut self, path: &Path) {
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        let mut conversation = Conversation::default();
        let mut callsign = None;
        let mut lines = 0usize;
        for line in text.lines() {
            lines += 1;
            match serde_json::from_str::<Line>(line) {
                Ok(Line::Message(mut message)) => {
                    callsign.get_or_insert_with(|| message.callsign.clone());
                    if message.state == MessageState::Sending {
                        message.state = MessageState::Queued;
                    }
                    if let Some(kept) = conversation.message_mut(message.dir, message.id) {
                        *kept = *message;
                    } else {
                        conversation.messages.push(*message);
                    }
                }
                Ok(Line::Peer(peer)) => conversation.peer = peer,
                Err(_) => {}
            }
        }
        let Some(callsign) = callsign else {
            return;
        };
        let rewrite = lines > 2 * conversation.messages.len() + 10;
        self.conversations.insert(callsign.clone(), conversation);
        if rewrite {
            self.rewrite(&callsign);
        }
    }

    /// This station's store number.
    #[must_use]
    pub const fn store(&self) -> u32 {
        self.store
    }

    /// Whether chat's automatic transmissions are suspended.
    #[must_use]
    pub const fn suspended(&self) -> bool {
        self.suspended
    }

    /// Suspend chat's automatic transmissions, or let them go again. Kept across restarts.
    pub fn set_suspended(&mut self, on: bool) {
        self.suspended = on;
        self.save_store();
    }

    /// The incident this station works.
    #[must_use]
    pub const fn incident(&self) -> &Incident {
        &self.incident
    }

    /// Change the incident. Kept across restarts.
    pub fn set_incident(&mut self, incident: Incident) {
        self.incident = incident;
        self.save_store();
    }

    /// The stations whose files are taken without asking (ADR-0159): none unless the operator
    /// names them.
    #[must_use]
    pub fn accept_files_from(&self) -> &[String] {
        &self.accept_files_from
    }

    /// Name the stations whose files are taken without asking. Kept across restarts.
    pub fn set_accept_files_from(&mut self, stations: Vec<String>) {
        self.accept_files_from = stations;
        self.save_store();
    }

    /// Why the last write failed, if one did.
    #[must_use]
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }

    /// Where the journal is kept.
    #[must_use]
    pub fn dir(&self) -> Option<&Path> {
        self.dir.as_deref()
    }

    /// Every conversation, by callsign.
    #[must_use]
    pub const fn conversations(&self) -> &BTreeMap<String, Conversation> {
        &self.conversations
    }

    /// One conversation.
    #[must_use]
    pub fn conversation(&self, callsign: &str) -> Option<&Conversation> {
        self.conversations.get(callsign)
    }

    /// A message written here, queued for `callsign`.
    pub fn add_out(
        &mut self,
        callsign: &str,
        text: &str,
        precedence: u8,
        ack: bool,
        now_ms: u64,
    ) -> Message {
        self.add_out_kind(callsign, text, precedence, ack, Written::Words, now_ms)
    }

    /// A message written here and queued for `callsign`: words, an acknowledgement or a form.
    pub fn add_out_kind(
        &mut self,
        callsign: &str,
        text: &str,
        precedence: u8,
        ack: bool,
        what: Written,
        now_ms: u64,
    ) -> Message {
        let mut roll = None;
        let mut checkin = None;
        let mut file = None;
        let mut of_broadcast = false;
        let mut assigner = false;
        let mut coded = None;
        let (kind, of, form) = match what {
            Written::Words => (MessageKind::Text, None, None),
            Written::Ack {
                refers,
                code,
                of_broadcast: broadcast,
            } => {
                of_broadcast = broadcast;
                (MessageKind::Ack, Some((refers, code)), None)
            }
            Written::Status { code } => {
                coded = Some(code);
                (MessageKind::Status, None, None)
            }
            Written::Task {
                state,
                refers,
                assigner: by,
            } => {
                coded = Some(state);
                checkin = refers;
                assigner = by;
                (MessageKind::Task, None, None)
            }
            Written::Form(payload) => (MessageKind::Form, None, Some(payload)),
            Written::CheckIn { refers } => {
                checkin = Some(refers);
                (MessageKind::CheckIn, None, None)
            }
            Written::RollCall(stations) => {
                roll = Some(stations);
                (MessageKind::RollCall, None, None)
            }
            Written::File(info) => {
                file = Some(info);
                (MessageKind::File, None, None)
            }
        };
        let conversation = self.conversations.entry(callsign.to_owned()).or_default();
        let id = conversation.next_id(Dir::Out);
        let message = Message {
            callsign: callsign.to_owned(),
            dir: Dir::Out,
            id,
            counter: id,
            text: text.to_owned(),
            at_ms: now_ms,
            state: MessageState::Queued,
            state_ms: now_ms,
            precedence: precedence.min(3),
            ack,
            via: None,
            reason: None,
            kind,
            refers: of.map(|(counter, _)| counter).or(checkin),
            code: of.map(|(_, code)| code).or(coded),
            answered: None,
            form,
            incident: self.incident.name(),
            exercise: self.incident.exercise,
            from: None,
            store: None,
            roll,
            file,
            of_broadcast,
            assigner,
        };
        conversation.messages.push(message.clone());
        self.append(callsign, &Line::Message(Box::new(message.clone())));
        message
    }

    /// A message received from `callsign`.
    pub fn add_in(&mut self, callsign: &str, text: &str, heard: Heard, now_ms: u64) -> Message {
        let Heard {
            counter,
            precedence,
            ack,
            via,
            kind,
            refers,
            code,
            form,
            from,
            roll,
            file,
            flagged,
        } = heard;
        let of_broadcast = flagged && kind == MessageKind::Ack;
        let assigner = kind == MessageKind::Task && (flagged || refers.is_none());
        let conversation = self.conversations.entry(callsign.to_owned()).or_default();
        let id = conversation.next_id(Dir::In);
        let message = Message {
            callsign: callsign.to_owned(),
            dir: Dir::In,
            id,
            counter,
            text: text.to_owned(),
            at_ms: now_ms,
            state: MessageState::Received,
            state_ms: now_ms,
            precedence: precedence.min(3),
            ack,
            via: Some(via),
            reason: None,
            kind,
            refers,
            code,
            answered: None,
            form,
            incident: self.incident.name(),
            exercise: self.incident.exercise,
            from: from.as_ref().map(|(call, _)| call.clone()),
            store: from.map(|(_, store)| store),
            roll,
            file,
            of_broadcast,
            assigner,
        };
        conversation.messages.push(message.clone());
        self.append(callsign, &Line::Message(Box::new(message.clone())));
        message
    }

    /// A roll call's stations and answers, changed. The changed message.
    pub fn set_roll(&mut self, callsign: &str, id: u32, roll: Roll) -> Option<Message> {
        let message = self
            .conversations
            .get_mut(callsign)?
            .message_mut(Dir::Out, id)?;
        if message.roll.as_ref() == Some(&roll) {
            return None;
        }
        message.roll = Some(roll);
        let changed = message.clone();
        self.append(callsign, &Line::Message(Box::new(changed.clone())));
        Some(changed)
    }

    /// Change an outgoing message: its new state, how it went, and why. Nothing is written
    /// when nothing changes. The changed message, if it changed.
    pub fn set_state(
        &mut self,
        callsign: &str,
        id: u32,
        state: MessageState,
        via: Option<Via>,
        reason: Option<&str>,
        now_ms: u64,
    ) -> Option<Message> {
        let message = self
            .conversations
            .get_mut(callsign)?
            .message_mut(Dir::Out, id)?;
        let via = via.or(message.via);
        let reason = reason.map(str::to_owned);
        if message.state == state && message.via == via && message.reason == reason {
            return None;
        }
        message.state = state;
        message.via = via;
        message.reason = reason;
        message.state_ms = now_ms;
        let changed = message.clone();
        self.append(callsign, &Line::Message(Box::new(changed.clone())));
        Some(changed)
    }

    /// A file's part of message `id` going `dir`, changed. Written to the journal only when
    /// `keep` (a change of state, not a piece's progress). The changed message.
    pub fn set_file(
        &mut self,
        callsign: &str,
        dir: Dir,
        id: u32,
        file: FileInfo,
        keep: bool,
    ) -> Option<Message> {
        let message = self.conversations.get_mut(callsign)?.message_mut(dir, id)?;
        if message.file.as_ref() == Some(&file) {
            return None;
        }
        message.file = Some(file);
        let changed = message.clone();
        if keep {
            self.append(callsign, &Line::Message(Box::new(changed.clone())));
        }
        Some(changed)
    }

    /// The operator acknowledged the received message `id` with `code`. The changed message.
    pub fn set_answered(&mut self, callsign: &str, id: u32, code: u8) -> Option<Message> {
        let message = self
            .conversations
            .get_mut(callsign)?
            .message_mut(Dir::In, id)?;
        message.answered = Some(code);
        let changed = message.clone();
        self.append(callsign, &Line::Message(Box::new(changed.clone())));
        Some(changed)
    }

    /// What this station holds of `callsign`'s store, changed.
    pub fn set_peer(&mut self, callsign: &str, peer: Peer) {
        let conversation = self.conversations.entry(callsign.to_owned()).or_default();
        if conversation.peer == peer {
            return;
        }
        conversation.peer = peer.clone();
        self.append(callsign, &Line::Peer(peer));
    }

    /// The operator has seen what `callsign` sent up to `now_ms`.
    pub fn mark_read(&mut self, callsign: &str, now_ms: u64) {
        let Some(conversation) = self.conversations.get(callsign) else {
            return;
        };
        let peer = Peer {
            read_ms: now_ms,
            ..conversation.peer.clone()
        };
        self.set_peer(callsign, peer);
    }

    fn save_store(&mut self) {
        let Some(dir) = self.dir.clone() else {
            return;
        };
        let text = serde_json::to_string_pretty(&StoreFile {
            store: self.store,
            suspended: self.suspended,
            incident: self.incident.clone(),
            accept_files_from: self.accept_files_from.clone(),
        })
        .unwrap_or_default();
        let result =
            std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(STORE_FILE), text));
        self.store_saved = result.is_ok();
        self.note(result);
    }

    fn append(&mut self, callsign: &str, line: &Line) {
        let Some(dir) = self.dir.clone() else {
            return;
        };
        if !self.store_saved {
            self.save_store();
        }
        let Ok(mut text) = serde_json::to_string(line) else {
            return;
        };
        text.push('\n');
        let result = std::fs::create_dir_all(&dir).and_then(|()| {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(file_name(callsign)))
                .and_then(|mut file| file.write_all(text.as_bytes()))
        });
        self.note(result);
    }

    fn rewrite(&mut self, callsign: &str) {
        let (Some(dir), Some(conversation)) = (self.dir.clone(), self.conversations.get(callsign))
        else {
            return;
        };
        let mut text = String::new();
        for message in &conversation.messages {
            if let Ok(line) = serde_json::to_string(&Line::Message(Box::new(message.clone()))) {
                let _ = writeln!(text, "{line}");
            }
        }
        if let Ok(line) = serde_json::to_string(&Line::Peer(conversation.peer.clone())) {
            let _ = writeln!(text, "{line}");
        }
        let path = dir.join(file_name(callsign));
        let temporary = path.with_extension("jsonl.new");
        let result =
            std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, &path));
        self.note(result);
    }

    fn note(&mut self, result: std::io::Result<()>) {
        self.fault = result.err().map(|e| e.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("aether-chat-journal-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_journal_keeps_its_messages_and_store_across_a_restart() {
        let dir = scratch("restart");
        let store = {
            let mut journal = Journal::open(&dir);
            let sent = journal.add_out("KK4ODA-2", "hello", 0, false, 10);
            journal.set_state("KK4ODA-2", sent.id, MessageState::Sending, None, None, 11);
            journal.add_in(
                "KK4ODA-2",
                "hi",
                Heard {
                    counter: 4,
                    precedence: 2,
                    ack: true,
                    via: Via::Records,
                    kind: MessageKind::Text,
                    refers: None,
                    code: None,
                    form: None,
                    from: None,
                    roll: None,
                    file: None,
                    flagged: false,
                },
                12,
            );
            journal.set_peer(
                "KK4ODA-2",
                Peer {
                    store: Some(9),
                    up_to: 4,
                    above: vec![6],
                    read_ms: 0,
                    ..Peer::default()
                },
            );
            journal.set_suspended(true);
            journal.store()
        };
        let journal = Journal::open(&dir);
        assert_eq!(journal.store(), store);
        assert!(journal.suspended());
        let conversation = journal.conversation("KK4ODA-2").expect("kept");
        // a message that was going when the daemon stopped is queued again
        assert_eq!(
            conversation.message(Dir::Out, 1).map(|m| m.state),
            Some(MessageState::Queued)
        );
        let heard = conversation.message(Dir::In, 1).expect("received");
        assert_eq!((heard.counter, heard.precedence, heard.ack), (4, 2, true));
        assert_eq!(conversation.peer.up_to, 4);
        assert_eq!(conversation.peer.above, vec![6]);
        assert_eq!(conversation.unread(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_grown_file_is_written_again_whole() {
        let dir = scratch("compact");
        {
            let mut journal = Journal::open(&dir);
            let sent = journal.add_out("W1AW", "x", 0, false, 1);
            for t in 0..40 {
                let state = if t % 2 == 0 {
                    MessageState::Sending
                } else {
                    MessageState::Queued
                };
                journal.set_state("W1AW", sent.id, state, None, None, t);
            }
        }
        let path = dir.join("W1AW.jsonl");
        assert!(std::fs::read_to_string(&path).unwrap().lines().count() > 40);
        let journal = Journal::open(&dir);
        assert_eq!(journal.conversation("W1AW").unwrap().messages.len(), 1);
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn counters_held_out_of_order_move_up_to_over_the_gap_once_it_fills() {
        let mut peer = Peer::default();
        assert!(peer.hold(3));
        assert!(peer.hold(1));
        assert_eq!((peer.up_to, peer.above.clone()), (1, vec![3]));
        assert!(!peer.hold(3));
        assert!(!peer.hold(1));
        assert!(peer.hold(2));
        assert_eq!((peer.up_to, peer.above.clone()), (3, vec![]));
        assert!(peer.holds(2) && !peer.holds(4));
    }

    #[test]
    fn callsigns_are_kept_in_upper_case_and_checked() {
        assert_eq!(normalise(" kk4oda-1 ").as_deref(), Ok("KK4ODA-1"));
        assert_eq!(normalise("VE3/KK4ODA").as_deref(), Ok("VE3/KK4ODA"));
        assert!(normalise("").is_err());
        assert!(normalise("A B").is_err());
        assert!(normalise("../etc").is_err());
        assert_eq!(file_name("VE3/KK4ODA"), "VE3_KK4ODA.jsonl");
    }
}
