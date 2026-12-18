//! The record format, version 1 (ADR-0154): the port of `aether_model.chat.records`.
//!
//! A record is a header byte (the kind in the high four bits; the precedence, "an acknowledgement
//! by a person is asked" and "refers to a message" in the low four), the counter as a varint of
//! one to three bytes, the payload's length as a varint of one or two bytes, and the payload.
//! Varints are minimal unsigned LEB128. A receiver steps over a kind it does not know by its
//! length.

use std::fmt;

/// The record format this crate reads and writes.
pub const VERSION: u8 = 1;
/// A counter's varint is at most three bytes.
pub const COUNTER_BYTES: usize = 3;
/// A length's varint is at most two bytes.
pub const LENGTH_BYTES: usize = 2;
/// A file's size or an offset in it is at most five bytes.
pub const OFFSET_BYTES: usize = 5;
/// The largest counter: 2 097 151 messages a store.
pub const MAX_COUNTER: u32 = (1 << (7 * COUNTER_BYTES)) - 1;
/// The longest payload: 16 383 bytes.
pub const MAX_LENGTH: usize = (1 << (7 * LENGTH_BYTES)) - 1;
/// The largest size or offset.
pub const MAX_OFFSET: u64 = (1 << (7 * OFFSET_BYTES)) - 1;
/// Header flag: an acknowledgement by a person is asked.
pub const FLAG_ACK_ASKED: u8 = 0x04;
/// Header flag: the payload starts with the counter of the message this record refers to.
pub const FLAG_REFERS: u8 = 0x08;
/// A form's template is named by 8 bytes of SHA-256 of its CBOR (`RadioPost`'s RP-2 §8).
pub const FINGERPRINT_BYTES: usize = 8;
/// A SHA-256.
pub const SHA256_BYTES: usize = 32;
/// The datagram frame type that carries chat (ADR-0156). KISS clients never see it.
pub const FRAME_TYPE: u8 = 3;
/// The longest callsign a chat datagram is addressed to.
pub const MAX_TO: usize = 10;
/// A check-in's flag: the station has traffic to pass.
pub const CHECKIN_TRAFFIC: u8 = 0x01;
/// A check-in's flag: some of its traffic is priority or emergency.
pub const CHECKIN_PRIORITY_TRAFFIC: u8 = 0x02;
/// An acknowledgement's flag (ADR-0161): the message it refers to is one of the receiver's
/// broadcasts, named by its counter there, not a message to the sender.
pub const ACK_OF_BROADCAST: u8 = 0x80;
/// A task record's flag (ADR-0161): the task it refers to is one the sender assigned, named by
/// the sender's counter; without it, the task is one the receiver assigned.
pub const TASK_BY_SENDER: u8 = 0x80;

/// Why bytes could not be read or a record could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// More bytes are needed before the record can be read.
    Incomplete,
    /// The bytes are not a record of this format: a stream cannot be read past them.
    Malformed(&'static str),
    /// A record this format cannot carry was asked to be written.
    Invalid(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => f.write_str("more bytes are needed"),
            Self::Malformed(why) => write!(f, "malformed: {why}"),
            Self::Invalid(why) => write!(f, "cannot be written: {why}"),
        }
    }
}

impl std::error::Error for Error {}

/// A record's kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// What a station says first in a session.
    Greeting = 0,
    /// Words.
    Text = 1,
    /// "I hold every message of your store up to …".
    Receipt = 2,
    /// A person's acknowledgement of a message.
    Ack = 3,
    /// A form by its template's fingerprint.
    Form = 4,
    /// A file offered.
    FileOffer = 5,
    /// A piece of an offered file.
    FileData = 6,
    /// The end of an offered file.
    FileEnd = 7,
    /// The end of a round of a broadcast file (ADR-0160).
    Seal = 8,
    /// A listener's count of the pieces of a broadcast file it still needs (ADR-0160).
    Repair = 9,
    /// A station's status.
    Status = 10,
    /// A check-in to a net.
    CheckIn = 11,
    /// A task and its state.
    Task = 12,
    /// Net control's roll call: the stations to answer, in order, and their slots (ADR-0158).
    RollCall = 13,
    /// A coded piece of a broadcast file (ADR-0160).
    Piece = 14,
}

impl Kind {
    /// The kind a header's high nibble names, if this version knows it.
    #[must_use]
    pub const fn of(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::Greeting,
            1 => Self::Text,
            2 => Self::Receipt,
            3 => Self::Ack,
            4 => Self::Form,
            5 => Self::FileOffer,
            6 => Self::FileData,
            7 => Self::FileEnd,
            8 => Self::Seal,
            9 => Self::Repair,
            10 => Self::Status,
            11 => Self::CheckIn,
            12 => Self::Task,
            13 => Self::RollCall,
            14 => Self::Piece,
            _ => return None,
        })
    }

    /// Whether records of this kind are messages: numbered from 1, kept until a receipt covers
    /// them.
    #[must_use]
    pub const fn is_message(self) -> bool {
        matches!(
            self,
            Self::Text
                | Self::Ack
                | Self::Form
                | Self::FileOffer
                | Self::Status
                | Self::CheckIn
                | Self::Task
                | Self::RollCall
        )
    }

    const fn unnumbered(self) -> bool {
        matches!(
            self,
            Self::Greeting | Self::Receipt | Self::Seal | Self::Repair | Self::Piece
        )
    }

    const fn of_an_offer(self) -> bool {
        matches!(self, Self::FileData | Self::FileEnd)
    }
}

/// The four precedences, lowest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Precedence {
    /// Routine.
    Routine = 0,
    /// Health and welfare.
    Welfare = 1,
    /// Priority.
    Priority = 2,
    /// Emergency.
    Emergency = 3,
}

