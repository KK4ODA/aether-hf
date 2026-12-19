// SPDX-License-Identifier: MIT OR Apache-2.0
//! Files to every station (ADR-0160, `docs/spec/chat-protocol.md` §7.2): coded pieces in
//! datagrams, repaired by count. No I/O here: the run loop hands the station what this returns
//! and tells it what came back.
//!
//! - The sender cuts the file into `k` pieces of `piece` bytes (at most 256) and sends, each in
//!   a datagram of its own, the offer, `k` pieces and a tenth more, then a *seal*: the round is
//!   over, and a listener short of pieces says how many it needs within the seal's window.
//! - A listener keeps every piece it hears, from any station, in a decoder: any `k` independent
//!   pieces make the file. Short at a seal, it sends a *repair* naming how many it needs, at a
//!   random moment of the window, and not at all if it heard another repair asking as many.
//! - After the window the sender sends the largest need heard, a quarter more and one, as new
//!   pieces (each new piece helps every listener short of any), and seals again: four rounds
//!   at most.
//! - A station that holds the whole file and hears a repair the sender does not answer fills
//!   it with pieces of its own (indexes from 2^16), and seals them.
//!
//! The sender's first round is the operator's act. Its later rounds, a listener's repairs and a
//! filler's pieces are chat's own automatic transmissions: none goes while chat is suspended,
//! and repairs and fills not under automatic control.

use std::collections::{BTreeMap, VecDeque};

use aether_chat::coding::{self, Decoder};
use aether_chat::records::{self, ChatDatagram, FILE_ID_BYTES, Record, SHA256_BYTES, Seal};

use super::datagram::{Outgoing, Station};
use super::files::{callsign_part, sha256_of};
use super::forms::hex;
use super::journal::{ALL, Dir, FileInfo, FileState, Message, MessageState, Via, Written};
use super::service::{Chat, Out};

/// The window a seal gives the listeners to ask for more, tenths of a second.
pub const WINDOW_DS: u16 = 300;

/// What the sender waits past the window: the last repair's air and its decode.
const WINDOW_SLACK_MS: u64 = 12_000;

/// The most rounds a file goes in: the first and three of repair.
pub const ROUNDS: u8 = 4;

/// Datagrams of a round handed the station at once: the rest wait for their reports, so the
/// station's queue of 16 keeps room for everything else.
const IN_FLIGHT: usize = 2;

/// How long past the first round's end (from the pieces' own pace) a listener that heard
/// pieces and no seal waits before it asks anyway.
const UNSEALED_MS: u64 = 60_000;

/// How long a listener waits for anything of the file after a repair it sent before it asks
/// again: the window, the sender's slack, a filler's quiet, and 30 s for the answer's first
/// datagram.
const REPAIR_UNANSWERED_MS: u64 = WINDOW_DS_MS + WINDOW_SLACK_MS + FILL_QUIET_MS + 30_000;

/// [`WINDOW_DS`] in milliseconds.
const WINDOW_DS_MS: u64 = 30_000;

/// The span a repair asked again is spread over: listeners whose repairs collided ask apart.
const AGAIN_SPREAD_MS: u64 = 21_000;

/// How long past a repair's window a station holding the file waits for the sender before it
/// fills the repair itself.
const FILL_QUIET_MS: u64 = 30_000;

/// The first index a filler's pieces take: a sender's own never reach it.
const FILL_FROM: u32 = 1 << 16;

/// The most pieces one fill sends.
const FILL_MOST: u16 = 12;

/// The most repairs a listener sends for one file.
const REPAIRS_MOST: u8 = 4;

/// The largest file sent to every station: 256 pieces of the largest piece two datagram
/// fragments carry.
#[must_use]
pub const fn file_most(piece: usize) -> usize {
    piece * coding::MAX_PIECES
}

/// What the station's datagram adds to a piece's bytes: the record's header, counter and
/// length, the file's id, the index at its longest, and the datagram's address and store.
#[must_use]
pub fn piece_frame_len(piece: usize) -> usize {
    ChatDatagram {
        store: 0,
        records: vec![
            records::piece([0; FILE_ID_BYTES], u32::MAX, &vec![0; piece.max(1)])
                .unwrap_or_else(|_| Record::new(records::Kind::Piece, 0, Vec::new())),
        ],
        to: String::new(),
    }
    .encode()
    .map_or(usize::MAX, |frame| frame.len())
}

/// A round's datagram, waiting to be handed over.
#[derive(Debug, Clone)]
struct Queued {
    frame: Vec<u8>,
    /// `o` the offer, `p` a piece, `s` the seal.
    tag: char,
}

/// A file this station sends to every station.
#[derive(Debug)]
struct Cast {
    /// Its message in [`ALL`].
    id: u32,
    file: [u8; FILE_ID_BYTES],
    own: Vec<Vec<u8>>,
    piece: u16,
    /// The next index a new piece takes.
    next: u32,
    round: u8,
    queue: VecDeque<Queued>,
    in_flight: usize,
    /// Times the seal did not go.
    seal_misses: u8,
    /// When the round's window closes, on the timers' clock.
    window_until: Option<u64>,
    /// The largest need heard in the window.
    need: u16,
    /// Pieces sent, all rounds.
    sent: u32,
}

