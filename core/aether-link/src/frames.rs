//! Link-layer frame formats — the bytes inside a PHY DATA or CONTROL payload.
//!
//! Two containers exist at the physical layer: a DATA frame (a rung of the air's ladder — a
//! tone-floor kind, or an OFDM mode on the LONG layout with the mode signalled in the pilot
//! chips) and a CONTROL frame (seven bytes: the tone floor's control frame, or the SHORT layout at
//! the control mode). The link layer puts its own header at the front of each.
//!
//! **DATA container**, three-byte header (five with an explicit length, two more for a piece):
//!
//! | Offset | Field |
//! |---|---|
//! | 0 | kind (3 bits) \| flags (5 bits) |
//! | 1 | sequence number |
//! | 2 | session id |
//! | 3–4 | offset (12 bits) \| last (1) \| 0 (3), only when `FRAGMENT` is set |
//! | then 2 bytes | data length, only when `PARTIAL` is set |
//!
//! **Nothing in this header may change between transmissions of the same sequence number.**
//! A retransmission is the *same codeword* under another redundancy version, and the receiver
//! soft-combines them; a header that differed would make the combination meaningless. That is
//! why there is no burst position here — the receiver takes a frame's place in its burst from
//! its air time, and the end of a burst from the silence that follows.
//!
//! **CONTROL container**, seven bytes: [`GrantFrame`] (ADR-0069), whose documentation has the
//! layout — a header (the master's, which grants the slave its slot), an answer (the slave's, in
//! it), a `DISC` or a `DISC_ACK`.
//!
//! Everything is big-endian. Callsigns pack six bits per character (`A–Z 0–9 - /`), nine
//! characters into seven bytes.

/// Selective-repeat window: the ACK bitmap width and the most frames in flight per burst.
pub const WINDOW: usize = 16;
/// Sequence numbers are eight bits.
pub const SEQ_MOD: usize = 256;
/// Most frames one burst may carry.
pub const MAX_BURST: usize = 16;
/// Characters a callsign may hold.
pub const CALL_MAX_CHARS: usize = 9;
/// Bytes a packed callsign occupies.
pub const CALL_BYTES: usize = 7;
/// Bytes of DATA header before the payload.
pub const DATA_HEADER: usize = 3;
/// Bytes in a CONTROL frame.
pub const CONTROL_BYTES: usize = 7;
/// SNR byte meaning "not measured".
pub const SNR_UNKNOWN: u8 = 0x7F;
/// The callsign alphabet; index 0 is the padding character.
pub const CALL_ALPHABET: &[u8] = b"\0ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-/";

/// What a DATA container carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    /// User data.
    Data,
    /// A connection request, carrying both callsigns.
    ConnectReq,
    /// A connection acceptance.
    ConnectAck,
    /// Unproto: sent outside any session, addressed to nobody, carrying this station's
    /// callsign. It is how an operator answers "can anybody hear me?" without arranging a
    /// contact first, which on HF is most of what a new station needs to know.
    Beacon,
    /// A beacon with a destination (P7-1): "can *you* hear me, and how well?" — sent
    /// outside any session, answered with a [`ProbeAck`](Self::ProbeAck) carrying the SNR
    /// the answering station measured on it, so both operators see both directions of
    /// the path without arranging a contact. The one thing a receiver cannot measure is
    /// how it is heard; this is how it asks.
    Probe,
    /// The answer to a probe: the probed station's callsign, the prober's, and the SNR the
    /// probe arrived at. Answering is a *response* in the sense of §97.221(c), so a
    /// station that may only answer may answer this too; sending a probe is a call.
    ProbeAck,
    /// A fragment of another program's frame — an AX.25 frame a KISS client handed the
    /// modem — sent outside any session with no acknowledgement (ADR-0019). `seq` holds the
    /// fragment's index in its high nibble and the last index in its low one; `session` the
    /// datagram's number, 1–255. See [`crate::datagram`].
    Datagram,
    /// A frame that measures a rung of the path (protocol 9, ADR-0077): filler at the rung
    /// measured, sent once in a transmission of its own and never delivered or sent again. Its
    /// `seq` is its index among the transmission's measurement frames, not a sequence number: it
    /// takes none, so a frame of it that does not arrive leaves nothing to deliver. The other
    /// station reports which arrived ([`REPORT`]).
    Measure,
}

impl DataKind {
    /// Whether frames of this kind are sent outside any session — a beacon, a probe or its
    /// answer, a datagram — and so never belong to a session's stream, whatever their
    /// session byte holds.
    #[must_use]
    pub const fn outside_sessions(self) -> bool {
        matches!(
            self,
            Self::Beacon | Self::Probe | Self::ProbeAck | Self::Datagram
        )
    }

    const fn to_bits(self) -> u8 {
        match self {
            Self::Data => 0,
            Self::ConnectReq => 1,
            Self::ConnectAck => 2,
            Self::Beacon => 3,
            Self::Probe => 4,
            Self::ProbeAck => 5,
            Self::Datagram => 6,
            Self::Measure => 7,
        }
    }

    const fn from_bits(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Data),
            1 => Some(Self::ConnectReq),
            2 => Some(Self::ConnectAck),
            3 => Some(Self::Beacon),
            4 => Some(Self::Probe),
            5 => Some(Self::ProbeAck),
            6 => Some(Self::Datagram),
            7 => Some(Self::Measure),
            _ => None,
        }
    }
}

/// Flags on a DATA container.
pub mod data_flags {
    /// An explicit data length follows the header (the frame is not full).
    pub const PARTIAL: u8 = 0x01;
    /// The frame carries a piece of the body of the frame with its sequence number (protocol
    /// 11, ADR-0086): two more header bytes say where in that body the piece starts and whether
    /// it ends it. A frame stranded at a rung its body fits, which the path refuses, is sent
    /// again in pieces at a rung the other station recommends; its sequence number is
    /// acknowledged once all its bytes have arrived. Pieces are placed by offset, so a body split
    /// again later, at another rung and at other boundaries, still reassembles.
    pub const FRAGMENT: u8 = 0x02;
}

/// The bytes a piece's header adds: the offset (12 bits) and the last flag.
pub const FRAGMENT_HEADER: usize = 2;
/// The largest offset a piece's header holds.
pub const FRAGMENT_MAX_OFFSET: u16 = 0x0FFF;

/// Anything malformed in a received frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// The payload is shorter than its header requires.
    TooShort,
    /// The kind field holds a value this version does not define.
    UnknownKind(u8),
    /// A declared length runs past the end of the payload.
    BadLength,
    /// A callsign is empty, too long, or holds a character outside the alphabet.
    BadCallsign,
    /// A sequence number or session id outside its eight-bit range.
    OutOfRange,
}

impl core::fmt::Display for FrameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooShort => write!(f, "frame is shorter than its header requires"),
            Self::UnknownKind(k) => write!(f, "unknown frame kind {k}"),
            Self::BadLength => write!(f, "declared length runs past the end of the frame"),
            Self::BadCallsign => write!(f, "callsign is empty, too long, or has bad characters"),
            Self::OutOfRange => write!(f, "value outside its eight-bit range"),
        }
    }
}

impl core::error::Error for FrameError {}

// ── callsigns ─────────────────────────────────────────────────────────

/// Pack a callsign into seven bytes, six bits per character.
///
/// # Errors
/// If the callsign is empty, longer than [`CALL_MAX_CHARS`], or holds a character outside
/// the alphabet.
pub fn pack_callsign(call: &str) -> Result<[u8; CALL_BYTES], FrameError> {
    let upper = call.trim().to_ascii_uppercase();
    if upper.is_empty() || upper.len() > CALL_MAX_CHARS {
        return Err(FrameError::BadCallsign);
    }
    let mut value: u64 = 0;
    for index in 0..CALL_MAX_CHARS {
        let character = upper.as_bytes().get(index).copied().unwrap_or(0);
        let position = CALL_ALPHABET
            .iter()
            .position(|&c| c == character)
            .ok_or(FrameError::BadCallsign)?;
        value = (value << 6) | position as u64;
    }
    value <<= 2; // the model pads to a whole number of bytes
    let bytes = value.to_be_bytes();
    let mut out = [0u8; CALL_BYTES];
    out.copy_from_slice(&bytes[8 - CALL_BYTES..]);
    Ok(out)
}

/// Unpack a callsign.
///
/// # Errors
/// If a six-bit group is outside the alphabet.
pub fn unpack_callsign(raw: &[u8]) -> Result<String, FrameError> {
    if raw.len() < CALL_BYTES {
        return Err(FrameError::TooShort);
    }
    let mut value: u64 = 0;
    for &byte in &raw[..CALL_BYTES] {
        value = (value << 8) | u64::from(byte);
    }
    value >>= 2;
    let mut out = String::with_capacity(CALL_MAX_CHARS);
    for index in 0..CALL_MAX_CHARS {
        let code = ((value >> (6 * (CALL_MAX_CHARS - 1 - index))) & 0x3F) as usize;
        let character = *CALL_ALPHABET.get(code).ok_or(FrameError::BadCallsign)?;
        if character != 0 {
            out.push(character as char);
        }
    }
    Ok(out)
}

// ── DATA container ────────────────────────────────────────────────────

/// The static part of a DATA container header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataHeader {
    /// What the frame carries.
    pub kind: DataKind,
    /// Sequence number.
    pub seq: u8,
    /// Session id.
    pub session: u8,
    /// Where the piece the frame carries sits in its frame's body (`FRAGMENT`); `None` for a
    /// frame sent whole.
    pub piece: Option<Piece>,
}

/// A piece's place in the body of the frame with its sequence number (ADR-0086).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// Where in the body the piece starts: twelve bits.
    pub offset: u16,
    /// The piece ends the body.
    pub last: bool,
}

/// Encode a DATA container, padded to the PHY payload size.
///
/// # Errors
/// If the body does not fit the capacity.
pub fn encode_data(
    header: &DataHeader,
    body: &[u8],
    capacity: usize,
) -> Result<Vec<u8>, FrameError> {
    let extra = if header.piece.is_some() {
        FRAGMENT_HEADER
    } else {
        0
    };
    let room = capacity.saturating_sub(DATA_HEADER + extra);
    let partial = body.len() < room;
    let mut flags = 0u8;
    if partial {
        flags |= data_flags::PARTIAL;
    }
    if header.piece.is_some() {
        flags |= data_flags::FRAGMENT;
    }
    let mut out = Vec::with_capacity(capacity);
    out.push((header.kind.to_bits() << 5) | (flags & 0x1F));
    out.push(header.seq);
    out.push(header.session);
    if let Some(piece) = header.piece {
        if piece.offset > FRAGMENT_MAX_OFFSET {
            return Err(FrameError::OutOfRange);
        }
        let word = (piece.offset << 4) | (u16::from(piece.last) << 3);
        out.extend_from_slice(&word.to_be_bytes());
    }
    if partial {
        if body.len() > room.saturating_sub(2) {
            return Err(FrameError::BadLength);
        }
        let length = u16::try_from(body.len()).map_err(|_| FrameError::BadLength)?;
        out.extend_from_slice(&length.to_be_bytes());
    }
    out.extend_from_slice(body);
    if out.len() > capacity {
        return Err(FrameError::BadLength);
    }
    out.resize(capacity, 0);
    Ok(out)
}

