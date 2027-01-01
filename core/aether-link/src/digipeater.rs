// SPDX-License-Identifier: MIT OR Apache-2.0
//! The FM digipeater (ADR-0152): a station that relays a session between two stations that may
//! not hear each other, inside the master's schedule.
//!
//! A port of `model/aether_model/link/digipeater.py`, held to it by the replay vectors. A
//! digipeater C takes part in a session between A (the caller, the master) and B only as an
//! echo. It learns the session from A's call, which names it ([`ViaBody`]), and from then on
//! relays every transmission of either station whose opening frame it decoded, in the relay
//! slot that transmission grants it ([`GrantedEngine::relay_start`]). It sends only the frames
//! it decoded, each unchanged and in its own place, so a frame it missed leaves a silence where
//! the frame was. It never keys outside a relay slot, never relays a relay, and keys no later
//! than the slot's slack allows: past it the relay is dropped, and the exchange is a silent
//! slot, which the master handles as it handles any.
//!
//! Nothing here decides anything about the session: rate, acknowledgements and the end stay
//! A's and B's (ADR-0152 §2.3, §2.4).

use std::collections::HashMap;

use crate::frames::{
    AcceptFrame, CAP_VIA, ConnectBody, DataKind, GrantFrame, GrantKind, ViaBody, decode_data,
    is_acceptance, is_identification,
};
use crate::granted::{GrantConfig, GrantedEngine};
use crate::phy::{Container, PhyTiming, SoftFrame, TxFrame};

/// A session the digipeater has heard nothing of for this long is forgotten: past a relayed
/// session's link timeout, about 90 s on FM (ADR-0152 §2.7).
pub const SESSION_FORGET_S: f64 = 120.0;

/// A relay: the frames the digipeater decoded, each at its place in the transmission it
/// repeats.
#[derive(Debug, Clone, PartialEq)]
pub struct Relay {
    /// The frames, in order, each marked as a relay.
    pub frames: Vec<TxFrame>,
    /// Each frame's start after the first frame's place (after `lead_s`), seconds: a frame the
    /// digipeater missed leaves its place silent.
    pub offsets: Vec<f64>,
    /// The air the relay takes, its lead and its silences included: the transmission it repeats.
    pub duration_s: f64,
    /// The relay slot's start, on the air's clock.
    pub not_before: f64,
    /// The latest the relay may start: the slot's slack. Past it, it is not sent.
    pub not_after: f64,
    /// FM's level ladder ahead of the frames, when the transmission repeated was a call's
    /// connect request or an acceptance.
    pub lead_s: f64,
}

/// What the digipeater asks of its driver.
#[derive(Debug, Clone, PartialEq)]
pub enum DigiAction {
    /// Key the radio for a relay.
    Relay(Relay),
    /// Something to log: `relaying` with the two stations, when a session through this station
    /// begins.
    Event {
        /// What happened.
        name: &'static str,
        /// The stations.
        detail: String,
    },
}

#[derive(Debug, Clone)]
struct Session {
    number: u8,
    caller: String,
    called: String,
    /// Each station's turnaround, as its call or acceptance stated it: a relay waits it out.
    turnaround: Vec<(String, f64)>,
    heard_at: f64,
}

/// A transmission being heard, opened by a frame that names its session.
#[derive(Debug, Clone)]
struct Heard {
    /// The session's whole number.
    session: u8,
    sender: String,
    /// The first frame's place.
    start: f64,
    /// Where the transmission's frames end, as its opening frame states it.
    end: f64,
    last_floor: bool,
    lead_s: f64,
    /// Each decoded frame's start and what to send again.
    frames: Vec<(f64, TxFrame)>,
    /// The transmission is a `DISC_ACK`: the session is over once it is relayed.
    closing: bool,
}

/// A call's connect request heard, waiting for the frame that names the digipeater.
#[derive(Debug, Clone)]
struct Call {
    request: ConnectBody,
    t_start: f64,
    t_end: f64,
    again: TxFrame,
}

