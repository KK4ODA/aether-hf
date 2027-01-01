//! Datagrams for KISS clients (ADR-0019): a client's frame sent outside any session, and the
//! frames other stations sent, joined and handed on.
//!
//! A datagram waits in a queue of its own and goes out only while no session is up — the
//! session's slots have no room for a stranger's burst — as bursts that each fit the key
//! (`burst_limit_s`), at the rung the client's configuration names (the tone floor's `tone-36`
//! by default, which a station of either bandwidth decodes). It reaches the air through the
//! same queue, gate and keying as everything else: `start_pending` feeds the next burst in
//! when the queue is empty, after the client's channel access — the busy detector, then
//! p-persistence, KISS's own P and SLOTTIME — says it may.

use std::collections::VecDeque;

use aether_link::datagram::{
    DatagramError, Reassembler, body, fragments, max_payload, parse_body, read_fragment,
};

use super::{KEY_TIME_MARGIN_S, Outgoing, State, Station, StationConfig, burst_limit_s};

/// The longest keying a datagram burst makes, lead and tail included. `VarAC` turns its PTT off
/// after 25 s ("PTT is ON for too long (25 seconds)"), and its broadcasts come through the KISS
/// port: K3JSJ's bench of 2026-12-20 keyed a 168-byte one for 27 s, and on a radio `VarAC` keys
/// the end of it would have been lost. VARA HF sends the same broadcast in 19 s.
pub(super) const DATAGRAM_KEYING_S: f64 = 25.0;

/// The air a datagram burst's frames may take: the station's own key limit, and `VarAC`'s.
pub(super) fn datagram_burst_limit_s(config: &StationConfig) -> f64 {
    burst_limit_s(config).min(
        (DATAGRAM_KEYING_S - config.key_lead_s - config.key_tail_s - KEY_TIME_MARGIN_S).max(1.1),
    )
}
use crate::ptt::Ptt;

/// The most datagrams waiting to go; a client past it is told to wait (TCP backpressure).
pub const DATAGRAM_QUEUE: usize = 16;

/// The most joined datagrams, and the most reports, held between two takes: a client that
/// never drains them loses the oldest rather than growing a heap.
const MAX_UNTAKEN: usize = 256;

/// How long packet frames of one group wait for the next of their window, seconds: a
/// program's frames come a round trip to the run loop apart (a block, 20 ms or so).
const GROUP_GATHER_S: f64 = 0.15;

/// The longest a window's first frame waits for the rest, seconds.
const GROUP_GATHER_MAX_S: f64 = 1.0;

/// How long a datagram's pieces are waited for once the first has arrived. Bursts of one
/// datagram follow each other within a key's length and a channel's wait; two minutes covers
/// both with room, and a piece lost for good is not waited for longer.
pub(super) const REASSEMBLY_TIMEOUT_S: f64 = 120.0;

/// What a client asks to send.
#[derive(Debug, Clone, PartialEq)]
pub struct DatagramRequest {
    /// The frame type the client gave: 0 AX.25, 1 AX.25 with eight-byte addresses, 2 data.
    pub frame_type: u8,
    /// The frame, as the client handed it over.
    pub frame: Vec<u8>,
    /// The client's name for it, reported back when it has gone out (KISS ACKMODE).
    pub reference: Option<String>,
    /// The rung to send it at; the tone floor's `tone-36` when none.
    pub rung: Option<usize>,
    /// Wait for a clear channel first (VARA's KISS DCD; `IGNOREKISSDCD` turns it off).
    pub wait_for_clear: bool,
    /// p-persistence: the chance of going in any slot once the channel is clear.
    pub persistence: f64,
    /// The slot, seconds.
    pub slot_s: f64,
    /// The dial it belongs on: an answer to a broadcast heard there. A scan that has the dial
    /// goes there to send it (ADR-0129 §15); with no scan, or a dial the scan has not, it goes
    /// where the radio is.
    pub dial_hz: Option<u64>,
    /// The program's name for the frames that may share a keying with this one: on an air that
    /// sends legacy packet, frames of one group waiting back to back go in one transmission, as
    /// a packet TNC sends a window (ADR-0125 §7). `None` goes alone.
    pub group: Option<String>,
    /// The program's TXDELAY in seconds, for legacy packet: the time from the key to the first
    /// frame. 0 when it named none.
    pub txdelay_s: f64,
}