/// The kind a DATA container's first byte names, read without the rest of it.
#[must_use]
pub fn data_kind(payload: &[u8]) -> Option<DataKind> {
    payload.first().and_then(|&b| DataKind::from_bits(b >> 5))
}

/// Decode a DATA container into its header and body.
///
/// # Errors
/// If the payload is too short, the kind is unknown, or a declared length overruns.
pub fn decode_data(payload: &[u8]) -> Result<(DataHeader, Vec<u8>), FrameError> {
    if payload.len() < DATA_HEADER {
        return Err(FrameError::TooShort);
    }
    let kind_bits = payload[0] >> 5;
    let kind = DataKind::from_bits(kind_bits).ok_or(FrameError::UnknownKind(kind_bits))?;
    let flags = payload[0] & 0x1F;
    let mut at = DATA_HEADER;
    let mut piece = None;
    if flags & data_flags::FRAGMENT != 0 {
        if payload.len() < at + FRAGMENT_HEADER {
            return Err(FrameError::TooShort);
        }
        let word = u16::from_be_bytes([payload[at], payload[at + 1]]);
        piece = Some(Piece {
            offset: word >> 4,
            last: word & 0x08 != 0,
        });
        at += FRAGMENT_HEADER;
    }
    let header = DataHeader {
        kind,
        seq: payload[1],
        session: payload[2],
        piece,
    };
    if flags & data_flags::PARTIAL != 0 {
        if payload.len() < at + 2 {
            return Err(FrameError::TooShort);
        }
        let length = usize::from(u16::from_be_bytes([payload[at], payload[at + 1]]));
        if length > payload.len() - (at + 2) {
            return Err(FrameError::BadLength);
        }
        let start = at + 2;
        return Ok((header, payload[start..start + length].to_vec()));
    }
    Ok((header, payload[at..].to_vec()))
}

/// User bytes per full DATA frame for a PHY payload of the given size.
#[must_use]
pub const fn data_capacity(phy_payload_bytes: usize) -> usize {
    phy_payload_bytes.saturating_sub(DATA_HEADER)
}

/// `body` in pieces for frames of `phy_payload_bytes`, a full frame's worth at a time
/// (ADR-0086). A piece one byte short of full is the one length the container cannot carry (a
/// partial frame spends two bytes on its length), so such a last piece goes as two.
///
/// # Errors
/// If a frame holds fewer than three bytes of a piece, or the body is longer than an offset
/// reaches.
pub fn pieces(body: &[u8], phy_payload_bytes: usize) -> Result<Vec<(Piece, Vec<u8>)>, FrameError> {
    let room = phy_payload_bytes.saturating_sub(DATA_HEADER + FRAGMENT_HEADER);
    if room < 3 {
        return Err(FrameError::BadLength);
    }
    let mut out = Vec::new();
    let mut at = 0usize;
    loop {
        let mut take = room.min(body.len() - at);
        if take == room - 1 && at + take == body.len() {
            take -= 1;
        }
        let offset = u16::try_from(at)
            .ok()
            .filter(|&o| o <= FRAGMENT_MAX_OFFSET)
            .ok_or(FrameError::OutOfRange)?;
        let last = at + take == body.len();
        out.push((Piece { offset, last }, body[at..at + take].to_vec()));
        at += take;
        if at >= body.len() {
            return Ok(out);
        }
    }
}

/// Body of a connection request or acceptance: who is calling whom, and what they support.
#[derive(Debug, Clone, PartialEq)]
pub struct ConnectBody {
    /// Calling station.
    pub src: String,
    /// Called station.
    pub dst: String,
    /// Capability bits (reserved: compression, bandwidth options).
    pub caps: u8,
    /// Protocol version.
    pub version: u8,
    /// In an acceptance: the SNR (3 kHz) the request arrived at, whole decibels — what
    /// the caller starts its first burst from (P9-2). `None` in a request, and from a
    /// station of an earlier version, whose body stops at the version byte.
    pub snr_db: Option<f64>,
    /// Protocol 8: how long the sender's radio takes to hear again after it stops sending —
    /// its VOX hold and receiver recovery — in 0.1 s steps up to 1.5 s. The other station's
    /// slot starts no sooner after this station's transmission, and its transmissions no
    /// sooner after this station's slot (ADR-0069). Absent before protocol 8.
    pub turnaround_s: f64,
    /// Protocol 8: how long the sender's Morse identifier lasts, in 0.5 s steps (0 for none):
    /// a master grants a slot that much longer when the slave's identifier is due. Absent
    /// before protocol 8.
    pub identifier_s: f64,
}

/// Capability bit 0: stream compression (deflate) — offered, and used only if both offer.
pub const CAP_COMPRESSION: u8 = 0x01;
/// Capability bits 1–2: the bandwidth of the waveform the frame was sent in. Not a
/// negotiation — a receiver knows the waveform from having decoded the frame — but a
/// statement, so a station can refuse a request that claims a bandwidth other than the
/// one it arrived in, and a station listening in more than one answers in the one it was
/// called in. A session lives its whole life in one bandwidth.
pub const CAP_BANDWIDTH_SHIFT: u8 = 1;
/// The mask of the bandwidth bits.
pub const CAP_BANDWIDTH_MASK: u8 = 0x03 << CAP_BANDWIDTH_SHIFT;

/// The bandwidth code stated in a capability byte: 0 = 2 300 Hz, 1 = 500 Hz, 2 = 2 750 Hz.
#[must_use]
pub const fn bandwidth_code(caps: u8) -> u8 {
    (caps & CAP_BANDWIDTH_MASK) >> CAP_BANDWIDTH_SHIFT
}

/// The code for a bandwidth in hertz, if it is one the air interface names.
#[must_use]
pub const fn bandwidth_code_of(bandwidth_hz: usize) -> Option<u8> {
    match bandwidth_hz {
        2300 => Some(0),
        500 => Some(1),
        2750 => Some(2),
        _ => None,
    }
}

/// The bandwidth in hertz a capability byte states; `None` for the reserved code.
#[must_use]
pub const fn bandwidth_hz_of(caps: u8) -> Option<usize> {
    match bandwidth_code(caps) {
        0 => Some(2300),
        1 => Some(500),
        2 => Some(2750),
        _ => None,
    }
}

/// A capability byte with its bandwidth bits set for `bandwidth_hz`.
///
/// # Panics
/// If the bandwidth is not one the air interface names.
#[must_use]
pub const fn with_bandwidth(caps: u8, bandwidth_hz: usize) -> u8 {
    let Some(code) = bandwidth_code_of(bandwidth_hz) else {
        panic!("no bandwidth code for this bandwidth");
    };
    (caps & !CAP_BANDWIDTH_MASK) | (code << CAP_BANDWIDTH_SHIFT)
}

/// The largest count of frames to follow a data frame carries (ADR-0041, ADR-0068 §2.1): the
/// physical layer turns an ordinary frame's mode chips a quarter turn a step, and a tone frame's
/// middle sync block names one of four, so four values — 3 for three or more.
pub const MAX_FOLLOWS: u8 = 3;

/// Bytes a connect body occupies; one of an earlier version is one byte shorter.
pub const CONNECT_BODY_BYTES: usize = 2 * CALL_BYTES + 3;

/// Protocol 8's connect body: the turnaround and the identifier's length after the SNR. With a
/// DATA header and an explicit length it fills the 24 bytes of the tone floor's slowest rung.
pub const CONNECT_BODY_8_BYTES: usize = CONNECT_BODY_BYTES + 2;

/// The first link protocol of granted slots (ADR-0069): the caller is the session's master and
/// the only station that keys on its own initiative; every master transmission grants the other
/// station one slot, defined by what it states; a station keys only in a slot granted by a frame
/// it decoded in time. Its control frame ([`GrantFrame`]) and its connect body's two more bytes
/// are not version 7's, and neither is any of its timing.
pub const GRANTED_VERSION: u8 = 8;

/// The link protocol a station speaks, in the connect body's version byte; what a release
/// states (`link_protocol`) and the shell's `LINK_PROTOCOL` is held to; a station ignores a
/// call of another, and says so. The same number names different frames in different versions,
/// so a session between two versions cannot run.
///
/// 2 since the tone floor (ADR-0013): a mode number is a rung of the air's ladder. 3 since the
/// fast kinds (ADR-0014): four more rungs on the 2 300 Hz air, and a control frame whose
/// recommended mode has five bits. 4 since the narrow middle kinds (ADR-0015). 5 since the burst
/// countdown (ADR-0041): an ordinary data frame's mode chips are turned by the number of frames
/// that follow it. 6 since the countdown counts in pairs (ADR-0046). 7 since the turn offered at
/// the end of a burst (ADR-0047), the last of the turn engine, retired in ADR-0069's Step 5. 8,
/// [`GRANTED_VERSION`], since granted slots. 9 since the measurement frames (ADR-0077): a
/// [`DataKind::Measure`] frame, the control frame's `measure` bit in the place of version 8's
/// identifier request inside a session, and an acknowledgement that reports a measurement
/// ([`REPORT`]), none of which a station of version 8 reads. 10 since tone4x100-93
/// (ADR-0081): rung 4 of the 500 Hz ladder is a tone kind where it was QPSK ⅓. 11 since a
/// stuck frame is sent in pieces (ADR-0086): a DATA frame's `FRAGMENT` flag and its two header
/// bytes, which a station of version 10 does not read. 12 since one rate controller, at the
/// sender (ADR-0099): the control frame's five bits that recommended a rung say the family a
/// header's slot is sized in and how many frames of the transmission answered the receiver never
/// detected ([`GrantFrame`]). 13 since the capped call (ADR-0126): a call is at most a set number
/// of tries chosen by what was heard, and its acceptance is the control frame [`AcceptFrame`], not
/// a `CONNECT_ACK` data frame. 14 since shorter answers, longer transmissions and the grid
/// (ADR-0170): on the 2 300 Hz air a session's floor control frames are the reply frame R1 and
/// its rooms hold [`LONG_MAX_DATA`] data frames; both airs' sessions are fast ([`CAP_FAST`]),
/// their control frames carry the grid `wish` and a two-bit `missed`, and a rung may go as its
/// grid twin.
pub const PROTOCOL_VERSION: u8 = 14;

