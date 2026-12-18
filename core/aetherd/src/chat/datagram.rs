// SPDX-License-Identifier: MIT OR Apache-2.0
//! Aether Chat outside a session (ADR-0158): messages to every station, messages to one station
//! with no session up, and the roll call. Each goes as a chat datagram (frame type 3,
//! `docs/spec/chat-protocol.md` §5), with no I/O here: the run loop hands the station what this
//! returns and tells it what came back.
//!
//! - A broadcast (to nobody, kept in the conversation [`ALL`]) has a counter series of its own
//!   and asks no receipt: it is sent once, and is `sent` when it left the transmitter.
//! - A message to one station goes in that station's counter series. Its station answers with a
//!   receipt datagram naming it; with none, it goes once more at half the time asked, and at
//!   the time asked it is `unanswered`, kept for the next session with that station.
//! - A roll call is a broadcast that names stations. Each answers with a check-in in its own
//!   slot, counted from the end of the roll call as it heard it; the check-ins ask no receipt,
//!   and net control marks each station answered or missing.
//!
//! Receipts and check-ins are this station's own automatic transmissions: none goes while chat
//! is suspended or under automatic control. A message the operator sends goes whatever the
//! switch says: it is a person's act.

use aether_chat::records::{ChatDatagram, Kind, Record, RollCall, read_receipt, receipt_for};

use super::journal::{
    ALL, Dir, Heard, Message, MessageKind, MessageState, Roll, RollEntry, Via, Written,
};
use super::service::{Chat, Out, encode};

/// The silence before a roll call's first answer: the answering stations' receivers have
/// finished with the roll call and their transmitters are keyed by then.
pub const ROLL_GAP_DS: u8 = 15;

/// What each slot holds beside the check-in's own air: the keying's lead and tail, the
/// receiver's deafness after its own release, and what clocks a few tenths apart cost.
pub const ROLL_GUARD_S: f64 = 1.5;

/// How late in its slot an answer may still start.
pub const SLOT_LATE_S: f64 = 1.0;

/// How long net control waits past the last slot before it marks the silent stations
/// missing: the last answer's decode.
const ROLL_MARGIN_MS: u64 = 4_000;

/// The longest remark a check-in carries: its slot is sized for it.
pub const CHECKIN_REMARK_MAX: usize = 16;

/// How long a message to one station waits for its receipt, unless the operator says.
pub const ANSWER_S: u32 = 60;

/// The longest a message to one station may wait for its receipt.
pub const ANSWER_S_MAX: u32 = 600;

/// A chat datagram to hand the station.
#[derive(Debug, Clone, PartialEq)]
pub struct Outgoing {
    /// The datagram's frame: `ChatDatagram`'s bytes.
    pub frame: Vec<u8>,
    /// The reference its report comes back under; `None` for a receipt, which nobody follows.
    pub reference: Option<String>,
    /// A slot it must start in: an answer to a roll call.
    pub slot: Option<Slot>,
}

/// A slot counted from the end of a roll call as this station heard it, on the station's clock.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Slot {
    /// Where the roll call ended.
    pub heard_end_s: f64,
    /// The slot's start after that end.
    pub start_s: f64,
}

impl Slot {
    /// The window, on the station's clock, an answer may start in.
    #[must_use]
    pub fn window(&self) -> (f64, f64) {
        let from = self.heard_end_s + self.start_s;
        (from, from + SLOT_LATE_S)
    }
}

/// A chat datagram another station sent, as the station joined it.
#[derive(Debug, Clone, PartialEq)]
pub struct HeardDatagram {
    /// Its sender.
    pub source: String,
    /// Its frame.
    pub frame: Vec<u8>,
    /// The SNR of its last piece.
    pub snr_db: f64,
    /// Where its last piece ended, on the station's clock.
    pub end_s: f64,
}

/// What this station is, for a datagram that came.
#[derive(Debug, Clone, Default)]
pub struct Station {
    /// The callsigns it answers to, upper case.
    pub callsigns: Vec<String>,
    /// Whether it may answer by itself: chat is offered, and not under automatic control.
    pub may_answer: bool,
}

/// A message to one station waiting for its receipt.
#[derive(Debug, Clone)]
struct Directed {
    callsign: String,
    id: u32,
    answer_ms: u64,
    /// When it left the transmitter.
    sent_ms: Option<u64>,
    resent: bool,
}

/// A roll call waiting for its answers.
#[derive(Debug, Clone)]
struct Calling {
    id: u32,
    /// When the last slot has passed.
    until_ms: Option<u64>,
}

/// What waits on the air: receipts for messages to one station, answers to roll calls.
#[derive(Debug, Default)]
pub struct Waiting {
    directed: Vec<Directed>,
    rolls: Vec<Calling>,
    /// The station's clock, ms, when the daemon gives it: what the timers run on, since the
    /// slots are on it. Unset (the tests), they run on the wall clock they are given.
    clock_ms: Option<u64>,
    /// Until when, on the station's clock, a roll call's slots run: nothing of chat's own
    /// goes on the air outside a slot before then.
    quiet_until_ms: u64,
    /// What waits for the slots to pass.
    held: Vec<Outgoing>,
}

impl Waiting {
    /// Nothing waits.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            directed: Vec::new(),
            rolls: Vec::new(),
            clock_ms: None,
            quiet_until_ms: 0,
            held: Vec::new(),
        }
    }
}

/// The reference a message's datagram goes under.
fn reference(callsign: &str, id: u32) -> String {
    format!("chat-dg:{callsign}:{id}")
}

