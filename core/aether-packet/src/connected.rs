//! AX.25 2.2's connected mode, modulo 8 (TAPR, AX.25 2.2 §4.3, §6): one link between two
//! stations, sans IO.
//!
//! A [`Link`] is told the frames heard ([`Link::on_frame`]) and the time ([`Link::tick`]), and
//! hands back the frames to send ([`Link::take_frames`]), the bytes received
//! ([`Link::take_received`]) and what happened ([`Link::take_events`]). The frames are whole
//! AX.25 frames without their FCS, as a KISS TNC or the HDLC layer takes them. Times are seconds
//! on any clock that only moves forward.
//!
//! It speaks AX.25 2.0's subset of 2.2, which every packet BBS, node and Winlink RMS Packet
//! gateway answers: SABM (never SABME, so modulo 8 and a window of at most 7), I frames, RR, RNR
//! and REJ (no SREJ), DISC, DM, UA, and FRMR read as a reset. It answers a SABME with DM, which
//! tells a 2.2 station to fall back to SABM.
//!
//! Its timers follow the specification's: T1 waits for an acknowledgement and is sized at each
//! transmission by the frames just handed over and their time on the air; T2 holds an
//! acknowledgement until the other station's transmission has ended (a KISS TNC hands over a
//! burst frame by frame, and an answer after the first frame would key over the rest); T3 polls
//! an idle link. N2 tries of anything end the link.

use std::collections::VecDeque;

use crate::ax25::{Address, Ax25Error, NO_LAYER3, decode};

const SABM: u8 = 0x2F;
const SABME: u8 = 0x6F;
const DISC: u8 = 0x43;
const DM: u8 = 0x0F;
const UA: u8 = 0x63;
const FRMR: u8 = 0x87;
const PF: u8 = 0x10;

const RR: u8 = 0x01;
const RNR: u8 = 0x05;
const REJ: u8 = 0x09;

/// A link's settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Config {
    /// I frames sent and not yet acknowledged, at most (k, 1 to 7).
    pub window: usize,
    /// Bytes in an I frame's information field, at most (N1).
    pub paclen: usize,
    /// Tries of a frame that needs an answer before the link ends (N2).
    pub retries: u32,
    /// T1 beyond the frames' own time on the air, in seconds.
    pub t1_s: f64,
    /// How long an acknowledgement waits for the other station's transmission to end (T2).
    pub t2_s: f64,
    /// An idle link is polled after this long (T3).
    pub t3_s: f64,
    /// The channel's bit rate, for the frames' time on the air.
    pub bit_rate: f64,
    /// The PID of the I frames sent.
    pub pid: u8,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            window: 4,
            paclen: 128,
            retries: 10,
            t1_s: 4.0,
            t2_s: 1.5,
            t3_s: 180.0,
            bit_rate: 1200.0,
            pid: NO_LAYER3,
        }
    }
}

/// Where the link is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// No link.
    Disconnected,
    /// SABM sent, waiting for UA.
    Connecting,
    /// Up.
    Connected,
    /// DISC sent, waiting for UA.
    Disconnecting,
}

/// How a link ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// This station asked for it.
    Asked,
    /// The other station ended it (DISC or DM).
    ByPeer,
    /// The station called answered DM: it takes no connection.
    Refused,
    /// The other station stopped answering after N2 tries.
    NoAnswer,
    /// A frame that cannot be (FRMR, or an acknowledgement of a frame never sent).
    Error(String),
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The link came up: the call answered, or a call was taken.
    Connected,
    /// The link ended.
    Disconnected(End),
}

