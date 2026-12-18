// SPDX-License-Identifier: MIT OR Apache-2.0
//! Aether Chat in the daemon (ADR-0157): the journal, the service that speaks the records of
//! `docs/spec/chat-protocol.md` in the station's own sessions, and what joins it to the station
//! each pass of the run loop.

pub mod export;
pub mod forms;
pub mod journal;
pub mod service;

pub use journal::{Dir, Heard, Journal, Message, MessageKind, MessageState, Via};
pub use service::{Chat, Out, Room};

use crate::{ptt::Ptt, station::Delivery, station::Station};
use aether_link::State;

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
        self.set_room(Room::of(
            engine.transmission_bytes(),
            engine.tx_unsent_bytes(),
        ));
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
                hand(station, outs);
            }
        }
        if self.session_remote().is_none() {
            return false;
        }
        if received.is_empty() {
            let outs = self.tick(now_ms);
            hand(station, outs);
            return false;
        }
        let (took, outs) = self.received(received, now_ms);
        hand(station, outs);
        took
    }

    /// Suspend chat's automatic transmissions, or lift the suspension: lifted, what waited
    /// is handed to the session at once.
    pub fn suspend_now<P: Ptt>(&mut self, station: &mut Station<P>, on: bool, now_ms: u64) {
        let outs = self.suspend(on, now_ms);
        hand(station, outs);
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
        hand(station, outs);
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
        hand(station, outs);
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
        let (message, outs) = self.acknowledge(callsign, id, code, comment, now_ms)?;
        hand(station, outs);
        Ok(message)
    }
}

/// Hand the link what chat has for it, only while the session is up: bytes given while it
/// closes would wait in the station's queue for the next session, to whoever that is.
fn hand<P: Ptt>(station: &mut Station<P>, outs: Vec<Out>) {
    if station.state() != State::Connected {
        return;
    }
    for out in outs {
        match out {
            Out::Send(bytes) => station.send(&bytes),
            Out::Track(bytes, reference) => station.send_tracked(&bytes, &reference),
        }
    }
}