/// What the station made of a request.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DatagramQueued {
    /// Datagrams waiting, this one included.
    pub queued: usize,
    /// Fragments it went into.
    pub fragments: usize,
    /// Keyings it takes.
    pub bursts: usize,
    /// Seconds on the air, all bursts together.
    pub air_s: f64,
    /// The rung it goes at.
    pub rung: usize,
}

/// Why a datagram was not queued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DatagramRefusal {
    /// The queue is full: try again when it has room.
    QueueFull,
    /// It cannot be sent: too long for the rung, an unknown type, an empty frame.
    Invalid(String),
    /// The station may not start an exchange (answer-only).
    NotAllowed(&'static str),
}

/// A datagram another station sent, joined.
#[derive(Debug, Clone, PartialEq)]
pub struct ReceivedDatagram {
    /// The sending station's callsign, as its datagram carried it.
    pub source: String,
    /// The frame type it came with.
    pub frame_type: u8,
    /// The frame.
    pub frame: Vec<u8>,
    /// The SNR of its last piece.
    pub snr_db: f64,
    /// The rung it came at.
    pub rung: usize,
    /// The radio's dial when it was heard whole, when the station knows the dial: where an
    /// answer to it belongs (ADR-0129 §15).
    pub dial_hz: Option<u64>,
    /// Where its last piece ended, on the station's clock: an answer in a slot counts from it
    /// (a roll call's, ADR-0158).
    pub end_s: f64,
}

/// What became of a datagram sent with a reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DatagramReport {
    /// The client's reference.
    pub reference: String,
    /// Whether all of it went out.
    pub sent: bool,
    /// Why not, when it did not.
    pub reason: Option<String>,
}

/// A datagram waiting: its remaining bursts, and how it may reach the channel.
#[derive(Debug, Clone)]
pub(super) struct QueuedDatagram {
    pub(super) reference: Option<String>,
    pub(super) bursts: VecDeque<Vec<aether_link::TxFrame>>,
    /// An AX.25 frame, on an air that sends legacy packet: it goes whole, in place of `bursts`
    /// (ADR-0125 stage P-b), and with the frames of its group behind it (§7).
    pub(super) packet: Option<PacketItem>,
    pub(super) wait_for_clear: bool,
    pub(super) persistence: f64,
    pub(super) slot_s: f64,
    pub(super) dial_hz: Option<u64>,
    /// A slot it must start in, on the station's clock: it goes at its start whatever the
    /// channel's state, and is dropped once its end has passed (a roll call's answer).
    pub(super) window: Option<(f64, f64)>,
}

/// An AX.25 frame waiting to go as legacy packet.
#[derive(Debug, Clone)]
pub(super) struct PacketItem {
    pub(super) frame: Vec<u8>,
    /// Flags asked for ahead of the first frame, seconds (TXDELAY less the key lead).
    pub(super) flags_s: f64,
    /// The frames it may share a keying with.
    pub(super) group: Option<String>,
    /// When it was queued, on the station's clock.
    pub(super) queued_s: f64,
}

/// A datagram's last burst, on the air: what to report when it has left.
#[derive(Debug, Clone)]
pub(super) struct OnAir {
    pub(super) reference: Option<String>,
    /// The references of the other packet frames that went in the same keying.
    pub(super) also: Vec<String>,
}