impl Precedence {
    /// The precedence two bits name.
    #[must_use]
    pub const fn of(bits: u8) -> Self {
        match bits & 0x03 {
            0 => Self::Routine,
            1 => Self::Welfare,
            2 => Self::Priority,
            _ => Self::Emergency,
        }
    }
}

/// A person's acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AckKind {
    /// Received.
    Received = 1,
    /// Understood.
    Understood = 2,
    /// Will do.
    WillDo = 3,
    /// Unable.
    Unable = 4,
}

/// Why a file ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FileEnd {
    /// All of it went.
    Complete = 0,
    /// The sender stopped.
    Cancelled = 1,
    /// The receiver will not take it.
    Refused = 2,
}

/// A station's status, as a net control station keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    /// Available.
    Available = 1,
    /// Busy.
    Busy = 2,
    /// On an assignment.
    OnAssignment = 3,
    /// Away.
    Away = 4,
    /// Needs assistance.
    NeedsAssistance = 5,
    /// Leaving the net.
    Closing = 6,
}

/// A task's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum TaskState {
    /// Assigned.
    Assigned = 1,
    /// Accepted.
    Accepted = 2,
    /// Done.
    Done = 3,
    /// Cancelled.
    Cancelled = 4,
    /// Unable.
    Unable = 5,
}

// ── varints ────────────────────────────────────────────────────────────

/// `value` as minimal unsigned LEB128 in at most `max_bytes` bytes.
///
/// # Errors
/// If it does not fit.
pub fn encode_varint(value: u64, max_bytes: usize) -> Result<Vec<u8>, Error> {
    if max_bytes < 9 && value >= 1 << (7 * max_bytes) {
        return Err(Error::Invalid("a value too large for its varint"));
    }
    let mut out = Vec::with_capacity(max_bytes);
    let mut rest = value;
    loop {
        let byte = (rest & 0x7F) as u8;
        rest >>= 7;
        if rest == 0 {
            out.push(byte);
            return Ok(out);
        }
        out.push(byte | 0x80);
    }
}

/// The varint at `pos` and the position after it.
///
/// # Errors
/// [`Error::Incomplete`] when the data ends inside it, [`Error::Malformed`] when it runs past
/// `max_bytes` or is not minimal.
pub fn decode_varint(data: &[u8], pos: usize, max_bytes: usize) -> Result<(u64, usize), Error> {
    let mut value = 0u64;
    for i in 0..max_bytes {
        let Some(&byte) = data.get(pos + i) else {
            return Err(Error::Incomplete);
        };
        value |= u64::from(byte & 0x7F) << (7 * i);
        if byte & 0x80 == 0 {
            if byte == 0 && i > 0 {
                return Err(Error::Malformed("a varint that is not minimal"));
            }
            return Ok((value, pos + i + 1));
        }
    }
    Err(Error::Malformed("a varint longer than its limit"))
}

fn varint_whole(data: &[u8], pos: usize, max_bytes: usize) -> Result<(u64, usize), Error> {
    decode_varint(data, pos, max_bytes).map_err(|e| match e {
        Error::Incomplete => Error::Malformed("a payload that ends inside a varint"),
        other => other,
    })
}

fn counter_of(value: u64) -> u32 {
    // a three-byte varint holds 21 bits
    u32::try_from(value).unwrap_or(u32::MAX)
}

// ── records ────────────────────────────────────────────────────────────

/// One record. `payload` is what follows the referred counter, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// The kind's code, 0–15 (13–15 are not known to this version and are stepped over).
    pub kind: u8,
    /// The message's counter; 0 for a greeting or a receipt; the offer's for file data.
    pub counter: u32,
    /// The payload after the referred counter.
    pub payload: Vec<u8>,
    /// The precedence, 0–3.
    pub precedence: u8,
    /// An acknowledgement by a person is asked.
    pub ack_asked: bool,
    /// The counter of the message this record refers to.
    pub refers: Option<u32>,
}

impl Record {
    /// A record of `kind` with `counter` and `payload`, routine, referring to nothing.
    #[must_use]
    pub fn new(kind: Kind, counter: u32, payload: Vec<u8>) -> Self {
        Self {
            kind: kind as u8,
            counter,
            payload,
            precedence: 0,
            ack_asked: false,
            refers: None,
        }
    }

    /// The same record at another precedence.
    #[must_use]
    pub fn with_precedence(mut self, precedence: Precedence) -> Self {
        self.precedence = precedence as u8;
        self
    }

    /// The same record with an acknowledgement by a person asked.
    #[must_use]
    pub fn asking_ack(mut self) -> Self {
        self.ack_asked = true;
        self
    }

    /// The same record referring to the other station's message `counter`.
    #[must_use]
    pub fn referring_to(mut self, counter: u32) -> Self {
        self.refers = Some(counter);
        self
    }

    /// The kind, if this version knows it.
    #[must_use]
    pub const fn known_kind(&self) -> Option<Kind> {
        Kind::of(self.kind)
    }

    /// Whether this record is a message.
    #[must_use]
    pub fn is_message(&self) -> bool {
        self.known_kind().is_some_and(Kind::is_message)
    }