/// A file another station sends to every station, as this station catches it.
#[derive(Debug, Default)]
struct Catch {
    /// Its message in [`ALL`], once the offer came.
    id: Option<u32>,
    size: Option<u64>,
    sha256: Option<[u8; SHA256_BYTES]>,
    decoder: Option<Decoder>,
    /// Pieces heard before the piece count was known.
    early: Vec<(u32, Vec<u8>)>,
    /// When anything of it was last heard.
    heard_ms: u64,
    /// A repair to send: when, and how many it asks.
    repair_due: Option<(u64, u16)>,
    /// The largest need another station asked for since the last seal.
    heard_need: u16,
    repairs: u8,
    /// When a seal was last heard.
    sealed_ms: Option<u64>,
    /// When this station's last repair went, until something of the file answers it.
    asked_ms: Option<u64>,
    /// The first and the latest piece of the first round heard: index and time, the round's
    /// pace.
    first_piece: Option<(u32, u64)>,
    last_piece: Option<(u32, u64)>,
    done: bool,
}

impl Catch {
    /// A piece heard: it answers any repair this station asked, and one of the first round's
    /// times the round's pace.
    fn heard_piece(&mut self, index: u32, timer: u64) {
        self.heard_ms = timer;
        self.asked_ms = None;
        if self.sealed_ms.is_none() && index < FILL_FROM {
            if self.first_piece.is_none_or(|(i, _)| index < i) {
                self.first_piece = Some((index, timer));
            }
            if self.last_piece.is_none_or(|(i, _)| index > i) {
                self.last_piece = Some((index, timer));
            }
        }
    }

    /// When the first round's seal should have come, from the pieces' own pace: the round is
    /// `k + ceil(k/10)` pieces. `None` while the pace or `k` is unknown.
    fn round_end(&self) -> Option<u64> {
        let (i0, t0) = self.first_piece?;
        let (i1, t1) = self.last_piece?;
        if i1 <= i0 {
            return None;
        }
        let k = u64::try_from(self.decoder.as_ref()?.k()).ok()?;
        let count = k + k.div_ceil(10);
        let pace = (t1 - t0) / u64::from(i1 - i0);
        let left = count.saturating_sub(u64::from(i1));
        Some(t1 + left.min(coding::MAX_PIECES as u64) * pace)
    }
}

/// A whole file this station holds, to fill another's repair with.
#[derive(Debug)]
struct Held {
    own: Vec<Vec<u8>>,
    /// A fill waiting: when it goes, and how many pieces.
    fill_due: Option<(u64, u16)>,
    /// When the repair it answers was heard.
    asked_ms: u64,
    /// When a seal or piece of the file was last heard.
    heard_ms: u64,
    next: u32,
    fills: u8,
}

/// Broadcast files on the air.
#[derive(Debug, Default)]
pub struct Casts {
    sending: Vec<Cast>,
    catching: BTreeMap<[u8; FILE_ID_BYTES], Catch>,
    held: BTreeMap<[u8; FILE_ID_BYTES], Held>,
    rng: u64,
}

impl Casts {
    /// Nothing on the air.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            sending: Vec::new(),
            catching: BTreeMap::new(),
            held: BTreeMap::new(),
            rng: 0,
        }
    }

    /// Stir this station's own into the draws: its journal's store number, drawn at random,
    /// and the time. Without it every listener drew the same moments and their repairs
    /// collided.
    fn stir(&mut self, store: u32, now_ms: u64) {
        self.rng ^= u64::from(store) << 32 ^ now_ms;
    }

    /// A draw in `0..n` (`SplitMix64`).
    fn draw(&mut self, n: u64) -> u64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        if n == 0 { 0 } else { z % n }
    }
}

impl Chat {
    /// The files this station sends to every station, as `chat.status` shows them: the
    /// message, the round, the pieces sent, and whether a seal's window is open.
    #[must_use]
    pub fn casts_status(&self) -> Vec<serde_json::Value> {
        self.casts
            .sending
            .iter()
            .map(|cast| {
                serde_json::json!({
                    "id": cast.id,
                    "round": cast.round,
                    "sent": cast.sent,
                    "window": cast.window_until.is_some(),
                })
            })
            .collect()
    }

    /// Files from other stations being caught: pieces held of those needed.
    #[must_use]
    pub fn catches_status(&self) -> Vec<serde_json::Value> {
        self.casts
            .catching
            .values()
            .filter(|c| !c.done)
            .map(|c| {
                serde_json::json!({
                    "id": c.id,
                    "held": c.decoder.as_ref().map(Decoder::rank),
                    "needed": c.decoder.as_ref().map(Decoder::k),
                    "repairs": c.repairs,
                })
            })
            .collect()
    }
}

fn reference(id: u32, tag: char) -> String {
    format!("chat-bf:{id}:{tag}")
}

/// The message and tag a broadcast file's reference names.
#[must_use]
pub fn reference_of(reference: &str) -> Option<(u32, char)> {
    let rest = reference.strip_prefix("chat-bf:")?;
    let (id, tag) = rest.split_once(':')?;
    let mut tags = tag.chars();
    let tag = tags.next()?;
    if tags.next().is_some() {
        return None;
    }
    Some((id.parse().ok()?, tag))
}