/// One connected-mode link.
#[derive(Debug, Clone)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "the specification's own flags: listening, timer recovery, peer busy, reject sent, leaving"
)]
pub struct Link {
    config: Config,
    me: Address,
    peer: Option<Address>,
    path: Vec<Address>,
    state: State,
    listening: bool,
    /// V(A): the oldest frame not acknowledged.
    va: u8,
    /// V(R): the next frame expected.
    vr: u8,
    /// Frames sent from V(A) on, oldest first.
    unacked: VecDeque<Vec<u8>>,
    /// V(S) as an offset from V(A): frames before it have been sent since the last rewind.
    next: usize,
    queue: VecDeque<u8>,
    received: Vec<u8>,
    frames: Vec<Vec<u8>>,
    events: Vec<Event>,
    t1: Option<f64>,
    t2: Option<f64>,
    t3: Option<f64>,
    tries: u32,
    recovery: bool,
    peer_busy: bool,
    rejected: bool,
    leave: bool,
}

impl Link {
    /// A link for `me`.
    ///
    /// # Errors
    /// If `me` is not an AX.25 callsign.
    pub fn new(me: &str, config: Config) -> Result<Self, Ax25Error> {
        let config = Config {
            window: config.window.clamp(1, 7),
            paclen: config.paclen.clamp(1, 256),
            retries: config.retries.max(1),
            ..config
        };
        Ok(Self {
            config,
            me: Address::parse(me)?,
            peer: None,
            path: Vec::new(),
            state: State::Disconnected,
            listening: false,
            va: 0,
            vr: 0,
            unacked: VecDeque::new(),
            next: 0,
            queue: VecDeque::new(),
            received: Vec::new(),
            frames: Vec::new(),
            events: Vec::new(),
            t1: None,
            t2: None,
            t3: None,
            tries: 0,
            recovery: false,
            peer_busy: false,
            rejected: false,
            leave: false,
        })
    }

    /// Where the link is.
    #[must_use]
    pub fn state(&self) -> State {
        self.state
    }

    /// The other station, once there is one.
    #[must_use]
    pub fn peer(&self) -> Option<String> {
        self.peer.as_ref().map(ToString::to_string)
    }

    /// Whether a SABM to this station while disconnected is answered with UA.
    pub fn listen(&mut self, on: bool) {
        self.listening = on;
    }

    /// Call `peer` through the digipeaters `via`, in order.
    ///
    /// # Errors
    /// If an address is not one, or the link is not disconnected.
    pub fn connect(&mut self, now: f64, peer: &str, via: &[&str]) -> Result<(), Ax25Error> {
        if self.state != State::Disconnected {
            return Err(Ax25Error::Callsign(format!("{peer}: a link is already up")));
        }
        let peer = Address::parse(peer)?;
        let path = via
            .iter()
            .map(|v| Address::parse(v).map(|a| Address { flag: false, ..a }))
            .collect::<Result<Vec<_>, _>>()?;
        if path.len() > 8 {
            return Err(Ax25Error::TooManyHops);
        }
        self.reset();
        self.queue.clear();
        self.leave = false;
        self.peer = Some(Address {
            flag: false,
            ..peer
        });
        self.path = path;
        self.state = State::Connecting;
        self.tries = 1;
        self.unnumbered(SABM | PF, true);
        self.start_t1(now);
        Ok(())
    }

    /// Queue bytes to send. They go once the link is up.
    pub fn send(&mut self, data: &[u8]) {
        self.queue.extend(data);
    }

    /// End the link once everything queued is acknowledged.
    pub fn disconnect(&mut self, now: f64) {
        match self.state {
            State::Connected => {
                self.leave = true;
                self.pump(now);
            }
            State::Connecting => self.end(End::Asked),
            State::Disconnected | State::Disconnecting => {}
        }
    }

    /// End the link now: one DISC, nothing waited for.
    pub fn abort(&mut self) {
        if matches!(self.state, State::Connected | State::Connecting) {
            self.unnumbered(DISC | PF, true);
        }
        if self.state != State::Disconnected {
            self.end(End::Asked);
        }
    }

