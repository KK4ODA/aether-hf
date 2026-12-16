// SPDX-License-Identifier: MIT OR Apache-2.0
//! The radio moved during a call, a probe or a session, by another program or at the radio.
//!
//! The station never moves the radio while a contact is under way (`dial_movable`), so a dial
//! reading that changes then is someone else's doing. KG9NI's linbpq scanned its channels through
//! `FLRig` while `RadioPost` called on 3.590 MHz (2026-12-05, report 24 §6): 3.5 s into the first
//! try the radio went to 7.1013 MHz, then to two other channels, and the call's tries went out on
//! all of them with no word of it. The rules check reads the dial before every transmission whose
//! reading has aged (`DIAL_FRESH_S`, 2 s) where the keying can ask (CAT, rigctld, `FLRig`),
//! whatever the rules, so a move is seen before the station keys on the new dial: it is now said
//! once a contact, in the log and on the panel.
//!
//! A contact keeps its dial (the author's decision, 2026-12-16, from KG9NI's session of
//! 2026-12-15 18:22Z: linbpq moved the radio between 7.1013, 10.147 and 14.1023 MHz for ten
//! minutes, and the station keyed 10 s and 25 s on 40 m in a session on 30 m). The dial a
//! contact first keyed on is its dial; before each later transmission of the contact the station
//! puts the radio back there when the reading says it is elsewhere, and holds the transmission
//! while the radio will not go (refused, or another program on the air with it), trying again
//! every [`TUNE_BACK_EVERY_S`]. What it held is dropped when the contact ends, so nothing of a
//! contact goes on another dial.

use super::{Outgoing, State, Station};
use crate::ptt::Ptt;

/// How often a held transmission tries the radio again.
const TUNE_BACK_EVERY_S: f64 = 1.0;

/// A move of the radio during a contact, as the panel shows it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct DialMoved {
    pub(super) from_hz: u64,
    pub(super) to_hz: u64,
    /// `call`, `probe` or `session`.
    pub(super) during: &'static str,
    pub(super) remote: String,
    /// When it was seen, milliseconds since 1970: what the panel's × is kept against.
    pub(super) at_ms: u64,
}

/// What the station watches of its dial during a contact.
#[derive(Debug, Default)]
pub(super) struct DialWatch {
    /// When the contact under way began, as the watch first saw it; `None` between contacts.
    contact_since: Option<f64>,
    /// The last move seen, kept for the panel until the next contact begins.
    pub(super) moved: Option<DialMoved>,
    /// The dial the contact first keyed on: where its later transmissions go.
    dial: Option<u64>,
    /// A transmission of the contact is held off its dial: since when, and when the radio is
    /// asked again.
    held_since: Option<f64>,
    retry_at: f64,
    /// How many times this contact the radio was put back on its dial.
    pub(super) tuned_back: u32,
}

impl<P: Ptt> Station<P> {
    /// Whether a call, a probe or a session is under way: the station keeps the radio where it is
    /// for it, so a move is another's.
    pub(super) fn in_contact(&self) -> bool {
        self.engine.state() != State::Idle || self.probing()
    }

    /// Called every pass: a contact that has begun clears the last move, and one that is over
    /// lets the next be said.
    pub(super) fn advance_dial_watch(&mut self, now: f64) {
        if self.in_contact() {
            if self.dial_watch.contact_since.is_none() {
                self.begin_dial_watch(now);
            }
        } else {
            self.dial_watch.contact_since = None;
            self.dial_watch.dial = None;
            if self.dial_watch.held_since.take().is_some() {
                // what the contact left queued would go out on the dial it was moved to
                self.drop_link_pending();
                self.note(
                    "dial",
                    "the contact ended with its transmission held off its dial: dropped",
                );
            }
        }
    }

    fn begin_dial_watch(&mut self, now: f64) {
        self.dial_watch.contact_since = Some(now);
        self.dial_watch.moved = None;
        self.dial_watch.dial = None;
        self.dial_watch.held_since = None;
        self.dial_watch.tuned_back = 0;
    }