/// Version fields from here up name FM's link protocols (ADR-0119 §2.4): FM's protocol `n` is
/// carried as `FM_PROTOCOL_BASE + n`, HF's stay under it.
pub const FM_PROTOCOL_BASE: u8 = 32;

/// A control frame's `missed` when its sender read no count for the transmission it answers, so
/// cannot say how many of its frames it never detected (ADR-0099).
pub const MISSED_UNKNOWN: u8 = 7;

/// FM protocol 2's selective-repeat window (ADR-0151): the bitmap's width when a control frame
/// carries its two more bytes, and the most frames in flight. HF keeps [`WINDOW`].
pub const WIDE_WINDOW: usize = 24;

/// The largest `count`, `n` or `missed` a control frame's two more bytes carry (ADR-0151):
/// three bits in the seven bytes and two in the eighth.
pub const WIDE_FIELD_MAX: u8 = 31;

/// `missed` when its sender read no count, in FM protocol 2's frames (ADR-0151).
pub const WIDE_MISSED_UNKNOWN: u8 = WIDE_FIELD_MAX;

/// The bytes after a control frame's seven when one of its fields needs them (ADR-0151):
///
/// ```text
/// 7: count, high (2) | n, high (2) | missed, high (2) | 0 (2)
/// 8: bitmap bits 16-23
/// ```
///
/// Sent only by FM protocol 2 and only when a field needs them; a frame without them reads as
/// their zeros, so a seven-byte frame means what it always meant.
pub const GRANT_WIDE_BYTES: usize = 2;

/// Capability bits 3–4, in a request (a call, a probe) of protocol 8: the gap level of the
/// slot its answer goes in (ADR-0069). A caller raises it every second try, so a called
/// station whose computer decodes late is reached; an answer carries 0.
pub const CAP_LEVEL_SHIFT: u8 = 3;
/// The mask of the level bits.
pub const CAP_LEVEL_MASK: u8 = 0x03 << CAP_LEVEL_SHIFT;

/// Capability bit 5, in a call of the FM air (ADR-0152): the call goes through a digipeater,
/// named in the frame after it ([`ViaBody`]). The try is the connect request and that frame,
/// back to back; the called station answers only the digipeater's relay of it.
pub const CAP_VIA: u8 = 0x20;

/// Capability bit 6, in a call (ADR-0155): the caller speaks Aether Chat's records (ADR-0154). The
/// called station states the same in its acceptance ([`AcceptFrame::chat`]); when both do, the
/// session's bytes are records, otherwise plain text. A station of an earlier version leaves the
/// bit clear and ignores it.
pub const CAP_CHAT: u8 = 0x40;

/// Capability bit 7, in a call of the 2 300 Hz air (ADR-0165): the caller decodes the dense rungs
/// (20-25, ADR-0164) and reads [`FAST_MAX_DATA`] data frames a transmission. The called station
/// states the same in its acceptance ([`AcceptFrame::fast`]), and only to a caller that said it;
/// when both do, the session may use both. A station of an earlier version leaves the bit clear
/// and ignores it. Since protocol 14 (ADR-0170) a 500 Hz station sets it too: its sessions have
/// 12-frame rooms and the fast control frame, the 500 Hz air having no dense rungs.
pub const CAP_FAST: u8 = 0x80;

/// The most data frames of a transmission in a session whose two stations offer [`CAP_FAST`]
/// (ADR-0165): twice [`MAX_DATA`](crate::granted::MAX_DATA), so that an exchange's fixed 2.6 s
/// weigh on 12.6 s of data where they weighed on 6.3.
pub const FAST_MAX_DATA: usize = 12;

/// The most data frames of a transmission in a fast session on the 2 300 Hz air (ADR-0170): the
/// largest a header's four-bit `count` says. The 500 Hz air keeps [`FAST_MAX_DATA`].
pub const LONG_MAX_DATA: usize = 15;

/// A fast session's `missed` on the air (ADR-0170): two bits, 3 for "three or more, or no count
/// read", which a receiver reads as [`MISSED_UNKNOWN`].
pub const FAST_MISSED_UNKNOWN: u8 = 3;

/// What a control frame's three-bit `n` means in such a session: the floor's rooms exactly (five
/// of its frames fill the 30 s a key may last), the ordinary family's in three larger steps. In
/// a session of [`LONG_MAX_DATA`] rooms the last index means 15 ([`GrantFrame::decode_fast`]'s
/// `long`).
pub const FAST_ROOMS: [u8; 8] = [0, 1, 2, 3, 4, 5, 8, FAST_MAX_DATA as u8];

/// The index in [`FAST_ROOMS`] of the smallest room that holds `frames`, the largest room when
/// none does.
#[must_use]
pub fn room_index(frames: u8) -> u8 {
    let last = FAST_ROOMS.len() - 1;
    let index = FAST_ROOMS.iter().position(|&r| r >= frames).unwrap_or(last);
    u8::try_from(index).unwrap_or(7)
}

/// The second frame of a call through a digipeater (ADR-0152 §2.5): a `CONNECT_REQ` whose body
/// is the caller's callsign and the digipeater's. Fourteen bytes, short of every connect body,
/// so a station that knows no digipeating reads it as no call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViaBody {
    /// The caller.
    pub src: String,
    /// The digipeater.
    pub via: String,
}

/// Bytes a [`ViaBody`] occupies.
pub const VIA_BODY_BYTES: usize = 2 * CALL_BYTES;

impl ViaBody {
    /// The body's bytes.
    ///
    /// # Errors
    /// A callsign that does not pack.
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let mut out = Vec::with_capacity(VIA_BODY_BYTES);
        out.extend_from_slice(&pack_callsign(&self.src)?);
        out.extend_from_slice(&pack_callsign(&self.via)?);
        Ok(out)
    }

    /// Read a body.
    ///
    /// # Errors
    /// A body of another length, or a callsign that does not unpack.
    pub fn decode(body: &[u8]) -> Result<Self, FrameError> {
        if body.len() != VIA_BODY_BYTES {
            return Err(FrameError::BadLength);
        }
        Ok(Self {
            src: unpack_callsign(&body[..CALL_BYTES])?,
            via: unpack_callsign(&body[CALL_BYTES..])?,
        })
    }
}

/// A capability byte with the answer slot's gap level set (bits 3–4).
#[must_use]
pub const fn with_level(caps: u8, level: u8) -> u8 {
    (caps & !CAP_LEVEL_MASK) | ((level & 0x03) << CAP_LEVEL_SHIFT)
}

/// The answer slot's gap level a request's capability byte states.
#[must_use]
pub const fn level_of(caps: u8) -> u8 {
    (caps & CAP_LEVEL_MASK) >> CAP_LEVEL_SHIFT
}

/// The SNR byte of the connect and probe bodies: signed whole decibels
/// (3 kHz reference), clamped to ±40, [`SNR_UNKNOWN`] for "not measured".
///
/// Ties round to even, matching the reference model. Rust's `round` goes half away from
/// zero and Python's goes half to even, so an SNR of exactly 12.5 would otherwise be
/// reported as 13 dB by one station and 12 dB by the other. Harmless for rate control,
/// but the two would disagree byte for byte, and a wire format that two correct
/// implementations encode differently is a bug.
#[must_use]
pub fn snr_byte(snr_db: Option<f64>) -> u8 {
    match snr_db {
        None => SNR_UNKNOWN,
        Some(value) => {
            let clamped = value.round_ties_even().clamp(-40.0, 40.0) as i32;
            (clamped as i8) as u8
        }
    }
}

/// The SNR an [`snr_byte`] carries, `None` for "not measured".
#[must_use]
pub fn snr_from_byte(byte: u8) -> Option<f64> {
    (byte != SNR_UNKNOWN).then(|| f64::from(byte as i8))
}

/// Body of a probe or its answer: who is asking whom, the SNR the answer reports, and the
/// capability bits (the bandwidth the frame was sent in, so a probe in another bandwidth
/// than it arrived in is ignored like a connect request would be).
#[derive(Debug, Clone, PartialEq)]
pub struct ProbeBody {
    /// The station asking (a probe) or answering (an answer).
    pub src: String,
    /// The station asked, or the one being answered.
    pub dst: String,
    /// An answer: the SNR (3 kHz) the probe arrived at, whole decibels. A probe: `None`.
    pub snr_db: Option<f64>,
    /// Capability bits, as the connect body's.
    pub caps: u8,
}

/// Bytes a probe body occupies.
pub const PROBE_BODY_BYTES: usize = 2 * CALL_BYTES + 2;

impl ProbeBody {
    /// Serialise it.
    ///
    /// # Errors
    /// If either callsign cannot be packed.
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let mut out = Vec::with_capacity(PROBE_BODY_BYTES);
        out.extend_from_slice(&pack_callsign(&self.src)?);
        out.extend_from_slice(&pack_callsign(&self.dst)?);
        out.push(snr_byte(self.snr_db));
        out.push(self.caps);
        Ok(out)
    }

    /// Parse it.
    ///
    /// # Errors
    /// If the body is short or a callsign is malformed.
    pub fn decode(body: &[u8]) -> Result<Self, FrameError> {
        if body.len() < PROBE_BODY_BYTES {
            return Err(FrameError::TooShort);
        }
        Ok(Self {
            src: unpack_callsign(&body[..CALL_BYTES])?,
            dst: unpack_callsign(&body[CALL_BYTES..2 * CALL_BYTES])?,
            snr_db: snr_from_byte(body[2 * CALL_BYTES]),
            caps: body[2 * CALL_BYTES + 1],
        })
    }
}

impl ConnectBody {
    /// Serialise it.
    ///
    /// # Errors
    /// If either callsign cannot be packed.
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let mut out = Vec::with_capacity(CONNECT_BODY_BYTES);
        out.extend_from_slice(&pack_callsign(&self.src)?);
        out.extend_from_slice(&pack_callsign(&self.dst)?);
        out.push(self.caps);
        out.push(self.version);
        out.push(snr_byte(self.snr_db));
        if self.version >= GRANTED_VERSION {
            // whole steps up, as the model's ceil less a hair: 0.25 s says 0.3, 0.2 says 0.2
            let turnaround = (self.turnaround_s * 10.0 - 1e-9).ceil().clamp(0.0, 15.0);
            let identifier = (self.identifier_s * 2.0 - 1e-9).ceil().clamp(0.0, 255.0);
            out.push(turnaround as u8);
            out.push(identifier as u8);
        }
        Ok(out)
    }

    /// Parse it.
    ///
    /// # Errors
    /// If the body is short or a callsign is malformed.
    pub fn decode(body: &[u8]) -> Result<Self, FrameError> {
        if body.len() < 2 * CALL_BYTES + 2 {
            return Err(FrameError::TooShort);
        }
        let version = body[2 * CALL_BYTES + 1];
        let (turnaround_s, identifier_s) =
            if version >= GRANTED_VERSION && body.len() >= CONNECT_BODY_8_BYTES {
                (
                    f64::from(body[2 * CALL_BYTES + 3] & 0x0F) / 10.0,
                    f64::from(body[2 * CALL_BYTES + 4]) / 2.0,
                )
            } else {
                (0.0, 0.0)
            };
        Ok(Self {
            src: unpack_callsign(&body[..CALL_BYTES])?,
            dst: unpack_callsign(&body[CALL_BYTES..2 * CALL_BYTES])?,
            caps: body[2 * CALL_BYTES],
            version,
            // a body from an earlier version stops here: not measured
            snr_db: body
                .get(2 * CALL_BYTES + 2)
                .and_then(|&byte| snr_from_byte(byte)),
            turnaround_s,
            identifier_s,
        })
    }
}

