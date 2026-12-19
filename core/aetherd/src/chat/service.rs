// SPDX-License-Identifier: MIT OR Apache-2.0
//! Aether Chat's service (ADR-0157): what a session with another station carries for chat, with
//! no I/O of its own. The run loop tells it when the station's own session comes and goes and
//! what arrives; it answers with what to hand the link, and keeps the journal.
//!
//! The rules are `docs/spec/chat-protocol.md` §7:
//!
//! - Nothing goes until this station has something to say; then its greeting, then its records.
//! - A greeting received is answered with this station's greeting before anything else of its
//!   own. A greeting's "up to" is a receipt.
//! - The stream is read as records only when its first two bytes are a greeting's; otherwise as
//!   lines of text. A station that does not state the chat bit is sent lines of text.
//! - Records go in precedence order, emergency first, and in counter order within a precedence;
//!   a receiver keeps the counters it holds above a gap, and shows none twice.
//! - What is handed the link is paced: at most one transmission's worth waits there unsent, so a
//!   message of higher precedence written now goes before everything not yet handed over.
//! - A message sent in a session and not covered by the other's greeting in the next is sent
//!   again.

use aether_chat::{Greeting, Kind, Precedence, Record, StreamReader};

use super::journal::{Dir, Heard, Journal, Message, MessageKind, MessageState, Peer, Via, Written};

/// A received line longer than this is not text: the session's bytes are left to the panel.
const LINE_MAX: usize = 4096;

/// After this much text in a session the rest is left to the panel: a program's file sent
/// without a program at this end is not a conversation to keep.
const SESSION_TEXT_MAX: usize = 64 * 1024;

/// What the service hands the link.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// Bytes for the session, not followed.
    Send(Vec<u8>),
    /// Bytes for the session, followed under a reference: a delivery comes back for it.
    Track(Vec<u8>, String),
    /// A chat datagram, outside any session (ADR-0158).
    Datagram(super::datagram::Outgoing),
}

/// How the other station's stream is being read.
#[derive(Debug)]
enum Reading {
    /// Nothing has come, or too little to tell.
    Unknown(Vec<u8>),
    /// Records: the stream began with a greeting.
    Records(StreamReader),
    /// Lines of text.
    Text,
    /// Not chat's: bytes that are not text came, or too much. The panel shows them.
    Raw,
}

/// The session up, as chat sees it.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // independent facts about one session
pub(super) struct Session {
    pub(super) remote: String,
    /// When the session came up: a message the link delivered before then, in an earlier
    /// session, is the only kind sent again before a receipt says what came.
    began_ms: u64,
    /// Both stations stated the chat bit, and nothing else wrote to the session first.
    records_out: bool,
    reading: Reading,
    greeted: bool,
    greeting_heard: bool,
    /// Messages sent before the other's greeting said what it holds: none go again until it
    /// has, or they would arrive out of counter order.
    waiting_for_greeting: bool,
    /// The "up to" last said to the other station.
    receipt_said: u32,
    /// When a message last arrived with no receipt said for it since: a receipt goes alone
    /// once nothing has gone with it for [`RECEIPT_QUIET_MS`].
    unreceipted_since: Option<u64>,
    text: Vec<u8>,
    text_total: usize,
    raw_used: bool,
    records_sent: bool,
    /// Messages the operator sent in this session: while chat is suspended only these go, a
    /// person's own act, never what waited from before.
    pub(super) asked: Vec<u32>,
    /// Messages wait that the pacing held back: the run loop's passes hand them over as the
    /// link takes what it holds.
    pub(super) backlog: bool,
    /// Files going, by the offer's id: the next byte to hand the link (ADR-0159).
    pub(super) sending: std::collections::BTreeMap<u32, u64>,
    /// Files coming whose want went in this session, by the message's id.
    pub(super) wanted: std::collections::BTreeSet<u32>,
    /// Files coming that the operator accepted in this session: while chat is suspended only
    /// these are asked for.
    pub(super) accepted: Vec<u32>,
    /// Files of this station's whose end went in this session with no word yet that they came
    /// whole: the end goes once a session until that word comes.
    pub(super) ended: std::collections::BTreeSet<u32>,
}

impl Session {
    fn new(remote: String, speaks_chat: bool, now_ms: u64) -> Self {
        Self {
            remote,
            began_ms: now_ms,
            records_out: speaks_chat,
            reading: Reading::Unknown(Vec::new()),
            greeted: false,
            greeting_heard: false,
            waiting_for_greeting: false,
            receipt_said: 0,
            unreceipted_since: None,
            text: Vec::new(),
            text_total: 0,
            raw_used: false,
            records_sent: false,
            asked: Vec::new(),
            backlog: false,
            sending: std::collections::BTreeMap::new(),
            wanted: std::collections::BTreeSet::new(),
            accepted: Vec::new(),
            ended: std::collections::BTreeSet::new(),
        }
    }
}

/// How much chat may hand the link now (`docs/spec/chat-protocol.md` §7 rule 5): what the link
/// holds unsent goes first, so the pacing keeps that to one transmission's worth, and a message
/// of higher precedence written meanwhile waits behind no more than that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    /// Bytes chat may add to what the link holds unsent.
    pub left: usize,
    /// The link holds nothing unsent: one record goes whatever its size.
    pub link_empty: bool,
}

impl Room {
    /// No pacing: the tests', and a station with no link to ask.
    pub const UNLIMITED: Self = Self {
        left: usize::MAX,
        link_empty: true,
    };

    /// No room yet: the link cuts its next transmission later, and what waits here until just
    /// before then can still be put in precedence order.
    pub const HELD: Self = Self {
        left: 0,
        link_empty: false,
    };

    /// Room in a link that carries `transmission` bytes a transmission and holds `unsent`.
    #[must_use]
    pub const fn of(transmission: usize, unsent: usize) -> Self {
        Self {
            left: transmission.saturating_sub(unsent),
            link_empty: unsent == 0,
        }
    }
}

/// The words an acknowledgement's code is shown with.
#[must_use]
pub const fn ack_word(code: u8) -> &'static str {
    match code {
        1 => "Received",
        2 => "Understood",
        3 => "Will do",
        4 => "Unable",
        _ => "Acknowledged",
    }
}

/// An acknowledgement's kind on the air.
const fn ack_kind(code: u8) -> aether_chat::records::AckKind {
    use aether_chat::records::AckKind;
    match code {
        2 => AckKind::Understood,
        3 => AckKind::WillDo,
        4 => AckKind::Unable,
        _ => AckKind::Received,
    }
}

/// How long a station waits, after a message arrived, for something of its own to carry the
/// receipt before it sends the receipt alone. A burst's messages arrive together; 4 s takes
/// them all in one receipt and is well inside the next exchange.
pub const RECEIPT_QUIET_MS: u64 = 4_000;

/// Why a raw `send` is refused.
pub const RECORDS_FLOW: &str = "Aether Chat is carrying this session's messages: send them with \
                                chat.send, which keeps them in order and in the journal.";

/// The reference a message goes under.
fn reference(id: u32) -> String {
    format!("chat:{id}")
}

/// The message a reference names.
#[must_use]
pub fn reference_id(reference: &str) -> Option<u32> {
    reference.strip_prefix("chat:")?.parse().ok()
}

/// Aether Chat's service.
#[derive(Debug)]
pub struct Chat {
    journal: Journal,
    pub(super) session: Option<Session>,
    pub(super) changed: Vec<Message>,
    pub(super) room: Room,
    /// Files' bytes (ADR-0159).
    pub(super) files: super::files::Files,
    /// Datagrams waiting for their receipts, and roll calls for their answers.
    pub(super) air: super::datagram::Waiting,
    /// Files to every station on the air (ADR-0160).
    pub(super) casts: super::broadcast::Casts,
}

