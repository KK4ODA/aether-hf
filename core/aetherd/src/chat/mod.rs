// SPDX-License-Identifier: MIT OR Apache-2.0
//! Aether Chat in the daemon (ADR-0157): the journal, the service that speaks the records of
//! `docs/spec/chat-protocol.md` in the station's own sessions, and what joins it to the station
//! each pass of the run loop.

pub mod broadcast;
pub mod datagram;
pub mod export;
pub mod files;
pub mod forms;
pub mod journal;
pub mod net;
pub mod service;
pub mod transfer;

pub use journal::{
    Dir, FileInfo, FileState, Heard, Journal, Message, MessageKind, MessageState, Via,
};
pub use service::{Chat, Out, Room};

use crate::{
    ptt::Ptt,
    station::Delivery,
    station::Station,
    station::{DatagramRefusal, DatagramReport, DatagramRequest, ReceivedDatagram},
};
use aether_link::State;

/// How long before a master cuts its next transmission chat tops the link up: several passes
/// of the run loop, so a slow pass does not leave the transmission without chat's records.
const TOP_UP_S: f64 = 1.5;

impl Chat {
    /// One pass of the run loop: the chat bit brought to what the station offers, the link's
    /// word on chat's messages, the station's own session followed, and what it delivered
    /// read. Whether chat took `received`: what it did not take the panel shows as before.
    ///
    /// A session is chat's when it is the station's own (no program owns it, ADR-0106) and no
    /// Test runs: a Test's bytes are measurements, and a program's session is the program's.
    pub fn pass<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        received: &[u8],
        deliveries: &[Delivery],
        now_ms: u64,
    ) -> bool {
        station.sync_chat_offer();
        let engine = station.engine();
        // a master cuts its next transmission at the slot's end: records handed over earlier
        // would sit in the link's queue ahead of an emergency written meanwhile, so chat tops
        // the link up only in the last moments before the cut, and only with what that
        // transmission carries new: the frames that go again take their part of it
        let room = match engine.proceed_in() {
            Some(left_s) if left_s > TOP_UP_S => Room::HELD,
            _ => Room::of(engine.transmission_new_bytes(), engine.tx_unsent_bytes()),
        };
        self.set_room(room);
        for delivery in deliveries {
            if service::reference_id(&delivery.reference).is_some() {
                self.delivered(&delivery.reference, delivery.delivered, now_ms);
            }
        }
        let ours = matches!(station.state(), State::Connected | State::Disconnecting)
            && station.owner().is_none()
            && !station.test_running();
        let remote = if ours {
            journal::normalise(&station.engine().remote_call).ok()
        } else {
            None
        };
        if self.session_remote() != remote.as_deref() {
            self.session_down(now_ms);
            if let Some(remote) = &remote
                && station.state() == State::Connected
            {
                let outs = self.session_up(remote, station.session_speaks_chat(), now_ms);
                hand(station, self.pace(outs));
            }
        }
        if self.session_remote().is_none() {
            return false;
        }
        if received.is_empty() {
            let outs = self.tick(now_ms);
            hand(station, self.pace(outs));
            return false;
        }
        let (took, outs) = self.received(received, now_ms);
        hand(station, self.pace(outs));
        took
    }

    /// Suspend chat's automatic transmissions, or lift the suspension: lifted, what waited
    /// is handed to the session at once.
    pub fn suspend_now<P: Ptt>(&mut self, station: &mut Station<P>, on: bool, now_ms: u64) {
        let outs = self.suspend(on, now_ms);
        hand(station, self.pace(outs));
    }

    /// The operator writes to `to`: queued, and sent now when the session up is with `to`.
    pub fn write<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        to: &str,
        text: &str,
        precedence: u8,
        ack: bool,
        now_ms: u64,
    ) -> Message {
        let (message, outs) = self.send(to, text, precedence, ack, now_ms);
        hand(station, self.pace(outs));
        message
    }

    /// The operator sends `to` a form: queued, and sent now when the session is with `to`.
    pub fn write_form<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        to: &str,
        filled: &forms::Filled,
        precedence: u8,
        ack: bool,
        now_ms: u64,
    ) -> Message {
        let (message, outs) = self.send_form(to, filled, precedence, ack, now_ms);
        hand(station, self.pace(outs));
        message
    }
}