/// The conversation and message a datagram's reference names.
#[must_use]
pub fn reference_of(reference: &str) -> Option<(String, u32)> {
    let rest = reference.strip_prefix("chat-dg:")?;
    let (callsign, id) = rest.rsplit_once(':')?;
    Some((callsign.to_owned(), id.parse().ok()?))
}

/// The most bytes a check-in's frame takes: what a roll call's slot is sized for.
#[must_use]
pub fn checkin_frame_most() -> usize {
    let record = aether_chat::records::checkin(
        aether_chat::records::MAX_COUNTER,
        0,
        &"W".repeat(CHECKIN_REMARK_MAX),
    )
    .referring_to(aether_chat::records::MAX_COUNTER)
    .with_precedence(aether_chat::Precedence::Emergency);
    ChatDatagram {
        store: u32::MAX,
        records: vec![record],
        to: "W".repeat(aether_chat::records::MAX_TO),
    }
    .encode()
    .map_or(64, |b| b.len())
}

/// A roll call's slot, in tenths of a second, for a check-in that takes `air_s` on the air.
#[must_use]
pub fn slot_ds(air_s: f64) -> u8 {
    let tenths = ((air_s + ROLL_GUARD_S) * 10.0).ceil();
    if tenths >= 255.0 {
        255
    } else if tenths <= 1.0 {
        1
    } else {
        tenths as u8
    }
}

impl Chat {
    /// The station's clock, seconds: the timers of chat's datagrams run on it from now on.
    pub fn set_clock(&mut self, clock_s: f64) {
        if clock_s.is_finite() && clock_s >= 0.0 {
            // the clock is never negative and fits: whole ms are enough
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let ms = (clock_s * 1000.0) as u64;
            self.air.clock_ms = Some(ms);
        }
    }

    /// The time the timers run on: the station's clock when given, else `now_ms`.
    pub(super) fn timer_ms(&self, now_ms: u64) -> u64 {
        self.air.clock_ms.unwrap_or(now_ms)
    }

    /// Keep the slots of a roll call clear: until they have passed, a datagram of chat's that
    /// has no slot of its own waits.
    #[must_use]
    pub fn pace(&mut self, outs: Vec<Out>) -> Vec<Out> {
        let Some(clock) = self.air.clock_ms else {
            return outs;
        };
        let mut kept = Vec::new();
        for out in outs {
            match out {
                Out::Datagram(going) if going.slot.is_none() && clock < self.air.quiet_until_ms => {
                    self.air.held.push(going);
                }
                other => kept.push(other),
            }
        }
        if clock >= self.air.quiet_until_ms {
            kept.extend(self.air.held.drain(..).map(Out::Datagram));
        }
        kept
    }

    /// A roll call heard, its last piece ending at `end_s` on the station's clock: its slots,
    /// then the guard, are kept clear.
    fn heard_roll(&mut self, call: &RollCall, end_s: f64) {
        if self.air.clock_ms.is_none() {
            return;
        }
        let slots = u64::from(call.gap_ds) + u64::from(call.slot_ds) * call.stations.len() as u64;
        // the station's clock is never negative and fits: whole ms are enough
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let end = (end_s.max(0.0) * 1000.0) as u64;
        self.quiet_until(end + slots * 100 + ROLL_MARGIN_MS);
    }

    /// A roll call's slots run until `until_ms` on the timers' clock.
    fn quiet_until(&mut self, until_ms: u64) {
        self.air.quiet_until_ms = self.air.quiet_until_ms.max(until_ms);
    }

    /// The operator sends `text` as a datagram: to every station when `to` is [`ALL`], else to
    /// one station, whose receipt is waited for `answer_s` seconds.
    ///
    /// # Errors
    /// When `to` is too long for a datagram's address.
    pub fn send_datagram(
        &mut self,
        to: &str,
        text: &str,
        precedence: u8,
        ack: bool,
        answer_s: u32,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        self.send_datagram_kind(to, text, precedence, ack, answer_s, Written::Words, now_ms)
    }

    /// A message of any kind written as a datagram: as [`Chat::send_datagram`] (ADR-0162's
    /// status, tasks and acknowledgements of a broadcast go this way too).
    ///
    /// # Errors
    /// As [`Chat::send_datagram`].
    #[allow(clippy::too_many_arguments)]
    pub fn send_datagram_kind(
        &mut self,
        to: &str,
        text: &str,
        precedence: u8,
        ack: bool,
        answer_s: u32,
        what: Written,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        if to != ALL && to.len() > aether_chat::records::MAX_TO {
            return Err("a datagram is addressed to at most 10 characters");
        }
        let broadcast = to == ALL;
        let message =
            self.journal_mut()
                .add_out_kind(to, text, precedence, ack && !broadcast, what, now_ms);
        self.changed.push(message.clone());
        if !broadcast {
            self.air.directed.push(Directed {
                callsign: to.to_owned(),
                id: message.id,
                answer_ms: u64::from(answer_s.clamp(10, ANSWER_S_MAX)) * 1000,
                sent_ms: None,
                resent: false,
            });
        }
        let outs = self.going(&message, now_ms).into_iter().collect();
        Ok((message, outs))
    }