// ── CONTROL container ─────────────────────────────────────────────────

/// What a protocol 8 control frame is (ADR-0069).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GrantKind {
    /// The master's: what this transmission carries, what it acknowledges, and the slot it
    /// grants the slave.
    Header,
    /// The slave's, in its slot: what it acknowledges, what follows, what it has queued.
    Answer,
    /// Either's: the session ends. A master's grants the `DISC_ACK`'s slot; a slave's goes in a
    /// slot it was granted, the last it uses.
    Disc,
    /// The answer to a DISC.
    DiscAck,
}

impl GrantKind {
    /// The kind's two bits.
    #[must_use]
    pub const fn to_bits(self) -> u8 {
        match self {
            Self::Header => 0,
            Self::Answer => 1,
            Self::Disc => 2,
            Self::DiscAck => 3,
        }
    }

    /// The kind two bits name (every value names one).
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        match bits & 0x03 {
            0 => Self::Header,
            1 => Self::Answer,
            2 => Self::Disc,
            _ => Self::DiscAck,
        }
    }
}

/// The six-bit SNR field's "not measured": −32 in two's complement, outside −31 … +31.
pub const GRANT_SNR_UNKNOWN: u8 = 0x20;

/// An acknowledgement's bitmap bit 0, set: the bitmap reports the other station's last
/// measurement — bit `i + 1` set means its measurement frame `i` arrived — and acknowledges
/// nothing at or above `base` (protocol 9, ADR-0077). In a plain acknowledgement the bit is
/// always clear: `base` is the first sequence number not received.
pub const REPORT: u32 = 0x0001;

/// Protocol 8's control frame (ADR-0069): seven bytes, 56 bits.
///
/// ```text
/// 0: kind (2) | count (3) | data family (1) | level (2)
/// 1: session (7) | fam (1)
/// 2: flag (1) | id / measure (1) | SNR (6)
/// 3: base       4–5: bitmap         (selective acknowledgement, as version 7's)
/// 6: slot family (1) | missed (3) | 0 (1) | n (3)
/// ```
///
/// `count`: data frames after this one in its transmission, exactly (0–6), and their family
/// (`data_floor`) — with it a receiver that reads this frame and none of them still knows where
/// the transmission ends. `level`: in a header, the gap level of the slot it grants; in an
/// answer, the level its sender needs. `fam`: in a header, the family the answer goes in; in an
/// answer, the family its sender needs headers in. `flag`: the header's slot is an open window;
/// the answer asks to leave. `ident` (a DISC, a `DISC_ACK`): the slot includes the slave's closing
/// Morse identifier (ADR-0075). `measure` (a header, an answer; the same bit, protocol 9): the
/// data frames after this one are measurement frames ([`DataKind::Measure`]), and with none
/// after it, the sender's last were and it has not read their report — it sends no data until
/// it has (ADR-0077). `base`/`bitmap`: what the sender has received of the other station's
/// data, or with [`REPORT`] set, which of its last measurement's frames arrived. `snr_db`: how
/// the sender hears the other station, −31 … +31 dB (ADR-0021). `slot_floor` (a header): the
/// slot's `n` frames are the floor's — the family the slave says its data goes in, which the
/// slave reckons its room in. `missed`: frames of the other station's last transmission, by a
/// count its sender stated, that this station neither decoded nor detected — 0–6,
/// [`MISSED_UNKNOWN`] when it read no count (protocol 12, ADR-0099; in protocol 11 these five
/// bits recommended a rung). `n`: frames granted (or an open window's size step) / frames
/// queued, at most 7. `session` is the session number's low
/// seven bits: data frames carry all eight.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // the frame's flag bits, as the wire has them
pub struct GrantFrame {
    /// What it is.
    pub kind: GrantKind,
    /// The session number's low seven bits.
    pub session: u8,
    /// Data frames after it in its transmission.
    pub count: u8,
    /// The family of those data frames.
    pub data_floor: bool,
    /// A header's slot's gap level; an answer's sender's need.
    pub level: u8,
    /// A header: the answer's family; an answer: the family its sender needs headers in.
    pub fam: bool,
    /// A header: the slot is an open window; an answer: its sender asks to leave.
    pub flag: bool,
    /// A DISC or a `DISC_ACK`: the slot includes the slave's closing identifier.
    pub ident: bool,
    /// A header or an answer: measurement frames follow, or the sender's last were.
    pub measure: bool,
    /// Next sequence number the sender needs.
    pub base: u8,
    /// Bit *i* set means `base + i` has been received (16 bits, 24 with FM protocol 2's).
    pub bitmap: u32,
    /// How the sender hears the other station, whole decibels, `None` if not measured.
    pub snr_db: Option<f64>,
    /// A header: the slot is sized in floor frames.
    pub slot_floor: bool,
    /// Frames of the other station's last transmission this station never detected.
    pub missed: u8,
    /// Frames granted (or an open window's size step) / frames queued.
    pub n: u8,
    /// Encode with FM protocol 2's two more bytes when a field needs them (ADR-0151): `count`,
    /// `n` and `missed` up to [`WIDE_FIELD_MAX`], the bitmap [`WIDE_WINDOW`] bits. A decoded
    /// frame reads them whenever they are there, and says `false` here.
    pub wide: bool,
    /// A frame of a session of two [`CAP_FAST`] stations (ADR-0165): byte 6's spare bit is
    /// `count`'s fourth, and `n` is an index into [`FAST_ROOMS`]: of the frames granted in a
    /// header; in an answer, of the frames queued beyond the `count` it carries. An open window's
    /// `n` is its size step, as ever. Since protocol 14 (ADR-0170) byte 6's bit 6 is [`Self::wish`]
    /// and `missed` keeps two bits ([`FAST_MISSED_UNKNOWN`]).
    pub fast: bool,
    /// In a fast session (ADR-0170): the sender asks for the grid twins of the rungs that have
    /// one, from the Doppler spread of the first OFDM data it read.
    pub wish: bool,
}

impl GrantFrame {
    /// A frame of a kind and session with every other field zero.
    #[must_use]
    pub const fn new(kind: GrantKind, session: u8) -> Self {
        Self {
            kind,
            session,
            count: 0,
            data_floor: false,
            level: 0,
            fam: false,
            flag: false,
            ident: false,
            measure: false,
            base: 0,
            bitmap: 0,
            snr_db: None,
            slot_floor: false,
            missed: 0,
            n: 0,
            wide: false,
            fast: false,
            wish: false,
        }
    }

    /// Serialise into [`CONTROL_BYTES`] bytes, or two more when the frame is `wide` and a field
    /// needs them (ADR-0151).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let snr = match self.snr_db {
            None => GRANT_SNR_UNKNOWN,
            Some(value) => ((value.round_ties_even().clamp(-31.0, 31.0) as i8) as u8) & 0x3F,
        };
        if self.fast {
            let n = if self.window_step() {
                self.n
            } else {
                room_index(self.n.saturating_sub(self.rooms_after()))
            };
            let mut out = self.seven(
                self.count & 0x07,
                n,
                self.missed.min(FAST_MISSED_UNKNOWN),
                snr,
            );
            out[6] |= (self.count & 0x08) | (u8::from(self.wish) << 6);
            return out.to_vec();
        }
        if self.wide {
            let count = self.count.min(WIDE_FIELD_MAX);
            let n = self.n.min(WIDE_FIELD_MAX);
            let missed = self.missed.min(WIDE_MISSED_UNKNOWN);
            let high = ((count >> 3) << 6) | ((n >> 3) << 4) | ((missed >> 3) << 2);
            let more = ((self.bitmap >> 16) & 0xFF) as u8;
            let mut out = self
                .seven(count & 0x07, n & 0x07, missed & 0x07, snr)
                .to_vec();
            if high != 0 || more != 0 {
                out.extend_from_slice(&[high, more]);
            }
            return out;
        }
        self.seven(
            self.count.min(7),
            self.n.min(7),
            self.missed.min(MISSED_UNKNOWN),
            snr,
        )
        .to_vec()
    }

    /// `n` is an open window's size step, not a number of frames.
    fn window_step(&self) -> bool {
        self.kind == GrantKind::Header && self.flag
    }

    /// The frames `n` counts from in a fast session: an answer's own.
    fn rooms_after(&self) -> u8 {
        if self.kind == GrantKind::Answer {
            self.count
        } else {
            0
        }
    }

    fn seven(&self, count: u8, n: u8, missed: u8, snr: u8) -> [u8; CONTROL_BYTES] {
        [
            (self.kind.to_bits() << 6)
                | (count << 3)
                | (u8::from(self.data_floor) << 2)
                | (self.level & 0x03),
            ((self.session & 0x7F) << 1) | u8::from(self.fam),
            (u8::from(self.flag) << 7) | (u8::from(self.ident || self.measure) << 6) | snr,
            self.base,
            ((self.bitmap >> 8) & 0xFF) as u8,
            (self.bitmap & 0xFF) as u8,
            (u8::from(self.slot_floor) << 7) | (missed << 4) | (n & 0x07),
        ]
    }

    /// Parse one.
    ///
    /// # Errors
    /// If the payload is short.
    pub fn decode(payload: &[u8]) -> Result<Self, FrameError> {
        if payload.len() < CONTROL_BYTES {
            return Err(FrameError::TooShort);
        }
        let raw = payload[2] & 0x3F;
        let snr_db = (raw != GRANT_SNR_UNKNOWN).then(|| {
            f64::from(if raw >= 32 {
                i16::from(raw) - 64
            } else {
                i16::from(raw)
            })
        });
        let kind = GrantKind::from_bits(payload[0] >> 6);
        let bit = payload[2] & 0x40 != 0;
        let closing = matches!(kind, GrantKind::Disc | GrantKind::DiscAck);
        let (high, more) = if payload.len() >= CONTROL_BYTES + GRANT_WIDE_BYTES {
            (payload[7], payload[8])
        } else {
            (0, 0)
        };
        Ok(Self {
            kind,
            count: ((payload[0] >> 3) & 0x07) | ((high >> 6) << 3),
            data_floor: payload[0] & 0x04 != 0,
            level: payload[0] & 0x03,
            session: payload[1] >> 1,
            fam: payload[1] & 0x01 != 0,
            flag: payload[2] & 0x80 != 0,
            ident: bit && closing,
            measure: bit && !closing,
            snr_db,
            base: payload[3],
            bitmap: (u32::from(more) << 16) | (u32::from(payload[4]) << 8) | u32::from(payload[5]),
            slot_floor: payload[6] & 0x80 != 0,
            missed: ((payload[6] >> 4) & 0x07) | (((high >> 2) & 0x03) << 3),
            n: (payload[6] & 0x07) | (((high >> 4) & 0x03) << 3),
            wide: false,
            fast: false,
            wish: false,
        })
    }

    /// Parse one of a session of two [`CAP_FAST`] stations (ADR-0165); `long`: of one whose
    /// largest room is [`LONG_MAX_DATA`] (ADR-0170).
    ///
    /// # Errors
    /// If the payload is short.
    pub fn decode_fast(payload: &[u8], long: bool) -> Result<Self, FrameError> {
        let seven = payload.get(..CONTROL_BYTES).ok_or(FrameError::TooShort)?;
        let mut ctl = Self::decode(seven)?;
        ctl.count |= seven[6] & 0x08;
        ctl.wish = seven[6] & 0x40 != 0;
        let missed = (seven[6] >> 4) & 0x03;
        ctl.missed = if missed == FAST_MISSED_UNKNOWN {
            MISSED_UNKNOWN
        } else {
            missed
        };
        ctl.fast = true;
        if !ctl.window_step() {
            let index = usize::from(ctl.n);
            let room = if long && index == FAST_ROOMS.len() - 1 {
                LONG_MAX_DATA as u8
            } else {
                FAST_ROOMS[index]
            };
            ctl.n = room + ctl.rooms_after();
        }
        Ok(ctl)
    }

    /// Acknowledgement semantics: has `seq` been received — below the base, or set in the
    /// bitmap? A report acknowledges only
    /// what is below `base`.
    #[must_use]
    pub fn received(&self, seq: u8) -> bool {
        let distance = seq_distance(seq, self.base);
        if distance >= WIDE_WINDOW {
            return distance >= SEQ_MOD / 2;
        }
        !self.reports() && (self.bitmap >> distance) & 1 == 1
    }

    /// Whether the bitmap reports the other station's last measurement ([`REPORT`]).
    #[must_use]
    pub const fn reports(&self) -> bool {
        self.bitmap & REPORT != 0
    }

    /// In a report: whether the measurement's frame `index` arrived.
    #[must_use]
    pub const fn measured(&self, index: usize) -> bool {
        self.reports() && index < WIDE_WINDOW - 1 && (self.bitmap >> (index + 1)) & 1 == 1
    }
}