fn frame_of(store: u32, records: Vec<Record>) -> Option<Vec<u8>> {
    ChatDatagram {
        store,
        records,
        to: String::new(),
    }
    .encode()
    .ok()
}

fn ms_of_ds(ds: u16) -> u64 {
    u64::from(ds) * 100
}

/// The pieces sent after a need: the need, a quarter more, and one.
fn answer_to(need: u16) -> u16 {
    need.saturating_add(need.div_ceil(4)).saturating_add(1)
}

impl Chat {
    /// The operator sends a file to every station, cut in pieces of `piece` bytes.
    ///
    /// # Errors
    /// When the file is empty, more than 256 pieces, or its name or media type unfit.
    #[allow(clippy::too_many_arguments)]
    pub fn send_broadcast_file(
        &mut self,
        name: &str,
        media: &str,
        bytes: &[u8],
        precedence: u8,
        piece: usize,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        if bytes.len() > file_most(piece) {
            return Err("a file to every station is at most 256 pieces: about 10 kB at 500 Hz");
        }
        let (name, media) = super::transfer::checked_file(name, media, bytes)?;
        let piece16 = u16::try_from(piece).map_err(|_| "a piece is at most 4096 bytes")?;
        let own = coding::pieces_of(bytes, piece).ok_or("the file does not cut into pieces")?;
        let sha = sha256_of(bytes);
        let file = FileInfo {
            name: name.clone(),
            size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            sha256: hex(&sha),
            media,
            state: FileState::Offered,
            done: 0,
            path: None,
            store: None,
            want_due: false,
            end_due: None,
            mismatches: 0,
        };
        let message = self.journal_mut().add_out_kind(
            ALL,
            &name,
            precedence,
            false,
            Written::File(file.clone()),
            now_ms,
        );
        let key = super::transfer::out_key(ALL, message.id);
        let message = if self.files.write(&key, bytes).is_ok() {
            self.journal_mut()
                .set_file(
                    ALL,
                    Dir::Out,
                    message.id,
                    FileInfo {
                        path: Some(key),
                        ..file
                    },
                    true,
                )
                .unwrap_or(message)
        } else {
            message
        };
        let offer = super::service::encode(&message)
            .ok()
            .and_then(|r| records::read_record(&r, 0).ok())
            .map(|(record, _)| record)
            .ok_or("the offer does not make a record")?;
        let store = self.journal().store();
        let file_id = records::file_id(&sha);
        let k = own.len();
        let mut queue = VecDeque::new();
        queue.push_back(Queued {
            frame: frame_of(store, vec![offer]).ok_or("the offer does not fit a datagram")?,
            tag: 'o',
        });
        let first = k + k.div_ceil(10);
        let first = u32::try_from(first).unwrap_or(u32::MAX);
        let mut cast = Cast {
            id: message.id,
            file: file_id,
            own,
            piece: piece16,
            next: 0,
            round: 1,
            queue,
            in_flight: 0,
            seal_misses: 0,
            window_until: None,
            need: 0,
            sent: 0,
        };
        self.casts.stir(store, now_ms);
        self.round(&mut cast, first);
        self.set(
            ALL,
            message.id,
            MessageState::Sending,
            Some(Via::Datagram),
            Some("on the air in pieces; listeners short of some ask after each round"),
            now_ms,
        );
        let outs = Self::feed(&mut cast);
        self.casts.sending.push(cast);
        let message = self
            .journal()
            .conversation(ALL)
            .and_then(|c| c.message(Dir::Out, message.id))
            .cloned()
            .unwrap_or(message);
        self.changed.push(message.clone());
        Ok((message, outs))
    }

    /// `n` new pieces and the seal, queued.
    fn round(&self, cast: &mut Cast, n: u32) {
        let store = self.journal().store();
        for _ in 0..n {
            let index = cast.next;
            cast.next = cast.next.saturating_add(1);
            let bytes = coding::make_piece(&cast.own, index);
            if let Some(frame) = records::piece(cast.file, index, &bytes)
                .ok()
                .and_then(|r| frame_of(store, vec![r]))
            {
                cast.queue.push_back(Queued { frame, tag: 'p' });
            }
        }
        if let Some(frame) = self.seal_frame(cast) {
            cast.queue.push_back(Queued { frame, tag: 's' });
        }
    }

    /// The seal, with the offer again for a listener that missed it.
    fn seal_frame(&self, cast: &Cast) -> Option<Vec<u8>> {
        let seal = Seal {
            file: cast.file,
            pieces: u16::try_from(cast.own.len()).ok()?,
            piece: cast.piece,
            sent: u64::from(cast.next),
            window_ds: WINDOW_DS,
        }
        .record()
        .ok()?;
        let offer = self
            .journal()
            .conversation(ALL)
            .and_then(|c| c.message(Dir::Out, cast.id))
            .and_then(|m| super::service::encode(m).ok())
            .and_then(|r| records::read_record(&r, 0).ok())
            .map(|(record, _)| record);
        let store = self.journal().store();
        offer
            .and_then(|o| frame_of(store, vec![seal.clone(), o]))
            .or_else(|| frame_of(store, vec![seal]))
    }