impl Chat {
    /// The service over a journal.
    #[must_use]
    pub fn new(journal: Journal) -> Self {
        let files = journal
            .dir()
            .map_or_else(super::files::Files::in_memory, |dir| {
                super::files::Files::at(dir.join(super::files::DIR))
            });
        Self {
            journal,
            session: None,
            changed: Vec::new(),
            room: Room::UNLIMITED,
            files,
            air: super::datagram::Waiting::new(),
            casts: super::broadcast::Casts::new(),
        }
    }

    /// How much may be handed the link now; the run loop sets it each pass.
    pub const fn set_room(&mut self, room: Room) {
        self.room = room;
    }

    /// The journal.
    #[must_use]
    pub const fn journal(&self) -> &Journal {
        &self.journal
    }

    /// The journal, to change.
    pub const fn journal_mut(&mut self) -> &mut Journal {
        &mut self.journal
    }

    /// The station chat is in a session with.
    #[must_use]
    pub fn session_remote(&self) -> Option<&str> {
        self.session.as_ref().map(|s| s.remote.as_str())
    }

    /// Whether the session carries records out.
    #[must_use]
    pub fn session_records(&self) -> Option<bool> {
        self.session.as_ref().map(|s| s.records_out && !s.raw_used)
    }

    /// Messages that changed since the last call: the `chat` events.
    pub fn take_changed(&mut self) -> Vec<Message> {
        std::mem::take(&mut self.changed)
    }

    /// The station's own session with `remote` is up. `speaks_chat`: both stations stated the
    /// chat bit. What to hand the link.
    pub fn session_up(&mut self, remote: &str, speaks_chat: bool, now_ms: u64) -> Vec<Out> {
        self.session = Some(Session::new(remote.to_owned(), speaks_chat, now_ms));
        // a message queued earlier goes without a click: held while chat is suspended
        if self.journal.suspended() {
            return Vec::new();
        }
        self.flush(now_ms)
    }

    /// Change the incident this station works; the next greeting says it.
    pub fn set_incident(&mut self, incident: super::journal::Incident) {
        self.journal.set_incident(incident);
    }

    /// Suspend chat's automatic transmissions, or let them go again: lifted, what waited goes
    /// at once (the queue, then a receipt owed). Kept across a restart by the journal.
    pub fn suspend(&mut self, on: bool, now_ms: u64) -> Vec<Out> {
        self.journal.set_suspended(on);
        if on || self.session.is_none() {
            return Vec::new();
        }
        let mut outs = self.flush(now_ms);
        outs.extend(self.tick(now_ms));
        outs
    }

    /// The session ended. A message handed to it and not delivered waits for the next.
    pub fn session_down(&mut self, now_ms: u64) {
        let Some(mut session) = self.session.take() else {
            return;
        };
        // a line the other station never ended is still its words
        if matches!(session.reading, Reading::Text) && !session.text.is_empty() {
            let line = std::mem::take(&mut session.text);
            self.take_line(&session.remote, &line, now_ms);
        }
        let sending: Vec<u32> = self
            .journal
            .conversation(&session.remote)
            .map(|c| {
                c.messages
                    .iter()
                    .filter(|m| m.dir == Dir::Out && m.state == MessageState::Sending)
                    .map(|m| m.id)
                    .collect()
            })
            .unwrap_or_default();
        for id in sending {
            self.set(
                &session.remote,
                id,
                MessageState::Queued,
                None,
                Some("the session ended first"),
                now_ms,
            );
        }
    }