/// The station's datagram state.
#[derive(Debug)]
pub(super) struct Datagrams {
    pub(super) queue: VecDeque<QueuedDatagram>,
    number: u8,
    reassembler: Reassembler,
    received: Vec<ReceivedDatagram>,
    reports: Vec<DatagramReport>,
    /// The datagram whose last burst is on the air.
    pub(super) on_air: Option<OnAir>,
    /// When the channel may next be tried (p-persistence's slot).
    next_try_s: f64,
    rng: u64,
    /// Datagrams sent, whole.
    pub(super) sent: usize,
    /// Datagrams heard, whole.
    pub(super) heard: usize,
}

impl Datagrams {
    pub(super) fn new(seed: u64) -> Self {
        Self {
            queue: VecDeque::new(),
            number: 0,
            reassembler: Reassembler::new(REASSEMBLY_TIMEOUT_S, 8),
            received: Vec::new(),
            reports: Vec::new(),
            on_air: None,
            next_try_s: f64::NEG_INFINITY,
            rng: seed ^ 0x9E37_79B9_7F4A_7C15 | 1,
            sent: 0,
            heard: 0,
        }
    }

    /// The next datagram number, 1–255.
    fn next_number(&mut self) -> u8 {
        self.number = if self.number == 255 {
            1
        } else {
            self.number + 1
        };
        self.number
    }

    /// A draw in [0, 1): xorshift, for the persistence coin.
    fn draw(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    pub(super) fn report(&mut self, reference: Option<String>, sent: bool, reason: Option<String>) {
        let Some(reference) = reference else { return };
        if self.reports.len() >= MAX_UNTAKEN {
            self.reports.remove(0);
        }
        self.reports.push(DatagramReport {
            reference,
            sent,
            reason,
        });
    }

    /// Drop every datagram waiting, reporting each: a station stopping, or told to.
    pub(super) fn clear(&mut self, reason: &str) {
        for datagram in std::mem::take(&mut self.queue) {
            self.report(datagram.reference, false, Some(reason.to_owned()));
        }
    }

    /// The datagrams waiting and the ones heard, for a status display.
    pub(super) fn waiting(&self) -> usize {
        self.queue.len()
    }

    pub(super) fn take_received(&mut self) -> Vec<ReceivedDatagram> {
        std::mem::take(&mut self.received)
    }

    pub(super) fn take_reports(&mut self) -> Vec<DatagramReport> {
        std::mem::take(&mut self.reports)
    }
}

impl<P: Ptt> Station<P> {
    /// Queue a KISS client's frame to go out as a datagram (ADR-0019).
    ///
    /// # Errors
    /// The queue is full ([`DatagramRefusal::QueueFull`], try again), the frame cannot go at
    /// the rung asked for, or the station may not start an exchange.
    pub fn send_datagram(
        &mut self,
        request: DatagramRequest,
    ) -> Result<DatagramQueued, DatagramRefusal> {
        self.queue_datagram(request, None)
    }

    /// Queue a datagram that must start between `from_s` and `to_s` on the station's clock:
    /// an answer in a roll call's slot (ADR-0158). It goes at the slot's start, waiting for no
    /// clear channel (the slot is its own), and is dropped, reported, when it cannot start in
    /// it. It must fit one keying.
    ///
    /// # Errors
    /// As [`Self::send_datagram`], and when it needs more than one keying.
    pub fn send_datagram_in_slot(
        &mut self,
        request: DatagramRequest,
        from_s: f64,
        to_s: f64,
    ) -> Result<DatagramQueued, DatagramRefusal> {
        self.queue_datagram(request, Some((from_s, to_s)))
    }