    /// Hand the station what of a round fits in flight.
    fn feed(cast: &mut Cast) -> Vec<Out> {
        let mut outs = Vec::new();
        while cast.in_flight < IN_FLIGHT
            && let Some(next) = cast.queue.pop_front()
        {
            cast.in_flight += 1;
            if next.tag == 'p' {
                cast.sent += 1;
            }
            outs.push(Out::Datagram(Outgoing {
                frame: next.frame,
                reference: Some(reference(cast.id, next.tag)),
                slot: None,
            }));
        }
        outs
    }

    /// The station's word on a datagram of a broadcast file: the next goes, and a seal that
    /// left the transmitter opens its window.
    pub fn broadcast_report(&mut self, reference: &str, sent: bool, now_ms: u64) -> Vec<Out> {
        let Some((id, tag)) = reference_of(reference) else {
            return Vec::new();
        };
        let timer = self.timer_ms(now_ms);
        let Some(at) = self.casts.sending.iter().position(|c| c.id == id) else {
            return Vec::new();
        };
        let mut cast = self.casts.sending.swap_remove(at);
        cast.in_flight = cast.in_flight.saturating_sub(1);
        if tag == 's' {
            if sent {
                cast.window_until = Some(timer + ms_of_ds(WINDOW_DS) + WINDOW_SLACK_MS);
            } else if cast.seal_misses < 2 {
                cast.seal_misses += 1;
                if let Some(frame) = self.seal_frame(&cast) {
                    cast.queue.push_back(Queued { frame, tag: 's' });
                }
            } else {
                cast.window_until = Some(timer);
            }
        }
        let outs = Self::feed(&mut cast);
        self.casts.sending.push(cast);
        outs
    }

    /// A pass: a sender's window closed starts its next round or ends the file; a listener's
    /// repair and a holder's fill go when due.
    pub fn tick_broadcast(&mut self, station: &Station, now_ms: u64) -> Vec<Out> {
        let timer = self.timer_ms(now_ms);
        let suspended = self.journal().suspended();
        let mut outs = Vec::new();
        let mut finished = Vec::new();
        let sending = std::mem::take(&mut self.casts.sending);
        let mut going = Vec::new();
        for mut cast in sending {
            let Some(until) = cast.window_until else {
                going.push(cast);
                continue;
            };
            if timer < until {
                going.push(cast);
                continue;
            }
            cast.window_until = None;
            if cast.need > 0 && cast.round < ROUNDS && !suspended {
                let n = answer_to(cast.need);
                cast.need = 0;
                cast.round += 1;
                self.round(&mut cast, u32::from(n));
                outs.extend(Self::feed(&mut cast));
                going.push(cast);
            } else {
                finished.push(cast);
            }
        }
        self.casts.sending = going;
        for cast in finished {
            self.sent_whole(cast, now_ms);
        }
        if station.may_answer && !suspended {
            outs.extend(self.due_repairs(timer));
            outs.extend(self.due_fills(timer));
        }
        outs
    }

    /// A sender's file whose rounds are over: kept to fill late repairs, and marked sent.
    fn sent_whole(&mut self, cast: Cast, now_ms: u64) {
        let why = format!(
            "on the air: {} pieces in {} rounds; a broadcast file is not confirmed",
            cast.sent, cast.round
        );
        self.casts.held.insert(
            cast.file,
            Held {
                own: cast.own,
                fill_due: None,
                asked_ms: 0,
                heard_ms: 0,
                next: FILL_FROM,
                fills: 0,
            },
        );
        self.set(ALL, cast.id, MessageState::Sent, None, Some(&why), now_ms);
    }

    /// Repairs whose moment came, unless another station asked as many.
    fn due_repairs(&mut self, timer: u64) -> Vec<Out> {
        let store = self.journal().store();
        // a repair that nothing of the file answered: asked again, at a moment of its own
        let unanswered: Vec<[u8; FILE_ID_BYTES]> = self
            .casts
            .catching
            .iter()
            .filter(|(_, c)| {
                !c.done
                    && c.repair_due.is_none()
                    && c.repairs < REPAIRS_MOST
                    && c.asked_ms
                        .is_some_and(|at| timer >= at + REPAIR_UNANSWERED_MS)
            })
            .map(|(file, _)| *file)
            .collect();
        if !unanswered.is_empty() {
            self.casts.stir(store, timer);
        }
        for file in unanswered {
            let jitter = self.casts.draw(AGAIN_SPREAD_MS);
            if let Some(catch) = self.casts.catching.get_mut(&file) {
                catch.asked_ms = None;
                let need = catch
                    .decoder
                    .as_ref()
                    .map_or(1, |d| u16::try_from(d.needs()).unwrap_or(u16::MAX));
                catch.heard_need = 0;
                catch.repair_due = Some((timer + jitter, need.max(1)));
            }
        }
        let mut outs = Vec::new();
        for (file, catch) in &mut self.casts.catching {
            if catch.done {
                continue;
            }
            // pieces and no seal a minute past the first round's end (or the last piece, while
            // the round's pace is unknown): ask anyway, once
            if catch.repair_due.is_none()
                && catch.sealed_ms.is_none()
                && catch.repairs == 0
                && catch.heard_ms > 0
                && timer >= catch.heard_ms + UNSEALED_MS
                && catch
                    .round_end()
                    .is_none_or(|end| timer >= end + UNSEALED_MS)
            {
                let need = catch
                    .decoder
                    .as_ref()
                    .map_or(1, |d| u16::try_from(d.needs()).unwrap_or(u16::MAX));
                catch.repair_due = Some((timer, need.max(1)));
                catch.sealed_ms = Some(timer);
            }
            let Some((due, need)) = catch.repair_due else {
                continue;
            };
            if timer < due {
                continue;
            }
            catch.repair_due = None;
            if catch.heard_need >= need || catch.repairs >= REPAIRS_MOST {
                continue;
            }
            catch.repairs += 1;
            catch.asked_ms = Some(timer);
            if let Some(frame) = records::repair(*file, need)
                .ok()
                .and_then(|r| frame_of(store, vec![r]))
            {
                outs.push(Out::Datagram(Outgoing {
                    frame,
                    reference: None,
                    slot: None,
                }));
            }
        }
        outs
    }