impl Chat {
    /// The operator acknowledges `callsign`'s message `id`: queued, and sent now when the
    /// session up is with `callsign`.
    ///
    /// # Errors
    /// As [`Chat::acknowledge`].
    pub fn answer<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        callsign: &str,
        id: u32,
        code: u8,
        comment: &str,
        now_ms: u64,
    ) -> Result<Message, &'static str> {
        if callsign == journal::ALL {
            return self.answer_broadcast(station, id, code, comment, now_ms);
        }
        let (message, outs) = self.acknowledge(callsign, id, code, comment, now_ms)?;
        hand(station, self.pace(outs));
        Ok(message)
    }

    /// The operator acknowledges a broadcast (ADR-0162): the acknowledgement goes to the
    /// station that sent it, as a datagram whose receipt is waited for, naming the broadcast by
    /// its counter among that station's broadcasts.
    fn answer_broadcast<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        id: u32,
        code: u8,
        comment: &str,
        now_ms: u64,
    ) -> Result<Message, &'static str> {
        if !(1..=4).contains(&code) {
            return Err("an acknowledgement is 1 received, 2 understood, 3 will do or 4 unable");
        }
        let of = self
            .journal()
            .conversation(journal::ALL)
            .and_then(|c| c.message(Dir::In, id))
            .cloned()
            .ok_or("there is no such message")?;
        let from = of
            .from
            .clone()
            .ok_or("that broadcast does not say who sent it")?;
        if of.counter == 0
            || matches!(
                of.kind,
                MessageKind::Ack | MessageKind::CheckIn | MessageKind::RollCall
            )
        {
            return Err("that broadcast is not one to acknowledge");
        }
        let (message, outs) = self.send_datagram_kind(
            &from,
            comment,
            of.precedence,
            false,
            datagram::ANSWER_S,
            journal::Written::Ack {
                refers: of.counter,
                code,
                of_broadcast: true,
            },
            now_ms,
        )?;
        if let Some(answered) = self.journal_mut().set_answered(journal::ALL, id, code) {
            self.changed.push(answered);
        }
        hand(station, self.pace(outs));
        Ok(message)
    }

    /// The operator sends a status or a task (ADR-0162): in a session with `to`, or as a
    /// datagram (`datagram`; a status to [`journal::ALL`] always goes as one).
    ///
    /// # Errors
    /// When a datagram cannot carry it, or a task goes to every station.
    #[allow(clippy::too_many_arguments)]
    pub fn write_kind<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        to: &str,
        text: &str,
        precedence: u8,
        what: journal::Written,
        datagram: bool,
        now_ms: u64,
    ) -> Result<Message, &'static str> {
        let broadcast = to == journal::ALL;
        if broadcast && matches!(what, journal::Written::Task { .. }) {
            return Err("a task is one station's: it does not go to every station");
        }
        let (message, outs) = if datagram || broadcast {
            self.send_datagram_kind(
                to,
                text,
                precedence,
                false,
                datagram::ANSWER_S,
                what,
                now_ms,
            )?
        } else {
            self.send_kind(to, text, precedence, false, what, now_ms)
        };
        hand(station, self.pace(outs));
        Ok(message)
    }

    /// The operator offers `to` a file (ADR-0159): queued, its offer sent now when the session
    /// is with `to`.
    ///
    /// # Errors
    /// As [`Chat::send_file`].
    #[allow(clippy::too_many_arguments)]
    pub fn offer_file<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        to: &str,
        name: &str,
        media: &str,
        bytes: &[u8],
        precedence: u8,
        now_ms: u64,
    ) -> Result<Message, &'static str> {
        let (message, outs) = if to == journal::ALL {
            let piece = broadcast_piece(station).ok_or("a piece does not fit a datagram")?;
            self.send_broadcast_file(name, media, bytes, precedence, piece, now_ms)?
        } else {
            self.send_file(to, name, media, bytes, precedence, now_ms)?
        };
        hand(station, self.pace(outs));
        Ok(message)
    }

    /// The operator accepts, refuses or cancels a file; what it hands the link goes now.
    ///
    /// # Errors
    /// As [`Chat::accept_file`], [`Chat::refuse_file`] and [`Chat::cancel_file`].
    pub fn file_act<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        act: FileAct,
        callsign: &str,
        id: u32,
        now_ms: u64,
    ) -> Result<Message, &'static str> {
        let (message, outs) = match act {
            FileAct::Accept => self.accept_file(callsign, id, now_ms)?,
            FileAct::Refuse => self.refuse_file(callsign, id, now_ms)?,
            FileAct::Cancel => self.cancel_file(callsign, id, now_ms)?,
        };
        hand(station, self.pace(outs));
        Ok(message)
    }
}

/// What the operator does with a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAct {
    /// Take the file offered.
    Accept,
    /// Say no to the file offered, or stop it coming.
    Refuse,
    /// Take back a file this station offered.
    Cancel,
}