    /// The record's bytes.
    ///
    /// # Errors
    /// If the kind, precedence, counter, reference or length is one the format cannot carry.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.kind > 15 {
            return Err(Error::Invalid("a kind is four bits"));
        }
        if self.precedence > 3 {
            return Err(Error::Invalid("a precedence is two bits"));
        }
        check_counter(self.kind, self.counter).map_err(|e| match e {
            Error::Malformed(why) => Error::Invalid(why),
            other => other,
        })?;
        let mut flags = self.precedence;
        let mut body = Vec::with_capacity(self.payload.len() + 3);
        if self.ack_asked {
            flags |= FLAG_ACK_ASKED;
        }
        match self.refers {
            Some(0) => {
                return Err(Error::Invalid(
                    "a record refers to a message, whose counter is at least 1",
                ));
            }
            Some(refers) => {
                flags |= FLAG_REFERS;
                body.extend(encode_varint(u64::from(refers), COUNTER_BYTES)?);
            }
            None if self.kind == Kind::Ack as u8 => {
                return Err(Error::Invalid(
                    "an acknowledgement refers to the message it acknowledges",
                ));
            }
            None => {}
        }
        body.extend(&self.payload);
        if body.len() > MAX_LENGTH {
            return Err(Error::Invalid("a record carries at most 16 383 bytes"));
        }
        let mut out = vec![(self.kind << 4) | flags];
        out.extend(encode_varint(u64::from(self.counter), COUNTER_BYTES)?);
        out.extend(encode_varint(body.len() as u64, LENGTH_BYTES)?);
        out.extend(body);
        Ok(out)
    }
}

fn check_counter(kind: u8, counter: u32) -> Result<(), Error> {
    if counter > MAX_COUNTER {
        return Err(Error::Malformed("a counter past its limit"));
    }
    match Kind::of(kind) {
        Some(k) if k.unnumbered() && counter != 0 => Err(Error::Malformed(
            "a greeting's, receipt's or broadcast file record's counter is 0",
        )),
        Some(k) if (k.is_message() || k.of_an_offer()) && counter == 0 => Err(Error::Malformed(
            "a message's or file's counter is at least 1",
        )),
        _ => Ok(()),
    }
}

/// The record at `pos` and the position after it.
///
/// # Errors
/// [`Error::Incomplete`] when `data` ends inside the record, [`Error::Malformed`] when the bytes
/// are not a record.
pub fn read_record(data: &[u8], pos: usize) -> Result<(Record, usize), Error> {
    let Some(&header) = data.get(pos) else {
        return Err(Error::Incomplete);
    };
    let kind = header >> 4;
    let flags = header & 0x0F;
    let (counter, at) = decode_varint(data, pos + 1, COUNTER_BYTES)?;
    let (length, at) = decode_varint(data, at, LENGTH_BYTES)?;
    let end = at + usize::try_from(length).unwrap_or(usize::MAX);
    if end > data.len() {
        return Err(Error::Incomplete);
    }
    let counter = counter_of(counter);
    check_counter(kind, counter)?;
    let mut body = &data[at..end];
    let mut refers = None;
    if flags & FLAG_REFERS != 0 {
        let (value, used) = varint_whole(body, 0, COUNTER_BYTES)?;
        if value == 0 {
            return Err(Error::Malformed("a record that refers to counter 0"));
        }
        refers = Some(counter_of(value));
        body = &body[used..];
    } else if kind == Kind::Ack as u8 {
        return Err(Error::Malformed(
            "an acknowledgement that refers to nothing",
        ));
    }
    Ok((
        Record {
            kind,
            counter,
            payload: body.to_vec(),
            precedence: flags & 0x03,
            ack_asked: flags & FLAG_ACK_ASKED != 0,
            refers,
        },
        end,
    ))
}

/// Every record in `data`, which must end where a record ends.
///
/// # Errors
/// [`Error::Malformed`] when a record is, or the data ends inside one.
pub fn read_all(data: &[u8]) -> Result<Vec<Record>, Error> {
    let mut out = Vec::new();
    let mut pos = 0;
    while pos < data.len() {
        let (record, next) = read_record(data, pos).map_err(|e| match e {
            Error::Incomplete => Error::Malformed("bytes that end inside a record"),
            other => other,
        })?;
        out.push(record);
        pos = next;
    }
    Ok(out)
}

/// Records out of a session's byte stream, however the link cuts it. Once a malformed record is
/// met the reader stops (ADR-0154 §2.6).
#[derive(Debug, Default, Clone)]
pub struct StreamReader {
    buffer: Vec<u8>,
    broken: bool,
}

impl StreamReader {
    /// A reader with nothing in it.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The records `data` completes.
    ///
    /// # Errors
    /// [`Error::Malformed`] at the first malformed record, and at every call after it.
    pub fn feed(&mut self, data: &[u8]) -> Result<Vec<Record>, Error> {
        if self.broken {
            return Err(Error::Malformed(
                "the stream already held a malformed record",
            ));
        }
        self.buffer.extend_from_slice(data);
        let mut out = Vec::new();
        let mut pos = 0;
        loop {
            match read_record(&self.buffer, pos) {
                Ok((record, next)) => {
                    out.push(record);
                    pos = next;
                }
                Err(Error::Incomplete) => break,
                Err(e) => {
                    self.broken = true;
                    return Err(e);
                }
            }
        }
        self.buffer.drain(..pos);
        Ok(out)
    }

    /// The records `data` completes and, once a malformed record is met, the bytes from it on:
    /// what the service shows as text (ADR-0154 §2.6). The records before it stand.
    pub fn feed_or_rest(&mut self, data: &[u8]) -> (Vec<Record>, Option<Vec<u8>>) {
        if self.broken {
            return (Vec::new(), Some(data.to_vec()));
        }
        self.buffer.extend_from_slice(data);
        let mut out = Vec::new();
        let mut pos = 0;
        loop {
            match read_record(&self.buffer, pos) {
                Ok((record, next)) => {
                    out.push(record);
                    pos = next;
                }
                Err(Error::Incomplete) => break,
                Err(_) => {
                    self.broken = true;
                    let rest = self.buffer[pos..].to_vec();
                    self.buffer.clear();
                    return (out, Some(rest));
                }
            }
        }
        self.buffer.drain(..pos);
        (out, None)
    }