    /// The operator calls the roll: `stations` answer in turn, each in a slot of `slot_ds`
    /// tenths of a second after a silence of [`ROLL_GAP_DS`].
    ///
    /// # Errors
    /// When the stations do not make a roll call (none, too many, a callsign too long).
    pub fn roll_call(
        &mut self,
        stations: &[String],
        slot_ds: u8,
        precedence: u8,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        let call = RollCall {
            stations: stations.to_vec(),
            slot_ds,
            gap_ds: ROLL_GAP_DS,
        };
        call.record(1)
            .map_err(|_| "a roll call names 1 to 32 stations, each of 1 to 10 characters")?;
        let roll = Roll {
            gap_ds: ROLL_GAP_DS,
            slot_ds,
            stations: stations
                .iter()
                .map(|callsign| RollEntry {
                    callsign: callsign.clone(),
                    answered_ms: None,
                    snr_db: None,
                    remark: None,
                })
                .collect(),
            over: false,
        };
        let text = format!("Roll call: {}", stations.join(", "));
        let message = self.journal_mut().add_out_kind(
            ALL,
            &text,
            precedence,
            false,
            Written::RollCall(roll),
            now_ms,
        );
        self.changed.push(message.clone());
        self.air.rolls.push(Calling {
            id: message.id,
            until_ms: None,
        });
        let outs = self.going(&message, now_ms).into_iter().collect();
        Ok((message, outs))
    }

    /// A message of this station's as a datagram, marked going.
    fn going(&mut self, message: &Message, now_ms: u64) -> Option<Out> {
        let frame = self.datagram_frame(&message.callsign, message)?;
        self.set(
            &message.callsign,
            message.id,
            MessageState::Sending,
            Some(Via::Datagram),
            None,
            now_ms,
        );
        Some(Out::Datagram(Outgoing {
            frame,
            reference: Some(reference(&message.callsign, message.id)),
            slot: None,
        }))
    }

    /// The datagram that carries `message` to `callsign` ([`ALL`]: to nobody in particular).
    fn datagram_frame(&self, callsign: &str, message: &Message) -> Option<Vec<u8>> {
        let record = encode(message).ok()?;
        let (record, _) = aether_chat::records::read_record(&record, 0).ok()?;
        ChatDatagram {
            store: self.journal().store(),
            records: vec![record],
            to: if callsign == ALL {
                String::new()
            } else {
                callsign.to_owned()
            },
        }
        .encode()
        .ok()
    }

    /// The station's word on a datagram chat sent: it left the transmitter, or it did not go.
    pub fn datagram_report(
        &mut self,
        reference: &str,
        sent: bool,
        reason: Option<&str>,
        now_ms: u64,
    ) {
        let Some((callsign, id)) = reference_of(reference) else {
            return;
        };
        let timer = self.timer_ms(now_ms);
        let Some(message) = self
            .journal()
            .conversation(&callsign)
            .and_then(|c| c.message(Dir::Out, id))
            .cloned()
        else {
            return;
        };
        if !sent {
            self.air
                .directed
                .retain(|d| !(d.callsign == callsign && d.id == id));
            self.air.rolls.retain(|r| !(callsign == ALL && r.id == id));
            if message.state == MessageState::Sending {
                let why = format!(
                    "the datagram did not go out: {}",
                    reason.unwrap_or("no reason given")
                );
                // a check-in's slot is gone with it; anything else waits for a session
                let state = if message.kind == MessageKind::CheckIn {
                    MessageState::Failed
                } else {
                    MessageState::Queued
                };
                self.set(&callsign, id, state, None, Some(&why), now_ms);
            }
            return;
        }
        if let Some(directed) = self
            .air
            .directed
            .iter_mut()
            .find(|d| d.callsign == callsign && d.id == id)
        {
            directed.sent_ms.get_or_insert(timer);
            return;
        }
        if callsign == ALL
            && let Some(calling) = self.air.rolls.iter_mut().find(|r| r.id == id)
            && let Some(roll) = &message.roll
        {
            let slots =
                u64::from(roll.gap_ds) + u64::from(roll.slot_ds) * roll.stations.len() as u64;
            let until = timer + slots * 100 + ROLL_MARGIN_MS;
            calling.until_ms = Some(until);
            self.quiet_until(until);
        }
        if message.state == MessageState::Sending {
            let why = if message.kind == MessageKind::RollCall {
                "on the air: the stations answer in turn"
            } else {
                "on the air: a broadcast is not confirmed"
            };
            self.set(&callsign, id, MessageState::Sent, None, Some(why), now_ms);
        }
    }

