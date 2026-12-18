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
//! - Records go in counter order, so a receiver takes a message's counter as its "up to"; one it
//!   holds already is not shown again.
//! - A message sent in a session and not covered by the other's greeting in the next is sent
//!   again.

use aether_chat::{Greeting, Kind, Precedence, Record, StreamReader};

use super::journal::{Dir, Heard, Journal, Message, MessageState, Peer, Via};

/// A received line longer than this is not text: the session's bytes are left to the panel.
const LINE_MAX: usize = 4096;

/// After this much text in a session the rest is left to the panel: a program's file sent
/// without a program at this end is not a conversation to keep.
const SESSION_TEXT_MAX: usize = 64 * 1024;

/// What the service hands the link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// Bytes for the session, not followed.
    Send(Vec<u8>),
    /// Bytes for the session, followed under a reference: a delivery comes back for it.
    Track(Vec<u8>, String),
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
struct Session {
    remote: String,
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
        }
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
    session: Option<Session>,
    changed: Vec<Message>,
}

impl Chat {
    /// The service over a journal.
    #[must_use]
    pub const fn new(journal: Journal) -> Self {
        Self {
            journal,
            session: None,
            changed: Vec::new(),
        }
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
        self.changed.push(message.clone());
        let outs = if self.session_remote() == Some(to) {
            self.flush(now_ms)
        } else {
            Vec::new()
        };
        (message, outs)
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
        if state != MessageState::Queued {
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
                Some(Kind::Text) if self.take_text(&remote, record, now_ms) => {
                    receipt_asked |= record.ack_asked
                        || Precedence::of(record.precedence) >= Precedence::Priority;
                }
                // the kinds steps 3 to 6 read: stepped over until then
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

    /// A text record: shown unless held already. Whether it was new.
    fn take_text(&mut self, remote: &str, record: &Record, now_ms: u64) -> bool {
        let peer = self
            .journal
            .conversation(remote)
            .map(|c| c.peer.clone())
            .unwrap_or_default();
        if record.counter <= peer.up_to {
            return false;
        }
        let message = self.journal.add_in(
            remote,
            &aether_chat::records::read_text(record),
            Heard {
                counter: record.counter,
                precedence: record.precedence,
                ack: record.ack_asked,
                via: Via::Records,
            },
            now_ms,
        );
        self.changed.push(message);
        self.journal.set_peer(
            remote,
            Peer {
                up_to: record.counter,
                ..peer
            },
        );
        if let Some(session) = self.session.as_mut() {
            session.unreceipted_since.get_or_insert(now_ms);
        }
        true
    }

    /// The other station's greeting named its store: another than the one known means its
    /// journal is new, and its counters start again.
    fn heard_store(&mut self, remote: &str, store: u32) {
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
                read_ms: peer.read_ms,
            },
        );
    }

    /// The other station holds this station's messages up to `up_to`.
    fn covered(&mut self, remote: &str, up_to: u32, now_ms: u64) {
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
                            && matches!(m.state, MessageState::Sending | MessageState::Delivered)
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
        let greeting = Greeting::new(store, up_to);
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
        if self.journal.suspended() {
            return Vec::new();
        }
        let due = self.session.as_ref().is_some_and(|s| {
            s.unreceipted_since
                .is_some_and(|t| now_ms.saturating_sub(t) >= RECEIPT_QUIET_MS)
        });
        if !due {
            return Vec::new();
        }
        let outs = self.receipt_due();
        if let Some(session) = self.session.as_mut() {
            session.unreceipted_since = None;
        }
        outs
    }

    /// Hand the session what waits for its station.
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
            .filter(|m| m.dir == Dir::Out && m.state == MessageState::Queued)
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
        if queued.is_empty() && unconfirmed.is_empty() {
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
        going.sort_by_key(|m| m.counter);
        for message in going {
            let mut record = aether_chat::records::text(message.counter, &message.text)
                .with_precedence(precedence(message.precedence));
            if message.ack {
                record = record.asking_ack();
            }
            let Ok(bytes) = record.encode() else {
                continue;
            };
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
        outs
    }

    /// Lines of text to a station that does not speak chat.
    fn send_text(&mut self, remote: &str, queued: &[Message], now_ms: u64) -> Vec<Out> {
        let mut outs = Vec::new();
        for message in queued {
            let mut line = message.text.replace(['\r', '\n'], " ");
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

    fn set(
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

/// A record's precedence from the journal's number.
const fn precedence(value: u8) -> Precedence {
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