    /// Bytes held for a record not yet whole.
    #[must_use]
    pub fn pending(&self) -> usize {
        self.buffer.len()
    }

    /// Whether a malformed record stopped the reader.
    #[must_use]
    pub const fn is_broken(&self) -> bool {
        self.broken
    }
}

// ── payloads ───────────────────────────────────────────────────────────

const TAG_TACTICAL: u8 = 1;
const TAG_INCIDENT: u8 = 2;
const TAG_EXERCISE: u8 = 3;

/// What a station says first in a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Greeting {
    /// The store its messages are numbered in.
    pub store: u32,
    /// The highest counter of the other station's store it holds with nothing missing below it.
    pub have_up_to: u32,
    /// The record version it speaks.
    pub version: u8,
    /// Its tactical call.
    pub tactical: Option<String>,
    /// The incident or net it works.
    pub incident: Option<String>,
    /// The exercise it is in (an empty name: an exercise all the same).
    pub exercise: Option<String>,
}

impl Greeting {
    /// A greeting of this version with no items.
    #[must_use]
    pub const fn new(store: u32, have_up_to: u32) -> Self {
        Self {
            store,
            have_up_to,
            version: VERSION,
            tactical: None,
            incident: None,
            exercise: None,
        }
    }

    /// The greeting as a record.
    ///
    /// # Errors
    /// If an item is over 255 bytes or the counter past its limit.
    pub fn record(&self) -> Result<Record, Error> {
        let mut payload = vec![self.version];
        payload.extend(self.store.to_be_bytes());
        payload.extend(encode_varint(u64::from(self.have_up_to), COUNTER_BYTES)?);
        for (tag, value) in [
            (TAG_TACTICAL, &self.tactical),
            (TAG_INCIDENT, &self.incident),
            (TAG_EXERCISE, &self.exercise),
        ] {
            if let Some(value) = value {
                let len = u8::try_from(value.len())
                    .map_err(|_| Error::Invalid("a greeting's item is at most 255 bytes"))?;
                payload.push(tag);
                payload.push(len);
                payload.extend(value.as_bytes());
            }
        }
        Ok(Record::new(Kind::Greeting, 0, payload))
    }

    /// The greeting a record carries. Items of a tag this version does not know are stepped over.
    ///
    /// # Errors
    /// If the payload is short or an item runs past it.
    pub fn read(record: &Record) -> Result<Self, Error> {
        let data = &record.payload;
        if data.len() < 5 {
            return Err(Error::Malformed(
                "a greeting shorter than its version and store",
            ));
        }
        let store = u32::from_be_bytes([data[1], data[2], data[3], data[4]]);
        let (have, mut pos) = varint_whole(data, 5, COUNTER_BYTES)?;
        let mut greeting = Self {
            store,
            have_up_to: counter_of(have),
            version: data[0],
            tactical: None,
            incident: None,
            exercise: None,
        };
        while pos < data.len() {
            let Some(&size) = data.get(pos + 1) else {
                return Err(Error::Malformed(
                    "a greeting item that runs past the record",
                ));
            };
            let end = pos + 2 + usize::from(size);
            if end > data.len() {
                return Err(Error::Malformed(
                    "a greeting item that runs past the record",
                ));
            }
            let value = String::from_utf8_lossy(&data[pos + 2..end]).into_owned();
            match data[pos] {
                TAG_TACTICAL => greeting.tactical = Some(value),
                TAG_INCIDENT => greeting.incident = Some(value),
                TAG_EXERCISE => greeting.exercise = Some(value),
                _ => {}
            }
            pos = end;
        }
        Ok(greeting)
    }
}

/// A text.
#[must_use]
pub fn text(counter: u32, words: &str) -> Record {
    Record::new(Kind::Text, counter, words.as_bytes().to_vec())
}

/// A text's words; bytes that are not UTF-8 show as replacement characters.
#[must_use]
pub fn read_text(record: &Record) -> String {
    String::from_utf8_lossy(&record.payload).into_owned()
}

/// "I hold every message of your store up to `up_to`."
///
/// # Errors
/// If `up_to` is past the counter's limit.
pub fn receipt(up_to: u32) -> Result<Record, Error> {
    Ok(Record::new(
        Kind::Receipt,
        0,
        encode_varint(u64::from(up_to), COUNTER_BYTES)?,
    ))
}

/// A datagram's receipt (ADR-0158): "I hold every message of your store up to `up_to`, and
/// your message `refers` whatever the gaps below it".
///
/// # Errors
/// If `up_to` is past the counter's limit.
pub fn receipt_for(up_to: u32, refers: u32) -> Result<Record, Error> {
    Ok(receipt(up_to)?.referring_to(refers))
}

/// The counter a receipt holds up to.
///
/// # Errors
/// If the payload is not one varint.
pub fn read_receipt(record: &Record) -> Result<u32, Error> {
    let (value, used) = varint_whole(&record.payload, 0, COUNTER_BYTES)?;
    if used != record.payload.len() {
        return Err(Error::Malformed("a receipt with bytes after its counter"));
    }
    Ok(counter_of(value))
}

/// A person's acknowledgement of the other station's message `refers`.
#[must_use]
pub fn ack(counter: u32, refers: u32, kind: AckKind, comment: &str) -> Record {
    let mut payload = vec![kind as u8];
    payload.extend(comment.as_bytes());
    Record::new(Kind::Ack, counter, payload).referring_to(refers)
}

