//! HDLC as AX.25 2.2 uses it: flags, bit stuffing, the frame check sequence and NRZI.
//!
//! Bits go least significant first in each byte. The FCS is CRC-16/X.25 (reflected polynomial
//! `0x8408`, initial `0xFFFF`, inverted, low byte first); a good frame with its FCS leaves
//! [`GOOD_RESIDUE`].

/// The flag, `01111110`.
pub const FLAG: u8 = 0x7E;
/// The residue a frame's bytes with their own FCS leave in the CRC register.
pub const GOOD_RESIDUE: u16 = 0xF0B8;
/// The shortest frame: two addresses and a control byte.
pub const MIN_FRAME: usize = 15;
/// The longest frame kept, its FCS included.
pub const MAX_FRAME: usize = 330;

/// The CRC register after `data`, from `crc`.
#[must_use]
pub fn crc_register(data: &[u8], mut crc: u16) -> u16 {
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0x8408
            } else {
                crc >> 1
            };
        }
    }
    crc
}

/// The two FCS bytes for `data`, low byte first.
#[must_use]
pub fn fcs(data: &[u8]) -> [u8; 2] {
    (crc_register(data, 0xFFFF) ^ 0xFFFF).to_le_bytes()
}

/// Whether a frame's last two bytes are its FCS.
#[must_use]
pub fn fcs_ok(frame_with_fcs: &[u8]) -> bool {
    frame_with_fcs.len() >= 3 && crc_register(frame_with_fcs, 0xFFFF) == GOOD_RESIDUE
}

pub(crate) fn bits_lsb_first(data: &[u8]) -> impl Iterator<Item = u8> + '_ {
    data.iter()
        .flat_map(|&byte| (0..8).map(move |k| (byte >> k) & 1))
}

/// A frame's bits with its FCS appended, a 0 after every five 1s.
#[must_use]
pub fn stuffed(data: &[u8]) -> Vec<u8> {
    let mut whole = data.to_vec();
    whole.extend(fcs(data));
    let mut out = Vec::with_capacity(whole.len() * 9);
    let mut ones = 0;
    for bit in bits_lsb_first(&whole) {
        out.push(bit);
        ones = if bit == 1 { ones + 1 } else { 0 };
        if ones == 5 {
            out.push(0);
            ones = 0;
        }
    }
    out
}

/// `count` flags' bits.
#[must_use]
pub fn flag_bits(count: usize) -> Vec<u8> {
    bits_lsb_first(&vec![FLAG; count]).collect()
}

/// A transmission's bits: `preamble` flags, each frame closed by a flag, `postamble` flags.
#[must_use]
pub fn frame_bits(frames: &[Vec<u8>], preamble: usize, postamble: usize) -> Vec<u8> {
    let mut out = flag_bits(preamble);
    for frame in frames {
        out.extend(stuffed(frame));
        out.extend(flag_bits(1));
    }
    out.extend(flag_bits(postamble));
    out
}

/// NRZI: a 0 changes the line, a 1 keeps it. The line levels, 1 mark and 0 space.
#[must_use]
pub fn nrzi_encode(bits: &[u8], mut level: u8) -> Vec<u8> {
    bits.iter()
        .map(|&bit| {
            if bit == 0 {
                level ^= 1;
            }
            level
        })
        .collect()
}

/// Bits in (after NRZI), frames out: those whose FCS checks, without it.
#[derive(Debug, Clone, Default)]
pub struct Deframer {
    shift: u8,
    ones: u32,
    byte: u8,
    nbits: u32,
    buf: Vec<u8>,
    inside: bool,
}

impl Deframer {
    /// A deframer waiting for a flag.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// One bit; the frame it ends, when it ends a good one.
    pub fn push(&mut self, bit: u8) -> Option<Vec<u8>> {
        self.shift = (self.shift << 1) | bit;
        if self.shift == FLAG {
            let mut found = None;
            if self.inside
                && self.nbits == 7
                && (MIN_FRAME + 2..=MAX_FRAME).contains(&self.buf.len())
                && fcs_ok(&self.buf)
            {
                found = Some(self.buf[..self.buf.len() - 2].to_vec());
            }
            self.inside = true;
            self.buf.clear();
            self.byte = 0;
            self.nbits = 0;
            self.ones = 0;
            return found;
        }
        if bit == 1 {
            self.ones += 1;
            if self.ones >= 7 {
                self.inside = false;
                return None;
            }
        } else {
            if self.ones == 5 {
                self.ones = 0;
                return None;
            }
            self.ones = 0;
        }
        if !self.inside {
            return None;
        }
        self.byte |= bit << self.nbits;
        self.nbits += 1;
        if self.nbits == 8 {
            if self.buf.len() >= MAX_FRAME {
                self.inside = false;
                return None;
            }
            self.buf.push(self.byte);
            self.byte = 0;
            self.nbits = 0;
        }
        None
    }
}

/// Every good frame in `bits`.
#[must_use]
pub fn deframe(bits: &[u8]) -> Vec<Vec<u8>> {
    let mut d = Deframer::new();
    bits.iter().filter_map(|&b| d.push(b)).collect()
}