    /// A pass with nothing new: a message to one station goes again at half its time, and is
    /// unanswered at its time; a roll call's silent stations are missing once its slots passed.
    pub fn tick_datagrams(&mut self, now_ms: u64) -> Vec<Out> {
        let timer = self.timer_ms(now_ms);
        let mut outs = Vec::new();
        let suspended = self.journal().suspended();
        // a message whose receipt came, by its number or by the count, waits no more
        let journal = self.journal();
        let still: Vec<bool> = self
            .air
            .directed
            .iter()
            .map(|d| {
                journal
                    .conversation(&d.callsign)
                    .and_then(|c| c.message(Dir::Out, d.id))
                    .is_some_and(|m| {
                        matches!(m.state, MessageState::Sending | MessageState::Delivered)
                    })
            })
            .collect();
        let mut keep = still.into_iter();
        self.air.directed.retain(|_| keep.next().unwrap_or(false));
        let mut done = Vec::new();
        let mut again = Vec::new();
        for directed in &mut self.air.directed {
            let Some(sent) = directed.sent_ms else {
                continue;
            };
            let waited = timer.saturating_sub(sent);
            if waited >= directed.answer_ms {
                done.push((directed.callsign.clone(), directed.id));
            } else if !directed.resent && !suspended && waited >= directed.answer_ms / 2 {
                directed.resent = true;
                again.push((directed.callsign.clone(), directed.id));
            }
        }
        for (callsign, id) in again {
            let message = self
                .journal()
                .conversation(&callsign)
                .and_then(|c| c.message(Dir::Out, id))
                .cloned();
            if let Some(message) = message
                && let Some(frame) = self.datagram_frame(&callsign, &message)
            {
                outs.push(Out::Datagram(Outgoing {
                    frame,
                    reference: Some(reference(&callsign, id)),
                    slot: None,
                }));
            }
        }
        for (callsign, id) in done {
            self.air
                .directed
                .retain(|d| !(d.callsign == callsign && d.id == id));
            let waiting = self
                .journal()
                .conversation(&callsign)
                .and_then(|c| c.message(Dir::Out, id))
                .is_some_and(|m| m.state == MessageState::Sending);
            if waiting {
                let why = format!("no receipt came: it goes in the next session with {callsign}");
                self.set(
                    &callsign,
                    id,
                    MessageState::Unanswered,
                    None,
                    Some(&why),
                    now_ms,
                );
            }
        }
        let over: Vec<u32> = self
            .air
            .rolls
            .iter()
            .filter(|r| r.until_ms.is_some_and(|t| timer >= t))
            .map(|r| r.id)
            .collect();
        for id in over {
            self.air.rolls.retain(|r| r.id != id);
            let roll = self
                .journal()
                .conversation(ALL)
                .and_then(|c| c.message(Dir::Out, id))
                .and_then(|m| m.roll.clone());
            if let Some(mut roll) = roll {
                roll.over = true;
                if let Some(changed) = self.journal_mut().set_roll(ALL, id, roll) {
                    self.changed.push(changed);
                }
            }
        }
        outs
    }

    /// A chat datagram the station heard: what to hand it back (a receipt, a check-in).
    pub fn heard_datagram(
        &mut self,
        heard: &HeardDatagram,
        station: &Station,
        now_ms: u64,
    ) -> Vec<Out> {
        let Ok(datagram) = ChatDatagram::decode(&heard.frame) else {
            return Vec::new();
        };
        let Ok(source) = super::journal::normalise(&heard.source) else {
            return Vec::new();
        };
        let to = datagram.to.to_ascii_uppercase();
        if to.is_empty() {
            return self.heard_broadcast(&source, &datagram, heard, station, now_ms);
        }
        if !station
            .callsigns
            .iter()
            .any(|c| c.eq_ignore_ascii_case(&to))
        {
            return Vec::new();
        }
        self.heard_directed(&source, &datagram, heard, station, now_ms)
    }

    /// A datagram to this station: its messages kept, its receipts read, and a receipt sent.
    fn heard_directed(
        &mut self,
        source: &str,
        datagram: &ChatDatagram,
        heard: &HeardDatagram,
        station: &Station,
        now_ms: u64,
    ) -> Vec<Out> {
        self.heard_store(source, datagram.store);
        let mut answer: Option<u32> = None;
        for record in &datagram.records {
            match record.known_kind() {
                Some(Kind::Receipt) => {
                    if let Ok(up_to) = read_receipt(record) {
                        self.covered(source, up_to, now_ms);
                    }
                    if let Some(refers) = record.refers {
                        self.receipt_names(source, refers, now_ms);
                    }
                }
                Some(Kind::CheckIn) if record.refers.is_some() => {
                    // a roll call's answer: shown, kept on the roll call, never receipted
                    self.take_message(source, record, Kind::CheckIn, Via::Datagram, now_ms);
                    self.checked_in(source, record, heard.snr_db, now_ms);
                }
                Some(
                    kind @ (Kind::Text
                    | Kind::Ack
                    | Kind::Form
                    | Kind::CheckIn
                    | Kind::Status
                    | Kind::Task),
                ) => {
                    self.take_message(source, record, kind, Via::Datagram, now_ms);
                    answer = Some(record.counter);
                }
                Some(kind) if kind.is_message() && record.counter != 0 => {
                    answer = Some(record.counter);
                }
                _ => {}
            }
        }
        let Some(refers) = answer else {
            return Vec::new();
        };
        if !station.may_answer || self.journal().suspended() {
            return Vec::new();
        }
        let up_to = self
            .journal()
            .conversation(source)
            .map_or(0, |c| c.peer.up_to);
        let Ok(receipt) = receipt_for(up_to, refers) else {
            return Vec::new();
        };
        let frame = ChatDatagram {
            store: self.journal().store(),
            records: vec![receipt],
            to: source.to_owned(),
        }
        .encode();
        frame.map_or_else(
            |_| Vec::new(),
            |frame| {
                vec![Out::Datagram(Outgoing {
                    frame,
                    reference: None,
                    slot: None,
                })]
            },
        )
    }

    /// A receipt named this station's message with `counter` to `source`.
    fn receipt_names(&mut self, source: &str, counter: u32, now_ms: u64) {
        let Some(id) = self.journal().conversation(source).and_then(|c| {
            c.messages
                .iter()
                .find(|m| {
                    m.dir == Dir::Out
                        && m.counter == counter
                        && matches!(
                            m.state,
                            MessageState::Sending
                                | MessageState::Delivered
                                | MessageState::Unanswered
                        )
                })
                .map(|m| m.id)
        }) else {
            return;
        };
        self.air
            .directed
            .retain(|d| !(d.callsign == source && d.id == id));
        self.set(source, id, MessageState::Received, None, None, now_ms);
    }