    /// Before a transmission of the contact is judged: whether it may go now. The first keys the
    /// contact's dial; a later one finds the radio there, puts it back there, or waits.
    pub(super) fn keep_contact_dial(&mut self, now: f64) -> bool {
        if !self.in_contact() || !self.ptt.can_tune() {
            return true;
        }
        if !matches!(self.pending.front(), Some(Outgoing::Link(..))) {
            return true;
        }
        if self.dial_watch.contact_since.is_none() {
            self.begin_dial_watch(now);
        }
        // a reading fresh enough to key on: the rules check's own
        let _ = self.situation(true);
        let Some(here) = self.frequency.value else {
            return true;
        };
        let Some(dial) = self.dial_watch.dial else {
            self.dial_watch.dial = Some(here);
            return true;
        };
        if here == dial {
            if let Some(since) = self.dial_watch.held_since.take() {
                self.note(
                    "dial",
                    &format!(
                        "the radio is back on {:.4} MHz: the contact goes on after {:.1} s held",
                        dial as f64 / 1e6,
                        now - since
                    ),
                );
            }
            return true;
        }
        if now < self.dial_watch.retry_at {
            return false;
        }
        self.dial_watch.retry_at = now + TUNE_BACK_EVERY_S;
        let mhz = |hz: u64| hz as f64 / 1e6;
        let remote = self.engine.remote_call.clone();
        // never under another program's transmission on the radio
        let refused = if self.keyed_elsewhere_lately(now) || self.radio_on_air(now) {
            Some("another program is transmitting on the radio".to_owned())
        } else {
            match self.ptt.inner_mut().set_frequency_hz(dial) {
                Ok(()) => None,
                Err(error) => Some(error.to_string()),
            }
        };
        match refused {
            None => {
                self.restart_receiver();
                self.read_dial(dial, now);
                self.frequency.next_ask_s = now + 2.0;
                self.refresh_ceiling(true);
                self.dial_watch.tuned_back += 1;
                self.dial_watch.held_since = None;
                self.note(
                    "dial",
                    &format!(
                        "the radio put back on {:.4} MHz from {:.4} MHz for the contact with \
                         {remote} ({} this contact)",
                        mhz(dial),
                        mhz(here),
                        self.dial_watch.tuned_back
                    ),
                );
                true
            }
            Some(why) => {
                if self.dial_watch.held_since.is_none() {
                    self.dial_watch.held_since = Some(now);
                    self.note(
                        "dial",
                        &format!(
                            "the contact with {remote} is on {:.4} MHz and the radio is on {:.4} \
                             MHz: nothing goes until it is back ({why})",
                            mhz(dial),
                            mhz(here)
                        ),
                    );
                }
                false
            }
        }
    }

    /// A reading of the dial that differs from the last one, during a contact: said once a
    /// contact, in the log and in the status.
    pub(super) fn note_dial_moved(&mut self, from_hz: u64, to_hz: u64, now: f64) {
        if !self.in_contact() {
            return;
        }
        if self.dial_watch.contact_since.is_none() {
            self.begin_dial_watch(now);
        }
        // moved before the contact keyed: its dial is the one the radio was on as it began
        self.dial_watch.dial.get_or_insert(from_hz);
        if self.dial_watch.moved.is_some() {
            return;
        }
        let during = match self.engine.state() {
            State::Connected | State::Disconnecting => "session",
            State::Connecting => "call",
            State::Idle => "probe",
        };
        // a probe's remote is the operator's probe's, when the engine is not calling
        let remote = match (&self.probe_try, self.engine.state()) {
            (Some(probe), State::Idle) => probe.remote.clone(),
            _ => self.engine.remote_call.clone(),
        };
        let mhz = |hz: u64| hz as f64 / 1e6;
        self.note(
            "dial",
            &format!(
                "the radio was moved from {:.4} MHz to {:.4} MHz during the {during} with \
                 {remote}, by another program or at the radio: the station puts it back before \
                 it transmits",
                mhz(from_hz),
                mhz(to_hz)
            ),
        );
        self.dial_watch.moved = Some(DialMoved {
            from_hz,
            to_hz,
            during,
            remote,
            at_ms: super::beacons::unix_ms(),
        });
    }

    /// The last move of the radio during a contact, for the panel: `null` when there was none
    /// since the last contact began.
    #[must_use]
    pub fn dial_moved_status(&self) -> serde_json::Value {
        self.dial_watch
            .moved
            .as_ref()
            .map_or(serde_json::Value::Null, |moved| {
                serde_json::json!({
                    "from_hz": moved.from_hz,
                    "to_hz": moved.to_hz,
                    "during": moved.during,
                    "remote": moved.remote,
                    "at_ms": moved.at_ms,
                })
            })
    }
}