    /// A program wrote to the session with `send`. Refused once records went; otherwise chat
    /// sends this session's messages as text after it.
    ///
    /// # Errors
    /// [`RECORDS_FLOW`] once records have gone.
    pub fn note_raw_send(&mut self) -> Result<(), &'static str> {
        let Some(session) = self.session.as_mut() else {
            return Ok(());
        };
        if session.records_sent {
            return Err(RECORDS_FLOW);
        }
        session.raw_used = true;
        Ok(())
    }

    /// The operator writes to `to`. Queued, and handed to the session if it is with `to`.
    pub fn send(
        &mut self,
        to: &str,
        text: &str,
        precedence: u8,
        ack: bool,
        now_ms: u64,
    ) -> (Message, Vec<Out>) {
        let message = self.journal.add_out(to, text, precedence, ack, now_ms);
        let outs = self.queued(&message, now_ms);
        (message, outs)
    }

    /// The operator sends `to` a message of another kind (ADR-0162: a status, a task) in a
    /// session: queued, and handed to the session if it is with `to`.
    pub fn send_kind(
        &mut self,
        to: &str,
        text: &str,
        precedence: u8,
        ack: bool,
        what: Written,
        now_ms: u64,
    ) -> (Message, Vec<Out>) {
        let message = self
            .journal
            .add_out_kind(to, text, precedence, ack, what, now_ms);
        let outs = self.queued(&message, now_ms);
        (message, outs)
    }

    /// The operator sends `to` a form filled in (`forms::fill`).
    pub fn send_form(
        &mut self,
        to: &str,
        filled: &super::forms::Filled,
        precedence: u8,
        ack: bool,
        now_ms: u64,
    ) -> (Message, Vec<Out>) {
        let mut payload = filled.fingerprint.to_vec();
        payload.extend(&filled.body);
        let message = self.journal.add_out_kind(
            to,
            &filled.text,
            precedence,
            ack,
            Written::Form(super::forms::hex(&payload)),
            now_ms,
        );
        let outs = self.queued(&message, now_ms);
        (message, outs)
    }

    /// A message the operator wrote, queued: handed to the session if it is with its station.
    fn queued(&mut self, message: &Message, now_ms: u64) -> Vec<Out> {
        self.changed.push(message.clone());
        if self.session_remote() != Some(message.callsign.as_str()) {
            return Vec::new();
        }
        if let Some(session) = self.session.as_mut() {
            session.asked.push(message.id);
        }
        self.flush(now_ms)
    }

    /// The operator acknowledges `callsign`'s message `id` with `code` (1 received, 2
    /// understood, 3 will do, 4 unable) and an optional comment. The acknowledgement is a
    /// message of its own, at the precedence of the one it answers.
    ///
    /// # Errors
    /// When there is no such message, or it came as plain text, which cannot be answered so.
    pub fn acknowledge(
        &mut self,
        callsign: &str,
        id: u32,
        code: u8,
        comment: &str,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        if !(1..=4).contains(&code) {
            return Err("an acknowledgement is 1 received, 2 understood, 3 will do or 4 unable");
        }
        let of = self
            .journal
            .conversation(callsign)
            .and_then(|c| c.message(Dir::In, id))
            .cloned()
            .ok_or("there is no such message")?;
        if of.via != Some(Via::Records) || of.counter == 0 {
            return Err("it came as a line of plain text: that station reads no acknowledgements");
        }
        if of.kind == MessageKind::Ack {
            return Err("an acknowledgement is not acknowledged");
        }
        let message = self.journal.add_out_kind(
            callsign,
            comment,
            of.precedence,
            false,
            Written::Ack {
                refers: of.counter,
                code,
                of_broadcast: false,
            },
            now_ms,
        );
        if let Some(answered) = self.journal.set_answered(callsign, id, code) {
            self.changed.push(answered);
        }
        let outs = self.queued(&message, now_ms);
        Ok((message, outs))
    }

    /// The operator takes back a message not yet delivered.
    ///
    /// # Errors
    /// When there is no such message, or it has gone already.
    pub fn cancel(
        &mut self,
        callsign: &str,
        id: u32,
        now_ms: u64,
    ) -> Result<Message, &'static str> {
        let state = self
            .journal
            .conversation(callsign)
            .and_then(|c| c.message(Dir::Out, id))
            .map(|m| m.state)
            .ok_or("there is no such message")?;
        if !matches!(state, MessageState::Queued | MessageState::Unanswered) {
            return Err("only a message still queued can be cancelled");
        }
        self.set(
            callsign,
            id,
            MessageState::Failed,
            None,
            Some("cancelled"),
            now_ms,
        )
        .ok_or("there is no such message")
    }

    /// The link's word on a message followed under a reference.
    pub fn delivered(&mut self, reference: &str, delivered: bool, now_ms: u64) {
        let (Some(id), Some(remote)) = (
            reference_id(reference),
            self.session.as_ref().map(|s| s.remote.clone()),
        ) else {
            return;
        };
        let Some(message) = self
            .journal
            .conversation(&remote)
            .and_then(|c| c.message(Dir::Out, id))
            .cloned()
        else {
            return;
        };
        if message.state != MessageState::Sending {
            return;
        }
        if delivered {
            self.set(&remote, id, MessageState::Delivered, None, None, now_ms);
        } else {
            self.set(
                &remote,
                id,
                MessageState::Queued,
                None,
                Some("the session ended first"),
                now_ms,
            );
        }
    }

    /// Bytes the session delivered. Whether chat took them (the panel shows the rest), and
    /// what to hand the link.
    pub fn received(&mut self, bytes: &[u8], now_ms: u64) -> (bool, Vec<Out>) {
        let Some(session) = self.session.as_mut() else {
            return (false, Vec::new());
        };
        if let Reading::Unknown(held) = &mut session.reading {
            held.extend_from_slice(bytes);
            if held.len() < 2 && held.first().is_none_or(|b| *b == 0) {
                return (true, Vec::new());
            }
            let held = std::mem::take(held);
            session.reading = if held.starts_with(&[0, 0]) {
                Reading::Records(StreamReader::new())
            } else {
                Reading::Text
            };
            return self.read(&held, now_ms);
        }
        self.read(bytes, now_ms)
    }

    fn read(&mut self, bytes: &[u8], now_ms: u64) -> (bool, Vec<Out>) {
        let Some(session) = self.session.as_mut() else {
            return (false, Vec::new());
        };
        match &mut session.reading {
            Reading::Raw => (false, Vec::new()),
            Reading::Unknown(_) => (true, Vec::new()),
            Reading::Text => {
                let took = self.read_text(bytes, now_ms);
                (took, Vec::new())
            }
            Reading::Records(reader) => {
                let (records, rest) = reader.feed_or_rest(bytes);
                let outs = self.take_records(&records, now_ms);
                if let Some(rest) = rest {
                    if let Some(session) = self.session.as_mut() {
                        session.reading = Reading::Text;
                    }
                    self.read_text(&rest, now_ms);
                }
                (true, outs)
            }
        }
    }

    /// Lines of text: each one a message, once it is whole. Bytes that are not text end
    /// chat's part in the session.
    fn read_text(&mut self, bytes: &[u8], now_ms: u64) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        session.text_total += bytes.len();
        session.text.extend_from_slice(bytes);
        let mut lines = Vec::new();
        while let Some(end) = session.text.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = session.text.drain(..=end).collect();
            lines.push(line);
        }
        let too_much = session.text.len() > LINE_MAX || session.text_total > SESSION_TEXT_MAX;
        let not_text = lines.iter().any(|line| !is_text(line)) || !is_text(&session.text);
        if too_much || not_text {
            session.reading = Reading::Raw;
            session.text.clear();
            return false;
        }
        let remote = session.remote.clone();
        for line in lines {
            self.take_line(&remote, &line, now_ms);
        }
        true
    }

    fn take_line(&mut self, remote: &str, line: &[u8], now_ms: u64) {
        let text = String::from_utf8_lossy(line);
        let text = text.trim_end_matches(['\n', '\r']);
        if text.trim().is_empty() {
            return;
        }
        let message = self.journal.add_in(remote, text, Heard::text(), now_ms);
        self.changed.push(message);
    }

    /// Records the other station sent.
    fn take_records(&mut self, records: &[Record], now_ms: u64) -> Vec<Out> {
        let Some(remote) = self.session_remote().map(str::to_owned) else {
            return Vec::new();
        };
        let mut answer_greeting = false;
        let mut receipt_asked = false;
        for record in records {
            match record.known_kind() {
                Some(Kind::Greeting) => {
                    let Ok(greeting) = Greeting::read(record) else {
                        continue;
                    };
                    if greeting.version != 1 {
                        continue;
                    }
                    self.heard_store(&remote, greeting.store);
                    self.heard_greeting(&remote, &greeting);
                    self.covered(&remote, greeting.have_up_to, now_ms);
                    if let Some(session) = self.session.as_mut() {
                        session.greeting_heard = true;
                        session.waiting_for_greeting = false;
                        answer_greeting = !session.greeted;
                    }
                }
                Some(Kind::Receipt) => {
                    if let Ok(up_to) = aether_chat::records::read_receipt(record) {
                        self.covered(&remote, up_to, now_ms);
                    }
                }
                Some(Kind::FileData | Kind::FileEnd) => {
                    self.file_record(&remote, record, now_ms);
                }
                Some(
                    kind @ (Kind::Text
                    | Kind::Ack
                    | Kind::Form
                    | Kind::CheckIn
                    | Kind::Status
                    | Kind::Task
                    | Kind::FileOffer),
                ) if self.take_message(&remote, record, kind, Via::Records, now_ms) => {
                    receipt_asked |= record.ack_asked
                        || Precedence::of(record.precedence) >= Precedence::Priority;
                }
                // a message of a kind not shown yet still takes its counter, or every receipt
                // after it would stop at the gap
                Some(kind) if kind.is_message() => {
                    self.hold_only(&remote, record.counter, now_ms);
                }
                _ => {}
            }
        }
        let mut outs = Vec::new();
        if answer_greeting && !self.journal.suspended() {
            outs.extend(self.greet());
        }
        if !self.journal.suspended() {
            outs.extend(self.flush(now_ms));
        }
        if receipt_asked && !self.journal.suspended() {
            outs.extend(self.receipt_due());
        }
        outs
    }

    /// A message record (words or an acknowledgement): shown unless held already. Whether it
    /// was new.
    pub(super) fn take_message(
        &mut self,
        remote: &str,
        record: &Record,
        kind: Kind,
        via: Via,
        now_ms: u64,
    ) -> bool {
        let mut peer = self
            .journal
            .conversation(remote)
            .map(|c| c.peer.clone())
            .unwrap_or_default();
        if record.counter == 0 || !peer.hold(record.counter) {
            return false;
        }
        let mut form = None;
        let mut file = None;
        let mut flagged = false;
        let (text, heard_kind, code) = match kind {
            Kind::FileOffer => {
                // a file comes only in a session: its bytes need one
                if via != Via::Records {
                    return false;
                }
                let Some(offered) = super::transfer::file_offered(record, peer.store) else {
                    return false;
                };
                let name = offered.name.clone();
                file = Some(offered);
                (name, MessageKind::File, None)
            }
            Kind::Ack | Kind::Status | Kind::Task => {
                let Some((words, shown, code, flag)) = coded_message(kind, record) else {
                    return false;
                };
                flagged = flag;
                (words, shown, Some(code))
            }
            Kind::Form => {
                let Ok((fingerprint, body)) = aether_chat::records::read_form(record) else {
                    return false;
                };
                form = Some(super::forms::hex(&record.payload));
                let text = super::forms::text(&fingerprint, &body).map_or_else(
                    || {
                        format!(
                            "Form {} (its values could not be read)",
                            super::forms::hex(&fingerprint)
                        )
                    },
                    |shown| shown.text,
                );
                (text, MessageKind::Form, None)
            }
            Kind::CheckIn => {
                let Ok((flags, remark)) = aether_chat::records::read_coded(record) else {
                    return false;
                };
                (checkin_words(flags, &remark), MessageKind::CheckIn, None)
            }
            _ => (
                aether_chat::records::read_text(record),
                MessageKind::Text,
                None,
            ),
        };
        let message = self.journal.add_in(
            remote,
            &text,
            Heard {
                counter: record.counter,
                precedence: record.precedence,
                ack: record.ack_asked,
                via,
                kind: heard_kind,
                refers: record.refers,
                code,
                form,
                from: None,
                roll: None,
                file,
                flagged,
            },
            now_ms,
        );
        let id = message.id;
        let offered = message.kind == MessageKind::File;
        self.changed.push(message);
        self.journal.set_peer(remote, peer);
        if offered {
            self.offered(remote, id, now_ms);
        }
        if heard_kind == MessageKind::Ack
            && !flagged
            && let (Some(code), Some(refers)) = (code, record.refers)
        {
            self.acknowledged(remote, refers, code, &text, now_ms);
        }
        if let Some(session) = self.session.as_mut()
            && session.remote == remote
            && via == Via::Records
        {
            session.unreceipted_since.get_or_insert(now_ms);
        }
        true
    }

    /// A message of a kind this version does not show yet: its counter is held, nothing else.
    fn hold_only(&mut self, remote: &str, counter: u32, now_ms: u64) {
        let mut peer = self
            .journal
            .conversation(remote)
            .map(|c| c.peer.clone())
            .unwrap_or_default();
        if counter == 0 || !peer.hold(counter) {
            return;
        }
        self.journal.set_peer(remote, peer);
        if let Some(session) = self.session.as_mut() {
            session.unreceipted_since.get_or_insert(now_ms);
        }
    }

    /// A person at `remote` acknowledged this station's message with `counter`.
    fn acknowledged(&mut self, remote: &str, counter: u32, code: u8, comment: &str, now_ms: u64) {
        let Some(id) = self.journal.conversation(remote).and_then(|c| {
            c.messages
                .iter()
                .find(|m| m.dir == Dir::Out && m.counter == counter && m.via == Some(Via::Records))
                .map(|m| m.id)
        }) else {
            return;
        };
        let word = ack_word(code);
        let reason = if comment.trim().is_empty() {
            word.to_owned()
        } else {
            format!("{word}: {}", comment.trim())
        };
        self.set(
            remote,
            id,
            MessageState::Acknowledged,
            None,
            Some(&reason),
            now_ms,
        );
    }

    /// The other station's greeting named its store: another than the one known means its
    /// journal is new, and its counters start again.
    pub(super) fn heard_store(&mut self, remote: &str, store: u32) {
        let peer = self
            .journal
            .conversation(remote)
            .map(|c| c.peer.clone())
            .unwrap_or_default();
        if peer.store == Some(store) {
            return;
        }
        self.journal.set_peer(
            remote,
            Peer {
                store: Some(store),
                up_to: 0,
                above: Vec::new(),
                ..peer
            },
        );
    }

    /// What the other station's greeting says of it: its tactical call, incident and exercise.
    fn heard_greeting(&mut self, remote: &str, greeting: &Greeting) {
        let Some(peer) = self.journal.conversation(remote).map(|c| c.peer.clone()) else {
            return;
        };
        self.journal.set_peer(
            remote,
            Peer {
                tactical: greeting.tactical.clone(),
                incident: greeting.incident.clone(),
                exercise: greeting.exercise.clone(),
                ..peer
            },
        );
    }

    /// The other station holds this station's messages up to `up_to`.
    pub(super) fn covered(&mut self, remote: &str, up_to: u32, now_ms: u64) {
        let ids: Vec<u32> = self
            .journal
            .conversation(remote)
            .map(|c| {
                c.messages
                    .iter()
                    .filter(|m| {
                        m.dir == Dir::Out
                            && m.via != Some(Via::Text)
                            && m.counter <= up_to
                            && matches!(
                                m.state,
                                MessageState::Sending
                                    | MessageState::Delivered
                                    | MessageState::Unanswered
                            )
                    })
                    .map(|m| m.id)
                    .collect()
            })
            .unwrap_or_default();
        for id in ids {
            self.set(remote, id, MessageState::Received, None, None, now_ms);
        }
    }

    /// This station's greeting, said once a session.
    fn greet(&mut self) -> Vec<Out> {
        let store = self.journal.store();
        let Some(session) = self.session.as_mut() else {
            return Vec::new();
        };
        if session.greeted {
            return Vec::new();
        }
        let up_to = self
            .journal
            .conversation(&session.remote)
            .map_or(0, |c| c.peer.up_to);
        let incident = self.journal.incident();
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let greeting = Greeting {
            tactical: some(&incident.tactical),
            incident: some(&incident.name),
            exercise: incident.exercise.then(|| incident.name.clone()),
            ..Greeting::new(store, up_to)
        };
        let Ok(bytes) = greeting.record().and_then(|r| r.encode()) else {
            return Vec::new();
        };
        session.greeted = true;
        session.records_sent = true;
        session.receipt_said = up_to;
        session.unreceipted_since = None;
        vec![Out::Send(bytes)]
    }

    /// A receipt for what came since the last "up to" said, if anything did.
    fn receipt_due(&mut self) -> Vec<Out> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        if !session.greeted {
            return Vec::new();
        }
        let up_to = self
            .journal
            .conversation(&session.remote)
            .map_or(0, |c| c.peer.up_to);
        if up_to <= session.receipt_said {
            return Vec::new();
        }
        let Ok(bytes) = aether_chat::records::receipt(up_to).and_then(|r| r.encode()) else {
            return Vec::new();
        };
        if let Some(session) = self.session.as_mut() {
            session.receipt_said = up_to;
            session.unreceipted_since = None;
        }
        vec![Out::Send(bytes)]
    }

    /// A pass of the run loop with nothing received: a receipt goes alone for messages that
    /// arrived [`RECEIPT_QUIET_MS`] ago or more and that nothing of this station's carried a
    /// receipt for since (the spec's §7 rule 8). Without it the last lines of a conversation
    /// stay unconfirmed until the next session's greeting.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Out> {
        let mut refill = Vec::new();
        if self.session.as_ref().is_some_and(|s| s.backlog)
            && (self.room.link_empty || self.room.left > 0)
        {
            refill = self.flush(now_ms);
        }
        if self.journal.suspended() {
            return refill;
        }
        let due = self.session.as_ref().is_some_and(|s| {
            s.unreceipted_since
                .is_some_and(|t| now_ms.saturating_sub(t) >= RECEIPT_QUIET_MS)
        });
        if !due {
            return refill;
        }
        refill.extend(self.receipt_due());
        if let Some(session) = self.session.as_mut() {
            session.unreceipted_since = None;
        }
        refill
    }

    /// Hand the session what waits for its station.
    pub(super) fn flush_now(&mut self, now_ms: u64) -> Vec<Out> {
        self.flush(now_ms)
    }

    fn flush(&mut self, now_ms: u64) -> Vec<Out> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let remote = session.remote.clone();
        let records = session.records_out && !session.raw_used;
        let Some(conversation) = self.journal.conversation(&remote) else {
            return Vec::new();
        };
        let queued: Vec<Message> = conversation
            .messages
            .iter()
            .filter(|m| {
                m.dir == Dir::Out
                    && matches!(m.state, MessageState::Queued | MessageState::Unanswered)
                    && m.kind != MessageKind::CheckIn
            })
            .cloned()
            .collect();
        if !records {
            return self.send_text(&remote, &queued, now_ms);
        }
        // sent in an earlier session and not yet said to be held: only the other's greeting
        // says whether it must go again. One the link delivered in this session is held there:
        // its receipt is on the way, and sending it again would only cost air
        let began = session.began_ms;
        let unconfirmed: Vec<Message> = conversation
            .messages
            .iter()
            .filter(|m| {
                m.dir == Dir::Out
                    && m.state == MessageState::Delivered
                    && m.via == Some(Via::Records)
                    && m.state_ms < began
            })
            .cloned()
            .collect();
        let file_work = self.file_work(&remote);
        if queued.is_empty() && unconfirmed.is_empty() && !file_work {
            return Vec::new();
        }
        let mut outs = self.greet();
        let heard = self.session.as_ref().is_some_and(|s| s.greeting_heard);
        if !heard && !unconfirmed.is_empty() {
            if let Some(session) = self.session.as_mut() {
                session.waiting_for_greeting = true;
            }
            return outs;
        }
        if self
            .session
            .as_ref()
            .is_some_and(|s| s.waiting_for_greeting)
        {
            return outs;
        }
        outs.extend(self.receipt_due());
        let mut going: Vec<Message> = if heard { unconfirmed } else { Vec::new() };
        going.extend(queued);
        // while suspended, only what the operator sent in this session goes
        if self.journal.suspended() {
            let asked = self
                .session
                .as_ref()
                .map(|s| s.asked.clone())
                .unwrap_or_default();
            going.retain(|m| asked.contains(&m.id));
        }
        going.sort_by_key(|m| (std::cmp::Reverse(m.precedence), m.counter));
        let mut room = self.room;
        let mut backlog = false;
        for message in going {
            let Ok(bytes) = encode(&message) else {
                continue;
            };
            if bytes.len() > room.left && !room.link_empty {
                backlog = true;
                break;
            }
            room.left = room.left.saturating_sub(bytes.len());
            room.link_empty = false;
            self.set(
                &remote,
                message.id,
                MessageState::Sending,
                Some(Via::Records),
                None,
                now_ms,
            );
            outs.push(Out::Track(bytes, reference(message.id)));
        }
        self.room = room;
        if let Some(session) = self.session.as_mut() {
            session.backlog = backlog;
        }
        if !backlog {
            outs.extend(self.file_outs(&remote, now_ms));
        }
        outs
    }

    /// Lines of text to a station that does not speak chat.
    fn send_text(&mut self, remote: &str, queued: &[Message], now_ms: u64) -> Vec<Out> {
        let mut outs = Vec::new();
        // an acknowledgement and a file need a station that reads records
        for message in queued
            .iter()
            .filter(|m| !matches!(m.kind, MessageKind::Ack | MessageKind::File))
        {
            // a form goes as its text, a line at a time
            let mut line = if message.kind == MessageKind::Form {
                message.text.replace('\r', "")
            } else {
                message.text.replace(['\r', '\n'], " ")
            };
            line.push('\n');
            self.set(
                remote,
                message.id,
                MessageState::Sending,
                Some(Via::Text),
                None,
                now_ms,
            );
            outs.push(Out::Track(line.into_bytes(), reference(message.id)));
        }
        outs
    }

    pub(super) fn set(
        &mut self,
        callsign: &str,
        id: u32,
        state: MessageState,
        via: Option<Via>,
        reason: Option<&str>,
        now_ms: u64,
    ) -> Option<Message> {
        let changed = self
            .journal
            .set_state(callsign, id, state, via, reason, now_ms)?;
        self.changed.push(changed.clone());
        Some(changed)
    }
}