    /// Bytes queued or sent and not yet acknowledged.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.queue.len() + self.unacked.iter().map(Vec::len).sum::<usize>()
    }

    /// The bytes received in order since the last call.
    pub fn take_received(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.received)
    }

    /// The frames to send, in order, since the last call.
    ///
    /// Each I and supervisory frame carries this moment's N(R) (AX.25 2.2 §4.2.4: V(R) as the
    /// frame goes), not the one it was made with; and an RR with no P/F bit that a later frame
    /// of the same batch makes redundant is left out. A modem that holds frames until the
    /// channel is clear takes them late, and an acknowledgement made while the other station
    /// was still sending acknowledged only the first frames of its burst.
    pub fn take_frames(&mut self) -> Vec<Vec<u8>> {
        let mut frames = std::mem::take(&mut self.frames);
        let vr = self.vr;
        let control_at = |f: &Vec<u8>| {
            // the address field ends at the byte whose low bit is set
            f.iter().position(|b| b & 1 == 1).map(|end| end + 1)
        };
        for f in &mut frames {
            if let Some(at) = control_at(f)
                && let Some(c) = f.get_mut(at)
                && (*c & 1 == 0 || *c & 3 == 1)
            {
                *c = vr << 5 | (*c & 0x1F);
            }
        }
        let numbered = |f: &Vec<u8>| {
            control_at(f)
                .and_then(|at| f.get(at))
                .is_some_and(|c| c & 1 == 0 || c & 3 == 1)
        };
        let plain_rr = |f: &Vec<u8>| {
            control_at(f)
                .and_then(|at| f.get(at))
                .is_some_and(|c| c & 0x1F == RR)
        };
        let mut keep = vec![true; frames.len()];
        for i in 0..frames.len() {
            if plain_rr(&frames[i]) && frames[i + 1..].iter().any(numbered) {
                keep[i] = false;
            }
        }
        let mut keep = keep.into_iter();
        frames.retain(|_| keep.next().unwrap_or(true));
        frames
    }

    /// What happened since the last call.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Everything handed over has left the transmitter: T1, when it runs, counts from now.
    ///
    /// AX.25 2.2 §6.7.1.1 starts T1 when a frame is sent. A modem that waits for a clear
    /// channel, or gathers a window into one keying, sends it later than it took it; a T1 that
    /// ran from the handover ran out while the frame still waited, and its repeat went out
    /// behind the frame it repeated (a second SABM after the UA resets the link).
    pub fn on_sent(&mut self, now: f64) {
        if self.t1.is_some() {
            self.start_t1(now);
        }
    }

    /// When [`Link::tick`] next has something to do.
    #[must_use]
    pub fn deadline(&self) -> Option<f64> {
        [self.t1, self.t2, self.t3]
            .into_iter()
            .flatten()
            .min_by(f64::total_cmp)
    }

    /// Run the timers due at `now`.
    pub fn tick(&mut self, now: f64) {
        if self.t2.is_some_and(|t| now >= t) {
            self.t2 = None;
            self.supervisory(RR, false, false);
        }
        if self.t1.is_some_and(|t| now >= t) {
            self.t1 = None;
            self.t1_expired(now);
        }
        if self.t3.is_some_and(|t| now >= t) {
            self.t3 = None;
            if self.state == State::Connected && !self.recovery {
                self.recovery = true;
                self.tries = 1;
                self.enquire(now);
            }
        }
        self.pump(now);
    }

    /// The channel carried a frame that ended at `now`, for this link or not. T1 stands still
    /// while the channel is busy (Dire Wolf pauses it on DCD): no acknowledgement can come
    /// before the frame ends. Without this T1 ran out halfway through the other station's
    /// window of four frames (7 s at 1200 Bd) and polls piled up behind it.
    pub fn channel_busy(&mut self, now: f64) {
        if let Some(t1) = self.t1 {
            self.t1 = Some(t1.max(now + self.config.t1_s));
        }
    }

    /// A frame heard on the channel (without its FCS). Frames for other stations are ignored.
    pub fn on_frame(&mut self, now: f64, bytes: &[u8]) {
        let Ok(frame) = decode(bytes) else { return };
        self.channel_busy(now);
        if !same(&frame.dest, &self.me) || frame.via.iter().any(|v| !v.flag) {
            return;
        }
        // AX.25 2.0's command bits: a command has C set in the destination and not the source.
        let command = frame.dest.flag && !frame.source.flag;
        let control = frame.control;
        let from_peer = self.peer.as_ref().is_some_and(|p| same(p, &frame.source));
        if self.state == State::Disconnected {
            self.heard_while_disconnected(now, &frame.source, &frame.via, control, command);
            self.pump(now);
            return;
        }
        if !from_peer {
            if control & !PF == SABM || control & !PF == SABME {
                // Somebody else calls while this link is busy.
                let reply = Link {
                    peer: Some(Address {
                        flag: false,
                        ..frame.source.clone()
                    }),
                    path: reversed(&frame.via),
                    frames: Vec::new(),
                    ..self.clone()
                }
                .refusal(control & PF);
                self.frames.push(reply);
            }
            return;
        }
        if self.t2.is_some() {
            // the other station is still sending: the acknowledgement waits for its end
            self.t2 = Some(now + self.t2_s());
        }
        if control & 1 == 0 {
            self.heard_i(now, control, command, &frame.info);
        } else if control & 3 == 1 {
            self.heard_s(now, control, command);
        } else {
            self.heard_u(now, control & !PF, control & PF);
        }
        self.pump(now);
    }

    fn heard_while_disconnected(
        &mut self,
        now: f64,
        source: &Address,
        via: &[Address],
        control: u8,
        command: bool,
    ) {
        let poll = control & PF;
        self.peer = Some(Address {
            flag: false,
            ..source.clone()
        });
        self.path = reversed(via);
        match control & !PF {
            SABM if self.listening => {
                self.reset();
                self.queue.clear();
                self.leave = false;
                self.unnumbered(UA | poll, false);
                self.state = State::Connected;
                self.start_t3(now);
                self.events.push(Event::Connected);
            }
            SABM | SABME | DISC => self.unnumbered(DM | poll, false),
            _ if command && poll != 0 => self.unnumbered(DM | PF, false),
            _ => {}
        }
        if self.state == State::Disconnected {
            self.peer = None;
        }
    }

    fn heard_u(&mut self, now: f64, kind: u8, poll: u8) {
        match (self.state, kind) {
            (State::Connecting, UA) => {
                self.reset();
                self.state = State::Connected;
                self.t1 = None;
                self.start_t3(now);
                self.events.push(Event::Connected);
            }
            (State::Connecting, DM) => self.end(End::Refused),
            (State::Connecting | State::Connected, SABM) => {
                // A crossed call, or the other station reset the link: what was unacknowledged
                // goes again from the start.
                self.unnumbered(UA | poll, false);
                let first_time = self.state == State::Connecting;
                let unsent: Vec<u8> = self.unacked.drain(..).flatten().collect();
                for b in unsent.into_iter().rev() {
                    self.queue.push_front(b);
                }
                self.reset();
                self.state = State::Connected;
                self.t1 = None;
                self.start_t3(now);
                if first_time {
                    self.events.push(Event::Connected);
                }
            }
            (_, SABME) => self.unnumbered(DM | poll, false),
            (State::Connected, DISC) => {
                self.unnumbered(UA | poll, false);
                self.end(End::ByPeer);
            }
            (State::Connected, DM) => self.end(End::ByPeer),
            (State::Connected, FRMR) => self.end(End::Error("the other station sent FRMR".into())),
            (State::Disconnecting, UA | DM) => self.end(End::Asked),
            (State::Disconnecting | State::Connecting, DISC) => {
                self.unnumbered(DM | poll, false);
                if self.state == State::Disconnecting {
                    self.end(End::Asked);
                }
            }
            _ => {}
        }
    }

    fn heard_s(&mut self, now: f64, control: u8, command: bool) {
        if self.state != State::Connected {
            if command && control & PF != 0 {
                self.unnumbered(DM | PF, false);
            }
            return;
        }
        let nr = control >> 5;
        let pf = control & PF != 0;
        let kind = control & 0x0F;
        if !self.acknowledge(now, nr) {
            return;
        }
        self.peer_busy = kind == RNR;
        if self.recovery && !command && pf {
            // The answer to our poll: carry on from what it acknowledged.
            self.recovery = false;
            self.tries = 0;
            self.next = 0;
            self.t1 = None;
            if self.unacked.is_empty() {
                self.start_t3(now);
            }
        } else if kind == REJ {
            self.next = 0;
        }
        if command && pf {
            self.supervisory(RR, false, true);
        }
    }

    fn heard_i(&mut self, now: f64, control: u8, command: bool, info: &[u8]) {
        if self.state != State::Connected {
            if control & PF != 0 {
                self.unnumbered(DM | PF, false);
            }
            return;
        }
        if !command {
            return;
        }
        let ns = (control >> 1) & 7;
        let nr = control >> 5;
        let poll = control & PF != 0;
        if !self.acknowledge(now, nr) {
            return;
        }
        if ns == self.vr {
            self.received.extend_from_slice(info);
            self.vr = (self.vr + 1) % 8;
            self.rejected = false;
            if poll {
                self.supervisory(RR, false, true);
            } else {
                self.t2 = Some(now + self.t2_s());
            }
        } else if !self.rejected {
            self.rejected = true;
            self.supervisory(REJ, false, poll);
        } else if poll {
            self.supervisory(RR, false, true);
        }
        self.start_t3(now);
    }

    /// N(R) received: drop what it acknowledges. False, and the link ended, when it
    /// acknowledges a frame never sent.
    fn acknowledge(&mut self, now: f64, nr: u8) -> bool {
        let count = usize::from((nr + 8 - self.va) % 8);
        if count > self.unacked.len() {
            self.unnumbered(DM | PF, false);
            self.end(End::Error(format!(
                "the other station acknowledged frame {nr}, never sent"
            )));
            return false;
        }
        self.unacked.drain(..count);
        self.va = nr;
        self.next = self.next.saturating_sub(count);
        if self.unacked.is_empty() {
            if !self.recovery {
                self.t1 = None;
            }
            self.tries = if self.recovery { self.tries } else { 0 };
            self.start_t3(now);
        } else if count > 0 && !self.recovery {
            self.start_t1(now);
        }
        true
    }

    fn t1_expired(&mut self, now: f64) {
        match self.state {
            State::Connecting | State::Disconnecting => {
                if self.tries >= self.config.retries {
                    self.end(End::NoAnswer);
                } else {
                    self.tries += 1;
                    let kind = if self.state == State::Connecting {
                        SABM
                    } else {
                        DISC
                    };
                    self.unnumbered(kind | PF, true);
                    self.start_t1(now);
                }
            }
            State::Connected => {
                if !self.recovery {
                    self.recovery = true;
                    self.tries = 1;
                    self.enquire(now);
                } else if self.tries >= self.config.retries {
                    self.unnumbered(DM | PF, false);
                    self.end(End::NoAnswer);
                } else {
                    self.tries += 1;
                    self.enquire(now);
                }
            }
            State::Disconnected => {}
        }
    }

    /// Poll the other station for its V(R).
    fn enquire(&mut self, now: f64) {
        self.t2 = None;
        self.supervisory(RR, true, true);
        self.start_t1(now);
    }

    /// Send what can go now.
    fn pump(&mut self, now: f64) {
        if self.state != State::Connected || self.recovery {
            return;
        }
        let mut sent = false;
        if !self.peer_busy {
            while self.next < self.unacked.len() {
                let ns = (self.va + u8::try_from(self.next).unwrap_or(0)) % 8;
                let info = self.unacked[self.next].clone();
                self.information(ns, &info);
                self.next += 1;
                sent = true;
            }
            while self.unacked.len() < self.config.window && !self.queue.is_empty() {
                let take = self.queue.len().min(self.config.paclen);
                let info: Vec<u8> = self.queue.drain(..take).collect();
                let ns = (self.va + u8::try_from(self.unacked.len()).unwrap_or(0)) % 8;
                self.information(ns, &info);
                self.unacked.push_back(info);
                self.next = self.unacked.len();
                sent = true;
            }
        }
        if sent {
            self.t2 = None;
            self.t3 = None;
            if self.t1.is_none() {
                self.start_t1(now);
            }
        }
        if self.leave && self.queue.is_empty() && self.unacked.is_empty() {
            self.leave = false;
            self.state = State::Disconnecting;
            self.tries = 1;
            self.t2 = None;
            self.t3 = None;
            self.unnumbered(DISC | PF, true);
            self.start_t1(now);
        }
    }

    fn reset(&mut self) {
        self.va = 0;
        self.vr = 0;
        self.unacked.clear();
        self.next = 0;
        self.t1 = None;
        self.t2 = None;
        self.t3 = None;
        self.tries = 0;
        self.recovery = false;
        self.peer_busy = false;
        self.rejected = false;
    }

    fn end(&mut self, why: End) {
        self.reset();
        self.state = State::Disconnected;
        self.leave = false;
        self.events.push(Event::Disconnected(why));
    }

    /// T1 from now: its base and the time on the air of every frame handed over and not yet
    /// heard of, since a TNC sends them after it takes them.
    fn start_t1(&mut self, now: f64) {
        let bytes: usize = self.frames.iter().map(|f| f.len() + 4).sum();
        #[allow(clippy::cast_precision_loss)]
        let air = bytes as f64 * 8.0 / self.config.bit_rate * 1.2;
        let hops = 1.0 + self.path.len() as f64;
        self.t1 = Some(now + self.config.t1_s * hops + air * hops);
    }

    /// T2: its base and one full I frame's time on the air, so that it outlasts the gap
    /// between two frames of the other station's burst (FX.25 and the bit stuffing add half).
    fn t2_s(&self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let frame = (self.config.paclen + 20) as f64 * 8.0 / self.config.bit_rate * 1.5;
        self.config.t2_s + frame
    }

    fn start_t3(&mut self, now: f64) {
        if self.state == State::Connected {
            self.t3 = Some(now + self.config.t3_s);
        }
    }

    fn header(&self, command: bool) -> Vec<u8> {
        let Some(peer) = &self.peer else {
            return Vec::new();
        };
        let mut addrs = vec![
            Address {
                flag: command,
                ..peer.clone()
            },
            Address {
                flag: !command,
                ..self.me.clone()
            },
        ];
        addrs.extend(self.path.iter().cloned());
        let last = addrs.len() - 1;
        addrs
            .iter()
            .enumerate()
            .flat_map(|(i, a)| a.encode(i == last))
            .collect()
    }

    fn unnumbered(&mut self, control: u8, command: bool) {
        let mut f = self.header(command);
        f.push(control);
        self.frames.push(f);
    }

    fn refusal(&self, poll: u8) -> Vec<u8> {
        let mut f = self.header(false);
        f.push(DM | poll);
        f
    }

    fn supervisory(&mut self, kind: u8, command: bool, pf: bool) {
        self.t2 = None;
        let mut f = self.header(command);
        f.push(self.vr << 5 | if pf { PF } else { 0 } | kind);
        self.frames.push(f);
    }

    fn information(&mut self, ns: u8, info: &[u8]) {
        let mut f = self.header(true);
        f.push(self.vr << 5 | ns << 1);
        f.push(self.config.pid);
        f.extend_from_slice(info);
        self.frames.push(f);
    }
}