    /// `source` answered one of this station's roll calls.
    fn checked_in(&mut self, source: &str, record: &Record, snr_db: f64, now_ms: u64) {
        let Some(refers) = record.refers else { return };
        let Some(message) = self
            .journal()
            .conversation(ALL)
            .and_then(|c| {
                c.messages.iter().find(|m| {
                    m.dir == Dir::Out && m.kind == MessageKind::RollCall && m.counter == refers
                })
            })
            .cloned()
        else {
            return;
        };
        let Some(mut roll) = message.roll.clone() else {
            return;
        };
        let remark = aether_chat::records::read_coded(record)
            .ok()
            .map(|(_, words)| words.trim().to_owned())
            .filter(|w| !w.is_empty());
        let Some(entry) = roll
            .stations
            .iter_mut()
            .find(|e| e.callsign.eq_ignore_ascii_case(source))
        else {
            return;
        };
        if entry.answered_ms.is_some() {
            return;
        }
        entry.answered_ms = Some(now_ms);
        entry.snr_db = Some(snr_db.round().clamp(-99.0, 99.0) as i16);
        entry.remark = remark;
        if let Some(changed) = self.journal_mut().set_roll(ALL, message.id, roll) {
            self.changed.push(changed);
        }
    }

    /// A datagram to every station: its messages kept in [`ALL`] once each, and a roll call
    /// that names this station answered in its slot.
    fn heard_broadcast(
        &mut self,
        source: &str,
        datagram: &ChatDatagram,
        heard: &HeardDatagram,
        station: &Station,
        now_ms: u64,
    ) -> Vec<Out> {
        let mut outs = Vec::new();
        for record in &datagram.records {
            let kind = record.known_kind();
            if matches!(kind, Some(Kind::Seal | Kind::Repair | Kind::Piece)) {
                self.heard_cast_record(record, now_ms);
                continue;
            }
            if !matches!(
                kind,
                Some(
                    Kind::Text
                        | Kind::Form
                        | Kind::RollCall
                        | Kind::Status
                        | Kind::Task
                        | Kind::FileOffer
                )
            ) || record.counter == 0
            {
                continue;
            }
            let seen = self.journal().conversation(ALL).is_some_and(|c| {
                c.messages.iter().any(|m| {
                    m.dir == Dir::In
                        && m.from.as_deref() == Some(source)
                        && m.store == Some(datagram.store)
                        && m.counter == record.counter
                })
            });
            if seen {
                continue;
            }
            let roll = (kind == Some(Kind::RollCall))
                .then(|| RollCall::read(record).ok())
                .flatten();
            if let Some(call) = &roll {
                self.heard_roll(call, heard.end_s);
            }
            let file = (kind == Some(Kind::FileOffer))
                .then(|| super::transfer::file_offered(record, Some(datagram.store)))
                .flatten();
            if kind == Some(Kind::FileOffer) && file.is_none() {
                continue;
            }
            let Some((text, message_kind, form, code)) =
                broadcast_words(record, roll.as_ref(), file.as_ref())
            else {
                continue;
            };
            let message = self.journal_mut().add_in(
                ALL,
                &text,
                Heard {
                    counter: record.counter,
                    precedence: record.precedence,
                    ack: false,
                    via: Via::Datagram,
                    kind: message_kind,
                    refers: record.refers,
                    code,
                    form,
                    from: Some((source.to_owned(), datagram.store)),
                    roll: roll.as_ref().map(|call| Roll {
                        gap_ds: call.gap_ds,
                        slot_ds: call.slot_ds,
                        stations: call
                            .stations
                            .iter()
                            .map(|c| RollEntry {
                                callsign: c.clone(),
                                answered_ms: None,
                                snr_db: None,
                                remark: None,
                            })
                            .collect(),
                        over: false,
                    }),
                    file,
                    flagged: false,
                },
                now_ms,
            );
            if message.kind == MessageKind::File {
                self.cast_offered(&message, now_ms);
            }
            self.changed.push(message);
            if let Some(call) = &roll {
                outs.extend(self.answer_roll(source, record, call, heard, station, now_ms));
            }
        }
        outs
    }

    /// This station's check-in to a roll call that names it, in its slot.
    fn answer_roll(
        &mut self,
        source: &str,
        record: &Record,
        call: &RollCall,
        heard: &HeardDatagram,
        station: &Station,
        now_ms: u64,
    ) -> Option<Out> {
        if !station.may_answer || self.journal().suspended() {
            return None;
        }
        let (named, start_s) = station
            .callsigns
            .iter()
            .find_map(|c| call.slot_start_s(c).map(|s| (c.clone(), s)))?;
        let _ = named;
        let mut remark = self.journal().incident().tactical.clone();
        while remark.len() > CHECKIN_REMARK_MAX {
            remark.pop();
        }
        let message = self.journal_mut().add_out_kind(
            source,
            &remark,
            record.precedence,
            false,
            Written::CheckIn {
                refers: record.counter,
            },
            now_ms,
        );
        self.changed.push(message.clone());
        let frame = self.datagram_frame(source, &message)?;
        self.set(
            source,
            message.id,
            MessageState::Sending,
            Some(Via::Datagram),
            Some("answering the roll call in its slot"),
            now_ms,
        );
        Some(Out::Datagram(Outgoing {
            frame,
            reference: Some(reference(source, message.id)),
            slot: Some(Slot {
                heard_end_s: heard.end_s,
                start_s,
            }),
        }))
    }
}