/// An acknowledgement of the receiver's broadcast with counter `refers` there (ADR-0161).
#[must_use]
pub fn ack_of_broadcast(counter: u32, refers: u32, kind: AckKind, comment: &str) -> Record {
    let mut payload = vec![kind as u8 | ACK_OF_BROADCAST];
    payload.extend(comment.as_bytes());
    Record::new(Kind::Ack, counter, payload).referring_to(refers)
}

/// An acknowledgement's kind (as it came: one this version does not name is kept) and comment.
///
/// # Errors
/// If the payload is empty.
pub fn read_ack(record: &Record) -> Result<(u8, String), Error> {
    let Some((&kind, rest)) = record.payload.split_first() else {
        return Err(Error::Malformed("an acknowledgement without its kind"));
    };
    Ok((kind, String::from_utf8_lossy(rest).into_owned()))
}

/// A form: its template's fingerprint and its values in CBOR by field number.
#[must_use]
pub fn form(counter: u32, fingerprint: [u8; FINGERPRINT_BYTES], values: &[u8]) -> Record {
    let mut payload = fingerprint.to_vec();
    payload.extend(values);
    Record::new(Kind::Form, counter, payload)
}

/// A form's fingerprint and values.
///
/// # Errors
/// If the payload is shorter than a fingerprint.
pub fn read_form(record: &Record) -> Result<([u8; FINGERPRINT_BYTES], Vec<u8>), Error> {
    let Some(fingerprint) = record.payload.get(..FINGERPRINT_BYTES) else {
        return Err(Error::Malformed("a form shorter than its fingerprint"));
    };
    let mut fp = [0u8; FINGERPRINT_BYTES];
    fp.copy_from_slice(fingerprint);
    Ok((fp, record.payload[FINGERPRINT_BYTES..].to_vec()))
}

/// A file offered: kept as data by the receiver, never run (ADR-0157).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileOffer {
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256.
    pub sha256: [u8; SHA256_BYTES],
    /// Its media type.
    pub media_type: String,
    /// Its name.
    pub name: String,
}

impl FileOffer {
    /// The offer as a record.
    ///
    /// # Errors
    /// If the size is past its limit or the media type is not ASCII of 255 bytes at most.
    pub fn record(&self, counter: u32) -> Result<Record, Error> {
        if !self.media_type.is_ascii() {
            return Err(Error::Invalid("a media type is ASCII"));
        }
        let media = u8::try_from(self.media_type.len())
            .map_err(|_| Error::Invalid("a media type is at most 255 bytes"))?;
        let mut payload = encode_varint(self.size, OFFSET_BYTES)?;
        payload.extend(self.sha256);
        payload.push(media);
        payload.extend(self.media_type.as_bytes());
        payload.extend(self.name.as_bytes());
        Ok(Record::new(Kind::FileOffer, counter, payload))
    }

    /// The offer a record carries.
    ///
    /// # Errors
    /// If the payload ends inside a field.
    pub fn read(record: &Record) -> Result<Self, Error> {
        let data = &record.payload;
        let (size, mut pos) = varint_whole(data, 0, OFFSET_BYTES)?;
        if pos + SHA256_BYTES + 1 > data.len() {
            return Err(Error::Malformed("a file offer that ends inside its hash"));
        }
        let mut sha256 = [0u8; SHA256_BYTES];
        sha256.copy_from_slice(&data[pos..pos + SHA256_BYTES]);
        pos += SHA256_BYTES;
        let media_len = usize::from(data[pos]);
        pos += 1;
        if pos + media_len > data.len() {
            return Err(Error::Malformed(
                "a file offer that ends inside its media type",
            ));
        }
        // ASCII as the model reads it: any other byte shows as a replacement character
        let media_type = data[pos..pos + media_len]
            .iter()
            .map(|&b| {
                if b.is_ascii() {
                    char::from(b)
                } else {
                    '\u{FFFD}'
                }
            })
            .collect();
        let name = String::from_utf8_lossy(&data[pos + media_len..]).into_owned();
        Ok(Self {
            size,
            sha256,
            media_type,
            name,
        })
    }
}

/// A piece of offer `offer`'s file, at `offset`.
///
/// # Errors
/// If the offset is past its limit.
pub fn file_data(offer: u32, offset: u64, chunk: &[u8]) -> Result<Record, Error> {
    let mut payload = encode_varint(offset, OFFSET_BYTES)?;
    payload.extend(chunk);
    Ok(Record::new(Kind::FileData, offer, payload))
}

/// A piece's offset and bytes.
///
/// # Errors
/// If the payload does not start with an offset.
pub fn read_file_data(record: &Record) -> Result<(u64, Vec<u8>), Error> {
    let (offset, used) = varint_whole(&record.payload, 0, OFFSET_BYTES)?;
    Ok((offset, record.payload[used..].to_vec()))
}

/// The receiver's word that it wants offer `offer`'s file from byte `held`: file data with no
/// bytes, carrying the offer's counter in the sender's store (`docs/spec/chat-protocol.md`
/// §4.2). It accepts the offer, asks for the rest after a session dropped, and with `held`
/// equal to the size says the file came whole and its SHA-256 matched.
///
/// # Errors
/// If `held` is past its limit.
pub fn file_want(offer: u32, held: u64) -> Result<Record, Error> {
    file_data(offer, held, &[])
}

/// The end of offer `offer`'s file.
#[must_use]
pub fn file_end(offer: u32, why: FileEnd) -> Record {
    Record::new(Kind::FileEnd, offer, vec![why as u8])
}

/// Why a file ended (as it came).
///
/// # Errors
/// If the payload is not one byte.
pub fn read_file_end(record: &Record) -> Result<u8, Error> {
    match record.payload.as_slice() {
        [why] => Ok(*why),
        _ => Err(Error::Malformed("a file's end is one byte")),
    }
}