    /// How long a datagram of `frame_len` bytes takes on the air at `rung` (tone-36 when none),
    /// all its bursts together, or `None` when it cannot go.
    #[must_use]
    pub fn datagram_air_s(&self, frame_len: usize, rung: Option<usize>) -> Option<f64> {
        let timing = self.engine.timing();
        let rung = rung
            .unwrap_or(1)
            .min(timing.data_capacity.len().saturating_sub(1));
        let capacity = timing.capacity(rung);
        let carried = body(&self.station_callsign(), 3, &vec![0u8; frame_len.max(1)]).ok()?;
        if carried.len() > max_payload(capacity) {
            return None;
        }
        let pieces = fragments(&carried, 1, capacity).ok()?;
        Some(pieces.len() as f64 * timing.data_frame_s_for(rung))
    }

    /// On an air that sends legacy packet a plain AX.25 frame goes as packet, so that a packet
    /// station hears it: a monitoring or APRS program on the KISS port works unchanged
    /// (ADR-0125 stage P-b). Checked as AX.25 first: a TNC sends what it is given, but nothing
    /// on the other end could read a frame that is not one. Hands the request back when it is
    /// not packet's to send.
    fn queue_packet(
        &mut self,
        request: DatagramRequest,
        window: Option<(f64, f64)>,
    ) -> Result<Result<DatagramQueued, DatagramRefusal>, Box<DatagramRequest>> {
        // TXDELAY counts from the key; the station's own key lead already covers part of it
        let flags_s = (request.txdelay_s - self.config.key_lead_s).max(0.0);
        let audio = match request.frame_type {
            0 => self
                .air
                .packet_audio(std::slice::from_ref(&request.frame), flags_s),
            _ => None,
        };
        let Some(audio) = audio else {
            return Err(Box::new(request));
        };
        if let Err(e) = aether_packet::ax25::decode(&request.frame) {
            return Ok(Err(DatagramRefusal::Invalid(format!(
                "not an AX.25 frame: {e}"
            ))));
        }
        let air_s = audio.len() as f64 / self.air.info().audio_rate as f64;
        let queued_s = self.now();
        self.datagrams.queue.push_back(QueuedDatagram {
            reference: request.reference,
            bursts: VecDeque::new(),
            packet: Some(PacketItem {
                frame: request.frame,
                flags_s,
                group: request.group,
                queued_s,
            }),
            wait_for_clear: request.wait_for_clear,
            persistence: request.persistence.clamp(0.05, 1.0),
            slot_s: request.slot_s.clamp(0.02, 2.0),
            dial_hz: request.dial_hz,
            window,
        });
        Ok(Ok(DatagramQueued {
            queued: self.datagrams.queue.len(),
            fragments: 1,
            bursts: 1,
            air_s,
            rung: 0,
        }))
    }