/// The sequence number `n` places after `seq`.
#[must_use]
pub const fn seq_after(seq: u8, n: u8) -> u8 {
    seq.wrapping_add(n)
}

/// Forward distance from `base` to `seq`, 0 … 255.
#[must_use]
pub fn seq_distance(seq: u8, base: u8) -> usize {
    usize::from(seq.wrapping_sub(base))
}

/// Whether `seq` lies in the window that starts at `base`.
#[must_use]
pub fn in_window(seq: u8, base: u8, width: usize) -> bool {
    seq_distance(seq, base) < width
}

// ── the call's acceptance (ADR-0126) ──────────────────────────────────

/// The bits of a caller's code.
pub const CALLER_CODE_BITS: u32 = 7;

/// The CRC-32 of IEEE 802.3 (zlib's), bit by bit: a caller's code is built on it,
/// and this crate takes no dependency for seven bits.
#[must_use]
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// A caller's code: the low seven bits of the CRC-32 of its packed callsign. An acceptance names
/// the call it answers by the session number and this.
///
/// # Errors
/// If the callsign cannot be packed.
pub fn caller_code(call: &str) -> Result<u8, FrameError> {
    let packed = pack_callsign(call)?;
    Ok((crc32(&packed) & ((1 << CALLER_CODE_BITS) - 1)) as u8)
}

/// A call's acceptance: an ANSWER whose session field is 0, which no session's
/// control frame has (session numbers keep their low seven bits set).
#[must_use]
pub fn is_acceptance(payload: &[u8]) -> bool {
    payload.len() >= CONTROL_BYTES
        && payload[1] >> 1 == 0
        && GrantKind::from_bits(payload[0] >> 6) == GrantKind::Answer
}

/// Whole steps up, as the model's ceil less a hair, clamped to four bits.
fn steps_up(seconds: f64, per_second: f64) -> u8 {
    (seconds * per_second - 1e-9).ceil().clamp(0.0, 15.0) as u8
}

/// A call's acceptance: an ANSWER with session field 0 (ADR-0126 §2.1).
///
/// ```text
/// 0: kind ANSWER (2) | 0 (3) | 0 (1) | level (2)
/// 1: 0 (7) | chat (1)
/// 2: fast (1) | 0 (1) | SNR (6)
/// 3: bandwidth (2) | version (6)
/// 4: caller code (7) | compression (1)
/// 5: session (8)
/// 6: turnaround (4) | identifier (4)
/// ```
///
/// `level`: the gap level the called station needs; `snr_db`: how it read the call;
/// `compression`: the called station offers stream compression (capability bit 0, used only if
/// both offer it);
/// `turnaround_s`: 0–1.5 s in 0.1 s steps; `identifier_s`: its closing Morse identifier, 0–7.5 s
/// in 0.5 s steps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcceptFrame {
    /// The caller's code ([`caller_code`]).
    pub caller: u8,
    /// The whole session number.
    pub session: u8,
    /// The gap level the called station needs.
    pub level: u8,
    /// How the called station read the call, whole decibels.
    pub snr_db: Option<f64>,
    /// The called station's air (the capability byte's bandwidth code).
    pub bandwidth: u8,
    /// The called station's link protocol.
    pub version: u8,
    /// The called station's declared turnaround.
    pub turnaround_s: f64,
    /// The called station's closing identifier's length.
    pub identifier_s: f64,
    /// The called station offers stream compression.
    pub compression: bool,
    /// The called station speaks Aether Chat's records (ADR-0155): byte 1's bit 0, which an
    /// acceptance of an earlier version leaves clear.
    pub chat: bool,
    /// The called station offers [`CAP_FAST`] to a caller that did (ADR-0165): byte 2's bit 7,
    /// which an acceptance of an earlier version leaves clear.
    pub fast: bool,
}

impl AcceptFrame {
    /// The called station's capability byte as the acceptance states it: its bandwidth, its
    /// compression, Aether Chat and the fast session (no level: an answer carries none).
    #[must_use]
    pub fn capabilities(&self) -> u8 {
        ((self.bandwidth & 0x03) << 1)
            | u8::from(self.compression)
            | if self.chat { CAP_CHAT } else { 0 }
            | if self.fast { CAP_FAST } else { 0 }
    }

    /// Serialise into exactly [`CONTROL_BYTES`] bytes.
    #[must_use]
    pub fn encode(&self) -> [u8; CONTROL_BYTES] {
        let snr = match self.snr_db {
            None => GRANT_SNR_UNKNOWN,
            Some(value) => ((value.round_ties_even().clamp(-31.0, 31.0) as i8) as u8) & 0x3F,
        };
        [
            (GrantKind::Answer.to_bits() << 6) | (self.level & 0x03),
            u8::from(self.chat),
            (u8::from(self.fast) << 7) | snr,
            ((self.bandwidth & 0x03) << 6) | (self.version & 0x3F),
            ((self.caller & 0x7F) << 1) | u8::from(self.compression),
            self.session,
            (steps_up(self.turnaround_s, 10.0) << 4) | steps_up(self.identifier_s, 2.0),
        ]
    }

    /// Parse one.
    ///
    /// # Errors
    /// If the payload is not an acceptance.
    pub fn decode(payload: &[u8]) -> Result<Self, FrameError> {
        if payload.len() < CONTROL_BYTES {
            return Err(FrameError::TooShort);
        }
        if !is_acceptance(payload) {
            return Err(FrameError::UnknownKind(payload[0] >> 6));
        }
        let raw = payload[2] & 0x3F;
        let snr_db = (raw != GRANT_SNR_UNKNOWN).then(|| {
            f64::from(if raw >= 32 {
                i16::from(raw) - 64
            } else {
                i16::from(raw)
            })
        });
        Ok(Self {
            caller: payload[4] >> 1,
            session: payload[5],
            level: payload[0] & 0x03,
            snr_db,
            bandwidth: payload[3] >> 6,
            version: payload[3] & 0x3F,
            turnaround_s: f64::from(payload[6] >> 4) / 10.0,
            identifier_s: f64::from(payload[6] & 0x0F) / 2.0,
            compression: payload[4] & 0x01 != 0,
            chat: payload[1] & 0x01 != 0,
            fast: payload[2] & 0x80 != 0,
        })
    }
}

// ── beacons ──────────────────────────────────────────────────────────

/// A beacon's capability byte, bit 6: the beacon says whether calls to its callsign are answered
/// now, in bit 5 (ADR-0140). A beacon from before that has both clear, and says nothing.
pub const BEACON_STATES_ANSWERING: u8 = 0x40;
/// A beacon's capability byte, bit 5, with bit 6 set: calls to its callsign are answered now.
pub const BEACON_ANSWERS: u8 = 0x20;
/// A beacon's capability byte, bit 7: its station speaks Aether Chat's records (ADR-0155). A
/// beacon from before that leaves it clear.
pub const BEACON_CHAT: u8 = 0x80;

/// The largest value of a position's 24-bit latitude or longitude (ADR-0142).
const EXACT_STEPS: f64 = 16_777_215.0;

/// Where a beacon says its station is (ADR-0142): a Maidenhead square of four or six
/// characters, or the latitude and longitude to about two metres.
#[derive(Debug, Clone, PartialEq)]
pub enum BeaconPosition {
    /// A four-character square, as `EM73`.
    Grid4(String),
    /// A six-character square, as `EM73tr`.
    Grid6(String),
    /// Degrees north and east.
    Exact {
        /// Latitude, −90 to 90.
        lat: f64,
        /// Longitude, −180 to 180.
        lon: f64,
    },
}