fn coded(kind: Kind, counter: u32, code: u8, words: &str) -> Record {
    let mut payload = vec![code];
    payload.extend(words.as_bytes());
    Record::new(kind, counter, payload)
}

/// A station's status.
#[must_use]
pub fn status(counter: u32, code: Status, remark: &str) -> Record {
    coded(Kind::Status, counter, code as u8, remark)
}

/// A check-in, with its flags ([`CHECKIN_TRAFFIC`], [`CHECKIN_PRIORITY_TRAFFIC`]).
#[must_use]
pub fn checkin(counter: u32, flags: u8, remark: &str) -> Record {
    coded(Kind::CheckIn, counter, flags, remark)
}

/// A task in a state.
#[must_use]
pub fn task(counter: u32, state: TaskState, words: &str) -> Record {
    coded(Kind::Task, counter, state as u8, words)
}

/// A task's new state, referring to the task it changes (ADR-0161): one the sender assigned
/// (`by_sender`) or one the receiver did.
#[must_use]
pub fn task_update(
    counter: u32,
    refers: u32,
    state: TaskState,
    by_sender: bool,
    words: &str,
) -> Record {
    let code = state as u8 | if by_sender { TASK_BY_SENDER } else { 0 };
    coded(Kind::Task, counter, code, words).referring_to(refers)
}

/// A status's, check-in's or task's leading byte and its words.
///
/// # Errors
/// If the payload is empty.
pub fn read_coded(record: &Record) -> Result<(u8, String), Error> {
    let Some((&code, rest)) = record.payload.split_first() else {
        return Err(Error::Malformed("a record without its code"));
    };
    Ok((code, String::from_utf8_lossy(rest).into_owned()))
}

// ── the roll call (ADR-0158) ──────────────────────────────────────────────

/// The most stations one roll call names.
pub const MAX_ROLL: usize = 32;

/// A roll call's times are in tenths of a second.
pub const ROLL_STEP_S: f64 = 0.1;

/// Net control's roll call: `stations` answer in this order, the first `gap_ds` tenths of a
/// second after the roll call's datagram ends, each `slot_ds` tenths after the one before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollCall {
    /// The stations, in the order they answer.
    pub stations: Vec<String>,
    /// Each station's slot, in tenths of a second: 1 to 255.
    pub slot_ds: u8,
    /// From the roll call's end to the first slot, in tenths of a second.
    pub gap_ds: u8,
}

impl RollCall {
    /// The roll call as message `counter`.
    ///
    /// # Errors
    /// No station or more than [`MAX_ROLL`], a slot of 0, or a callsign that is empty, longer
    /// than [`MAX_TO`] or not ASCII.
    pub fn record(&self, counter: u32) -> Result<Record, Error> {
        if self.stations.is_empty() || self.stations.len() > MAX_ROLL {
            return Err(Error::Invalid("a roll call names 1 to 32 stations"));
        }
        if self.slot_ds == 0 {
            return Err(Error::Invalid("a roll call's slot is 1 to 255 tenths"));
        }
        let mut payload = vec![self.gap_ds, self.slot_ds];
        for call in &self.stations {
            let raw = call.to_ascii_uppercase();
            if raw.is_empty() || raw.len() > MAX_TO || !raw.is_ascii() {
                return Err(Error::Invalid(
                    "a callsign in a roll call is 1 to 10 ASCII characters",
                ));
            }
            payload.push(raw.len() as u8);
            payload.extend(raw.as_bytes());
        }
        Ok(Record::new(Kind::RollCall, counter, payload))
    }

    /// The roll call a record carries.
    ///
    /// # Errors
    /// A payload shorter than its times, a slot of 0, a callsign that runs past the payload,
    /// is empty, longer than [`MAX_TO`] or not ASCII, or no station or more than [`MAX_ROLL`].
    pub fn read(record: &Record) -> Result<Self, Error> {
        let p = &record.payload;
        let [gap_ds, slot_ds, ..] = p[..] else {
            return Err(Error::Malformed("a roll call shorter than its times"));
        };
        if slot_ds == 0 {
            return Err(Error::Malformed("a roll call with no slot"));
        }
        let mut stations = Vec::new();
        let mut pos = 2;
        while pos < p.len() {
            let n = usize::from(p[pos]);
            if n == 0 || n > MAX_TO || pos + 1 + n > p.len() {
                return Err(Error::Malformed(
                    "a roll call's callsign runs past it, or is empty or too long",
                ));
            }
            let raw = &p[pos + 1..pos + 1 + n];
            if !raw.is_ascii() {
                return Err(Error::Malformed("a roll call's callsign that is not ASCII"));
            }
            stations.push(String::from_utf8_lossy(raw).into_owned());
            pos += 1 + n;
        }
        if stations.is_empty() || stations.len() > MAX_ROLL {
            return Err(Error::Malformed("a roll call names 1 to 32 stations"));
        }
        Ok(Self {
            stations,
            slot_ds,
            gap_ds,
        })
    }

    /// Seconds after the roll call's end at which `callsign` keys its answer; `None` when the
    /// roll call does not name it.
    #[must_use]
    pub fn slot_start_s(&self, callsign: &str) -> Option<f64> {
        let index = self
            .stations
            .iter()
            .position(|c| c.eq_ignore_ascii_case(callsign))?;
        Some(
            f64::from(u32::from(self.gap_ds) + index as u32 * u32::from(self.slot_ds))
                * ROLL_STEP_S,
        )
    }
}

// ── broadcast files (ADR-0160) ─────────────────────────────────────────────