impl Chat {
    /// Chat's datagrams each pass (ADR-0158): those heard of type 3, while the station offers
    /// chat, and the station's word on those chat sent; then the timers of messages waiting
    /// for a receipt and of roll calls waiting for answers. What chat took of `reports` is
    /// taken out; `heard` stays whole, for the `chat-datagram` events.
    pub fn datagrams<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        heard: &[ReceivedDatagram],
        reports: &mut Vec<DatagramReport>,
        now_ms: u64,
    ) {
        self.set_clock(station.now());
        let mut outs = Vec::new();
        reports.retain(|report| {
            if broadcast::reference_of(&report.reference).is_some() {
                outs.extend(self.broadcast_report(&report.reference, report.sent, now_ms));
                return false;
            }
            if datagram::reference_of(&report.reference).is_none() {
                return true;
            }
            self.datagram_report(
                &report.reference,
                report.sent,
                report.reason.as_deref(),
                now_ms,
            );
            false
        });
        let mut callsigns: Vec<String> = station
            .callsigns()
            .iter()
            .filter_map(|c| journal::normalise(c).ok())
            .collect();
        if let Ok(own) = journal::normalise(&station.station_callsign())
            && !callsigns.contains(&own)
        {
            callsigns.push(own);
        }
        let me = datagram::Station {
            callsigns,
            may_answer: station.offers_chat() && !station.under_automatic_control(),
        };
        if station.offers_chat() {
            for one in heard
                .iter()
                .filter(|h| h.frame_type == aether_link::datagram::CHAT_FRAME_TYPE)
            {
                let heard = datagram::HeardDatagram {
                    source: one.source.clone(),
                    frame: one.frame.clone(),
                    snr_db: one.snr_db,
                    end_s: one.end_s,
                };
                outs.extend(self.heard_datagram(&heard, &me, now_ms));
            }
        }
        outs.extend(self.tick_datagrams(now_ms));
        outs.extend(self.tick_broadcast(&me, now_ms));
        hand(station, self.pace(outs));
        // what fails at once comes back through the report path next pass
    }

    /// The operator sends `text` as a datagram (to [`journal::ALL`] for every station).
    ///
    /// # Errors
    /// As [`Chat::send_datagram`].
    #[allow(clippy::too_many_arguments)]
    pub fn write_datagram<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        to: &str,
        text: &str,
        precedence: u8,
        ack: bool,
        answer_s: u32,
        now_ms: u64,
    ) -> Result<Message, &'static str> {
        let (message, outs) = self.send_datagram(to, text, precedence, ack, answer_s, now_ms)?;
        hand(station, self.pace(outs));
        Ok(message)
    }

    /// The operator calls the roll of `stations`, each answer slot sized for a check-in at
    /// the station's datagram rung.
    ///
    /// # Errors
    /// As [`Chat::roll_call`].
    pub fn call_roll<P: Ptt>(
        &mut self,
        station: &mut Station<P>,
        stations: &[String],
        precedence: u8,
        now_ms: u64,
    ) -> Result<Message, &'static str> {
        let air_s = station
            .datagram_air_s(datagram::checkin_frame_most(), None)
            .ok_or("a check-in does not fit a datagram at this rung")?;
        let (message, outs) =
            self.roll_call(stations, datagram::slot_ds(air_s), precedence, now_ms)?;
        hand(station, self.pace(outs));
        Ok(message)
    }
}

/// The largest piece of a file to every station whose datagram fits two fragments at the
/// station's datagram rung (ADR-0160).
#[must_use]
pub fn broadcast_piece<P: Ptt>(station: &Station<P>) -> Option<usize> {
    let one = station.datagram_air_s(1, None)?;
    (16..=1024).rev().find(|&piece| {
        station
            .datagram_air_s(broadcast::piece_frame_len(piece), None)
            .is_some_and(|air| air <= 2.0 * one + 1e-6)
    })
}

/// Hand the station what chat has for it. Session bytes go only while the session is up:
/// bytes given while it closes would wait in the station's queue for the next session, to
/// whoever that is. Datagrams go in any state; one the station refuses is reported at once.
fn hand<P: Ptt>(station: &mut Station<P>, outs: Vec<Out>) {
    let connected = station.state() == State::Connected;
    for out in outs {
        match out {
            Out::Send(bytes) if connected => station.send(&bytes),
            Out::Track(bytes, reference) if connected => {
                station.send_tracked(&bytes, &reference);
            }
            Out::Send(_) | Out::Track(..) => {}
            Out::Datagram(going) => {
                let request = DatagramRequest {
                    frame_type: aether_link::datagram::CHAT_FRAME_TYPE,
                    frame: going.frame,
                    reference: going.reference.clone(),
                    rung: None,
                    wait_for_clear: true,
                    persistence: 1.0,
                    slot_s: 0.5,
                    dial_hz: None,
                    group: None,
                    txdelay_s: 0.0,
                };
                let queued = match going.slot {
                    Some(slot) => {
                        let (from, to) = slot.window();
                        station.send_datagram_in_slot(request, from, to)
                    }
                    None => station.send_datagram(request),
                };
                if let Err(refusal) = queued {
                    let reason = match refusal {
                        DatagramRefusal::QueueFull => "the datagram queue is full".to_owned(),
                        DatagramRefusal::Invalid(why) => why,
                        DatagramRefusal::NotAllowed(why) => why.to_owned(),
                    };
                    if let Some(reference) = going.reference {
                        station.refuse_datagram_later(reference, reason);
                    }
                }
            }
        }
    }
}