/// What a broadcast record shows in [`ALL`]: its words, its kind and a form's payload.
fn broadcast_words(
    record: &Record,
    roll: Option<&RollCall>,
    file: Option<&super::journal::FileInfo>,
) -> Option<(String, MessageKind, Option<String>, Option<u8>)> {
    Some(match record.known_kind() {
        Some(Kind::FileOffer) => (file?.name.clone(), MessageKind::File, None, None),
        Some(Kind::RollCall) => (
            format!("Roll call: {}", roll?.stations.join(", ")),
            MessageKind::RollCall,
            None,
            None,
        ),
        Some(Kind::Form) => {
            let (fingerprint, body) = aether_chat::records::read_form(record).ok()?;
            let text = super::forms::text(&fingerprint, &body).map_or_else(
                || format!("Form {}", super::forms::hex(&fingerprint)),
                |shown| shown.text,
            );
            (
                text,
                MessageKind::Form,
                Some(super::forms::hex(&record.payload)),
                None,
            )
        }
        Some(Kind::Status) => {
            let (code, words) = aether_chat::records::read_coded(record).ok()?;
            (words, MessageKind::Status, None, Some(code))
        }
        Some(Kind::Task) => {
            // a task is one station's: to every station it shows as its words
            let (_, words) = aether_chat::records::read_coded(record).ok()?;
            (words, MessageKind::Text, None, None)
        }
        _ => (
            aether_chat::records::read_text(record),
            MessageKind::Text,
            None,
            None,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Journal;

    const NET: &str = "W4EOC";

    fn chat(store: u32) -> Chat {
        Chat::new(Journal::in_memory(store))
    }

    fn station(call: &str) -> Station {
        Station {
            callsigns: vec![call.to_owned()],
            may_answer: true,
        }
    }

    /// The datagrams among what is handed the station.
    fn datagrams(outs: Vec<Out>) -> Vec<Outgoing> {
        outs.into_iter()
            .filter_map(|o| match o {
                Out::Datagram(d) => Some(d),
                _ => None,
            })
            .collect()
    }

    fn heard(source: &str, out: &Outgoing, end_s: f64) -> HeardDatagram {
        HeardDatagram {
            source: source.to_owned(),
            frame: out.frame.clone(),
            snr_db: 3.4,
            end_s,
        }
    }

    fn state(chat: &Chat, callsign: &str, id: u32) -> MessageState {
        chat.journal()
            .conversation(callsign)
            .and_then(|c| c.message(Dir::Out, id))
            .map(|m| m.state)
            .expect("the message")
    }

    #[test]
    #[allow(clippy::too_many_lines)]
    fn a_bulletin_its_acknowledgement_a_status_and_a_task_fill_the_net_table() {
        use crate::chat::journal::{Incident, Written};
        let mut net = chat(1);
        let mut b = chat(2);
        net.journal_mut().set_incident(Incident {
            net: vec!["KK4ODA".into()],
            ..Incident::default()
        });
        // the bulletin, to every station
        let (_, outs) = net
            .send_datagram(ALL, "Bulletin 3: roads closed", 0, false, 60, 1_000)
            .expect("queued");
        let sent = datagrams(outs);
        b.heard_datagram(&heard(NET, &sent[0], 5.0), &station("KK4ODA"), 2_000);
        let bulletin = b.journal().conversation(ALL).expect("kept").messages[0].clone();
        // KK4ODA acknowledges it: the acknowledgement names it among the sender's broadcasts
        let (_, outs) = b
            .send_datagram_kind(
                NET,
                "copied",
                0,
                false,
                60,
                Written::Ack {
                    refers: bulletin.counter,
                    code: 2,
                    of_broadcast: true,
                },
                3_000,
            )
            .expect("queued");
        let back = datagrams(outs);
        net.heard_datagram(&heard("KK4ODA", &back[0], 9.0), &station(NET), 4_000);
        // its status, to every station
        let (_, outs) = b
            .send_datagram_kind(
                ALL,
                "at Shelter 3",
                0,
                false,
                60,
                Written::Status { code: 3 },
                5_000,
            )
            .expect("queued");
        net.heard_datagram(
            &heard("KK4ODA", &datagrams(outs)[0], 12.0),
            &station(NET),
            6_000,
        );
        // net control assigns a task; KK4ODA accepts it
        let (task, outs) = net
            .send_datagram_kind(
                "KK4ODA",
                "Relay counts to EOC",
                0,
                false,
                60,
                Written::Task {
                    state: 1,
                    refers: None,
                    assigner: true,
                },
                7_000,
            )
            .expect("queued");
        b.heard_datagram(
            &heard(NET, &datagrams(outs)[0], 15.0),
            &station("KK4ODA"),
            8_000,
        );
        let got = b
            .journal()
            .conversation(NET)
            .expect("kept")
            .messages
            .clone();
        let assigned = got
            .iter()
            .find(|m| m.kind == MessageKind::Task)
            .expect("the task");
        assert!(assigned.assigner && assigned.refers.is_none());
        let (_, outs) = b
            .send_datagram_kind(
                NET,
                "on it",
                0,
                false,
                60,
                Written::Task {
                    state: 2,
                    refers: Some(assigned.counter),
                    assigner: false,
                },
                9_000,
            )
            .expect("queued");
        net.heard_datagram(
            &heard("KK4ODA", &datagrams(outs)[0], 18.0),
            &station(NET),
            10_000,
        );

        let table = super::super::net::table(net.journal(), &|_| None);
        assert_eq!(table.stations.len(), 1);
        let row = &table.stations[0];
        assert_eq!(row.callsign, "KK4ODA");
        assert_eq!(row.bulletin, Some(2), "understood");
        let status = row.status.as_ref().expect("a status");
        assert_eq!(
            (status.code, status.words.as_str()),
            (Some(3), "at Shelter 3")
        );
        let row_task = row.task.as_ref().expect("a task");
        assert_eq!((row_task.id, row_task.state), (task.id, 2));
        // the acknowledgement did not mark the station's own messages acknowledged
        assert!(
            net.journal()
                .conversation("KK4ODA")
                .expect("kept")
                .messages
                .iter()
                .all(|m| m.dir == Dir::In || m.state != MessageState::Acknowledged)
        );
    }

    #[test]
    fn a_message_to_one_station_is_received_when_its_receipt_names_it() {
        let mut a = chat(1);
        let mut b = chat(2);
        let (message, outs) = a
            .send_datagram("KK4ODA", "net at nine", 0, false, 60, 1_000)
            .expect("queued");
        let sent = datagrams(outs);
        assert_eq!(sent.len(), 1, "one datagram goes");
        a.datagram_report(sent[0].reference.as_deref().unwrap(), true, None, 2_000);
        let back =
            datagrams(b.heard_datagram(&heard("W4ODA", &sent[0], 5.0), &station("KK4ODA"), 3_000));
        let shown = b.journal().conversation("W4ODA").expect("kept");
        assert_eq!(shown.messages[0].text, "net at nine");
        assert_eq!(shown.messages[0].via, Some(Via::Datagram));
        assert_eq!(back.len(), 1, "a receipt goes back");
        assert!(back[0].reference.is_none());
        a.heard_datagram(&heard("KK4ODA", &back[0], 9.0), &station("W4ODA"), 4_000);
        assert_eq!(state(&a, "KK4ODA", message.id), MessageState::Received);
        // nothing waits now: no resend, no "no answer"
        let outs = a.tick_datagrams(100_000);
        assert!(outs.is_empty(), "{outs:?}");
        assert_eq!(state(&a, "KK4ODA", message.id), MessageState::Received);
    }

    #[test]
    fn a_message_heard_twice_is_shown_once_and_receipted_each_time() {
        let mut a = chat(1);
        let mut b = chat(2);
        let (_, outs) = a.send_datagram("KK4ODA", "x", 0, false, 60, 0).unwrap();
        let sent = datagrams(outs);
        let first = b.heard_datagram(&heard("W4ODA", &sent[0], 1.0), &station("KK4ODA"), 1);
        let second = b.heard_datagram(&heard("W4ODA", &sent[0], 2.0), &station("KK4ODA"), 2);
        assert_eq!(b.journal().conversation("W4ODA").unwrap().messages.len(), 1);
        assert_eq!((datagrams(first).len(), datagrams(second).len()), (1, 1));
    }

    #[test]
    fn a_message_with_no_receipt_goes_once_more_then_waits_for_a_session() {
        let mut a = chat(1);
        let (message, outs) = a.send_datagram("KK4ODA", "x", 0, false, 60, 0).unwrap();
        let reference = datagrams(outs)[0].reference.clone().unwrap();
        a.datagram_report(&reference, true, None, 1_000);
        let outs = a.tick_datagrams(20_000);
        assert!(outs.is_empty(), "{outs:?}");
        assert_eq!(
            datagrams(a.tick_datagrams(31_000)).len(),
            1,
            "again at half the time"
        );
        assert!(a.tick_datagrams(40_000).is_empty(), "only once");
        a.tick_datagrams(61_000);
        assert_eq!(state(&a, "KK4ODA", message.id), MessageState::Unanswered);
        // the next session with the station carries it
        let outs = a.session_up("KK4ODA", true, 70_000);
        assert!(
            outs.iter().any(|o| matches!(o, Out::Track(..))),
            "an unanswered message goes in the session"
        );
    }

    #[test]
    fn nothing_answers_by_itself_while_suspended_or_under_automatic_control() {
        let mut a = chat(1);
        let (_, outs) = a.send_datagram("KK4ODA", "x", 0, false, 60, 0).unwrap();
        let sent = datagrams(outs);
        let mut b = chat(2);
        let quiet = Station {
            may_answer: false,
            ..station("KK4ODA")
        };
        let outs = b.heard_datagram(&heard("W4ODA", &sent[0], 1.0), &quiet, 1);
        assert!(outs.is_empty(), "{outs:?}");
        let mut c = chat(3);
        c.suspend(true, 0);
        let outs = c.heard_datagram(&heard("W4ODA", &sent[0], 1.0), &station("KK4ODA"), 1);
        assert!(outs.is_empty(), "{outs:?}");
        // both keep the message
        assert_eq!(b.journal().conversation("W4ODA").unwrap().messages.len(), 1);
        assert_eq!(c.journal().conversation("W4ODA").unwrap().messages.len(), 1);
    }

    #[test]
    fn a_broadcast_is_kept_once_under_its_sender_and_asks_no_receipt() {
        let mut a = chat(1);
        let (message, outs) = a
            .send_datagram(ALL, "QST net tonight", 1, true, 60, 0)
            .unwrap();
        assert!(!message.ack, "a broadcast asks no acknowledgement");
        let sent = datagrams(outs);
        a.datagram_report(sent[0].reference.as_deref().unwrap(), true, None, 1);
        assert_eq!(state(&a, ALL, message.id), MessageState::Sent);
        let mut b = chat(2);
        let back = b.heard_datagram(&heard("W4ODA", &sent[0], 1.0), &station("KK4ODA"), 2);
        assert!(back.is_empty(), "no receipt for a broadcast");
        b.heard_datagram(&heard("W4ODA", &sent[0], 2.0), &station("KK4ODA"), 3);
        let all = b.journal().conversation(ALL).expect("kept");
        assert_eq!(all.messages.len(), 1);
        assert_eq!(all.messages[0].from.as_deref(), Some("W4ODA"));
        assert_eq!(all.messages[0].store, Some(1));
    }

    #[test]
    fn a_roll_call_is_answered_in_each_stations_slot_and_the_silent_one_is_missing() {
        let mut net = chat(1);
        let stations: Vec<String> = ["KK4ODA", "ND1J", "WC4Y"].map(str::to_owned).to_vec();
        let (call, outs) = net.roll_call(&stations, 80, 2, 0).expect("a roll call");
        let sent = datagrams(outs);
        net.datagram_report(sent[0].reference.as_deref().unwrap(), true, None, 1_000);
        let mut answers = Vec::new();
        for (i, callsign) in ["KK4ODA", "ND1J"].iter().enumerate() {
            let mut member = chat(10 + i as u32);
            let back = datagrams(member.heard_datagram(
                &heard(NET, &sent[0], 100.0),
                &station(callsign),
                1_200,
            ));
            assert_eq!(back.len(), 1, "{callsign} answers");
            let slot = back[0].slot.expect("in its slot");
            let (from, to) = slot.window();
            assert!((from - (100.0 + 1.5 + 8.0 * i as f64)).abs() < 1e-9);
            assert!((to - from - SLOT_LATE_S).abs() < 1e-9);
            answers.push((callsign.to_string(), back[0].clone()));
        }
        // a station not named keeps the roll call and says nothing
        let mut other = chat(30);
        let outs = other.heard_datagram(&heard(NET, &sent[0], 100.0), &station("W1AW"), 1);
        assert!(outs.is_empty(), "{outs:?}");
        for (callsign, answer) in &answers {
            let back = net.heard_datagram(&heard(callsign, answer, 0.0), &station(NET), 5_000);
            assert!(back.is_empty(), "a check-in is not receipted");
        }
        net.tick_datagrams(10_000);
        let roll = |net: &Chat| {
            net.journal()
                .conversation(ALL)
                .and_then(|c| c.message(Dir::Out, call.id))
                .and_then(|m| m.roll.clone())
                .unwrap()
        };
        assert!(!roll(&net).over, "the last slot has not passed");
        net.tick_datagrams(1_000 + (15 + 3 * 80) * 100 + ROLL_MARGIN_MS);
        let roll = roll(&net);
        assert!(roll.over);
        let answered: Vec<bool> = roll
            .stations
            .iter()
            .map(|e| e.answered_ms.is_some())
            .collect();
        assert_eq!(answered, [true, true, false]);
        assert_eq!(roll.stations[0].snr_db, Some(3));
    }

    #[test]
    fn a_check_in_fits_the_slot_it_was_sized_for() {
        let mut member = chat(5);
        member.set_incident(crate::chat::journal::Incident {
            tactical: "SHELTER-NUMBER-TWELVE-NORTH".to_owned(),
            ..Default::default()
        });
        let mut net = chat(1);
        let (_, outs) = net.roll_call(&["KK4ODA-15".to_owned()], 80, 3, 0).unwrap();
        let sent = datagrams(outs);
        let back =
            datagrams(member.heard_datagram(&heard(NET, &sent[0], 1.0), &station("KK4ODA-15"), 1));
        assert!(back[0].frame.len() <= checkin_frame_most());
    }

    #[test]
    fn a_station_that_heard_a_roll_call_keeps_its_slots_clear() {
        let mut net = chat(1);
        let stations: Vec<String> = ["KK4ODA", "ND1J"].map(str::to_owned).to_vec();
        let (_, outs) = net.roll_call(&stations, 80, 2, 0).expect("a roll call");
        let sent = datagrams(outs);
        let mut other = chat(30);
        other.set_clock(100.0);
        other.heard_datagram(&heard(NET, &sent[0], 100.0), &station("W1AW"), 1);
        // its own datagram, written while the slots run, waits for them
        let (_, outs) = other
            .send_datagram("KK4ODA", "net at 1900", 0, false, 60, 2)
            .expect("a datagram");
        let outs = other.pace(outs);
        assert!(outs.is_empty(), "{outs:?}");
        other.set_clock(100.0 + 1.5 + 16.0);
        let outs = other.pace(Vec::new());
        assert!(outs.is_empty(), "the guard has not passed: {outs:?}");
        other.set_clock(100.0 + 1.5 + 16.0 + 4.0);
        assert_eq!(
            datagrams(other.pace(Vec::new())).len(),
            1,
            "it goes once they passed"
        );
    }

    #[test]
    fn a_message_received_by_the_count_is_not_sent_again() {
        let mut a = chat(1);
        let (message, outs) = a
            .send_datagram("KK4ODA", "net at 1900", 0, false, 60, 0)
            .expect("a datagram");
        let sent = datagrams(outs);
        a.datagram_report(sent[0].reference.as_deref().unwrap(), true, None, 1_000);
        let mut b = chat(2);
        let back =
            datagrams(b.heard_datagram(&heard("W4EOC", &sent[0], 1.0), &station("KK4ODA"), 2));
        assert_eq!(back.len(), 1, "a receipt");
        a.heard_datagram(&heard("KK4ODA", &back[0], 2.0), &station("W4EOC"), 5_000);
        let state = |a: &Chat| {
            a.journal()
                .conversation("KK4ODA")
                .and_then(|c| c.message(Dir::Out, message.id))
                .map(|m| m.state)
        };
        assert_eq!(state(&a), Some(MessageState::Received));
        let outs = a.tick_datagrams(40_000);
        assert!(outs.is_empty(), "{outs:?}");
        a.tick_datagrams(70_000);
        assert_eq!(state(&a), Some(MessageState::Received));
    }
}