/// A broadcast file is named by the first four bytes of its SHA-256.
pub const FILE_ID_BYTES: usize = 4;
/// The largest piece a seal may state.
pub const MAX_PIECE: usize = 4096;
/// The largest index a piece may have.
pub const MAX_INDEX: u64 = (1 << 32) - 1;
/// The longest window a seal may give, in tenths of a second.
pub const MAX_WINDOW_DS: u64 = 3000;
/// The most pieces a seal may state.
pub const MAX_SEAL_PIECES: u64 = 256;

/// The id the seal, repair and pieces of a broadcast file name it by.
#[must_use]
pub fn file_id(sha256: &[u8; SHA256_BYTES]) -> [u8; FILE_ID_BYTES] {
    let mut id = [0u8; FILE_ID_BYTES];
    id.copy_from_slice(&sha256[..FILE_ID_BYTES]);
    id
}

fn id_of(record: &Record, kind: Kind, what: &'static str) -> Result<[u8; FILE_ID_BYTES], Error> {
    if record.kind != kind as u8 {
        return Err(Error::Invalid(what));
    }
    if record.payload.len() < FILE_ID_BYTES {
        return Err(Error::Malformed(
            "a broadcast file record shorter than its file id",
        ));
    }
    let mut id = [0u8; FILE_ID_BYTES];
    id.copy_from_slice(&record.payload[..FILE_ID_BYTES]);
    Ok(id)
}

/// The end of a round of a broadcast file: the file is `pieces` pieces of `piece` bytes, its
/// sender's pieces 0 to `sent - 1` have gone, and a listener that still needs some says how many
/// within `window_ds` tenths of a second of the seal's end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seal {
    /// The file's id.
    pub file: [u8; FILE_ID_BYTES],
    /// Pieces the file is cut into, 1 to 256.
    pub pieces: u16,
    /// Bytes a piece, 1 to 4096.
    pub piece: u16,
    /// The sender's pieces sent so far.
    pub sent: u64,
    /// The window for repairs, tenths of a second, 1 to 3000.
    pub window_ds: u16,
}

impl Seal {
    /// The seal as a record.
    ///
    /// # Errors
    /// [`Error::Invalid`] for a value out of range.
    pub fn record(&self) -> Result<Record, Error> {
        if !(1..=MAX_SEAL_PIECES).contains(&u64::from(self.pieces))
            || !(1..=MAX_PIECE as u64).contains(&u64::from(self.piece))
            || self.sent > MAX_INDEX + 1
            || !(1..=MAX_WINDOW_DS).contains(&u64::from(self.window_ds))
        {
            return Err(Error::Invalid("a seal's value out of range"));
        }
        let mut payload = self.file.to_vec();
        payload.extend(encode_varint(u64::from(self.pieces), 2)?);
        payload.extend(encode_varint(u64::from(self.piece), 2)?);
        payload.extend(encode_varint(self.sent, OFFSET_BYTES)?);
        payload.extend(encode_varint(u64::from(self.window_ds), 2)?);
        Ok(Record::new(Kind::Seal, 0, payload))
    }

    /// The seal a record carries.
    ///
    /// # Errors
    /// [`Error::Malformed`] for a seal that breaks the format, [`Error::Invalid`] for another kind.
    pub fn read(record: &Record) -> Result<Self, Error> {
        let file = id_of(record, Kind::Seal, "not a seal")?;
        let p = &record.payload;
        let (pieces, pos) = varint_whole(p, FILE_ID_BYTES, 2)?;
        let (piece, pos) = varint_whole(p, pos, 2)?;
        let (sent, pos) = varint_whole(p, pos, OFFSET_BYTES)?;
        let (window, pos) = varint_whole(p, pos, 2)?;
        if pos != p.len() {
            return Err(Error::Malformed("a seal with bytes past its window"));
        }
        if !(1..=MAX_SEAL_PIECES).contains(&pieces)
            || !(1..=MAX_PIECE as u64).contains(&piece)
            || !(1..=MAX_WINDOW_DS).contains(&window)
            || sent > MAX_INDEX + 1
        {
            return Err(Error::Malformed("a seal's value out of range"));
        }
        Ok(Self {
            file,
            pieces: pieces as u16,
            piece: piece as u16,
            sent,
            window_ds: window as u16,
        })
    }
}

/// A listener still needs `needs` pieces of the file.
///
/// # Errors
/// [`Error::Invalid`] when `needs` is not 1 to 256.
pub fn repair(file: [u8; FILE_ID_BYTES], needs: u16) -> Result<Record, Error> {
    if !(1..=MAX_SEAL_PIECES).contains(&u64::from(needs)) {
        return Err(Error::Invalid("a repair asks for 1 to 256 pieces"));
    }
    let mut payload = file.to_vec();
    payload.extend(encode_varint(u64::from(needs), 2)?);
    Ok(Record::new(Kind::Repair, 0, payload))
}

/// The file and the count a repair names.
///
/// # Errors
/// [`Error::Malformed`] for a repair that breaks the format, [`Error::Invalid`] for another kind.
pub fn read_repair(record: &Record) -> Result<([u8; FILE_ID_BYTES], u16), Error> {
    let file = id_of(record, Kind::Repair, "not a repair")?;
    let (needs, pos) = varint_whole(&record.payload, FILE_ID_BYTES, 2)?;
    if pos != record.payload.len() || !(1..=MAX_SEAL_PIECES).contains(&needs) {
        return Err(Error::Malformed(
            "a repair asks for 1 to 256 pieces and says nothing more",
        ));
    }
    Ok((file, needs as u16))
}

