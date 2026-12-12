//! IL2P, the Improved Layer 2 Protocol (IL2P specification draft 0.6, 16 March 2024, TARPN): an
//! AX.25 frame carried with Reed-Solomon parity, a scrambler and a compact header. The port of
//! `aether_model.packet.il2p`.
//!
//! On the air: an alternating preamble, the sync word `0xF15E48`, a 13-byte header with 2 parity
//! bytes, the payload in blocks of at most 239 bytes with 16 parity bytes each (large blocks
//! first), and an optional trailing CRC: the AX.25 FCS in four Hamming (7,4) codewords. Bits go
//! most significant first, mark is 1, and no differential encoding is used. The scrambler starts
//! afresh for the header and for every block.
//!
//! A frame whose header translates ("type 1": two addresses in DEC SIXBIT, no digipeaters, a
//! modulo-8 control field, a known PID) carries only its information field; any other goes whole
//! ("type 0"). Type 1 is taken only when the frame translated back is the same bytes.

use crate::{hdlc, rs};

/// The sync word, sent before each packet.
pub const SYNC: u32 = 0x00F1_5E48;
/// Bits in the sync word.
pub const SYNC_BITS: usize = 24;
/// A sync word is taken with at most this many bits wrong.
pub const SYNC_TOLERANCE: u32 = 1;
/// Header bytes before their parity.
pub const HEADER_BYTES: usize = 13;
/// The header's parity bytes.
pub const HEADER_PARITY: usize = 2;
/// Each payload block's parity bytes.
pub const BLOCK_PARITY: usize = 16;
/// The most data bytes in a block.
pub const BLOCK_MOST: usize = 239;
/// The most payload bytes a packet carries.
pub const MOST_PAYLOAD: usize = 1023;

/// Hamming (7,4) codewords of the sixteen nibbles (the specification's encode table).
pub const HAMMING: [u8; 16] = [
    0x00, 0x71, 0x62, 0x13, 0x54, 0x25, 0x36, 0x47, 0x38, 0x49, 0x5A, 0x2B, 0x6C, 0x1D, 0x0E, 0x7F,
];

/// AX.25 PIDs a type 1 header carries, with their IL2P nibbles.
const PIDS: [(u8, u8); 9] = [
    (0x01, 0x3),
    (0x06, 0x4),
    (0x07, 0x5),
    (0x08, 0x6),
    (0xCC, 0xB),
    (0xCD, 0xC),
    (0xCE, 0xD),
    (0xCF, 0xE),
    (0xF0, 0xF),
];
/// AX.25 U-frame control bytes (the P/F bit clear) by IL2P opcode.
const U_CONTROL: [u8; 8] = [0x2F, 0x43, 0x0F, 0x63, 0x87, 0x03, 0xAF, 0xE3];
const UI_OPCODE: u8 = 5;
const S_FRAME: u8 = 0x0;
const U_FRAME: u8 = 0x1;

fn pid_nibble(byte: u8) -> Option<u8> {
    PIDS.iter().find(|p| p.0 == byte).map(|p| p.1)
}

fn pid_byte(nibble: u8) -> Option<u8> {
    PIDS.iter().find(|p| p.1 == nibble).map(|p| p.0)
}

/// The nibble nearest a 7-bit word: the code is perfect, so one lies within one bit.
#[must_use]
pub fn hamming_decode(code: u8) -> u8 {
    let mut nibble = 0u8;
    for (i, &word) in HAMMING.iter().enumerate() {
        if ((code & 0x7F) ^ word).count_ones() <= 1 {
            nibble = u8::try_from(i).unwrap_or(0);
            break;
        }
    }
    nibble
}

fn bits_of(data: &[u8]) -> impl Iterator<Item = u8> + '_ {
    data.iter()
        .flat_map(|&byte| (0..8).rev().map(move |k| (byte >> k) & 1))
}

fn bytes_of(bits: &[u8]) -> Vec<u8> {
    bits.chunks_exact(8)
        .map(|c| c.iter().fold(0u8, |v, &b| v << 1 | b))
        .collect()
}

/// The transmit LFSR (x^9 + x^4 + 1, Galois form) over one header or block, from its initial
/// state, flushed: the output lags five bits, so five zeros push the last out and the first five
/// out are dropped.
#[must_use]
pub fn scramble(data: &[u8]) -> Vec<u8> {
    let mut r = [0u8, 0, 0, 0, 0, 1, 1, 1, 1];
    let mut out = Vec::with_capacity(data.len() * 8 + 5);
    for b in bits_of(data).chain([0; 5]) {
        let fb = r[8];
        let o = r[4] ^ fb;
        r = [b ^ fb, r[0], r[1], r[2], r[3], o, r[5], r[6], r[7]];
        out.push(o);
    }
    bytes_of(&out[5..])
}