    fn queue_datagram(
        &mut self,
        request: DatagramRequest,
        window: Option<(f64, f64)>,
    ) -> Result<DatagramQueued, DatagramRefusal> {
        if self.config.answer_only {
            return Err(DatagramRefusal::NotAllowed(
                "this station is answer-only: it starts no exchange, and a datagram is one",
            ));
        }
        // Nothing but the callsign and the type would go on the air, and every station that
        // decoded it would drop it (`parse_body` wants a frame after them). Refused before
        // the queue is looked at: an empty frame is no better for waiting.
        if request.frame.is_empty() {
            return Err(DatagramRefusal::Invalid(
                "an empty frame carries nothing".to_owned(),
            ));
        }
        if self.datagrams.queue.len() >= DATAGRAM_QUEUE {
            return Err(DatagramRefusal::QueueFull);
        }
        let request = match self.queue_packet(request, window) {
            Ok(queued) => return queued,
            Err(request) => *request,
        };
        let timing = self.engine.timing().clone();
        let rungs = timing.data_capacity.len();
        let rung = request.rung.unwrap_or(1).min(rungs.saturating_sub(1));
        let capacity = timing.capacity(rung);
        let invalid = |e: DatagramError| DatagramRefusal::Invalid(e.to_string());
        let carried =
            body(&self.station_callsign(), request.frame_type, &request.frame).map_err(invalid)?;
        if carried.len() > max_payload(capacity) {
            return Err(DatagramRefusal::Invalid(format!(
                "{} bytes do not fit the {} a datagram carries at rung {rung}",
                request.frame.len(),
                max_payload(capacity).saturating_sub(aether_link::datagram::HEADER_BYTES)
            )));
        }
        let number = self.datagrams.next_number();
        let pieces = fragments(&carried, number, capacity).map_err(invalid)?;
        let frame_s = timing.data_frame_s_for(rung);
        let per_burst = ((datagram_burst_limit_s(&self.config) / frame_s).floor() as usize).max(1);
        let frames: Vec<aether_link::TxFrame> = pieces
            .into_iter()
            .map(|payload| aether_link::TxFrame {
                container: aether_link::Container::Data,
                payload,
                mode: rung,
                rv: 0,
                floor: false,
                follows: 0,
                level_qdb: 0,
                relay: false,
                grid: false,
                r1: false,
            })
            .collect();
        let count = frames.len();
        let bursts: VecDeque<Vec<aether_link::TxFrame>> =
            frames.chunks(per_burst).map(<[_]>::to_vec).collect();
        if window.is_some() && bursts.len() > 1 {
            return Err(DatagramRefusal::Invalid(
                "an answer in a slot must fit one keying".to_owned(),
            ));
        }
        let queued = DatagramQueued {
            queued: self.datagrams.queue.len() + 1,
            fragments: count,
            bursts: bursts.len(),
            air_s: count as f64 * frame_s,
            rung,
        };
        self.datagrams.queue.push_back(QueuedDatagram {
            reference: request.reference,
            bursts,
            packet: None,
            wait_for_clear: request.wait_for_clear,
            persistence: request.persistence.clamp(0.05, 1.0),
            slot_s: request.slot_s.clamp(0.02, 2.0),
            dial_hz: request.dial_hz,
            window,
        });
        Ok(queued)
    }

    /// Put the next datagram burst on the transmit queue, when nothing else is on it, no
    /// session is up, and the channel access allows. Called from `start_pending`.
    /// Whether the packet frames at the head of the queue wait a moment for more of their
    /// group. A program hands its window over a frame at a time, each a round trip to this
    /// thread, so the first frame would leave alone if it went at once (ADR-0125 §7). The wait
    /// ends `GROUP_GATHER_S` after the newest frame of the run, and at most
    /// `GROUP_GATHER_MAX_S` after the first.
    fn gathering_window(&self, now: f64) -> bool {
        let mut run = self.datagrams.queue.iter().map_while(|q| q.packet.as_ref());
        let Some(first) = run.next() else {
            return false;
        };
        let Some(group) = first.group.as_ref() else {
            return false;
        };
        let newest = run
            .take_while(|p| p.group.as_ref() == Some(group))
            .map(|p| p.queued_s)
            .fold(first.queued_s, f64::max);
        now < newest + GROUP_GATHER_S && now < first.queued_s + GROUP_GATHER_MAX_S
    }