/// The body of a `BEACON` frame (air-interface §7.4): the callsign, then a capability byte stating
/// the bandwidth the sender runs (ADR-0024) and, from ADR-0140, whether calls to it are answered
/// now; then, from ADR-0142, a precision byte and the position. A receiver of an earlier version
/// reads the callsign and never looks further; a body that ends early says less.
#[derive(Debug, Clone, PartialEq)]
pub struct BeaconBody {
    /// The callsign, or the name a host program gave the beacon.
    pub callsign: String,
    /// The bandwidth the sender runs, hertz; `None` when the beacon does not say.
    pub bandwidth_hz: Option<usize>,
    /// Whether calls to the callsign are answered now; `None` when the beacon does not say.
    pub answers: Option<bool>,
    /// Where the station is, when the beacon says.
    pub position: Option<BeaconPosition>,
    /// The level ladder ahead of the beacon and the stations its sender heard best where, on
    /// an air whose level is calibrated (ADR-0149).
    pub levels: Option<BeaconLevels>,
    /// The station speaks Aether Chat's records (ADR-0155).
    pub chat: bool,
}

/// A station a beacon names, with the level its sender heard that station's beacon ladder best
/// at (ADR-0149).
#[derive(Debug, Clone, PartialEq)]
pub struct HeardLevel {
    /// The named station's code ([`beacon_code`]).
    pub code: u16,
    /// The level, dB of the named station's drive, its own ladder's step heard best
    /// (half decibels on the air).
    pub best_db: f64,
    /// The SNDR heard there, dB (whole decibels on the air).
    pub sndr_db: f64,
}

/// What a beacon says of levels (ADR-0149): the middle step of the ladder ahead of it, and up
/// to [`BEACON_HEARD_MOST`] stations heard with the level each is heard best at.
#[derive(Debug, Clone, PartialEq)]
pub struct BeaconLevels {
    /// The ladder's middle step, dB of the sender's drive (half decibels on the air).
    pub centre_db: f64,
    /// The stations heard.
    pub heard: Vec<HeardLevel>,
}

/// The most stations a beacon names with their levels (ADR-0149).
pub const BEACON_HEARD_MOST: usize = 3;

/// The tag that opens a beacon's level section (ADR-0149).
const BEACON_LEVELS_TAG: u8 = 1;

/// A station's code in a beacon's level section: the low sixteen bits of the CRC-32 of its
/// packed callsign (ADR-0149).
///
/// # Errors
/// If the callsign cannot be packed.
pub fn beacon_code(call: &str) -> Result<u16, FrameError> {
    let packed = pack_callsign(call)?;
    Ok((crc32(&packed) & 0xFFFF) as u16)
}

/// A level as a beacon carries it: half decibels in a signed byte.
fn half_db(db: f64) -> u8 {
    // clamped to the byte, so the cast cannot truncate
    #[allow(clippy::cast_possible_truncation)]
    let q = (db * 2.0).round().clamp(-128.0, 127.0) as i8;
    q.to_ne_bytes()[0]
}

/// A whole decibel in a signed byte.
fn whole_db(db: f64) -> u8 {
    #[allow(clippy::cast_possible_truncation)]
    let q = db.round().clamp(-128.0, 127.0) as i8;
    q.to_ne_bytes()[0]
}

/// The bytes a precision byte at `rest[0]` names, itself included; `None` for one this reader
/// does not know.
fn position_len(rest: &[u8]) -> Option<usize> {
    match rest.first()? {
        0 => Some(1),
        1 => Some(3),
        2 => Some(5),
        3 => Some(7),
        _ => None,
    }
}