/// The receive LFSR: the inverse of [`scramble`].
#[must_use]
pub fn descramble(data: &[u8]) -> Vec<u8> {
    let mut r = [1u8, 1, 1, 1, 1, 0, 0, 0, 0];
    let mut out = Vec::with_capacity(data.len() * 8);
    for b in bits_of(data) {
        out.push(r[8] ^ b);
        r = [b, r[0], r[1], r[2], r[3], r[4] ^ b, r[5], r[6], r[7]];
    }
    bytes_of(&out)
}

/// The payload's block sizes, large blocks first.
#[must_use]
pub fn block_sizes(count: usize) -> Vec<usize> {
    if count == 0 {
        return Vec::new();
    }
    let blocks = count.div_ceil(BLOCK_MOST);
    let small = count / blocks;
    let large = count - blocks * small;
    let mut out = vec![small + 1; large];
    out.resize(blocks, small);
    out
}

/// A shifted AX.25 address character in DEC SIXBIT, if it is one.
fn sixbit(byte: u8) -> Option<u8> {
    if byte & 1 == 1 {
        return None;
    }
    let c = byte >> 1;
    (0x20..=0x5F).contains(&c).then(|| c - 0x20)
}

/// A type 1 header (13 bytes, unscrambled, type and count not yet set) and the payload, if the
/// frame's fields fit one.
fn translate(frame: &[u8]) -> Option<([u8; HEADER_BYTES], &[u8])> {
    if frame.len() < 15 || frame[6] & 1 == 1 || frame[13] & 1 == 0 {
        return None;
    }
    let mut header = [0u8; HEADER_BYTES];
    for (i, &b) in frame[0..6].iter().chain(&frame[7..13]).enumerate() {
        header[i] = sixbit(b)?;
    }
    let command = (frame[6] >> 7) & 1;
    let control = frame[14];
    let mut rest = &frame[15..];
    let p = (control >> 4) & 1;
    let mut ui = 0u8;
    let (pid, ctrl);
    if control & 1 == 0 {
        // an I-frame, with a PID
        pid = pid_nibble(*rest.first()?)?;
        ctrl = p << 6 | (control >> 5) << 3 | (control >> 1) & 7;
        rest = &rest[1..];
    } else if control & 3 == 1 {
        pid = S_FRAME;
        ctrl = p << 6 | (control >> 5) << 3 | command << 2 | (control >> 2) & 3;
    } else {
        let opcode = U_CONTROL.iter().position(|&c| c == control & 0xEF)?;
        let opcode = u8::try_from(opcode).ok()?;
        ctrl = p << 6 | opcode << 3 | command << 2;
        if opcode == UI_OPCODE {
            ui = 1;
            pid = pid_nibble(*rest.first()?)?;
            rest = &rest[1..];
        } else {
            pid = U_FRAME;
        }
    }
    if rest.len() > MOST_PAYLOAD {
        return None;
    }
    header[0] |= ui << 6;
    for i in 0..4 {
        header[1 + i] |= (pid >> (3 - i) & 1) << 6;
    }
    for i in 0..7 {
        header[5 + i] |= (ctrl >> (6 - i) & 1) << 6;
    }
    header[12] = ((frame[6] >> 1) & 0x0F) << 4 | (frame[13] >> 1) & 0x0F;
    Some((header, rest))
}

fn with_type_and_count(header: [u8; HEADER_BYTES], kind: u8, count: usize) -> [u8; HEADER_BYTES] {
    let mut out = header;
    out[1] |= kind << 7;
    for i in 0..10 {
        out[2 + i] |= u8::from((count >> (9 - i)) & 1 == 1) << 7;
    }
    out
}