/// Relay sessions through this station (ADR-0152).
pub struct Digipeater {
    my_call: String,
    timing: PhyTiming,
    config: GrantConfig,
    /// Used only for the slot arithmetic all three stations share.
    engine: GrantedEngine,
    now: f64,
    actions: Vec<DigiAction>,
    /// Sessions through this station, in the order they were heard.
    sessions: Vec<Session>,
    calls: HashMap<u8, Call>,
    heard: Option<Heard>,
    /// A relay decided: when to hand it over, where its slot starts, what it carries.
    due: Option<(f64, f64, Heard)>,
    in_flight: usize,
    /// Transmissions relayed.
    pub relayed: usize,
    /// Relays not sent: one still on the air, or past its slot's slack.
    pub dropped: usize,
}

impl std::fmt::Debug for Digipeater {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Digipeater")
            .field("my_call", &self.my_call)
            .field("sessions", &self.sessions.len())
            .field("relayed", &self.relayed)
            .field("dropped", &self.dropped)
            .finish_non_exhaustive()
    }
}

impl Digipeater {
    /// A digipeater answering to `callsign`, on an air of `timing`, with the session's
    /// settings (its slot arithmetic must be the stations').
    #[must_use]
    pub fn new(callsign: &str, timing: PhyTiming, config: GrantConfig) -> Self {
        let my_call = callsign.trim().to_ascii_uppercase();
        let engine = GrantedEngine::new(&my_call, timing.clone(), config.clone(), 0);
        Self {
            my_call,
            timing,
            config,
            engine,
            now: 0.0,
            actions: Vec::new(),
            sessions: Vec::new(),
            calls: HashMap::new(),
            heard: None,
            due: None,
            in_flight: 0,
            relayed: 0,
            dropped: 0,
        }
    }

    /// The digipeater's callsign.
    #[must_use]
    pub fn my_call(&self) -> &str {
        &self.my_call
    }

    /// Whether a session goes through this station now.
    #[must_use]
    pub fn relaying(&self) -> bool {
        !self.sessions.is_empty()
    }

    /// What it asks of its driver since the last call.
    pub fn drain(&mut self) -> Vec<DigiAction> {
        std::mem::take(&mut self.actions)
    }

    /// When it next needs a [`tick`](Self::tick).
    #[must_use]
    pub fn next_deadline(&self) -> Option<f64> {
        let mut times = Vec::new();
        if let Some(heard) = &self.heard {
            times.push(self.decide_at(heard));
        }
        if let Some(due) = &self.due {
            times.push(due.0);
        }
        times.into_iter().reduce(f64::min)
    }

    /// Time passes.
    pub fn tick(&mut self, now: f64) {
        self.now = self.now.max(now);
        let now = self.now;
        let budget = self.config.decode_budget_s;
        if let Some(heard) = self
            .heard
            .take_if(|h| now >= h.end + budget[usize::from(h.last_floor)] - 1e-9)
        {
            self.decide(heard);
        }
        if let Some((_, start, heard)) = self.due.take_if(|d| now >= d.0 - 1e-9) {
            self.send(start, &heard);
        }
        self.forget();
    }

    /// A frame is announced: nothing to do.
    pub fn on_preamble(&mut self, _t_start: f64, now: f64, _frame_s: Option<f64>) {
        self.now = self.now.max(now);
    }

    /// A relay went on the air.
    pub fn on_tx_done(&mut self, now: f64, _frames_end: Option<f64>) {
        self.now = self.now.max(now);
        self.in_flight = self.in_flight.saturating_sub(1);
    }

    /// A relay was cut short.
    pub fn on_tx_cut_unread(&mut self, now: f64) {
        self.on_tx_done(now, None);
    }

    /// A relay was not sent (the keying gate, past its slack).
    pub fn on_tx_dropped(&mut self, now: f64) {
        self.now = self.now.max(now);
        self.in_flight = self.in_flight.saturating_sub(1);
        self.dropped += 1;
    }