/// A message as its record on the air.
pub(super) fn encode(message: &Message) -> Result<Vec<u8>, aether_chat::records::Error> {
    let record = match message.kind {
        MessageKind::File => {
            let file = message
                .file
                .as_ref()
                .ok_or(aether_chat::records::Error::Invalid(
                    "a file kept without its offer",
                ))?;
            let mut sha256 = [0u8; aether_chat::records::SHA256_BYTES];
            match super::forms::unhex(&file.sha256) {
                Some(bytes) if bytes.len() == sha256.len() => sha256.copy_from_slice(&bytes),
                _ => {
                    return Err(aether_chat::records::Error::Invalid(
                        "a file kept without its SHA-256",
                    ));
                }
            }
            aether_chat::records::FileOffer {
                size: file.size,
                sha256,
                media_type: file.media.clone(),
                name: file.name.clone(),
            }
            .record(message.counter)?
        }
        MessageKind::Ack if message.of_broadcast => aether_chat::records::ack_of_broadcast(
            message.counter,
            message.refers.unwrap_or(0),
            ack_kind(message.code.unwrap_or(1)),
            &message.text,
        ),
        MessageKind::Ack => aether_chat::records::ack(
            message.counter,
            message.refers.unwrap_or(0),
            ack_kind(message.code.unwrap_or(1)),
            &message.text,
        ),
        MessageKind::Status | MessageKind::Task => coded_record(message),
        MessageKind::Text => aether_chat::records::text(message.counter, &message.text),
        MessageKind::Form => {
            let payload = message
                .form
                .as_deref()
                .and_then(super::forms::unhex)
                .ok_or(aether_chat::records::Error::Invalid(
                    "a form kept without its record",
                ))?;
            let mut fingerprint = [0u8; 8];
            let Some(fp) = payload.get(..8) else {
                return Err(aether_chat::records::Error::Invalid(
                    "a form shorter than its fingerprint",
                ));
            };
            fingerprint.copy_from_slice(fp);
            aether_chat::records::form(message.counter, fingerprint, &payload[8..])
        }
        MessageKind::CheckIn => aether_chat::records::checkin(message.counter, 0, &message.text)
            .referring_to(message.refers.unwrap_or(0)),
        MessageKind::RollCall => {
            let roll = message
                .roll
                .as_ref()
                .ok_or(aether_chat::records::Error::Invalid(
                    "a roll call kept without its stations",
                ))?;
            aether_chat::records::RollCall {
                stations: roll.stations.iter().map(|s| s.callsign.clone()).collect(),
                slot_ds: roll.slot_ds,
                gap_ds: roll.gap_ds,
            }
            .record(message.counter)?
        }
    };
    let mut record = record.with_precedence(precedence(message.precedence));
    if message.ack {
        record = record.asking_ack();
    }
    record.encode()
}