    pub(super) fn feed_datagram(&mut self, now: f64) {
        // The reassembler drops a datagram whose pieces stopped coming only when it is next
        // asked to add one, so `incomplete_dropped` stood at 0 three minutes after two
        // broadcasts were lost to a collision on the VarAC bench (2026-10-07). Every pass
        // gives up on what has waited too long, and the status says so at once.
        self.datagrams.reassembler.expire(now);
        if !self.pending.is_empty()
            || self.transmitting
            || self.engine.state() != State::Idle
            || self.probing()
        {
            return;
        }
        let Some(front) = self.datagrams.queue.front() else {
            return;
        };
        // an answer in a slot goes at the slot's start, or not at all
        if let Some((from_s, to_s)) = front.window {
            if now > to_s {
                if let Some(late) = self.datagrams.queue.pop_front() {
                    self.datagrams.report(
                        late.reference,
                        false,
                        Some("its slot passed before it could start".to_owned()),
                    );
                }
                return;
            }
            if now < from_s {
                return;
            }
        }
        let slotted = front.window.is_some();
        if self.gathering_window(now) {
            return;
        }
        // one that belongs on another of the scan's dials waits for the scan to get there
        if self.scan_goes_elsewhere_for(front.dial_hz) {
            return;
        }
        if !slotted {
            // a frame the receiver announced is on the air whatever the busy detector made of
            // it: a 0 dB tone frame on a fading path lifts the passband 3 dB at most, and its
            // fades let the detector's hangover run out mid-frame. The roll call's gate keyed a
            // receipt 5.5 s into net control's next datagram that way (03-step4-gate.md)
            // ... and so is a session between other stations heard moments before: its quiet
            // between transmissions is another's slot, which a packet frame keyed there lost
            // (12-packet-ports.md P3)
            if front.wait_for_clear
                && (!self.air.sense().settled()
                    || self.air.sense().busy(now)
                    || now < self.rx_until
                    || self.reservation.holds(now))
            {
                return;
            }
            if now < self.datagrams.next_try_s {
                return;
            }
            let (persistence, slot_s) = (front.persistence, front.slot_s);
            if self.datagrams.draw() >= persistence {
                self.datagrams.next_try_s = now + slot_s;
                return;
            }
        }
        let Some(front) = self.datagrams.queue.front_mut() else {
            return;
        };
        if front.packet.is_some() {
            let (audio, reference, also) = self.take_packet_window();
            self.pending.push_back(Outgoing::Datagram {
                frames: Vec::new(),
                reference,
                last: true,
                packet: Some(audio),
                also,
            });
            return;
        }
        let Some(burst) = front.bursts.pop_front() else {
            self.datagrams.queue.pop_front();
            return;
        };
        let last = front.bursts.is_empty();
        let reference = front.reference.clone();
        if last {
            self.datagrams.queue.pop_front();
        }
        self.pending.push_back(Outgoing::Datagram {
            frames: burst,
            reference,
            last,
            packet: None,
            also: Vec::new(),
        });
    }

    /// The packet frame at the head of the queue and the frames of its group waiting right
    /// behind it, as one transmission's audio, as long as it fits a keying: a packet TNC sends a
    /// window of I frames in one keying, and AX.25's timers count on it. Sent one keying each,
    /// with a wait for the channel and an answer between, a gateway's window took a minute and
    /// its T1 ran out (03-rms-packet.md §3.2). Returns the audio, the first frame's reference
    /// and the others'.
    fn take_packet_window(&mut self) -> (Vec<f32>, Option<String>, Vec<String>) {
        let rate = self.air.info().audio_rate as f64;
        let limit_s = datagram_burst_limit_s(&self.config);
        let Some(first) = self.datagrams.queue.pop_front() else {
            return (Vec::new(), None, Vec::new());
        };
        let Some(item) = first.packet else {
            return (Vec::new(), first.reference, Vec::new());
        };
        let flags_s = item.flags_s;
        let group = item.group.clone();
        let mut frames = vec![item.frame];
        let mut audio = self.air.packet_audio(&frames, flags_s).unwrap_or_default();
        let mut also = Vec::new();
        while let Some(group) = &group
            && let Some(next) = self.datagrams.queue.front()
            && next.window.is_none()
            && let Some(candidate) = &next.packet
            && candidate.group.as_ref() == Some(group)
        {
            frames.push(candidate.frame.clone());
            let Some(longer) = self.air.packet_audio(&frames, flags_s) else {
                frames.pop();
                break;
            };
            if longer.len() as f64 / rate > limit_s {
                frames.pop();
                break;
            }
            audio = longer;
            if let Some(next) = self.datagrams.queue.pop_front()
                && let Some(reference) = next.reference
            {
                also.push(reference);
            }
        }
        (audio, first.reference, also)
    }