    /// A frame was heard.
    pub fn on_frame(&mut self, frame: &dyn SoftFrame, now: f64) {
        self.now = self.now.max(now);
        self.tick(now);
        if frame.relay() {
            return; // never a relay of a relay
        }
        let (payload, _) = frame.decode(None);
        let Some(payload) = payload else {
            return; // only what was decoded is sent again
        };
        let t_start = frame.t_start();
        if let Some(heard) = &mut self.heard
            && heard.start - 1e-6 <= t_start
            && t_start < heard.end - 1e-6
        {
            if frame.container() == Container::Data {
                heard.frames.push((t_start, again(frame, payload)));
            }
            return;
        }
        if let Some(heard) = self.heard.take_if(|h| t_start >= h.end - 1e-6) {
            self.decide(heard);
        }
        if frame.container() == Container::Control {
            self.control(frame, payload);
        } else {
            self.opening_data(frame, payload);
        }
    }

    // ── what opens a transmission ─────────────────────────────────────

    fn control(&mut self, frame: &dyn SoftFrame, payload: Vec<u8>) {
        if is_identification(&payload) {
            return; // each station identifies itself; the relay is the digipeater's own
        }
        if is_acceptance(&payload) {
            let Ok(acc) = AcceptFrame::decode(&payload) else {
                return;
            };
            let Some(index) = self.sessions.iter().position(|s| s.number == acc.session) else {
                return;
            };
            let called = self.sessions[index].called.clone();
            set_turnaround(
                &mut self.sessions[index].turnaround,
                &called,
                acc.turnaround_s,
            );
            self.open(index, called, frame, payload, frame.t_end(), true);
            return;
        }
        let Ok(ctl) = GrantFrame::decode(&payload) else {
            return;
        };
        let Some(index) = self.by_low_bits(ctl.session) else {
            return;
        };
        // a header is the caller's, every other control frame may be either station's: the
        // sender's turnaround only sizes the relay's gap, so the longer of the two is taken
        // when it cannot be told
        let sender = if ctl.kind == GrantKind::Header {
            self.sessions[index].caller.clone()
        } else {
            String::new()
        };
        let end = frame.t_end() + f64::from(ctl.count) * self.timing.data_frame_s_for(0);
        self.open(index, sender, frame, payload, end, false);
        if let Some(heard) = &mut self.heard {
            heard.closing = ctl.kind == GrantKind::DiscAck;
        }
    }

    fn opening_data(&mut self, frame: &dyn SoftFrame, payload: Vec<u8>) {
        let Ok((header, body)) = decode_data(&payload) else {
            return;
        };
        if header.kind != DataKind::ConnectReq {
            return; // a data frame without its opening frame: the relay slot is unknown
        }
        if let Ok(request) = ConnectBody::decode(&body) {
            if request.caps & CAP_VIA != 0 {
                self.calls.insert(
                    header.session,
                    Call {
                        request,
                        t_start: frame.t_start(),
                        t_end: frame.t_end(),
                        again: again(frame, payload),
                    },
                );
            }
            return;
        }
        let Ok(via) = ViaBody::decode(&body) else {
            return;
        };
        if via.via != self.my_call {
            return;
        }
        let Some(call) = self.calls.remove(&header.session) else {
            return;
        };
        if (call.t_end - frame.t_start()).abs() > 0.05 {
            return; // the connect request of this try was not read: nothing to relay it with
        }
        let request = call.request;
        let session = Session {
            number: header.session,
            caller: request.src.clone(),
            called: request.dst.clone(),
            turnaround: vec![(request.src.clone(), request.turnaround_s)],
            heard_at: 0.0,
        };
        let index = if let Some(i) = self
            .sessions
            .iter()
            .position(|s| s.number == header.session)
        {
            self.sessions[i] = session; // a dict keeps the key's place
            i
        } else {
            self.sessions.push(session);
            self.sessions.len() - 1
        };
        let first_floor = call.again.floor;
        self.open_with(
            index,
            request.src.clone(),
            call.t_start,
            call.again,
            frame.t_end(),
            first_floor,
            true,
        );
        if let Some(heard) = &mut self.heard {
            heard.frames.push((frame.t_start(), again(frame, payload)));
        }
        self.actions.push(DigiAction::Event {
            name: "relaying",
            detail: format!("{} to {}", request.src, request.dst),
        });
    }