    /// Fills whose moment came, unless the sender answered the repair.
    fn due_fills(&mut self, timer: u64) -> Vec<Out> {
        let store = self.journal().store();
        let mut outs = Vec::new();
        let mut indexes = Vec::new();
        for (file, held) in &mut self.casts.held {
            let Some((due, n)) = held.fill_due else {
                continue;
            };
            if timer < due {
                continue;
            }
            held.fill_due = None;
            if held.heard_ms > held.asked_ms || held.fills >= ROUNDS {
                continue;
            }
            held.fills += 1;
            indexes.push((*file, n));
        }
        for (file, n) in indexes {
            let jump = self.casts.draw(1 << 20);
            let Some(held) = self.casts.held.get_mut(&file) else {
                continue;
            };
            held.next = held
                .next
                .max(FILL_FROM)
                .saturating_add(u32::try_from(jump).unwrap_or(0));
            for _ in 0..n.min(FILL_MOST) {
                let index = held.next;
                held.next = held.next.saturating_add(1);
                let bytes = coding::make_piece(&held.own, index);
                if let Some(frame) = records::piece(file, index, &bytes)
                    .ok()
                    .and_then(|r| frame_of(store, vec![r]))
                {
                    outs.push(Out::Datagram(Outgoing {
                        frame,
                        reference: None,
                        slot: None,
                    }));
                }
            }
            let piece = held.own.first().map_or(0, Vec::len);
            if let (Ok(pieces), Ok(piece)) = (u16::try_from(held.own.len()), u16::try_from(piece))
                && let Some(frame) = (Seal {
                    file,
                    pieces,
                    piece,
                    sent: 0,
                    window_ds: WINDOW_DS,
                })
                .record()
                .ok()
                .and_then(|r| frame_of(store, vec![r]))
            {
                outs.push(Out::Datagram(Outgoing {
                    frame,
                    reference: None,
                    slot: None,
                }));
            }
        }
        outs
    }

    /// A broadcast file's record heard: a seal, a repair or a piece.
    pub(super) fn heard_cast_record(&mut self, record: &Record, now_ms: u64) {
        let timer = self.timer_ms(now_ms);
        match record.known_kind() {
            Some(records::Kind::Piece) => {
                let Ok((file, index, bytes)) = records::read_piece(record) else {
                    return;
                };
                let bytes = bytes.to_vec();
                if let Some(held) = self.casts.held.get_mut(&file) {
                    held.heard_ms = timer;
                }
                let catch = self.casts.catching.entry(file).or_default();
                catch.heard_piece(index, timer);
                if catch.done {
                    return;
                }
                if catch.decoder.is_none()
                    && let Some(size) = catch.size
                {
                    let k = usize::try_from(size.div_ceil(bytes.len() as u64)).unwrap_or(0);
                    catch.decoder = Decoder::new(k, bytes.len());
                }
                match &mut catch.decoder {
                    Some(decoder) => {
                        decoder.add(index, &bytes);
                    }
                    None => {
                        if catch.early.len() < coding::MAX_PIECES * 2 {
                            catch.early.push((index, bytes));
                        }
                    }
                }
                self.settle_catch(file, now_ms);
            }
            Some(records::Kind::Seal) => {
                let Ok(seal) = Seal::read(record) else {
                    return;
                };
                if let Some(held) = self.casts.held.get_mut(&seal.file) {
                    held.heard_ms = timer;
                }
                if self.casts.sending.iter().any(|c| c.file == seal.file) {
                    return;
                }
                let window = ms_of_ds(seal.window_ds);
                let store = self.journal().store();
                self.casts.stir(store, now_ms);
                let jitter = self.casts.draw(window * 7 / 10);
                let catch = self.casts.catching.entry(seal.file).or_default();
                catch.heard_ms = timer;
                catch.asked_ms = None;
                catch.sealed_ms = Some(timer);
                catch.heard_need = 0;
                if catch.done {
                    return;
                }
                if catch.decoder.is_none() {
                    catch.decoder = Decoder::new(usize::from(seal.pieces), usize::from(seal.piece));
                }
                self.settle_catch(seal.file, now_ms);
                let Some(catch) = self.casts.catching.get_mut(&seal.file) else {
                    return;
                };
                if catch.done {
                    return;
                }
                let need = catch
                    .decoder
                    .as_ref()
                    .map_or(usize::from(seal.pieces), Decoder::needs);
                if need > 0 {
                    catch.repair_due =
                        Some((timer + jitter, u16::try_from(need).unwrap_or(u16::MAX)));
                }
            }
            Some(records::Kind::Repair) => {
                let Ok((file, need)) = records::read_repair(record) else {
                    return;
                };
                if let Some(cast) = self.casts.sending.iter_mut().find(|c| c.file == file) {
                    cast.need = cast.need.max(need);
                    return;
                }
                if let Some(catch) = self.casts.catching.get_mut(&file) {
                    catch.heard_need = catch.heard_need.max(need);
                }
                if let Some(held) = self.casts.held.get_mut(&file)
                    && held.fill_due.is_none()
                {
                    held.asked_ms = timer;
                    held.fill_due = Some((
                        timer + ms_of_ds(WINDOW_DS) + WINDOW_SLACK_MS + FILL_QUIET_MS,
                        answer_to(need),
                    ));
                }
            }
            _ => {}
        }
    }