/// The AX.25 frame a type 1 header and its payload stand for.
fn ax25_of(header: &[u8], payload: &[u8]) -> Option<Vec<u8>> {
    let bit6: Vec<u8> = header.iter().map(|b| (b >> 6) & 1).collect();
    let ui = bit6[0];
    let pid = bit6[1] << 3 | bit6[2] << 2 | bit6[3] << 1 | bit6[4];
    let ctrl = bit6[5..12].iter().fold(0u8, |c, &b| c << 1 | b);
    let p = ctrl >> 6;
    let (command, tail): (u8, Vec<u8>) = if ui == 1 {
        if (ctrl >> 3) & 7 != UI_OPCODE {
            return None;
        }
        ((ctrl >> 2) & 1, vec![0x03 | p << 4, pid_byte(pid)?])
    } else if pid == S_FRAME {
        (
            (ctrl >> 2) & 1,
            vec![((ctrl >> 3) & 7) << 5 | p << 4 | (ctrl & 3) << 2 | 1],
        )
    } else if pid == U_FRAME {
        let opcode = (ctrl >> 3) & 7;
        if opcode == UI_OPCODE {
            return None;
        }
        (
            (ctrl >> 2) & 1,
            vec![U_CONTROL[usize::from(opcode)] | p << 4],
        )
    } else {
        (
            1,
            vec![
                ((ctrl >> 3) & 7) << 5 | p << 4 | (ctrl & 7) << 1,
                pid_byte(pid)?,
            ],
        )
    };
    let call = |start: usize| {
        header[start..start + 6]
            .iter()
            .map(|&b| ((b & 0x3F) + 0x20) << 1)
    };
    let mut out: Vec<u8> = call(0).collect();
    out.push(command << 7 | 0x60 | (header[12] >> 4) << 1);
    out.extend(call(6));
    out.push((1 - command) << 7 | 0x60 | (header[12] & 0x0F) << 1 | 1);
    out.extend(tail);
    out.extend_from_slice(payload);
    Some(out)
}

/// The AX.25 FCS of `frame` in four Hamming codewords, its high nibble first.
#[must_use]
pub fn trailing_crc(frame: &[u8]) -> [u8; 4] {
    let value = hdlc::crc_register(frame, 0xFFFF) ^ 0xFFFF;
    [12, 8, 4, 0].map(|s| HAMMING[usize::from((value >> s) & 0xF)])
}

/// A frame IL2P cannot carry: type 0 holds at most [`MOST_PAYLOAD`] bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooLong(pub usize);

impl std::fmt::Display for TooLong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} bytes: IL2P carries at most {MOST_PAYLOAD}", self.0)
    }
}

impl std::error::Error for TooLong {}

/// The IL2P packet after its sync word: header and parity, blocks and parity, and the trailing
/// CRC when asked.
///
/// `max_fec` sets the header's reserved bit (drafts 0.4 and 0.5 named it Max FEC: 16 parity bytes
/// a block, what draft 0.6 always sends). Dire Wolf 1.7 decodes nothing else, so it is set on the
/// air; the draft's own examples have it clear.
///
/// # Errors
/// [`TooLong`] for a type 0 frame over [`MOST_PAYLOAD`] bytes.
pub fn encode(frame: &[u8], crc: bool, max_fec: bool) -> Result<Vec<u8>, TooLong> {
    let typed = translate(frame).and_then(|(h, rest)| {
        let header = with_type_and_count(h, 1, rest.len());
        (ax25_of(&header, rest).as_deref() == Some(frame)).then_some((header, rest))
    });
    let (mut header, payload) = if let Some(t) = typed {
        t
    } else {
        if frame.len() > MOST_PAYLOAD {
            return Err(TooLong(frame.len()));
        }
        (
            with_type_and_count([0; HEADER_BYTES], 0, frame.len()),
            frame,
        )
    };
    if max_fec {
        header[0] |= 0x80;
    }
    let scrambled = scramble(&header);
    let mut out = scrambled.clone();
    out.extend(rs::encode(&scrambled, HEADER_PARITY, 0));
    let mut at = 0;
    for size in block_sizes(payload.len()) {
        let block = scramble(&payload[at..at + size]);
        out.extend_from_slice(&block);
        out.extend(rs::encode(&block, BLOCK_PARITY, 0));
        at += size;
    }
    if crc {
        out.extend(trailing_crc(frame));
    }
    Ok(out)
}

/// A transmission's bits: `preamble` alternating bits, then each frame's sync word and packet back
/// to back.
///
/// # Errors
/// [`TooLong`] for a frame [`encode`] refuses.
pub fn packet_bits(
    frames: &[Vec<u8>],
    preamble: usize,
    crc: bool,
    max_fec: bool,
) -> Result<Vec<u8>, TooLong> {
    let mut bits: Vec<u8> = (0..preamble).map(|i| u8::from((i + 1) & 1 == 1)).collect();
    for frame in frames {
        bits.extend((0..SYNC_BITS).map(|k| u8::from((SYNC >> (SYNC_BITS - 1 - k)) & 1 == 1)));
        bits.extend(bits_of(&encode(frame, crc, max_fec)?));
    }
    Ok(bits)
}

/// A received header's 15 bytes: the descrambled header, its type and its payload count.
#[must_use]
pub fn decode_header(raw: &[u8]) -> Option<(Vec<u8>, u8, usize)> {
    let fixed = rs::decode(raw, HEADER_PARITY, 0)?;
    let header = descramble(&fixed[..HEADER_BYTES]);
    let kind = header[1] >> 7;
    let count = header[2..12]
        .iter()
        .fold(0usize, |c, &b| c << 1 | usize::from(b >> 7));
    Some((header, kind, count))
}