/// An acknowledgement, a status or a task as it shows (ADR-0162): its words, its kind, its
/// code without the flag, and whether the flag was set.
fn coded_message(kind: Kind, record: &Record) -> Option<(String, MessageKind, u8, bool)> {
    let (code, words) = if kind == Kind::Ack {
        aether_chat::records::read_ack(record).ok()?
    } else {
        aether_chat::records::read_coded(record).ok()?
    };
    let (shown, flag) = match kind {
        Kind::Ack => (MessageKind::Ack, aether_chat::records::ACK_OF_BROADCAST),
        Kind::Task => (MessageKind::Task, aether_chat::records::TASK_BY_SENDER),
        _ => (MessageKind::Status, 0),
    };
    Some((words, shown, code & !flag, flag != 0 && code & flag != 0))
}

/// A status's or a task's record (ADR-0162): a task's change by its assigner carries the flag.
fn coded_record(message: &Message) -> aether_chat::records::Record {
    use aether_chat::records::{Kind as K, Record as R, TASK_BY_SENDER};
    let (kind, flag) = if message.kind == MessageKind::Task {
        let by_sender = message.assigner && message.refers.is_some();
        (K::Task, if by_sender { TASK_BY_SENDER } else { 0 })
    } else {
        (K::Status, 0)
    };
    let mut payload = vec![message.code.unwrap_or(1) | flag];
    payload.extend(message.text.as_bytes());
    let record = R::new(kind, message.counter, payload);
    match (kind, message.refers) {
        (K::Task, Some(refers)) => record.referring_to(refers),
        _ => record,
    }
}

/// What a check-in shows: its words, or that it has traffic.
pub(super) fn checkin_words(flags: u8, remark: &str) -> String {
    let traffic = if flags & aether_chat::records::CHECKIN_PRIORITY_TRAFFIC != 0 {
        "Checked in, priority traffic"
    } else if flags & aether_chat::records::CHECKIN_TRAFFIC != 0 {
        "Checked in, traffic"
    } else {
        "Checked in"
    };
    if remark.trim().is_empty() {
        traffic.to_owned()
    } else {
        format!("{traffic}: {}", remark.trim())
    }
}

/// A record's precedence from the journal's number.
pub(super) const fn precedence(value: u8) -> Precedence {
    match value {
        1 => Precedence::Welfare,
        2 => Precedence::Priority,
        3 => Precedence::Emergency,
        _ => Precedence::Routine,
    }
}