    /// A broadcast file's offer heard, under the message it became in [`ALL`].
    pub(super) fn cast_offered(&mut self, message: &Message, now_ms: u64) {
        let Some(file) = &message.file else {
            return;
        };
        let Some(sha) = super::forms::unhex(&file.sha256)
            .and_then(|b| <[u8; SHA256_BYTES]>::try_from(b.as_slice()).ok())
        else {
            return;
        };
        let id = records::file_id(&sha);
        let catch = self.casts.catching.entry(id).or_default();
        catch.id = Some(message.id);
        catch.size = Some(file.size);
        catch.sha256 = Some(sha);
        if catch.decoder.is_none()
            && let Some((_, first)) = catch.early.first()
        {
            let k = usize::try_from(file.size.div_ceil(first.len() as u64)).unwrap_or(0);
            catch.decoder = Decoder::new(k, first.len());
        }
        self.settle_catch(id, now_ms);
    }

    /// Feed a catch its early pieces once it can decode them, and keep the file once whole.
    fn settle_catch(&mut self, file: [u8; FILE_ID_BYTES], now_ms: u64) {
        let Some(catch) = self.casts.catching.get_mut(&file) else {
            return;
        };
        if let Some(decoder) = &mut catch.decoder {
            for (index, bytes) in catch.early.drain(..) {
                decoder.add(index, &bytes);
            }
        }
        let (Some(id), Some(size), Some(sha), Some(decoder)) =
            (catch.id, catch.size, catch.sha256, catch.decoder.as_ref())
        else {
            return;
        };
        let rank = decoder.rank();
        let piece = decoder.piece();
        if decoder.needs() > 0 {
            let done = u64::try_from(rank * piece).unwrap_or(0).min(size);
            if let Some(message) = self
                .journal()
                .conversation(ALL)
                .and_then(|c| c.message(Dir::In, id))
                .cloned()
                && let Some(info) = message.file.clone()
                && info.done != done
            {
                let _ =
                    self.journal_mut()
                        .set_file(ALL, Dir::In, id, FileInfo { done, ..info }, false);
            }
            return;
        }
        let Some(bytes) = usize::try_from(size).ok().and_then(|s| decoder.file(s)) else {
            return;
        };
        let own = coding::pieces_of(&bytes, piece);
        catch.done = true;
        catch.repair_due = None;
        let Some(message) = self
            .journal()
            .conversation(ALL)
            .and_then(|c| c.message(Dir::In, id))
            .cloned()
        else {
            return;
        };
        let Some(info) = message.file.clone() else {
            return;
        };
        let source = message.from.clone().unwrap_or_default();
        let info = if sha256_of(&bytes) == sha {
            let key = format!("partial/bc-{}-{}", callsign_part(&source), hex(&file));
            let path = self.files.write(&key, &bytes).ok().and_then(|()| {
                self.files
                    .settle(&key, &callsign_part(&source), &info.name)
                    .ok()
            });
            if let Some(own) = own {
                self.casts.held.insert(
                    file,
                    Held {
                        own,
                        fill_due: None,
                        asked_ms: 0,
                        heard_ms: 0,
                        next: FILL_FROM,
                        fills: 0,
                    },
                );
            }
            FileInfo {
                state: FileState::Complete,
                done: size,
                path,
                ..info
            }
        } else {
            FileInfo {
                state: FileState::Corrupt,
                done: 0,
                mismatches: info.mismatches.saturating_add(1),
                ..info
            }
        };
        if let Some(changed) = self.journal_mut().set_file(ALL, Dir::In, id, info, true) {
            self.changed.push(changed);
        }
        let _ = now_ms;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::Journal;
    use crate::chat::datagram::HeardDatagram;

    const PIECE: usize = 40;

    fn station(call: &str) -> Station {
        Station {
            callsigns: vec![call.to_owned()],
            may_answer: true,
        }
    }

    fn frames(outs: Vec<Out>) -> Vec<Outgoing> {
        outs.into_iter()
            .filter_map(|o| match o {
                Out::Datagram(d) => Some(d),
                _ => None,
            })
            .collect()
    }

    fn heard(source: &str, out: &Outgoing) -> HeardDatagram {
        HeardDatagram {
            source: source.to_owned(),
            frame: out.frame.clone(),
            snr_db: 0.0,
            end_s: 0.0,
        }
    }

    fn file(size: usize) -> Vec<u8> {
        (0..size).map(|i| (i * 31 + 7) as u8).collect()
    }

    /// The file `chat` holds from every station, if whole.
    fn caught(chat: &Chat) -> Option<Vec<u8>> {
        let message = chat
            .journal()
            .conversation(ALL)?
            .messages
            .iter()
            .find(|m| m.dir == Dir::In && m.file.is_some())?;
        let info = message.file.as_ref()?;
        if info.state != FileState::Complete {
            return None;
        }
        chat.files.read(info.path.as_ref()?).ok()
    }

    /// One sender and `losses.len()` listeners, listener `i` losing a datagram when
    /// `losses[i](n)` says so, `n` the datagram's number on the air. Returns the datagrams on
    /// the air: the first round's, and all after.
    fn run(
        bytes: &[u8],
        losses: &[&dyn Fn(usize) -> bool],
        minutes: u64,
    ) -> (Vec<Chat>, usize, usize) {
        let mut sender = Chat::new(Journal::in_memory(1));
        let mut listeners: Vec<Chat> = (0..losses.len())
            .map(|i| Chat::new(Journal::in_memory(10 + u32::try_from(i).unwrap())))
            .collect();
        let calls: Vec<String> = (0..losses.len()).map(|i| format!("N{i}")).collect();
        let (_, outs) = sender
            .send_broadcast_file("plan.txt", "text/plain", bytes, 0, PIECE, 0)
            .unwrap();
        let mut air: VecDeque<(String, Outgoing)> = frames(outs)
            .into_iter()
            .map(|o| ("W4EOC".to_owned(), o))
            .collect();
        let mut n = 0;
        let mut first_round = None;
        let mut now = 0u64;
        while now < minutes * 60_000 {
            if let Some((source, out)) = air.pop_front() {
                now += 6_000;
                for (i, listener) in listeners.iter_mut().enumerate() {
                    if calls[i] == source || losses[i](n) {
                        continue;
                    }
                    let back =
                        listener.heard_datagram(&heard(&source, &out), &station(&calls[i]), now);
                    air.extend(frames(back).into_iter().map(|o| (calls[i].clone(), o)));
                }
                if source != "W4EOC" {
                    sender.heard_datagram(&heard(&source, &out), &station("W4EOC"), now);
                }
                n += 1;
                if let Some(reference) = &out.reference {
                    let more = sender.broadcast_report(reference, true, now);
                    air.extend(frames(more).into_iter().map(|o| ("W4EOC".to_owned(), o)));
                }
                continue;
            }
            if first_round.is_none() {
                first_round = Some(n);
            }
            now += 1_000;
            let more = sender.tick_broadcast(&station("W4EOC"), now);
            air.extend(frames(more).into_iter().map(|o| ("W4EOC".to_owned(), o)));
            for (i, listener) in listeners.iter_mut().enumerate() {
                let more = listener.tick_broadcast(&station(&calls[i]), now);
                air.extend(frames(more).into_iter().map(|o| (calls[i].clone(), o)));
            }
        }
        let mut all = vec![sender];
        all.extend(listeners);
        (all, first_round.unwrap_or(n), n)
    }

    #[test]
    fn every_listener_gets_the_file_whatever_pieces_it_lost() {
        let bytes = file(1_000);
        let none = |_: usize| false;
        let some = |n: usize| n % 7 == 3;
        let many = |n: usize| n % 3 == 1;
        let (chats, first, all) = run(&bytes, &[&none, &some, &many], 30);
        for listener in &chats[1..] {
            assert_eq!(caught(listener).as_deref(), Some(bytes.as_slice()));
        }
        let sent = chats[0]
            .journal()
            .conversation(ALL)
            .unwrap()
            .messages
            .iter()
            .find(|m| m.dir == Dir::Out)
            .unwrap()
            .state;
        assert_eq!(sent, MessageState::Sent);
        assert!(
            all > first,
            "a listener that lost a third asks for more: {first} then {all}"
        );
    }

    #[test]
    fn a_round_with_nothing_lost_asks_for_nothing_more() {
        let bytes = file(400);
        let none = |_: usize| false;
        let (chats, first, all) = run(&bytes, &[&none, &none], 20);
        for listener in &chats[1..] {
            assert_eq!(caught(listener).as_deref(), Some(bytes.as_slice()));
        }
        assert_eq!(first, all, "nothing more went after the first round");
    }

    #[test]
    fn a_listener_that_missed_the_offer_takes_it_from_the_seal() {
        let bytes = file(300);
        let no_offer = |n: usize| n == 0;
        let (chats, ..) = run(&bytes, &[&no_offer], 20);
        assert_eq!(caught(&chats[1]).as_deref(), Some(bytes.as_slice()));
    }

    #[test]
    fn nothing_is_asked_while_suspended() {
        let bytes = file(600);
        let mut listener = Chat::new(Journal::in_memory(5));
        let mut sender = Chat::new(Journal::in_memory(1));
        let (_, outs) = sender
            .send_broadcast_file("a.bin", "", &bytes, 0, PIECE, 0)
            .unwrap();
        let mut outs = frames(outs);
        let mut now = 0;
        let mut seal_heard = false;
        listener.suspend(true, 0);
        while let Some(out) = outs.pop() {
            now += 6_000;
            // only the offer and the seal come through
            if out.reference.as_deref().is_some_and(|r| !r.ends_with(":p")) {
                seal_heard |= out.reference.as_deref().is_some_and(|r| r.ends_with(":s"));
                let _ = listener.heard_datagram(&heard("W4EOC", &out), &station("N0"), now);
            }
            if let Some(reference) = &out.reference {
                outs.extend(frames(sender.broadcast_report(reference, true, now)));
            }
        }
        assert!(seal_heard);
        for t in 0..120 {
            let more = listener.tick_broadcast(&station("N0"), now + t * 1_000);
            assert!(frames(more).is_empty(), "a repair went while suspended");
        }
    }

    /// The sender's first round, as frames in order: offer, pieces, seal.
    fn first_round(bytes: &[u8]) -> Vec<Outgoing> {
        let mut sender = Chat::new(Journal::in_memory(1));
        let (_, outs) = sender
            .send_broadcast_file("a.bin", "", bytes, 0, PIECE, 0)
            .unwrap();
        let mut queue: VecDeque<Outgoing> = frames(outs).into();
        let mut all = Vec::new();
        while let Some(out) = queue.pop_front() {
            if let Some(reference) = &out.reference {
                queue.extend(frames(sender.broadcast_report(reference, true, 0)));
            }
            all.push(out);
        }
        all
    }

    fn is(out: &Outgoing, tag: char) -> bool {
        out.reference
            .as_deref()
            .and_then(reference_of)
            .is_some_and(|(_, t)| t == tag)
    }

    #[test]
    fn the_windows_milliseconds_are_its_tenths() {
        assert_eq!(WINDOW_DS_MS, ms_of_ds(WINDOW_DS));
    }

    #[test]
    fn listeners_hearing_one_seal_ask_at_moments_of_their_own() {
        // every listener had drawn from the same start, so their repairs keyed together
        let round = first_round(&file(600));
        let mut moments = Vec::new();
        for store in [10, 11, 12, 13] {
            let mut listener = Chat::new(Journal::in_memory(store));
            let mut now = 0;
            let mut asked = None;
            for out in round.iter().filter(|o| !is(o, 'p')) {
                now += 6_000;
                let _ = listener.heard_datagram(&heard("W4EOC", out), &station("N0"), now);
            }
            for t in 0..40 {
                if !frames(listener.tick_broadcast(&station("N0"), now + t * 1_000)).is_empty() {
                    asked = Some(t);
                    break;
                }
            }
            moments.push(asked.expect("a listener short at the seal asks"));
        }
        moments.sort_unstable();
        moments.dedup();
        assert!(moments.len() >= 3, "four listeners asked at {moments:?}");
    }

    #[test]
    fn a_repair_nothing_answers_is_asked_again() {
        let round = first_round(&file(600));
        let mut listener = Chat::new(Journal::in_memory(10));
        let mut now = 0;
        for out in round.iter().filter(|o| !is(o, 'p')) {
            now += 6_000;
            let _ = listener.heard_datagram(&heard("W4EOC", out), &station("N0"), now);
        }
        let mut asks = Vec::new();
        for t in 0..600 {
            if !frames(listener.tick_broadcast(&station("N0"), now + t * 1_000)).is_empty() {
                asks.push(t);
            }
        }
        assert_eq!(asks.len(), usize::from(REPAIRS_MOST), "asked at {asks:?}");
        for pair in asks.windows(2) {
            assert!(
                pair[1] - pair[0] >= REPAIR_UNANSWERED_MS / 1_000,
                "asked at {asks:?}"
            );
        }
    }

    #[test]
    fn a_listener_short_of_the_seal_waits_out_the_round() {
        // a listener that hears the round's first pieces, then nothing, keys no repair over
        // the sender's round: it waits for the round's end at the pieces' pace
        let round = first_round(&file(1_000));
        let pieces = round.iter().filter(|o| is(o, 'p')).count();
        let mut listener = Chat::new(Journal::in_memory(10));
        let mut now = 0;
        for out in round.iter().take(6) {
            now += 6_000;
            let _ = listener.heard_datagram(&heard("W4EOC", out), &station("N0"), now);
        }
        let end = 6_000 * u64::try_from(pieces + 2).unwrap();
        let mut asked = None;
        for t in 0..1_200 {
            let at = now + t * 1_000;
            if !frames(listener.tick_broadcast(&station("N0"), at)).is_empty() {
                asked = Some(at);
                break;
            }
        }
        let asked = asked.expect("it asks once the round is over");
        assert!(
            asked >= end + UNSEALED_MS - 12_000,
            "asked at {asked} ms, round ends near {end}"
        );
    }

    #[test]
    fn a_reference_reads_back() {
        assert_eq!(reference_of(&reference(42, 's')), Some((42, 's')));
        assert_eq!(reference_of("chat-dg:ALL:3"), None);
    }
}