/// The bytes on the air after the header for a payload of `count` bytes, parity included.
#[must_use]
pub fn payload_length(count: usize) -> usize {
    count + BLOCK_PARITY * block_sizes(count).len()
}

/// The AX.25 frame of a decoded header and its payload's bytes as received.
#[must_use]
pub fn decode_payload(header: &[u8], kind: u8, count: usize, raw: &[u8]) -> Option<Vec<u8>> {
    let mut payload = Vec::with_capacity(count);
    let mut at = 0;
    for size in block_sizes(count) {
        let fixed = rs::decode(raw.get(at..at + size + BLOCK_PARITY)?, BLOCK_PARITY, 0)?;
        payload.extend(descramble(&fixed[..size]));
        at += size + BLOCK_PARITY;
    }
    if kind == 0 {
        return (payload.len() >= hdlc::MIN_FRAME).then_some(payload);
    }
    ax25_of(header, &payload)
}

/// Line levels in (mark 1), frames out: a sync word within one bit, a header that decodes, then
/// the payload its count says. A sync word with every bit inverted is taken too, and what follows
/// read inverted.
#[derive(Debug, Clone, Default)]
pub struct Deframer {
    shift: u32,
    inverted: u8,
    want: usize,
    got: Vec<u8>,
    byte: u8,
    nbits: u8,
    header: Option<(Vec<u8>, u8, usize)>,
}

impl Deframer {
    /// A deframer hunting for a sync word.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn hunt(&mut self) {
        self.shift = 0;
        self.want = 0;
        self.header = None;
        self.got.clear();
    }

    /// One line level; the frame it completes, when it completes a good one.
    pub fn push(&mut self, level: u8) -> Option<Vec<u8>> {
        let bit = level ^ self.inverted;
        if self.want == 0 {
            self.shift = ((self.shift << 1) | u32::from(level)) & 0x00FF_FFFF;
            if (self.shift ^ SYNC).count_ones() <= SYNC_TOLERANCE {
                self.inverted = 0;
            } else if (self.shift ^ SYNC ^ 0x00FF_FFFF).count_ones() <= SYNC_TOLERANCE {
                self.inverted = 1;
            } else {
                return None;
            }
            self.shift = 0;
            self.want = HEADER_BYTES + HEADER_PARITY;
            self.byte = 0;
            self.nbits = 0;
            return None;
        }
        self.byte = self.byte << 1 | bit;
        self.nbits += 1;
        if self.nbits < 8 {
            return None;
        }
        self.got.push(self.byte);
        self.byte = 0;
        self.nbits = 0;
        if self.got.len() < self.want {
            return None;
        }
        let Some((header, kind, count)) = self.header.take() else {
            let Some(decoded) = decode_header(&self.got) else {
                self.hunt();
                return None;
            };
            if decoded.2 == 0 && decoded.1 == 0 {
                self.hunt();
                return None;
            }
            self.got.clear();
            self.want = payload_length(decoded.2);
            if self.want == 0 {
                self.hunt();
                return decode_payload(&decoded.0, decoded.1, decoded.2, &[]);
            }
            self.header = Some(decoded);
            return None;
        };
        let raw = std::mem::take(&mut self.got);
        self.hunt();
        decode_payload(&header, kind, count, &raw)
    }
}

/// Every frame in a run of line levels.
#[must_use]
pub fn deframe(levels: &[u8]) -> Vec<Vec<u8>> {
    let mut d = Deframer::new();
    levels.iter().filter_map(|&l| d.push(l)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|b| u8::from_str_radix(b, 16).unwrap())
            .collect()
    }

    #[test]
    fn the_drafts_ui_example_encodes_exactly() {
        let ax = hex("86 A2 40 40 40 40 60 96 96 68 90 8A 94 FF 03 F0");
        let il2p = hex("6A EA 9C C2 01 11 FC 14 1F DA 6E F2 53 91 BD 47 6C 54 54");
        assert_eq!(encode(&ax, true, false).unwrap(), il2p);
    }

    #[test]
    fn inverted_packets_deframe_back() {
        let ax = hex("96 82 64 88 8A AE E4 96 96 68 90 8A 94 65 B8 CF 30 31 32 33 34 35 36 37 38");
        let bits = packet_bits(std::slice::from_ref(&ax), 16, true, true).unwrap();
        let inverted: Vec<u8> = bits.iter().map(|b| b ^ 1).collect();
        assert_eq!(deframe(&inverted), vec![ax]);
    }
}