fn same(a: &Address, b: &Address) -> bool {
    a.call == b.call && a.ssid == b.ssid
}

fn reversed(via: &[Address]) -> Vec<Address> {
    via.iter()
        .rev()
        .map(|a| Address {
            flag: false,
            ..a.clone()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_a_sabm_with_the_poll_bit_and_command_bits() {
        let mut a = Link::new("KK4ODA", Config::default()).unwrap();
        a.connect(0.0, "WD5EMA-10", &[]).unwrap();
        let f = a.take_frames();
        assert_eq!(f.len(), 1);
        let d = decode(&f[0]).unwrap();
        assert_eq!(d.dest.to_string(), "WD5EMA-10");
        assert_eq!(d.source.to_string(), "KK4ODA");
        assert!(d.dest.flag && !d.source.flag, "a command");
        assert_eq!(d.control, SABM | PF);
    }

    #[test]
    fn an_i_frame_numbers_its_sequence_and_acknowledges() {
        let mut a = Link::new("A1AAA", Config::default()).unwrap();
        a.connect(0.0, "B1BBB", &[]).unwrap();
        a.take_frames();
        let ua = Link {
            peer: Some(Address::parse("A1AAA").unwrap()),
            ..Link::new("B1BBB", Config::default()).unwrap()
        };
        let mut ua_frame = ua.header(false);
        ua_frame.push(UA | PF);
        a.on_frame(1.0, &ua_frame);
        assert_eq!(a.take_events(), vec![Event::Connected]);
        a.send(b"hello");
        a.tick(1.0);
        let f = a.take_frames();
        let d = decode(&f[0]).unwrap();
        assert_eq!(d.control, 0x00, "N(R) 0, N(S) 0");
        assert_eq!(d.pid, Some(NO_LAYER3));
        assert_eq!(d.info, b"hello");
    }

    fn connected_pair() -> (Link, Link) {
        let mut a = Link::new("A1AAA", Config::default()).unwrap();
        let mut b = Link::new("B1BBB", Config::default()).unwrap();
        b.listen(true);
        a.connect(0.0, "B1BBB", &[]).unwrap();
        for f in a.take_frames() {
            b.on_frame(0.5, &f);
        }
        for f in b.take_frames() {
            a.on_frame(1.0, &f);
        }
        a.take_events();
        b.take_events();
        (a, b)
    }

    #[test]
    fn t1_stands_still_while_frames_are_heard() {
        let (mut a, mut b) = connected_pair();
        a.send(&[7; 100]);
        a.tick(1.0);
        assert_eq!(a.take_frames().len(), 1);
        let first = a.deadline().unwrap();
        // the other station sends for longer than T1: a's T1 keeps moving past each frame
        b.send(&[9; 500]);
        b.tick(1.0);
        for (k, f) in b.take_frames().iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            a.on_frame(1.0 + 1.76 * (k + 1) as f64, f);
        }
        assert!(
            a.deadline().unwrap() > first + 2.0,
            "T1 moved past the burst"
        );
    }

    #[test]
    fn frames_carry_the_n_r_of_the_moment_they_are_taken() {
        let (mut a, mut b) = connected_pair();
        // a's acknowledgement is made, then more of b's frames arrive before it is taken
        b.send(&[1; 300]);
        b.tick(1.0);
        let burst = b.take_frames();
        assert_eq!(burst.len(), 3);
        a.on_frame(2.0, &burst[0]);
        a.tick(10.0);
        a.on_frame(11.0, &burst[1]);
        a.on_frame(12.0, &burst[2]);
        let taken = a.take_frames();
        let last = decode(taken.last().unwrap()).unwrap();
        assert_eq!(last.control >> 5, 3, "N(R) counts all three frames");
    }
}