    fn open(
        &mut self,
        index: usize,
        sender: String,
        frame: &dyn SoftFrame,
        payload: Vec<u8>,
        end: f64,
        lead: bool,
    ) {
        let floor = frame.floor();
        let t_start = frame.t_start();
        self.open_with(
            index,
            sender,
            t_start,
            again(frame, payload),
            end,
            floor,
            lead,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn open_with(
        &mut self,
        index: usize,
        sender: String,
        start: f64,
        first: TxFrame,
        end: f64,
        last_floor: bool,
        lead: bool,
    ) {
        self.sessions[index].heard_at = self.now;
        self.heard = Some(Heard {
            session: self.sessions[index].number,
            sender,
            start,
            end,
            last_floor,
            lead_s: if lead { self.timing.call_lead_s } else { 0.0 },
            frames: vec![(start, first)],
            closing: false,
        });
    }

    fn by_low_bits(&self, low: u8) -> Option<usize> {
        self.sessions.iter().position(|s| s.number & 0x7F == low)
    }

    // ── the relay ─────────────────────────────────────────────────────

    /// Once every frame of the transmission has had its decode budget.
    fn decide_at(&self, heard: &Heard) -> f64 {
        heard.end + self.config.decode_budget_s[usize::from(heard.last_floor)]
    }

    fn turnaround(&self, heard: &Heard) -> f64 {
        let Some(session) = self.sessions.iter().find(|s| s.number == heard.session) else {
            return 0.0;
        };
        let known = &session.turnaround;
        if let Some((_, t)) = known.iter().find(|(c, _)| *c == heard.sender) {
            return *t;
        }
        known.iter().map(|(_, t)| *t).fold(0.0, f64::max)
    }

    fn decide(&mut self, heard: Heard) {
        let start = self
            .engine
            .relay_start(heard.end, heard.last_floor, self.turnaround(&heard));
        let hand_over = self.now.max(start - self.timing.tx_latency_s);
        if hand_over <= self.now + 1e-9 {
            self.due = None;
            self.send(start, &heard);
        } else {
            self.due = Some((hand_over, start, heard));
        }
    }

    fn send(&mut self, start: f64, heard: &Heard) {
        if self.in_flight > 0 {
            self.dropped += 1;
            return; // still on the air with an earlier relay: never two at once
        }
        let first = heard.start;
        self.actions.push(DigiAction::Relay(Relay {
            frames: heard.frames.iter().map(|(_, f)| f.clone()).collect(),
            offsets: heard.frames.iter().map(|(t, _)| t - first).collect(),
            duration_s: heard.lead_s + (heard.end - first),
            not_before: start,
            not_after: start + self.config.slack_s,
            lead_s: heard.lead_s,
        }));
        self.in_flight += 1;
        self.relayed += 1;
        if heard.closing {
            self.sessions.retain(|s| s.number != heard.session);
        }
    }

    fn forget(&mut self) {
        let now = self.now;
        self.sessions
            .retain(|s| now - s.heard_at <= SESSION_FORGET_S);
    }
}

fn set_turnaround(known: &mut Vec<(String, f64)>, call: &str, seconds: f64) {
    match known.iter_mut().find(|(c, _)| c == call) {
        Some(entry) => entry.1 = seconds,
        None => known.push((call.to_owned(), seconds)),
    }
}

fn again(frame: &dyn SoftFrame, payload: Vec<u8>) -> TxFrame {
    TxFrame {
        container: frame.container(),
        payload,
        mode: frame.mode(),
        rv: frame.rv(),
        floor: frame.floor(),
        follows: frame.follows().unwrap_or(0),
        level_qdb: 0,
        relay: true,
        grid: false,
        r1: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::granted::Action;
    use crate::phy::HarqBuffer;

    const FRAME_S: f64 = 0.668;

    /// An air like FM's: one family, every frame as long.
    fn one_family() -> PhyTiming {
        PhyTiming {
            data_frame_s: FRAME_S,
            control_frame_s: FRAME_S,
            turnaround_s: 0.25,
            detect_latency_s: 0.15,
            tx_latency_s: 0.0,
            preamble_detect_s: Some(0.2),
            data_capacity: vec![27, 40, 60, 90],
            mode_threshold_db: vec![-1.0, 2.0, 5.0, 8.0],
            floor_data_frame_s: None,
            floor_control_frame_s: None,
            floor_modes: 0,
            control_threshold_db: Some([-1.0, -1.0]),
            floor_preamble_detect_s: None,
            call_lead_s: 0.0,
            echo_limit: Vec::new(),
            common_modes: None,
            grid_capacity: Vec::new(),
            reply_control_s: None,
        }
    }

    struct Heard {
        frame: TxFrame,
        t_start: f64,
        relay: bool,
    }

    impl SoftFrame for Heard {
        fn container(&self) -> Container {
            self.frame.container
        }
        fn mode(&self) -> usize {
            self.frame.mode
        }
        fn floor(&self) -> bool {
            false
        }
        fn rv(&self) -> u8 {
            0
        }
        fn snr_db(&self) -> f64 {
            15.0
        }
        fn relay(&self) -> bool {
            self.relay
        }
        fn t_start(&self) -> f64 {
            self.t_start
        }
        fn t_end(&self) -> f64 {
            self.t_start + FRAME_S
        }
        fn decode(&self, _buffer: Option<&HarqBuffer>) -> (Option<Vec<u8>>, HarqBuffer) {
            (Some(self.frame.payload.clone()), vec![1.0])
        }
    }

    /// A call through `WD5EMA-5`: its connect request and the frame that names the digipeater.
    fn call() -> Vec<TxFrame> {
        let mut caller = GrantedEngine::new("W4ODA", one_family(), GrantConfig::default(), 3);
        caller
            .connect_via("KK4XYZ", None, None, None, None, Some("WD5EMA-5"))
            .expect("a call through a digipeater");
        caller
            .drain()
            .into_iter()
            .find_map(|a| match a {
                Action::Transmit { frames, .. } => Some(frames),
                _ => None,
            })
            .expect("the call's first try")
    }

    /// Hand `frames` to a digipeater, the second `gap` after the first ends, and run it on.
    fn hear(frames: &[TxFrame], gap: f64, relay: bool) -> Vec<DigiAction> {
        let mut digi = Digipeater::new("WD5EMA-5", one_family(), GrantConfig::default());
        let mut t = 10.0;
        for frame in frames {
            let heard = Heard {
                frame: frame.clone(),
                t_start: t,
                relay,
            };
            digi.on_frame(&heard, t + FRAME_S + 0.1);
            t += FRAME_S + gap;
        }
        digi.tick(t + 10.0);
        digi.drain()
    }

    #[test]
    fn a_call_through_this_station_is_relayed_whole_in_its_slot() {
        let frames = call();
        assert_eq!(
            frames.len(),
            2,
            "the connect request and the frame naming the digipeater"
        );
        let actions = hear(&frames, 0.0, false);
        assert!(matches!(
            &actions[0],
            DigiAction::Event {
                name: "relaying",
                ..
            }
        ));
        let DigiAction::Relay(relay) = &actions[1] else {
            panic!("no relay: {actions:?}");
        };
        assert_eq!(relay.frames.len(), 2);
        assert!(relay.frames.iter().all(|f| f.relay));
        assert_eq!(relay.offsets.len(), 2);
        assert!(relay.offsets[0] == 0.0 && (relay.offsets[1] - FRAME_S).abs() < 1e-9);
        assert!(relay.not_before > 10.0 + 2.0 * FRAME_S);
    }

    #[test]
    fn a_relay_is_never_relayed_again() {
        let actions = hear(&call(), 0.0, true);
        assert!(actions.is_empty(), "{actions:?}");
    }

    #[test]
    fn a_frame_naming_the_digipeater_from_another_try_opens_nothing() {
        // the connect request it would go with was not this try's: nothing to relay it with
        let actions = hear(&call(), 1.0, false);
        assert!(actions.is_empty(), "{actions:?}");
    }
}
