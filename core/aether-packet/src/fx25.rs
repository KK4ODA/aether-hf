//! FX.25: AX.25 with Reed-Solomon parity that a plain AX.25 receiver still reads (ADR-0125). The
//! port of `aether_model.packet.fx25`.
//!
//! On the air, after the preamble flags: a 64-bit correlation tag that names the block's size,
//! then the block: the AX.25 frame as HDLC sends it (opening flag, the stuffed frame and FCS,
//! closing flag), padded to the block's data size with more flag bits, then the parity bytes. The
//! whole is NRZI, like plain AX.25. Tags go least significant bit first, data bytes are packed
//! least significant bit first, and the code is RS(255, 255 - check) over `0x11D` with first root
//! alpha^1, shortened by zeros between the data and the parity, which are not sent (the tag table
//! of the TAPR DCC 2020 paper by JE1WAZ, checked against Dire Wolf 1.7's transmissions).

use crate::hdlc::{self, bits_lsb_first};
use crate::rs;

/// The tag's bits.
pub const TAG_BITS: usize = 64;
/// A tag is taken with at most this many bits wrong.
pub const TAG_TOLERANCE: u32 = 5;
/// RS(255, 255 - check), first root alpha^1.
pub const FIRST_ROOT: usize = 1;
/// The check-byte counts a sender may choose.
pub const CHECKS: [usize; 3] = [16, 32, 64];

/// A correlation tag and the block it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tag {
    /// The tag's number, 0x01 to 0x0B.
    pub number: u8,
    /// Its 64 bits, the first sent in bit 0.
    pub value: u64,
    /// The block's data bytes.
    pub data: usize,
    /// The block's parity bytes.
    pub check: usize,
}

const fn tag(number: u8, value: u64, data: usize, check: usize) -> Tag {
    Tag {
        number,
        value,
        data,
        check,
    }
}

/// The tags FX.25 defines.
pub const TAGS: [Tag; 11] = [
    tag(0x01, 0xB74D_B7DF_8A53_2F3E, 239, 16),
    tag(0x02, 0x26FF_60A6_00CC_8FDE, 128, 16),
    tag(0x03, 0xC7DC_0508_F3D9_B09E, 64, 16),
    tag(0x04, 0x8F05_6EB4_3696_60EE, 32, 16),
    tag(0x05, 0x6E26_0B1A_C583_5FAE, 223, 32),
    tag(0x06, 0xFF94_DC63_4F1C_FF4E, 128, 32),
    tag(0x07, 0x1EB7_B9CD_BC09_C00E, 64, 32),
    tag(0x08, 0xDBF8_69BD_2DBB_1776, 32, 32),
    tag(0x09, 0x3ADB_0C13_DEAE_2836, 191, 64),
    tag(0x0A, 0xAB69_DB6A_5431_88D6, 128, 64),
    tag(0x0B, 0x4A4A_BEC4_A724_B796, 64, 64),
];

/// Bits packed into bytes least significant first; a last partial byte is dropped.
fn pack(bits: &[u8]) -> Vec<u8> {
    bits.chunks_exact(8)
        .map(|c| {
            c.iter()
                .enumerate()
                .fold(0u8, |b, (k, &bit)| b | (bit << k))
        })
        .collect()
}

/// The frame as HDLC sends it: a flag, the stuffed frame and its FCS, a flag.
#[must_use]
pub fn frame_bits_of(frame: &[u8]) -> Vec<u8> {
    let mut bits = hdlc::flag_bits(1);
    bits.extend(hdlc::stuffed(frame));
    bits.extend(hdlc::flag_bits(1));
    bits
}

/// The tag with `check` parity bytes and the fewest data bytes that hold the frame, if any.
#[must_use]
pub fn tag_for(frame: &[u8], check: usize) -> Option<Tag> {
    let need = frame_bits_of(frame).len().div_ceil(8);
    TAGS.iter()
        .filter(|t| t.check == check && t.data >= need)
        .min_by_key(|t| t.data)
        .copied()
}

/// The check bytes of a block's data: the shortened code's zeros go between the two.
#[must_use]
pub fn parity(data: &[u8], check: usize) -> Vec<u8> {
    let mut word = data.to_vec();
    word.resize(255 - check, 0);
    rs::encode(&word, check, FIRST_ROOT)
}

/// The tag and the block (data then parity) for a frame, or `None` when no block holds it.
#[must_use]
pub fn block(frame: &[u8], check: usize) -> Option<(Tag, Vec<u8>)> {
    let tag = tag_for(frame, check)?;
    let mut bits = frame_bits_of(frame);
    while bits.len() < 8 * tag.data {
        bits.extend(hdlc::flag_bits(1));
    }
    let mut out = pack(&bits[..8 * tag.data]);
    let check_bytes = parity(&out, check);
    out.extend(check_bytes);
    Some((tag, out))
}