/// The level section after a beacon's position, when there is one and it is whole.
fn levels_in(rest: &[u8]) -> Option<BeaconLevels> {
    if rest.first() != Some(&BEACON_LEVELS_TAG) {
        return None;
    }
    let signed = |b: u8| f64::from(i8::from_ne_bytes([b]));
    let centre_db = signed(*rest.get(1)?) / 2.0;
    let n = usize::from(*rest.get(2)?);
    let heard = (0..n)
        .map(|i| {
            let e = rest.get(3 + 4 * i..7 + 4 * i)?;
            Some(HeardLevel {
                code: u16::from_be_bytes([e[0], e[1]]),
                best_db: signed(e[2]) / 2.0,
                sndr_db: signed(e[3]),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(BeaconLevels { centre_db, heard })
}

/// A Maidenhead square's indices: across and up, in squares of its own size.
fn square_indices(grid: &str) -> Option<(u32, u32)> {
    let b = grid.as_bytes();
    let letter = |c: u8, most: u8| {
        c.to_ascii_uppercase()
            .checked_sub(b'A')
            .filter(|&v| v <= most)
    };
    let digit = |c: u8| c.checked_sub(b'0').filter(|&v| v <= 9);
    let (fx, fy) = (
        u32::from(letter(*b.first()?, 17)?),
        u32::from(letter(*b.get(1)?, 17)?),
    );
    let (sx, sy) = (u32::from(digit(*b.get(2)?)?), u32::from(digit(*b.get(3)?)?));
    match b.len() {
        4 => Some((fx * 10 + sx, fy * 10 + sy)),
        6 => {
            let (ux, uy) = (u32::from(letter(b[4], 23)?), u32::from(letter(b[5], 23)?));
            Some((fx * 240 + sx * 24 + ux, fy * 240 + sy * 24 + uy))
        }
        _ => None,
    }
}

/// The square whose indices these are, of `chars` characters.
fn square_named(x: u32, y: u32, chars: usize) -> Option<String> {
    let letter = |v: u32, base: u8| u8::try_from(v).ok().map(|v| char::from(base + v));
    let digit = |v: u32| u8::try_from(v).ok().map(|v| char::from(b'0' + v));
    let mut out = String::with_capacity(chars);
    if chars == 4 {
        if x >= 180 || y >= 180 {
            return None;
        }
        out.push(letter(x / 10, b'A')?);
        out.push(letter(y / 10, b'A')?);
        out.push(digit(x % 10)?);
        out.push(digit(y % 10)?);
    } else {
        if x >= 4320 || y >= 4320 {
            return None;
        }
        out.push(letter(x / 240, b'A')?);
        out.push(letter(y / 240, b'A')?);
        out.push(digit(x % 240 / 24)?);
        out.push(digit(y % 240 / 24)?);
        out.push(letter(x % 24, b'a')?);
        out.push(letter(y % 24, b'a')?);
    }
    Some(out)
}

/// The position after a beacon's capability byte: its precision byte and the bytes it names;
/// `None` for a precision this reader does not know, or bytes cut short.
fn position_in(rest: &[u8]) -> Option<BeaconPosition> {
    let word = |at: usize, len: usize| -> Option<u32> {
        let bytes = rest.get(at..at + len)?;
        Some(bytes.iter().fold(0, |acc, &b| (acc << 8) | u32::from(b)))
    };
    match rest.first()? {
        1 => square_named(word(1, 1)?, word(2, 1)?, 4).map(BeaconPosition::Grid4),
        2 => {
            let both = word(1, 4)?;
            square_named(both >> 13, both & 0x1FFF, 6).map(BeaconPosition::Grid6)
        }
        3 => Some(BeaconPosition::Exact {
            lat: f64::from(word(1, 3)?) / EXACT_STEPS * 180.0 - 90.0,
            lon: f64::from(word(4, 3)?) / EXACT_STEPS * 360.0 - 180.0,
        }),
        _ => None,
    }
}

impl BeaconBody {
    /// The body's bytes.
    ///
    /// # Errors
    /// If the callsign will not pack, the bandwidth is one the air interface does not name, or a
    /// square is not one.
    pub fn encode(&self) -> Result<Vec<u8>, FrameError> {
        let mut out = pack_callsign(&self.callsign)?.to_vec();
        if self
            .bandwidth_hz
            .is_some_and(|hz| bandwidth_code_of(hz).is_none())
        {
            return Err(FrameError::OutOfRange);
        }
        let mut caps = self.bandwidth_hz.map_or(0, |hz| with_bandwidth(0, hz));
        if let Some(answers) = self.answers {
            caps |= BEACON_STATES_ANSWERING;
            if answers {
                caps |= BEACON_ANSWERS;
            }
        }
        if self.chat {
            caps |= BEACON_CHAT;
        }
        out.push(caps);
        match &self.position {
            None => {}
            Some(BeaconPosition::Grid4(grid)) => {
                let (x, y) = square_indices(grid)
                    .filter(|_| grid.len() == 4)
                    .ok_or(FrameError::OutOfRange)?;
                out.extend([
                    1,
                    u8::try_from(x).map_err(|_| FrameError::OutOfRange)?,
                    u8::try_from(y).map_err(|_| FrameError::OutOfRange)?,
                ]);
            }
            Some(BeaconPosition::Grid6(grid)) => {
                let (x, y) = square_indices(grid)
                    .filter(|_| grid.len() == 6)
                    .ok_or(FrameError::OutOfRange)?;
                out.push(2);
                out.extend(((x << 13) | y).to_be_bytes());
            }
            Some(BeaconPosition::Exact { lat, lon }) => {
                if !(-90.0..=90.0).contains(lat) || !(-180.0..=180.0).contains(lon) {
                    return Err(FrameError::OutOfRange);
                }
                // within range, so the rounded steps fit 24 bits
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let step = |v: f64, span: f64| ((v / span) * EXACT_STEPS).round() as u32;
                out.push(3);
                out.extend(&step(lat + 90.0, 180.0).to_be_bytes()[1..]);
                out.extend(&step(lon + 180.0, 360.0).to_be_bytes()[1..]);
            }
        }
        if let Some(levels) = &self.levels {
            if self.position.is_none() {
                // precision 0: no position, and the level section follows
                out.push(0);
            }
            out.extend([
                BEACON_LEVELS_TAG,
                half_db(levels.centre_db),
                u8::try_from(levels.heard.len()).map_err(|_| FrameError::OutOfRange)?,
            ]);
            for h in &levels.heard {
                out.extend(h.code.to_be_bytes());
                out.extend([half_db(h.best_db), whole_db(h.sndr_db)]);
            }
        }
        Ok(out)
    }

    /// A body as a receiver reads it: the callsign, and whatever follows it that it can read.
    /// A precision it does not know says no position.
    ///
    /// # Errors
    /// If the callsign is missing or will not unpack.
    pub fn decode(body: &[u8]) -> Result<BeaconBody, FrameError> {
        let callsign = unpack_callsign(body)?;
        let caps = body.get(CALL_BYTES).copied();
        let bandwidth_hz = caps.and_then(bandwidth_hz_of);
        let answers = caps
            .filter(|c| c & BEACON_STATES_ANSWERING != 0)
            .map(|c| c & BEACON_ANSWERS != 0);
        let chat = caps.is_some_and(|c| c & BEACON_CHAT != 0);
        let rest = body.get(CALL_BYTES + 1..).unwrap_or(&[]);
        let position = position_in(rest);
        let levels = position_len(rest)
            .and_then(|len| rest.get(len..))
            .and_then(levels_in);
        Ok(BeaconBody {
            callsign,
            bandwidth_hz,
            answers,
            position,
            levels,
            chat,
        })
    }
}

#[cfg(test)]
mod beacon_tests {
    use super::{
        BeaconBody, BeaconLevels, BeaconPosition, CALL_BYTES, HeardLevel, beacon_code,
        pack_callsign, with_bandwidth,
    };

    fn body(answers: Option<bool>, position: Option<BeaconPosition>) -> BeaconBody {
        BeaconBody {
            callsign: "KK4ODA".into(),
            bandwidth_hz: Some(2300),
            answers,
            position,
            levels: None,
            chat: false,
        }
    }

    fn levels(n: usize) -> BeaconLevels {
        let calls = ["WD5EMA", "N0CALL", "KK4ODA-1"];
        BeaconLevels {
            centre_db: -20.5,
            heard: calls[..n]
                .iter()
                .enumerate()
                .map(|(i, c)| HeardLevel {
                    code: beacon_code(c).expect("packs"),
                    best_db: -24.0 + 1.5 * i as f64,
                    sndr_db: 31.0 - 4.0 * i as f64,
                })
                .collect(),
        }
    }

    #[test]
    fn a_beacon_says_its_station_speaks_chat_in_bit_7() {
        for answers in [None, Some(false), Some(true)] {
            let mut b = body(answers, Some(BeaconPosition::Grid4("EM73".into())));
            b.chat = true;
            let bytes = b.encode().expect("encodes");
            assert_eq!(bytes[CALL_BYTES] & super::BEACON_CHAT, super::BEACON_CHAT);
            assert_eq!(BeaconBody::decode(&bytes).expect("decodes"), b);
            // the bandwidth and the answering bits read as before
            b.chat = false;
            let plain = b.encode().expect("encodes");
            assert_eq!(bytes[CALL_BYTES] & !super::BEACON_CHAT, plain[CALL_BYTES]);
        }
    }

    #[test]
    fn a_beacons_levels_read_back_after_any_position_or_none() {
        for position in [
            None,
            Some(BeaconPosition::Grid4("EM73".into())),
            Some(BeaconPosition::Grid6("EM73tr".into())),
        ] {
            for n in 0..=3 {
                let mut b = body(Some(true), position.clone());
                b.levels = Some(levels(n));
                let bytes = b.encode().expect("encodes");
                assert_eq!(BeaconBody::decode(&bytes).expect("decodes"), b);
            }
        }
        // the section with no position: a precision byte 0, the tag, centre, count, four bytes
        // a station
        let mut b = body(Some(true), None);
        b.levels = Some(levels(3));
        assert_eq!(
            b.encode().expect("encodes").len(),
            CALL_BYTES + 1 + 1 + 3 + 12
        );
    }

    #[test]
    fn a_reader_from_before_the_levels_reads_the_same_position() {
        let mut b = body(Some(true), Some(BeaconPosition::Grid6("EM73tr".into())));
        b.levels = Some(levels(2));
        let bytes = b.encode().expect("encodes");
        // ADR-0142's reader takes the position and never looks past it
        assert_eq!(
            super::position_in(&bytes[CALL_BYTES + 1..]),
            Some(BeaconPosition::Grid6("EM73tr".into()))
        );
        // and with no position, precision 0 is a precision it does not know: no position
        let mut none = body(Some(true), None);
        none.levels = Some(levels(1));
        let bytes = none.encode().expect("encodes");
        assert_eq!(super::position_in(&bytes[CALL_BYTES + 1..]), None);
        // a section cut short says no levels; the rest still reads
        let cut = &bytes[..bytes.len() - 1];
        let read = BeaconBody::decode(cut).expect("decodes");
        assert_eq!((read.answers, read.levels), (Some(true), None));
    }

    #[test]
    fn a_beacon_body_reads_back_whatever_it_says() {
        for b in [
            body(None, None),
            body(Some(true), None),
            body(Some(false), Some(BeaconPosition::Grid4("EM73".into()))),
            body(Some(true), Some(BeaconPosition::Grid6("EM73tr".into()))),
            body(None, Some(BeaconPosition::Grid6("RR99xx".into()))),
            body(None, Some(BeaconPosition::Grid6("AA00aa".into()))),
        ] {
            assert_eq!(
                BeaconBody::decode(&b.encode().expect("encodes")).expect("decodes"),
                b
            );
        }
        let exact = body(
            Some(true),
            Some(BeaconPosition::Exact {
                lat: 33.78123,
                lon: -84.38765,
            }),
        );
        let bytes = exact.encode().expect("encodes");
        assert_eq!(bytes.len(), CALL_BYTES + 1 + 1 + 6, "fifteen bytes at most");
        let Some(BeaconPosition::Exact { lat, lon }) =
            BeaconBody::decode(&bytes).expect("decodes").position
        else {
            panic!("an exact position");
        };
        // 24 bits: a step of 180/2^24 degrees north, 360/2^24 east, about 1.2 m and 2.4 m
        assert!((lat - 33.78123).abs() < 1.1e-5, "{lat}");
        assert!((lon + 84.38765).abs() < 2.2e-5, "{lon}");
    }

    #[test]
    fn a_body_from_before_says_less_and_an_older_reader_reads_the_callsign() {
        // ADR-0024's body: the callsign and the bandwidth, no word on answering, no position
        let mut old = pack_callsign("N2CALL").expect("packs").to_vec();
        old.push(with_bandwidth(0, 500));
        let read = BeaconBody::decode(&old).expect("decodes");
        assert_eq!(
            (read.bandwidth_hz, read.answers, read.position),
            (Some(500), None, None)
        );
        // the callsign alone, from before ADR-0024
        let older = pack_callsign("N2CALL").expect("packs");
        assert_eq!(
            BeaconBody::decode(&older).expect("decodes").bandwidth_hz,
            None
        );
        // a new body's first seven bytes are the callsign an older receiver unpacks
        let new = body(Some(true), Some(BeaconPosition::Grid6("EM73tr".into())))
            .encode()
            .expect("encodes");
        assert_eq!(super::unpack_callsign(&new).expect("unpacks"), "KK4ODA");
        // and its bandwidth bits are where they were
        assert_eq!(super::bandwidth_hz_of(new[CALL_BYTES]), Some(2300));
        // a precision this reader does not know is no position
        let mut unknown = old.clone();
        unknown.extend([9, 1, 2]);
        assert_eq!(
            BeaconBody::decode(&unknown).expect("decodes").position,
            None
        );
    }

    #[test]
    fn a_beacons_bytes_are_the_air_interfaces_worked_examples() {
        // air-interface.md §7.4: EM73 is squares 47 across and 123 up; EM84cl subsquares
        // 1154 and 2987, as `x << 13 | y`; the answering bits are 6 (said) and 5 (yes)
        let caps = |b: &BeaconBody| b.encode().expect("encodes")[CALL_BYTES..].to_vec();
        assert_eq!(
            caps(&body(
                Some(true),
                Some(BeaconPosition::Grid4("EM73".into()))
            )),
            [with_bandwidth(0, 2300) | 0x60, 1, 47, 123]
        );
        let (across, up): (u32, u32) = (1154, 2987);
        let word = (across << 13) | up;
        let mut grid6 = vec![with_bandwidth(0, 2300) | 0x40, 2];
        grid6.extend(word.to_be_bytes());
        assert_eq!(
            caps(&body(
                Some(false),
                Some(BeaconPosition::Grid6("EM84cl".into()))
            )),
            grid6
        );
        // the exact position's steps: round((lat + 90) / 180 × (2^24 − 1)), and the same over
        // 360 for the longitude
        let exact = caps(&body(
            None,
            Some(BeaconPosition::Exact { lat: 0.0, lon: 0.0 }),
        ));
        assert_eq!(
            exact,
            [
                with_bandwidth(0, 2300),
                3,
                0x80,
                0x00,
                0x00,
                0x80,
                0x00,
                0x00
            ]
        );
    }

    #[test]
    fn a_square_that_is_not_one_is_refused() {
        for grid in ["EM7", "ZZ99", "EM73zz", "EM7a"] {
            let b = body(None, Some(BeaconPosition::Grid4(grid.into())));
            assert!(b.encode().is_err(), "{grid}");
        }
        let far = body(
            None,
            Some(BeaconPosition::Exact {
                lat: 91.0,
                lon: 0.0,
            }),
        );
        assert!(far.encode().is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_caller_code_is_built_on_zlibs_crc32() {
        // the CRC-32 check value of every catalogue (IEEE 802.3, reflected, zlib's)
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn an_acceptance_is_never_a_session_control_frame() {
        for kind in [
            GrantKind::Header,
            GrantKind::Answer,
            GrantKind::Disc,
            GrantKind::DiscAck,
        ] {
            for session in 1..=127_u8 {
                let frame = GrantFrame::new(kind, session);
                assert!(!is_acceptance(&frame.encode()), "{kind:?} {session}");
            }
        }
    }

    #[test]
    fn callsigns_round_trip() {
        for call in ["W4ODA", "KK4XYZ", "M0ABC", "VK2DEF/P", "A1", "9Z9ZZZ9ZZ"] {
            let packed = pack_callsign(call).expect("pack");
            assert_eq!(packed.len(), CALL_BYTES);
            assert_eq!(unpack_callsign(&packed).expect("unpack"), call);
        }
    }

    #[test]
    fn bad_callsigns_are_rejected() {
        assert!(pack_callsign("").is_err());
        assert!(pack_callsign("TOOLONGCALL").is_err());
        assert!(pack_callsign("W4ODA!").is_err());
        assert!(unpack_callsign(&[0, 1]).is_err());
    }

    #[test]
    fn data_frames_round_trip_full_and_partial() {
        let capacity = 144;
        for body_len in [
            0usize,
            5,
            capacity - DATA_HEADER - 2,
            capacity - DATA_HEADER,
        ] {
            let body: Vec<u8> = (0..body_len).map(|i| (i % 251) as u8).collect();
            let header = DataHeader {
                kind: DataKind::Data,
                seq: 200,
                session: 42,
                piece: None,
            };
            let frame = encode_data(&header, &body, capacity).expect("encode");
            assert_eq!(frame.len(), capacity);
            let (got_header, got_body) = decode_data(&frame).expect("decode");
            assert_eq!(got_header, header);
            assert_eq!(got_body, body, "body length {body_len}");
        }
    }

    #[test]
    fn a_body_in_pieces_fits_its_frames_and_makes_the_body_again() {
        // ADR-0086: every piece fits its frame, the one length the container cannot carry
        // included, the offsets run on, and the last piece says so
        for capacity in [24usize, 25, 51, 137, 732] {
            let room = capacity - DATA_HEADER - FRAGMENT_HEADER;
            for body_len in 1..3 * room + 3 {
                let body: Vec<u8> = (0..body_len).map(|i| ((7 * i + 1) % 256) as u8).collect();
                let parts = pieces(&body, capacity).expect("pieces");
                let mut got = Vec::new();
                for (n, (piece, bytes)) in parts.iter().enumerate() {
                    assert_eq!(usize::from(piece.offset), got.len());
                    assert!(!bytes.is_empty(), "an empty piece at {capacity}/{body_len}");
                    assert_eq!(piece.last, n == parts.len() - 1);
                    let header = DataHeader {
                        kind: DataKind::Data,
                        seq: 9,
                        session: 42,
                        piece: Some(*piece),
                    };
                    let frame = encode_data(&header, bytes, capacity).expect("encode");
                    assert_eq!(frame.len(), capacity);
                    assert_eq!(
                        decode_data(&frame).expect("decode"),
                        (header, bytes.clone())
                    );
                    got.extend_from_slice(bytes);
                }
                assert_eq!(got, body);
                assert!(parts.len() <= body_len.div_ceil(room) + 1);
            }
        }
        assert!(pieces(&[1, 2, 3], DATA_HEADER + FRAGMENT_HEADER + 2).is_err());
    }

    #[test]
    fn a_piece_header_is_twelve_bits_of_offset_and_a_last_flag() {
        let header = DataHeader {
            kind: DataKind::Data,
            seq: 3,
            session: 4,
            piece: Some(Piece {
                offset: FRAGMENT_MAX_OFFSET,
                last: true,
            }),
        };
        let frame = encode_data(&header, b"xyz", 24).expect("encode");
        assert_eq!(frame[..5], [0x03, 3, 4, 0xFF, 0xF8]); // DATA, FRAGMENT | PARTIAL
        assert_eq!(
            decode_data(&frame).expect("decode"),
            (header, b"xyz".to_vec())
        );
        let too_far = DataHeader {
            piece: Some(Piece {
                offset: FRAGMENT_MAX_OFFSET + 1,
                last: false,
            }),
            ..header
        };
        assert_eq!(
            encode_data(&too_far, b"xyz", 24),
            Err(FrameError::OutOfRange)
        );
    }

    #[test]
    fn a_retransmission_encodes_identically() {
        // HARQ combines identical codewords, so the encoded bytes must depend on nothing
        // beyond (header, body, capacity).
        let header = DataHeader {
            kind: DataKind::Data,
            seq: 7,
            session: 3,
            piece: None,
        };
        let body: Vec<u8> = (0..100).collect();
        assert_eq!(
            encode_data(&header, &body, 144).unwrap(),
            encode_data(&header, &body, 144).unwrap()
        );
    }

    #[test]
    fn connect_bodies_round_trip() {
        let body = ConnectBody {
            src: "W4ODA".into(),
            dst: "KK4XYZ".into(),
            caps: 0b101,
            version: 1,
            snr_db: None,
            turnaround_s: 0.0,
            identifier_s: 0.0,
        };
        let encoded = body.encode().expect("encode");
        assert_eq!(encoded.len(), CONNECT_BODY_BYTES);
        assert_eq!(ConnectBody::decode(&encoded).expect("decode"), body);
    }

    #[test]
    fn snr_ties_round_to_even() {
        // pinned because it differs between languages: see the note on `snr_byte`
        let read = |snr: f64| snr_from_byte(snr_byte(Some(snr)));
        assert_eq!(read(12.5), Some(12.0));
        assert_eq!(read(13.5), Some(14.0));
        assert_eq!(read(-12.5), Some(-12.0));
    }

    #[test]
    fn snr_is_clamped_to_the_reportable_range() {
        assert_eq!(snr_from_byte(snr_byte(Some(99.0))), Some(40.0));
        assert_eq!(snr_from_byte(snr_byte(Some(-99.0))), Some(-40.0));
    }

    #[test]
    fn an_unmeasured_snr_survives_the_round_trip() {
        assert_eq!(snr_byte(None), SNR_UNKNOWN);
        assert_eq!(snr_from_byte(snr_byte(None)), None);
    }

    #[test]
    fn sequence_arithmetic_wraps() {
        assert_eq!(seq_after(255, 1), 0);
        assert_eq!(seq_distance(0, 255), 1);
        assert!(in_window(3, 0, WINDOW));
        assert!(!in_window(200, 0, WINDOW));
    }

    #[test]
    fn a_beacon_carries_a_callsign_and_nothing_else() {
        // unproto: no session, no sequence, just who is transmitting
        let header = DataHeader {
            kind: DataKind::Beacon,
            seq: 0,
            session: 0,
            piece: None,
        };
        let body = pack_callsign("W4ODA").expect("pack");
        let frame = encode_data(&header, &body, 26).expect("encode");
        let (got_header, got_body) = decode_data(&frame).expect("decode");
        assert_eq!(got_header, header);
        assert_eq!(unpack_callsign(&got_body).expect("unpack"), "W4ODA");
    }

    #[test]
    fn every_data_kind_survives_the_header_byte() {
        for kind in [
            DataKind::Data,
            DataKind::ConnectReq,
            DataKind::ConnectAck,
            DataKind::Beacon,
            DataKind::Probe,
            DataKind::ProbeAck,
            DataKind::Datagram,
            DataKind::Measure,
        ] {
            let header = DataHeader {
                kind,
                seq: 5,
                session: 9,
                piece: None,
            };
            let frame = encode_data(&header, b"x", 26).expect("encode");
            assert_eq!(decode_data(&frame).expect("decode").0.kind, kind);
        }
    }

    #[test]
    fn malformed_frames_are_errors_not_panics() {
        assert!(matches!(decode_data(&[0, 1]), Err(FrameError::TooShort)));
        // the kind's three bits are all in use since protocol 9: 7 is a measurement frame
        assert!(matches!(
            decode_data(&[0xE0, 0, 0]),
            Ok((
                DataHeader {
                    kind: DataKind::Measure,
                    ..
                },
                _
            ))
        ));
        assert_eq!(data_kind(&[0xE0]), Some(DataKind::Measure));
        assert_eq!(data_kind(&[]), None);
        assert!(matches!(
            GrantFrame::decode(&[0, 1]),
            Err(FrameError::TooShort)
        ));
        // a PARTIAL frame whose declared length overruns
        assert!(matches!(
            decode_data(&[0x01, 0, 0, 0xFF, 0xFF, 1, 2]),
            Err(FrameError::BadLength)
        ));
    }
}

// ── the identification frame (ADR-0127) ─────────────────────────────

/// Characters of the callsign one identification frame carries.
pub const IDENT_CHARS: usize = 6;

/// The longest callsign the data identifier sends: two frames back to back.
pub const IDENT_MAX_CHARS: usize = 2 * IDENT_CHARS;

/// The callsign as an identifier sends it — the Morse identifier's rule (`cwid::sent_as`,
/// ADR-0076): upper case, no SSID, `-T` or `-R`, every `/` part kept.
#[must_use]
pub fn ident_callsign(call: &str) -> String {
    call.trim()
        .to_ascii_uppercase()
        .split('/')
        .map(|part| part.split('-').next().unwrap_or_default())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// An identification frame: a DISC whose session field is 0, which no session's control frame
/// has (session numbers keep their low seven bits set).
#[must_use]
pub fn is_identification(payload: &[u8]) -> bool {
    payload.len() >= CONTROL_BYTES
        && payload[1] >> 1 == 0
        && GrantKind::from_bits(payload[0] >> 6) == GrantKind::Disc
}

/// The data identifier (ADR-0127 §2.2): a DISC with session field 0, the callsign in 7-bit
/// ASCII (ITU-T T.50).
///
/// ```text
/// 0: kind DISC (2) | more (1) | 0 (3) | characters, bits 41–40
/// 1: 0 (7) | 0 (1)
/// 2–6: characters, bits 39–0
/// ```
///
/// The 42-bit character field holds six characters, the first in its top seven bits; a
/// callsign shorter than six ends at the first NUL. `more`: one frame more of the callsign
/// follows, back to back. The four zero bits are reserved: sent as 0, ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentFrame {
    /// Up to six characters of the callsign.
    pub text: String,
    /// One frame more of the callsign follows.
    pub more: bool,
}

impl IdentFrame {
    /// Serialise into exactly [`CONTROL_BYTES`] bytes.
    ///
    /// # Errors
    /// [`FrameError::BadCallsign`] for more than six characters or one outside 7-bit ASCII.
    pub fn encode(&self) -> Result<[u8; CONTROL_BYTES], FrameError> {
        if self.text.len() > IDENT_CHARS || !self.text.is_ascii() {
            return Err(FrameError::BadCallsign);
        }
        let mut field: u64 = 0;
        for (i, byte) in self.text.bytes().enumerate() {
            field |= u64::from(byte) << (7 * (IDENT_CHARS - 1 - i));
        }
        let mut out = [0u8; CONTROL_BYTES];
        out[0] =
            (GrantKind::Disc.to_bits() << 6) | (u8::from(self.more) << 5) | (field >> 40) as u8;
        for (i, byte) in out[2..].iter_mut().enumerate() {
            *byte = (field >> (8 * (4 - i))) as u8;
        }
        Ok(out)
    }

    /// Parse an identification frame.
    ///
    /// # Errors
    /// [`FrameError::TooShort`] or [`FrameError::UnknownKind`] for another control frame,
    /// [`FrameError::BadCallsign`] for no characters or one not printable.
    pub fn decode(payload: &[u8]) -> Result<Self, FrameError> {
        if payload.len() < CONTROL_BYTES {
            return Err(FrameError::TooShort);
        }
        if !is_identification(payload) {
            return Err(FrameError::UnknownKind(payload[0] >> 6));
        }
        let field = (u64::from(payload[0] & 0x03) << 40)
            | payload[2..CONTROL_BYTES]
                .iter()
                .fold(0u64, |acc, &b| (acc << 8) | u64::from(b));
        let mut text = String::new();
        for i in 0..IDENT_CHARS {
            let code = ((field >> (7 * (IDENT_CHARS - 1 - i))) & 0x7F) as u8;
            if code == 0 {
                break;
            }
            if !(0x21..0x7F).contains(&code) {
                return Err(FrameError::BadCallsign);
            }
            text.push(char::from(code));
        }
        if text.is_empty() {
            return Err(FrameError::BadCallsign);
        }
        Ok(Self {
            text,
            more: payload[0] & 0x20 != 0,
        })
    }
}

/// The identification frames of `call`: one for up to six characters as it is sent
/// ([`ident_callsign`]), two back to back for seven to twelve. Longer callsigns are cut.
#[must_use]
pub fn identification_frames(call: &str) -> Vec<IdentFrame> {
    let text: String = ident_callsign(call)
        .chars()
        .filter(char::is_ascii)
        .take(IDENT_MAX_CHARS)
        .collect();
    let pieces: Vec<String> = text
        .as_bytes()
        .chunks(IDENT_CHARS)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect();
    let last = pieces.len().saturating_sub(1);
    pieces
        .into_iter()
        .enumerate()
        .map(|(i, text)| IdentFrame {
            text,
            more: i < last,
        })
        .collect()
}