/// Whether bytes read as a line of text: UTF-8 with no control character but tab, carriage
/// return and line feed.
fn is_text(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok_and(|text| {
        text.chars()
            .all(|c| !c.is_control() || matches!(c, '\t' | '\r' | '\n'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "KK4ODA";
    const B: &str = "KK4ODA-2";

    fn chat(store: u32) -> Chat {
        Chat::new(Journal::in_memory(store))
    }

    /// The bytes of what is handed the link, and the references followed.
    fn bytes(outs: &[Out]) -> (Vec<u8>, Vec<String>) {
        let mut data = Vec::new();
        let mut refs = Vec::new();
        for out in outs {
            match out {
                Out::Send(b) => data.extend_from_slice(b),
                Out::Track(b, r) => {
                    data.extend_from_slice(b);
                    refs.push(r.clone());
                }
                Out::Datagram(_) => {}
            }
        }
        (data, refs)
    }

    /// Carry what one side hands the link to the other, the link delivering it all.
    fn carry(from: &mut Chat, to: &mut Chat, outs: &[Out], t: u64) -> Vec<Out> {
        let (data, refs) = bytes(outs);
        for r in refs {
            from.delivered(&r, true, t);
        }
        if data.is_empty() {
            return Vec::new();
        }
        let (took, answer) = to.received(&data, t);
        assert!(took);
        answer
    }

    fn state(chat: &Chat, remote: &str, id: u32) -> MessageState {
        chat.journal()
            .conversation(remote)
            .and_then(|c| c.message(Dir::Out, id))
            .map(|m| m.state)
            .expect("the message")
    }

    fn received(chat: &Chat, remote: &str) -> Vec<String> {
        chat.journal()
            .conversation(remote)
            .map(|c| {
                c.messages
                    .iter()
                    .filter(|m| m.dir == Dir::In)
                    .map(|m| m.text.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The references handed, in order.
    fn refs(outs: &[Out]) -> Vec<String> {
        bytes(outs).1
    }

    #[test]
    fn an_emergency_written_behind_a_backlog_goes_before_what_is_not_yet_handed() {
        let mut a = chat(1);
        // a link whose transmission carries 600 bytes: 5 kB of routine messages wait
        a.set_room(Room::of(600, 0));
        let words = "x".repeat(500);
        for t in 0..10 {
            a.send(B, &words, 0, false, t);
        }
        let outs = a.session_up(B, true, 20);
        // one transmission's worth goes; the rest waits for room
        assert_eq!(refs(&outs), ["chat:1"]);
        // the link holds a whole transmission unsent; then the emergency is written
        a.set_room(Room::of(600, 600));
        let (emergency, outs) = a.send(B, "MAYDAY relay", 3, true, 21);
        assert_eq!(emergency.id, 11);
        assert!(
            outs.is_empty(),
            "no room until the link takes what it holds"
        );
        // the link took it: the emergency is the next record handed, before the routine nine
        a.set_room(Room::of(600, 0));
        let outs = a.tick(22);
        assert_eq!(refs(&outs)[0], "chat:11");
        // and the paced rest follows, oldest first, as room comes
        let mut order = refs(&outs);
        for t in 23..40 {
            a.set_room(Room::of(600, 0));
            order.extend(refs(&a.tick(t)));
        }
        let expected: Vec<String> = [11, 2, 3, 4, 5, 6, 7, 8, 9, 10]
            .iter()
            .map(|id| format!("chat:{id}"))
            .collect();
        assert_eq!(order, expected);
    }

    #[test]
    fn a_receiver_holds_counters_out_of_order_and_shows_none_twice() {
        let (mut a, mut b) = (chat(1), chat(2));
        a.set_room(Room::of(20, 0));
        a.send(B, "routine one", 0, false, 1);
        a.send(B, "routine two", 0, false, 2);
        let first = a.session_up(B, true, 3);
        b.session_up(A, true, 3);
        carry(&mut a, &mut b, &first, 4);
        let (_, outs) = a.send(B, "priority", 2, false, 5);
        assert!(outs.is_empty(), "nothing should go: {}", outs.len());
        a.set_room(Room::of(20, 0));
        let outs = a.tick(6);
        assert_eq!(refs(&outs), ["chat:3"]);
        carry(&mut a, &mut b, &outs, 7);
        let peer = b.journal().conversation(A).unwrap().peer.clone();
        assert_eq!((peer.up_to, peer.above), (1, vec![3]));
        a.set_room(Room::of(20, 0));
        let outs = a.tick(8);
        carry(&mut a, &mut b, &outs, 9);
        let peer = b.journal().conversation(A).unwrap().peer.clone();
        assert_eq!((peer.up_to, peer.above), (3, Vec::<u32>::new()));
        assert_eq!(received(&b, A), ["routine one", "priority", "routine two"]);
        // the same records again show nothing new
        let mut again = chat(1);
        again.send(B, "routine one", 0, false, 1);
        let outs = again.session_up(B, true, 10);
        let (data, _) = bytes(&outs);
        let greeting = aether_chat::records::Greeting::new(1, 0)
            .record()
            .unwrap()
            .encode()
            .unwrap();
        // skip again's greeting: b's session already read one
        b.received(&data[greeting.len()..], 11);
        assert_eq!(received(&b, A).len(), 3);
    }

    #[test]
    fn a_form_crosses_and_shows_as_radiopost_shows_it() {
        let filled = super::super::forms::fill(
            "25393c52580e7a3c",
            &serde_json::json!({"2": "EOC", "3": "Shelter 2", "7": "Need 20 cots"}),
            "Cots",
            1_766_059_200,
        )
        .expect("an ICS-213 fills");
        let (mut a, mut b) = (chat(1), chat(2));
        let (sent, outs) = a.send_form(B, &filled, 0, false, 1);
        assert_eq!(sent.kind, MessageKind::Form);
        let outs = {
            let mut all = a.session_up(B, true, 2);
            all.extend(outs);
            all
        };
        b.session_up(A, true, 2);
        carry(&mut a, &mut b, &outs, 3);
        let heard = b
            .journal()
            .conversation(A)
            .unwrap()
            .message(Dir::In, 1)
            .cloned()
            .unwrap();
        assert_eq!(heard.kind, MessageKind::Form);
        assert_eq!(heard.text, filled.text);
        assert_eq!(heard.form, sent.form);
    }

    #[test]
    fn the_greeting_names_the_incident_and_each_message_carries_it() {
        let (mut a, mut b) = (chat(1), chat(2));
        a.set_incident(super::super::journal::Incident {
            net: Vec::new(),
            name: "Ice storm".into(),
            tactical: "EOC".into(),
            exercise: true,
        });
        let (sent, outs) = a.send(B, "Net opens at 1900", 0, false, 1);
        assert_eq!(sent.incident.as_deref(), Some("Ice storm"));
        assert!(
            sent.exercise,
            "a message written in an exercise is marked so"
        );
        let outs = {
            let mut all = a.session_up(B, true, 2);
            all.extend(outs);
            all
        };
        b.session_up(A, true, 2);
        carry(&mut a, &mut b, &outs, 3);
        let peer = &b.journal().conversation(A).unwrap().peer;
        assert_eq!(peer.tactical.as_deref(), Some("EOC"));
        assert_eq!(peer.incident.as_deref(), Some("Ice storm"));
        assert_eq!(peer.exercise.as_deref(), Some("Ice storm"));
        let heard = b
            .journal()
            .conversation(A)
            .unwrap()
            .message(Dir::In, 1)
            .unwrap();
        assert_eq!(heard.text, "Net opens at 1900");
        assert!(!heard.exercise, "B is in no exercise of its own");
    }

    #[test]
    fn a_form_to_a_station_without_chat_goes_as_its_text() {
        let filled = super::super::forms::fill(
            "25393c52580e7a3c",
            &serde_json::json!({"2": "EOC", "3": "Shelter 2", "7": "Need 20 cots"}),
            "",
            0,
        )
        .unwrap();
        let mut a = chat(1);
        a.session_up(B, false, 1);
        let (_, outs) = a.send_form(B, &filled, 0, false, 2);
        let (data, _) = bytes(&outs);
        let text = String::from_utf8(data).unwrap();
        assert!(text.starts_with("ICS-213 General Message\n"), "{text}");
        assert!(text.contains("Message:\nNeed 20 cots\n"), "{text}");
    }

    #[test]
    fn a_persons_acknowledgement_goes_back_and_marks_the_message() {
        let (mut a, mut b) = (chat(1), chat(2));
        let (asked, outs) = a.send(B, "Need water at shelter 2", 2, true, 1);
        let outs = {
            let mut all = a.session_up(B, true, 2);
            all.extend(outs);
            all
        };
        b.session_up(A, true, 2);
        let answer = carry(&mut a, &mut b, &outs, 3);
        carry(&mut b, &mut a, &answer, 4);
        assert_eq!(state(&a, B, asked.id), MessageState::Received);
        let heard = b
            .journal()
            .conversation(A)
            .unwrap()
            .message(Dir::In, 1)
            .cloned()
            .unwrap();
        assert!(heard.ack);
        let (ack, outs) = b
            .acknowledge(A, heard.id, 3, "truck leaves 1400", 5)
            .expect("acknowledged");
        assert_eq!(
            (ack.kind, ack.refers, ack.code),
            (MessageKind::Ack, Some(1), Some(3))
        );
        assert_eq!(ack.precedence, 2, "at the precedence of what it answers");
        let shown = b
            .journal()
            .conversation(A)
            .unwrap()
            .message(Dir::In, 1)
            .cloned()
            .unwrap();
        assert_eq!(shown.answered, Some(3));
        let (data, _) = bytes(&outs);
        assert_eq!(data[0] >> 4, Kind::Ack as u8);
        carry(&mut b, &mut a, &outs, 6);
        let sent = a
            .journal()
            .conversation(B)
            .unwrap()
            .message(Dir::Out, asked.id)
            .cloned()
            .unwrap();
        assert_eq!(sent.state, MessageState::Acknowledged);
        assert_eq!(sent.reason.as_deref(), Some("Will do: truck leaves 1400"));
        let shown = a
            .journal()
            .conversation(B)
            .unwrap()
            .message(Dir::In, 1)
            .cloned()
            .unwrap();
        assert_eq!((shown.kind, shown.code), (MessageKind::Ack, Some(3)));
        // an acknowledgement is not acknowledged, and a line of text cannot be
        assert!(a.acknowledge(B, 1, 1, "", 7).is_err());
    }

    #[test]
    fn a_status_in_a_session_is_kept_with_its_code_and_takes_its_counter() {
        let (mut a, mut b) = (chat(1), chat(2));
        b.session_up(A, true, 1);
        let greeting = aether_chat::records::Greeting::new(1, 0)
            .record()
            .unwrap()
            .encode()
            .unwrap();
        let status = aether_chat::records::status(1, aether_chat::records::Status::Available, "")
            .encode()
            .unwrap();
        let text = aether_chat::records::text(2, "after it").encode().unwrap();
        let mut data = greeting;
        data.extend(status);
        data.extend(text);
        b.received(&data, 2);
        // a status is shown since ADR-0162; its words here are none
        assert_eq!(received(&b, A), ["", "after it"]);
        let status = b
            .journal()
            .conversation(A)
            .unwrap()
            .message(Dir::In, 1)
            .cloned()
            .unwrap();
        assert_eq!((status.kind, status.code), (MessageKind::Status, Some(1)));
        assert_eq!(b.journal().conversation(A).unwrap().peer.up_to, 2);
        let _ = &mut a;
    }

    #[test]
    fn suspended_chat_paces_out_only_what_the_operator_sent_in_the_session() {
        let mut a = chat(1);
        a.send(B, "waited from before", 0, false, 1);
        a.suspend(true, 2);
        let up = a.session_up(B, true, 3);
        assert!(up.is_empty(), "nothing waits for B: {}", up.len());
        a.set_room(Room::of(30, 0));
        let (now, outs) = a.send(B, "typed now while suspended", 0, false, 4);
        assert_eq!(refs(&outs), [format!("chat:{}", now.id)]);
        a.set_room(Room::of(30, 0));
        assert!(refs(&a.tick(5)).is_empty(), "what waited stays held");
    }

    #[test]
    fn a_queued_message_goes_with_a_greeting_and_comes_back_received() {
        let (mut a, mut b) = (chat(1), chat(2));
        let (message, outs) = a.send(B, "hello", 0, false, 1);
        assert!(outs.is_empty(), "no session yet");
        assert_eq!(message.state, MessageState::Queued);
        let outs = a.session_up(B, true, 2);
        // greeting, then the text record: nothing said before there was something to say
        let (data, refs) = bytes(&outs);
        assert_eq!(&data[..2], &[0, 0]);
        assert_eq!(refs, ["chat:1"]);
        assert!(
            b.session_up(A, true, 2).is_empty(),
            "nothing to say, nothing sent"
        );
        let answer = carry(&mut a, &mut b, &outs, 3);
        assert_eq!(received(&b, A), ["hello"]);
        assert_eq!(state(&a, B, 1), MessageState::Delivered);
        // the answer is B's greeting, whose "up to" says it holds message 1
        assert_eq!(carry(&mut b, &mut a, &answer, 4), Vec::<Out>::new());
        assert_eq!(state(&a, B, 1), MessageState::Received);
        // a message written while the session is up goes at once, without another greeting
        let (_, outs) = a.send(B, "again", 0, false, 5);
        let (data, _) = bytes(&outs);
        assert_eq!(data[0] >> 4, Kind::Text as u8);
        carry(&mut a, &mut b, &outs, 6);
        assert_eq!(received(&b, A), ["hello", "again"]);
    }

    #[test]
    fn a_message_delivered_in_this_session_is_not_sent_again_before_its_receipt() {
        let (mut a, mut b) = (chat(1), chat(2));
        a.session_up(B, true, 0);
        b.session_up(A, true, 0);
        let (_, first) = a.send(B, "one", 0, false, 1);
        let (_, second) = a.send(B, "two", 0, false, 2);
        // the link has both; B has read only the first so far
        for r in bytes(&second).1 {
            a.delivered(&r, true, 3);
        }
        let answer = carry(&mut a, &mut b, &first, 3);
        let again = carry(&mut b, &mut a, &answer, 4);
        assert_eq!(bytes(&again).1, Vec::<String>::new(), "nothing sent twice");
        assert_eq!(state(&a, B, 2), MessageState::Delivered);
    }

    #[test]
    fn a_routine_message_draws_a_receipt_alone_once_the_receiver_has_nothing_to_say() {
        let (mut a, mut b) = (chat(1), chat(2));
        let outs = a.session_up(B, true, 0);
        assert_eq!(outs, Vec::<Out>::new(), "nothing to say yet");
        b.session_up(A, true, 0);
        let (_, outs) = a.send(B, "hello", 0, false, 1);
        let answer = carry(&mut a, &mut b, &outs, 2);
        // B's greeting answers A's and says it holds message 1
        carry(&mut b, &mut a, &answer, 3);
        assert_eq!(state(&a, B, 1), MessageState::Received);
        let (_, outs) = a.send(B, "again", 0, false, 10_000);
        assert_eq!(carry(&mut a, &mut b, &outs, 10_100), Vec::<Out>::new());
        assert_eq!(state(&a, B, 2), MessageState::Delivered);
        assert_eq!(b.tick(10_100 + RECEIPT_QUIET_MS - 1), Vec::<Out>::new());
        let receipt = b.tick(10_100 + RECEIPT_QUIET_MS);
        assert_eq!(bytes(&receipt).0[0] >> 4, Kind::Receipt as u8);
        carry(&mut b, &mut a, &receipt, 14_200);
        assert_eq!(state(&a, B, 2), MessageState::Received);
        assert_eq!(b.tick(30_000), Vec::<Out>::new(), "said once");
    }

    #[test]
    fn suspended_chat_sends_nothing_by_itself_and_lifted_sends_what_waited() {
        let (mut a, mut b) = (chat(1), chat(2));
        a.send(B, "queued", 0, false, 1);
        assert_eq!(a.suspend(true, 2), Vec::<Out>::new());
        // the queue does not go at session up, nor when something arrives
        assert_eq!(a.session_up(B, true, 3), Vec::<Out>::new());
        b.session_up(A, true, 3);
        let (_, outs) = b.send(A, "hello", 0, false, 4);
        assert_eq!(carry(&mut b, &mut a, &outs, 5), Vec::<Out>::new());
        assert_eq!(received(&a, B), ["hello"]);
        // the receipt owed waits too
        assert_eq!(a.tick(5 + 10 * RECEIPT_QUIET_MS), Vec::<Out>::new());
        assert_eq!(state(&a, B, 1), MessageState::Queued);
        // lifted: the queue and the receipt go at once
        let outs = a.suspend(false, 60_000);
        assert_eq!(bytes(&outs).1, ["chat:1"]);
        carry(&mut a, &mut b, &outs, 60_100);
        assert_eq!(received(&b, A), ["queued"]);
        assert!(!a.journal().suspended());
    }

    #[test]
    fn a_station_that_does_not_speak_chat_is_sent_lines_and_its_lines_are_read() {
        let mut a = chat(1);
        a.send(B, "line one\nstill one", 0, false, 1);
        let outs = a.session_up(B, false, 2);
        let (data, refs) = bytes(&outs);
        assert_eq!(data, b"line one still one\n");
        a.delivered(&refs[0], true, 3);
        // plain text is as far as the link can say
        assert_eq!(state(&a, B, 1), MessageState::Delivered);
        assert_eq!(a.received(b"from an older ", 4), (true, Vec::new()));
        assert_eq!(a.received(b"Aether\r\nsecond", 5), (true, Vec::new()));
        assert_eq!(received(&a, B), ["from an older Aether"]);
        // a line the other station never ended is kept when the session ends
        a.session_down(6);
        assert_eq!(received(&a, B), ["from an older Aether", "second"]);
    }

    #[test]
    fn bytes_that_are_not_text_are_left_to_the_panel() {
        let mut a = chat(1);
        a.session_up(B, false, 1);
        assert!(a.received(b"ok\n", 2).0);
        assert!(!a.received(&[0x89, 0xff, 0x00, b'\n'], 3).0);
        assert!(
            !a.received(b"later words\n", 4).0,
            "the session stays the panel's"
        );
        assert_eq!(received(&a, B), ["ok"]);
    }

    #[test]
    fn a_message_whose_receipt_was_lost_is_not_sent_again_once_the_greeting_says_it_came() {
        let (mut a, mut b) = (chat(1), chat(2));
        a.send(B, "one", 0, false, 1);
        let outs = a.session_up(B, true, 2);
        b.session_up(A, true, 2);
        carry(&mut a, &mut b, &outs, 3);
        // the session ends before B's greeting reaches A
        a.session_down(4);
        b.session_down(4);
        assert_eq!(state(&a, B, 1), MessageState::Delivered);
        // the next session: A greets and waits for B's greeting before sending anything again
        let outs = a.session_up(B, true, 10);
        let (data, refs) = bytes(&outs);
        assert!(refs.is_empty(), "held until the other says what it holds");
        assert_eq!(&data[..2], &[0, 0]);
        b.session_up(A, true, 10);
        let answer = carry(&mut a, &mut b, &outs, 11);
        let resent = carry(&mut b, &mut a, &answer, 12);
        assert!(
            bytes(&resent).1.is_empty(),
            "B holds it: nothing to send again"
        );
        assert_eq!(state(&a, B, 1), MessageState::Received);
        assert_eq!(received(&b, A), ["one"], "shown once");
    }

    #[test]
    fn a_message_the_other_never_kept_is_sent_again_in_order() {
        let (mut a, mut b) = (chat(1), chat(2));
        a.send(B, "one", 0, false, 1);
        let outs = a.session_up(B, true, 2);
        // the link delivered it, but B's daemon stopped before its journal kept it: a new B
        for r in bytes(&outs).1 {
            a.delivered(&r, true, 3);
        }
        a.session_down(4);
        a.send(B, "two", 0, false, 5);
        let outs = a.session_up(B, true, 10);
        b.session_up(A, true, 10);
        let answer = carry(&mut a, &mut b, &outs, 11);
        let resent = carry(&mut b, &mut a, &answer, 12);
        assert_eq!(bytes(&resent).1, ["chat:1", "chat:2"]);
        let last = carry(&mut a, &mut b, &resent, 13);
        assert_eq!(received(&b, A), ["one", "two"]);
        // B's receipt goes with nothing else to say only when asked: here it says nothing
        assert_eq!(last, Vec::<Out>::new());
    }

    #[test]
    fn an_emergency_message_draws_a_receipt_of_its_own() {
        let (mut a, mut b) = (chat(1), chat(2));
        a.session_up(B, true, 1);
        b.session_up(A, true, 1);
        let (_, outs) = a.send(B, "help", 3, false, 2);
        let answer = carry(&mut a, &mut b, &outs, 3);
        carry(&mut b, &mut a, &answer, 4);
        assert_eq!(state(&a, B, 1), MessageState::Received);
        // routine: only the greeting answers, once a session
        let (_, outs) = a.send(B, "thanks", 0, false, 5);
        assert_eq!(carry(&mut a, &mut b, &outs, 6), Vec::<Out>::new());
        assert_eq!(state(&a, B, 2), MessageState::Delivered);
    }

    #[test]
    fn a_message_not_delivered_waits_for_the_next_session() {
        let mut a = chat(1);
        let outs = {
            a.send(B, "one", 0, false, 1);
            a.session_up(B, true, 2)
        };
        assert_eq!(state(&a, B, 1), MessageState::Sending);
        a.delivered(&bytes(&outs).1[0], false, 3);
        assert_eq!(state(&a, B, 1), MessageState::Queued);
        a.session_down(4);
        assert_eq!(a.cancel(B, 1, 5).map(|m| m.state), Ok(MessageState::Failed));
        assert!(
            a.session_up(B, true, 6).is_empty(),
            "a cancelled message never goes"
        );
    }

    #[test]
    fn a_raw_send_first_turns_chat_to_text_and_is_refused_after_records() {
        let mut a = chat(1);
        a.session_up(B, true, 1);
        assert_eq!(a.note_raw_send(), Ok(()));
        let (_, outs) = a.send(B, "plain", 0, false, 2);
        assert_eq!(bytes(&outs).0, b"plain\n");
        let mut c = chat(1);
        c.session_up(B, true, 1);
        c.send(B, "records", 0, false, 2);
        assert_eq!(c.note_raw_send(), Err(RECORDS_FLOW));
    }

    #[test]
    fn a_new_store_at_the_other_end_starts_its_counters_again() {
        let (mut a, mut b) = (chat(1), chat(2));
        a.session_up(B, true, 1);
        b.session_up(A, true, 1);
        let (_, outs) = b.send(A, "first", 0, false, 2);
        carry(&mut b, &mut a, &outs, 3);
        a.session_down(4);
        // B's journal was lost: a new store, counting from 1 again
        let mut b = chat(3);
        b.send(A, "after", 0, false, 5);
        a.session_up(B, true, 6);
        let outs = b.session_up(A, true, 6);
        carry(&mut b, &mut a, &outs, 7);
        assert_eq!(received(&a, B), ["first", "after"]);
    }
}