/// A tag's bits in the order they are sent.
#[must_use]
pub fn tag_bits(tag: &Tag) -> Vec<u8> {
    (0..TAG_BITS)
        .map(|k| ((tag.value >> k) & 1) as u8)
        .collect()
}

/// A check-byte count FX.25 does not send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadCheck(pub usize);

impl std::fmt::Display for BadCheck {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FX.25 sends 16, 32 or 64 check bytes, not {}", self.0)
    }
}

impl std::error::Error for BadCheck {}

/// A transmission's bits before NRZI: `preamble` flags, each frame as an FX.25 block with its tag
/// (a frame no block holds goes as plain AX.25), a flag after each, `postamble` flags.
///
/// # Errors
/// [`BadCheck`] for a check-byte count other than 16, 32 or 64.
pub fn frame_bits(
    frames: &[Vec<u8>],
    preamble: usize,
    postamble: usize,
    check: usize,
) -> Result<Vec<u8>, BadCheck> {
    if !CHECKS.contains(&check) {
        return Err(BadCheck(check));
    }
    let mut out = hdlc::flag_bits(preamble);
    for frame in frames {
        match block(frame, check) {
            Some((tag, blk)) => {
                out.extend(tag_bits(&tag));
                out.extend(bits_lsb_first(&blk));
            }
            None => out.extend(hdlc::stuffed(frame)),
        }
        out.extend(hdlc::flag_bits(1));
    }
    out.extend(hdlc::flag_bits(postamble));
    Ok(out)
}

/// The AX.25 frame in a received block, corrected, and how many of the block's bits follow its
/// closing flag (the padding and the parity); or `None`.
#[must_use]
pub fn decode_block(tag: &Tag, raw: &[u8]) -> Option<(Vec<u8>, usize)> {
    if raw.len() != tag.data + tag.check {
        return None;
    }
    let mut word = raw[..tag.data].to_vec();
    word.resize(255 - tag.check, 0);
    word.extend_from_slice(&raw[tag.data..]);
    let fixed = rs::decode(&word, tag.check, FIRST_ROOT)?;
    if fixed[tag.data..255 - tag.check].iter().any(|&b| b != 0) {
        return None;
    }
    let mut deframer = hdlc::Deframer::new();
    for (k, bit) in bits_lsb_first(&fixed[..tag.data]).enumerate() {
        if let Some(frame) = deframer.push(bit) {
            return Some((frame, 8 * (tag.data + tag.check) - (k + 1)));
        }
    }
    None
}

/// Bits in (after NRZI), frames out: a tag within [`TAG_TOLERANCE`] bits, then the block it
/// names, corrected and read as HDLC.
#[derive(Debug, Clone, Default)]
pub struct Deframer {
    shift: u64,
    tag: Option<Tag>,
    got: Vec<u8>,
    tail: usize,
}

impl Deframer {
    /// A deframer looking for a tag.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// After a frame, the bits its block sent after the frame's closing flag: a plain HDLC
    /// receiver reading the same transmission has the frame that many bits sooner.
    #[must_use]
    pub fn tail(&self) -> usize {
        self.tail
    }

    /// One bit; the frame it completes, when its block decodes.
    pub fn push(&mut self, bit: u8) -> Option<Vec<u8>> {
        let Some(tag) = self.tag else {
            self.shift = (self.shift >> 1) | (u64::from(bit) << (TAG_BITS - 1));
            if let Some(t) = TAGS
                .iter()
                .find(|t| (self.shift ^ t.value).count_ones() <= TAG_TOLERANCE)
            {
                self.tag = Some(*t);
                self.got.clear();
            }
            return None;
        };
        self.got.push(bit);
        if self.got.len() < 8 * (tag.data + tag.check) {
            return None;
        }
        self.tag = None;
        self.shift = 0;
        let (frame, tail) = decode_block(&tag, &pack(&self.got))?;
        self.tail = tail;
        Some(frame)
    }
}

/// Every frame in `bits` (after NRZI) that came in a block and decoded.
#[must_use]
pub fn deframe(bits: &[u8]) -> Vec<Vec<u8>> {
    let mut d = Deframer::new();
    bits.iter().filter_map(|&b| d.push(b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_corrects_half_its_parity() {
        let frame: Vec<u8> = (0..40u8).map(|i| i.wrapping_mul(29)).collect();
        for check in CHECKS {
            let bits = frame_bits(std::slice::from_ref(&frame), 4, 1, check).unwrap();
            let mut damaged = bits.clone();
            let start = 32 + TAG_BITS;
            for byte in 0..check / 2 {
                damaged[start + 8 * (2 * byte) + byte % 8] ^= 1;
            }
            assert_eq!(deframe(&damaged), vec![frame.clone()]);
            assert_eq!(hdlc::deframe(&bits), vec![frame.clone()]);
        }
    }
}