    /// A datagram burst the gate refused: the rest of that datagram goes too, reported.
    pub(super) fn refuse_datagram(
        &mut self,
        reference: Option<String>,
        last: bool,
        also: Vec<String>,
        why: &str,
    ) {
        for other in also {
            self.datagrams
                .report(Some(other), false, Some(why.to_owned()));
        }
        if !last {
            // its remaining bursts are the front of the queue
            if let Some(front) = self.datagrams.queue.pop_front() {
                self.datagrams
                    .report(front.reference, false, Some(why.to_owned()));
                return;
            }
        }
        self.datagrams
            .report(reference, false, Some(why.to_owned()));
    }

    /// A datagram's last burst left the transmitter — whole, or cut short.
    pub(super) fn datagram_transmitted(&mut self, cut: bool) {
        let Some(OnAir { reference, also }) = self.datagrams.on_air.take() else {
            return;
        };
        for reference in std::iter::once(reference).chain(also.into_iter().map(Some)) {
            if cut {
                self.datagrams.report(
                    reference,
                    false,
                    Some("the transmission was cut short".to_owned()),
                );
            } else {
                self.datagrams.sent += 1;
                self.datagrams.report(reference, true, None);
            }
        }
    }

    /// A decoded DATAGRAM frame: join it with its datagram's other pieces, and when it
    /// completes one, keep it for the KISS clients. Returns the sender when this piece named it
    /// (the first piece carries the callsign), for the frame's report.
    pub(super) fn heard_datagram_piece(
        &mut self,
        payload: &[u8],
        snr_db: f64,
        rung: usize,
        now: f64,
        end_s: f64,
    ) -> Option<String> {
        let fragment = read_fragment(payload)?;
        let first = fragment.index == 0;
        let named = if first {
            aether_link::frames::unpack_callsign(&fragment.body).ok()
        } else {
            None
        };
        if let Some(joined) = self.datagrams.reassembler.add(fragment, now)
            && let Some((source, frame_type, frame)) = parse_body(&joined)
        {
            self.datagrams.heard += 1;
            if self.datagrams.received.len() >= MAX_UNTAKEN {
                self.datagrams.received.remove(0);
            }
            self.datagrams.received.push(ReceivedDatagram {
                source,
                frame_type,
                frame,
                snr_db,
                rung,
                dial_hz: self.frequency.value,
                end_s,
            });
        }
        named.filter(|call| !call.is_empty())
    }

    /// Datagrams heard since the last call, for the KISS clients.
    pub fn take_received_datagrams(&mut self) -> Vec<ReceivedDatagram> {
        self.datagrams.take_received()
    }

    /// Legacy packet frames the air heard since the last call (ADR-0125).
    pub fn take_packets(&mut self) -> Vec<crate::air::HeardPacket> {
        self.air.take_packets()
    }

    /// Report a datagram that never reached the queue as not sent, with the next reports: a
    /// program that sent it hears of it as of any other.
    pub fn refuse_datagram_later(&mut self, reference: String, reason: String) {
        self.datagrams.reports.push(DatagramReport {
            reference,
            sent: false,
            reason: Some(reason),
        });
    }

    /// What became of datagrams sent with a reference, since the last call.
    pub fn take_datagram_reports(&mut self) -> Vec<DatagramReport> {
        self.datagrams.take_reports()
    }

    /// Datagrams waiting to go, and the counters.
    #[must_use]
    pub fn datagram_status(&self) -> serde_json::Value {
        serde_json::json!({
            "queued": self.datagrams.waiting(),
            "limit": DATAGRAM_QUEUE,
            "sent": self.datagrams.sent,
            "heard": self.datagrams.heard,
            "incomplete_dropped": self.datagrams.reassembler.dropped,
        })
    }

    /// Drop every datagram waiting — the KISS server was switched off, or told to.
    pub fn clear_datagrams(&mut self, reason: &str) {
        self.datagrams.clear(reason);
    }
}