/// Piece `index` of the file.
///
/// # Errors
/// [`Error::Invalid`] for a piece of no bytes or more than 4096.
pub fn piece(file: [u8; FILE_ID_BYTES], index: u32, data: &[u8]) -> Result<Record, Error> {
    if data.is_empty() || data.len() > MAX_PIECE {
        return Err(Error::Invalid("a piece holds 1 to 4096 bytes"));
    }
    let mut payload = file.to_vec();
    payload.extend(encode_varint(u64::from(index), OFFSET_BYTES)?);
    payload.extend(data);
    Ok(Record::new(Kind::Piece, 0, payload))
}

/// The file, index and bytes a piece carries.
///
/// # Errors
/// [`Error::Malformed`] for a piece that breaks the format, [`Error::Invalid`] for another kind.
pub fn read_piece(record: &Record) -> Result<([u8; FILE_ID_BYTES], u32, &[u8]), Error> {
    let file = id_of(record, Kind::Piece, "not a piece")?;
    let (index, pos) = varint_whole(&record.payload, FILE_ID_BYTES, OFFSET_BYTES)?;
    let data = &record.payload[pos..];
    if index > MAX_INDEX || data.is_empty() || data.len() > MAX_PIECE {
        return Err(Error::Malformed(
            "a piece's index past 32 bits, or no bytes",
        ));
    }
    Ok((file, index as u32, data))
}

// ── the datagram's body (frame type 3, ADR-0156) ─────────────────────────

/// What a chat datagram carries after the datagram's own sender and type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatDatagram {
    /// The store its messages are numbered in.
    pub store: u32,
    /// Its records: at least one, no greeting.
    pub records: Vec<Record>,
    /// Whom it is for, upper case; empty: every station.
    pub to: String,
}

impl ChatDatagram {
    /// The body's bytes.
    ///
    /// # Errors
    /// If the address is too long or not ASCII, there is no record, a record is a greeting, or a
    /// record cannot be written.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let to = self.to.to_ascii_uppercase();
        if !to.is_ascii() || to.len() > MAX_TO {
            return Err(Error::Invalid(
                "a datagram is addressed to at most 10 ASCII characters",
            ));
        }
        if self.records.is_empty() {
            return Err(Error::Invalid(
                "a chat datagram carries at least one record",
            ));
        }
        if self.records.iter().any(|r| r.kind == Kind::Greeting as u8) {
            return Err(Error::Invalid(
                "a datagram's store is in its header: it carries no greeting",
            ));
        }
        let mut out = vec![to.len() as u8];
        out.extend(to.as_bytes());
        out.extend(self.store.to_be_bytes());
        for record in &self.records {
            out.extend(record.encode()?);
        }
        Ok(out)
    }

    /// The body a datagram of frame type 3 carries.
    ///
    /// # Errors
    /// [`Error::Malformed`] when it is not a chat datagram of this version.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let Some(&to_len) = body.first() else {
            return Err(Error::Malformed("an empty chat datagram"));
        };
        let to_len = usize::from(to_len);
        if to_len > MAX_TO {
            return Err(Error::Malformed(
                "a chat datagram addressed to too long a callsign",
            ));
        }
        if body.len() < 1 + to_len + 4 {
            return Err(Error::Malformed("a chat datagram shorter than its header"));
        }
        let to = &body[1..=to_len];
        if !to.is_ascii() {
            return Err(Error::Malformed(
                "a chat datagram addressed to bytes that are not ASCII",
            ));
        }
        let store = u32::from_be_bytes([
            body[1 + to_len],
            body[2 + to_len],
            body[3 + to_len],
            body[4 + to_len],
        ]);
        let records = read_all(&body[5 + to_len..])?;
        if records.is_empty() {
            return Err(Error::Malformed("a chat datagram without a record"));
        }
        if records.iter().any(|r| r.kind == Kind::Greeting as u8) {
            return Err(Error::Malformed("a chat datagram carrying a greeting"));
        }
        Ok(Self {
            store,
            records,
            to: String::from_utf8_lossy(to).into_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_cut_anywhere_reads_the_same_records() {
        let records = vec![
            Greeting::new(7, 3).record().expect("greeting"),
            text(1, "Shelter 3 open"),
            ack(2, 9, AckKind::Understood, ""),
            receipt(3).expect("receipt"),
        ];
        let bytes: Vec<u8> = records
            .iter()
            .flat_map(|r| r.encode().expect("encodes"))
            .collect();
        for cut in 1..bytes.len() {
            let mut reader = StreamReader::new();
            let mut got = reader.feed(&bytes[..cut]).expect("first part");
            got.extend(reader.feed(&bytes[cut..]).expect("second part"));
            assert_eq!(got, records, "cut at {cut}");
            assert_eq!(reader.pending(), 0);
        }
    }

    #[test]
    fn a_broken_stream_stays_broken() {
        let mut reader = StreamReader::new();
        assert!(reader.feed(&[0x10, 0x80, 0x80, 0x80, 0x01]).is_err());
        assert!(reader.is_broken());
        assert!(reader.feed(&[]).is_err());
    }

    #[test]
    fn the_records_before_a_malformed_one_stand_and_the_rest_is_text() {
        let mut reader = StreamReader::new();
        let good = text(1, "ok").encode().unwrap();
        let bad = b"\x10\x80\x80\x80\x01 and words";
        let mut first = good.clone();
        first.extend_from_slice(&bad[..3]);
        let (records, rest) = reader.feed_or_rest(&first);
        assert_eq!(records.iter().map(read_text).collect::<Vec<_>>(), ["ok"]);
        assert!(rest.is_none());
        let (records, rest) = reader.feed_or_rest(&bad[3..]);
        assert!(records.is_empty(), "{records:?}");
        assert_eq!(rest.as_deref(), Some(&bad[..]));
        assert_eq!(
            reader.feed_or_rest(b"more").1.as_deref(),
            Some(&b"more"[..])
        );
    }
}
