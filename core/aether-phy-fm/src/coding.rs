//! Aether FM's constellations, rungs and codewords (ADR-0116 §2, §4.4, §8.1; the model's
//! `aether_model.fm.coding`).
//!
//! The code is NR LDPC, as on HF. One codeword fills a frame's data symbols: `E =
//! data_symbols · bits_per_symbol` coded bits, rate-matched from a K′-bit information block
//! (payload and CRC-24A), interleaved by HF's coprime stride and Gray-mapped.
//!
//! The constellations are TS 38.211 §5.1's: π/2-BPSK (BPSK turned a quarter more each symbol,
//! which keeps a single carrier's envelope low), QPSK, 16-, 64- and 256-QAM, all unit mean
//! power. LLRs are max-log and positive for bit 0, as everywhere in Aether.

use aether_fec::{
    CRC24A, FecError,
    ldpc::{NrLdpcCode, select_base_graph, select_lifting_size},
    rate_match::RateMatcher,
};
use aether_phy::codec::coprime_stride;

use crate::Complex64;

/// One of the FM modulations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modulation {
    /// BPSK turned a quarter turn more each symbol (TS 38.211 §5.1.2).
    Pi2Bpsk,
    /// QPSK (§5.1.3).
    Qpsk,
    /// 16-QAM (§5.1.4).
    Qam16,
    /// 64-QAM (§5.1.5).
    Qam64,
    /// 256-QAM (§5.1.6).
    Qam256,
}

impl Modulation {
    /// Bits a symbol.
    #[must_use]
    pub fn bits_per_symbol(self) -> usize {
        match self {
            Self::Pi2Bpsk => 1,
            Self::Qpsk => 2,
            Self::Qam16 => 4,
            Self::Qam64 => 6,
            Self::Qam256 => 8,
        }
    }

    /// The model's name (`pi2bpsk`, `qpsk`, `qam16`, `qam64`, `qam256`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Pi2Bpsk => "pi2bpsk",
            Self::Qpsk => "qpsk",
            Self::Qam16 => "qam16",
            Self::Qam64 => "qam64",
            Self::Qam256 => "qam256",
        }
    }

    /// The modulation the model names so.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        [
            Self::Pi2Bpsk,
            Self::Qpsk,
            Self::Qam16,
            Self::Qam64,
            Self::Qam256,
        ]
        .into_iter()
        .find(|m| m.name() == name)
    }
}

/// Symbols over which [`Constellation::track_noise`] reads the noise (4 ms at 2 000 Bd).
pub const TRACK_WINDOW: usize = 8;
/// The decision error's scale in [`Constellation::track_noise`].
pub const TRACK_FACTOR: f64 = 2.0;

/// Mapper and max-log demapper for one modulation. π/2-BPSK's rotation depends on a symbol's
/// index in the transmission, so the methods take `first`, the index of their first symbol.
#[derive(Debug, Clone)]
pub struct Constellation {
    modulation: Modulation,
    points: Vec<Complex64>,
    zero: Vec<Vec<usize>>,
    one: Vec<Vec<usize>>,
}

fn bit(index: usize, position: usize, m: usize) -> usize {
    (index >> (m - 1 - position)) & 1
}

fn points_of(modulation: Modulation) -> Vec<Complex64> {
    let m = modulation.bits_per_symbol();
    let s = |k: usize, p: usize| 1.0 - 2.0 * bit(k, p, m) as f64;
    (0..1usize << m)
        .map(|k| match modulation {
            Modulation::Pi2Bpsk => Complex64::new(s(k, 0), s(k, 0)) / 2f64.sqrt(),
            Modulation::Qpsk => Complex64::new(s(k, 0), s(k, 1)) / 2f64.sqrt(),
            Modulation::Qam16 => {
                Complex64::new(s(k, 0) * (2.0 - s(k, 2)), s(k, 1) * (2.0 - s(k, 3))) / 10f64.sqrt()
            }
            Modulation::Qam64 => {
                Complex64::new(
                    s(k, 0) * (4.0 - s(k, 2) * (2.0 - s(k, 4))),
                    s(k, 1) * (4.0 - s(k, 3) * (2.0 - s(k, 5))),
                ) / 42f64.sqrt()
            }
            Modulation::Qam256 => {
                Complex64::new(
                    s(k, 0) * (8.0 - s(k, 2) * (4.0 - s(k, 4) * (2.0 - s(k, 6)))),
                    s(k, 1) * (8.0 - s(k, 3) * (4.0 - s(k, 5) * (2.0 - s(k, 7)))),
                ) / 170f64.sqrt()
            }
        })
        .collect()
}

/// `j^((first + i) mod 4)`.
fn quarter(first: usize, i: usize) -> Complex64 {
    match (first + i) % 4 {
        0 => Complex64::new(1.0, 0.0),
        1 => Complex64::new(0.0, 1.0),
        2 => Complex64::new(-1.0, 0.0),
        _ => Complex64::new(0.0, -1.0),
    }
}

impl Constellation {
    /// The mapper for a modulation.
    #[must_use]
    pub fn new(modulation: Modulation) -> Self {
        let m = modulation.bits_per_symbol();
        let points = points_of(modulation);
        let zero = (0..m)
            .map(|p| (0..points.len()).filter(|&k| bit(k, p, m) == 0).collect())
            .collect();
        let one = (0..m)
            .map(|p| (0..points.len()).filter(|&k| bit(k, p, m) == 1).collect())
            .collect();
        Self {
            modulation,
            points,
            zero,
            one,
        }
    }

    /// Which modulation this maps.
    #[must_use]
    pub fn modulation(&self) -> Modulation {
        self.modulation
    }

    /// The points by bit label (MSB first), π/2-BPSK's before its rotation.
    #[must_use]
    pub fn points(&self) -> &[Complex64] {
        &self.points
    }

    fn rotation(&self, first: usize, i: usize) -> Complex64 {
        if self.modulation == Modulation::Pi2Bpsk {
            quarter(first, i)
        } else {
            Complex64::new(1.0, 0.0)
        }
    }

    /// Bits (MSB first a symbol) onto symbols.
    ///
    /// # Panics
    /// If the bits are not a whole number of symbols.
    #[must_use]
    pub fn map(&self, bits: &[u8], first: usize) -> Vec<Complex64> {
        let m = self.modulation.bits_per_symbol();
        assert_eq!(bits.len() % m, 0, "bits must fill whole symbols");
        bits.chunks_exact(m)
            .enumerate()
            .map(|(i, chunk)| {
                let k = chunk
                    .iter()
                    .fold(0usize, |acc, &b| (acc << 1) | usize::from(b & 1));
                self.points[k] * self.rotation(first, i)
            })
            .collect()
    }

    fn derotate(&self, y: Complex64, first: usize, i: usize) -> Complex64 {
        y * self.rotation(first, i).conj()
    }

    fn nearest_index(&self, y: Complex64) -> usize {
        let mut best = 0;
        let mut d = f64::INFINITY;
        for (k, p) in self.points.iter().enumerate() {
            let e = (y - p).norm();
            if e < d {
                d = e;
                best = k;
            }
        }
        best
    }

    /// Each symbol's noise variance read near it in time: the decision error over
    /// [`TRACK_WINDOW`] symbols, scaled by [`TRACK_FACTOR`], never under `noise_var`, the
    /// pilots' reading. Fading on the radio path reaches the audio as noise that swells and
    /// fades over a few milliseconds, which a block's one figure would hide.
    #[must_use]
    pub fn track_noise(&self, symbols: &[Complex64], noise_var: &[f64], first: usize) -> Vec<f64> {
        let n = symbols.len();
        if n == 0 {
            return Vec::new();
        }
        let e: Vec<f64> = symbols
            .iter()
            .enumerate()
            .map(|(i, &y)| {
                let x = self.points[self.nearest_index(self.derotate(y, first, i))]
                    * self.rotation(first, i);
                (y - x).norm_sqr()
            })
            .collect();
        let w = TRACK_WINDOW;
        let before = w / 2;
        (0..n)
            .map(|i| {
                let mut acc = 0.0;
                for j in 0..w {
                    // numpy's edge padding: the window clipped to the ends' values
                    let at = (i + j).saturating_sub(before).min(n - 1);
                    let at = if i + j < before { 0 } else { at };
                    acc += e[at];
                }
                noise_var[i].max(TRACK_FACTOR * acc / w as f64)
            })
            .collect()
    }

    /// Max-log LLRs, `m` a symbol, positive for bit 0; `noise_var` is each symbol's total
    /// complex noise.
    #[must_use]
    pub fn llr(&self, symbols: &[Complex64], noise_var: &[f64], first: usize) -> Vec<f64> {
        let m = self.modulation.bits_per_symbol();
        let mut out = Vec::with_capacity(symbols.len() * m);
        let mut d2 = vec![0.0; self.points.len()];
        for (i, &y) in symbols.iter().enumerate() {
            let y = self.derotate(y, first, i);
            for (slot, p) in d2.iter_mut().zip(&self.points) {
                let d = y - p;
                *slot = d.re * d.re + d.im * d.im;
            }
            for b in 0..m {
                let one = self.one[b]
                    .iter()
                    .map(|&k| d2[k])
                    .fold(f64::INFINITY, f64::min);
                let zero = self.zero[b]
                    .iter()
                    .map(|&k| d2[k])
                    .fold(f64::INFINITY, f64::min);
                out.push((one - zero) / noise_var[i]);
            }
        }
        out
    }
}

/// A modulation and a code rate (`numerator / denominator`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rung {
    /// The modulation.
    pub modulation: Modulation,
    /// The code rate's numerator.
    pub numerator: usize,
    /// The code rate's denominator.
    pub denominator: usize,
}

impl Rung {
    const fn new(modulation: Modulation, numerator: usize, denominator: usize) -> Self {
        Self {
            modulation,
            numerator,
            denominator,
        }
    }

    /// The code rate.
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.numerator as f64 / self.denominator as f64
    }

    /// `pi2bpsk 1/4`, as the model names it.
    #[must_use]
    pub fn name(&self) -> String {
        format!(
            "{} {}/{}",
            self.modulation.name(),
            self.numerator,
            self.denominator
        )
    }
}

/// The ladder Gate 3 accepted (ADR-0116 §8.1), slowest first, its lowest rung at 1/4 so that a
/// call fits it (§8.2).
pub const LADDER: [Rung; 10] = [
    Rung::new(Modulation::Pi2Bpsk, 1, 4),
    Rung::new(Modulation::Qpsk, 1, 2),
    Rung::new(Modulation::Qpsk, 2, 3),
    Rung::new(Modulation::Qam16, 1, 2),
    Rung::new(Modulation::Qam16, 3, 4),
    Rung::new(Modulation::Qam16, 5, 6),
    Rung::new(Modulation::Qam64, 3, 4),
    Rung::new(Modulation::Qam64, 5, 6),
    Rung::new(Modulation::Qam256, 3, 4),
    Rung::new(Modulation::Qam256, 5, 6),
];

/// Blocks a frame: every FM frame is one codeword over two blocks (the author's choice,
/// 2026-12-12).
pub const FRAME_BLOCKS: usize = 2;

/// One codeword of a number of data symbols at one rung.
#[derive(Debug, Clone)]
pub struct Codeword {
    rung: Rung,
    coded_bits: usize,
    payload_bytes: usize,
    info_bits: usize,
    code: NrLdpcCode,
    constellation: Constellation,
    perm: Vec<usize>,
}

impl Codeword {
    /// The codeword of `data_symbols` symbols at `rung`.
    ///
    /// # Errors
    /// If no lifting size carries the information block.
    pub fn new(rung: Rung, data_symbols: usize) -> Result<Self, FecError> {
        let coded_bits = data_symbols * rung.modulation.bits_per_symbol();
        let raw = coded_bits * rung.numerator / rung.denominator;
        let crc = CRC24A.width as usize;
        let payload_bytes = (raw - crc) / 8;
        let info_bits = payload_bytes * 8 + crc;
        let bg = select_base_graph(payload_bytes * 8, rung.rate());
        let z = select_lifting_size(bg, info_bits)?;
        let code = NrLdpcCode::new(bg, z)?;
        let stride = coprime_stride(coded_bits);
        let perm = (0..coded_bits).map(|k| (k * stride) % coded_bits).collect();
        Ok(Self {
            rung,
            coded_bits,
            payload_bytes,
            info_bits,
            code,
            constellation: Constellation::new(rung.modulation),
            perm,
        })
    }

    /// The codeword of one frame at `rung`, [`FRAME_BLOCKS`] blocks of `data_per_block`.
    ///
    /// # Errors
    /// As [`Codeword::new`].
    pub fn frame(rung: Rung, data_per_block: usize) -> Result<Self, FecError> {
        Self::new(rung, FRAME_BLOCKS * data_per_block)
    }

    /// The rung.
    #[must_use]
    pub fn rung(&self) -> Rung {
        self.rung
    }

    /// Payload bytes the codeword carries.
    #[must_use]
    pub fn payload_bytes(&self) -> usize {
        self.payload_bytes
    }

    /// Coded bits on the air.
    #[must_use]
    pub fn coded_bits(&self) -> usize {
        self.coded_bits
    }

    /// The constellation.
    #[must_use]
    pub fn constellation(&self) -> &Constellation {
        &self.constellation
    }

    /// The interleaved coded bits of a payload, before mapping.
    ///
    /// # Errors
    /// If the payload is not [`payload_bytes`](Self::payload_bytes) long.
    pub fn encode_bits(&self, payload: &[u8]) -> Result<Vec<u8>, FecError> {
        self.encode_copy_bits(payload, 0)
    }

    /// The interleaved coded bits of one copy (redundancy version 0–3) of a payload: each copy
    /// sends another part of the mother code, and a receiver adds them up (HARQ).
    ///
    /// # Errors
    /// If the payload is not [`payload_bytes`](Self::payload_bytes) long, or `copy` is over 3.
    pub fn encode_copy_bits(&self, payload: &[u8], copy: u8) -> Result<Vec<u8>, FecError> {
        if payload.len() != self.payload_bytes {
            return Err(FecError::BadLength {
                expected: self.payload_bytes,
                got: payload.len(),
            });
        }
        let bits: Vec<u8> = payload
            .iter()
            .flat_map(|&byte| (0..8).rev().map(move |s| (byte >> s) & 1))
            .collect();
        let mut info = CRC24A.attach(&bits);
        info.resize(self.code.k, 0);
        let codeword = self.code.encode(&info)?;
        let matcher = RateMatcher::new(&self.code, self.info_bits, self.coded_bits, copy)?;
        let e = matcher.match_bits(&codeword)?;
        let mut out = vec![0u8; self.coded_bits];
        for (k, &b) in e.iter().enumerate() {
            out[self.perm[k]] = b;
        }
        Ok(out)
    }

    /// A payload's symbols, the first at index `first` of its transmission.
    ///
    /// # Errors
    /// As [`encode_bits`](Self::encode_bits).
    pub fn encode(&self, payload: &[u8], first: usize) -> Result<Vec<Complex64>, FecError> {
        self.encode_copy(payload, first, 0)
    }

    /// One copy's symbols (see [`encode_copy_bits`](Self::encode_copy_bits)).
    ///
    /// # Errors
    /// As [`encode_copy_bits`](Self::encode_copy_bits).
    pub fn encode_copy(
        &self,
        payload: &[u8],
        first: usize,
        copy: u8,
    ) -> Result<Vec<Complex64>, FecError> {
        Ok(self
            .constellation
            .map(&self.encode_copy_bits(payload, copy)?, first))
    }

    /// The payload, or `None` when the CRC fails or the block is all zeros. Each symbol's
    /// noise is read near it ([`Constellation::track_noise`]), as Gate 3 measured.
    ///
    /// # Errors
    /// If the symbols are not the codeword's count.
    pub fn decode(
        &self,
        symbols: &[Complex64],
        noise_var: &[f64],
        first: usize,
    ) -> Result<Option<Vec<u8>>, FecError> {
        let full = self.soft(symbols, noise_var, first, 0, None)?;
        self.decode_soft(&full)
    }

    /// The mother code's LLRs from one copy, added to `buffer` when one is given (the copies of
    /// a frame combine there). Each symbol's noise is read near it.
    ///
    /// # Errors
    /// If the symbols are not the codeword's count, `copy` is over 3, or the buffer is not the
    /// mother code's length.
    pub fn soft(
        &self,
        symbols: &[Complex64],
        noise_var: &[f64],
        first: usize,
        copy: u8,
        buffer: Option<&[f64]>,
    ) -> Result<Vec<f64>, FecError> {
        let expected = self.coded_bits / self.rung.modulation.bits_per_symbol();
        if symbols.len() != expected || noise_var.len() != expected {
            return Err(FecError::BadLength {
                expected,
                got: symbols.len(),
            });
        }
        let noise = self.constellation.track_noise(symbols, noise_var, first);
        let interleaved = self.constellation.llr(symbols, &noise, first);
        let llr_e: Vec<f64> = self.perm.iter().map(|&p| interleaved[p]).collect();
        let matcher = RateMatcher::new(&self.code, self.info_bits, self.coded_bits, copy)?;
        matcher.recover(&llr_e, buffer)
    }

    /// The payload from the mother code's LLRs, or `None` when the CRC fails or the block is
    /// all zeros.
    ///
    /// # Errors
    /// If `full` is not the mother code's length.
    pub fn decode_soft(&self, full: &[f64]) -> Result<Option<Vec<u8>>, FecError> {
        let decoded = self.code.decode(full, 25, 0.8)?;
        let block = &decoded.bits[..self.info_bits];
        if !CRC24A.check(block) || block.iter().all(|&b| b == 0) {
            return Ok(None);
        }
        let payload = block[..block.len() - CRC24A.width as usize]
            .chunks_exact(8)
            .map(|c| c.iter().fold(0u8, |acc, &b| (acc << 1) | (b & 1)))
            .collect();
        Ok(Some(payload))
    }
}

/// The frame word's length (ADR-0116 §8.2).
pub const WORD_SYMBOLS: usize = 64;

/// Where the relay words begin (ADR-0152 §2.6): a digipeater's relay of a frame sends the word
/// 256 above the original's.
pub const RELAY_WORDS: usize = 256;

/// What a frame's word says (ADR-0116 §8.2; the model's `FrameWord`): the rung its codeword is
/// at (`None` for a control frame, always at the lowest rung), the copy, how many frames of the
/// transmission follow it, and whether a digipeater relays it (ADR-0152 §2.6). The relay's mark
/// is in the word, so a receiver knows a relay before it decodes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameWord {
    /// Index into [`LADDER`], or `None` for a control frame.
    pub rung: Option<usize>,
    /// The redundancy version, 0–3.
    pub copy: u8,
    /// Frames of the transmission after this one, 0–3.
    pub following: u8,
    /// A digipeater's relay.
    pub relay: bool,
}

impl FrameWord {
    /// The word's value: the rung plus one in bits 4 to 7, the copy in bits 2 and 3, the count
    /// in bits 0 and 1, and [`RELAY_WORDS`] more for a relay.
    #[must_use]
    pub fn value(self) -> usize {
        let top = self.rung.map_or(0, |r| r + 1);
        let relay = if self.relay { RELAY_WORDS } else { 0 };
        relay | top << 4 | usize::from(self.copy & 3) << 2 | usize::from(self.following & 3)
    }

    /// The word a value names, or `None` for a value no frame sends.
    #[must_use]
    pub fn of(value: usize) -> Option<Self> {
        let relay = value >= RELAY_WORDS;
        let v = if relay { value - RELAY_WORDS } else { value };
        let top = v >> 4;
        if value >= 2 * RELAY_WORDS || top > LADDER.len() {
            return None;
        }
        Some(Self {
            rung: top.checked_sub(1),
            copy: (v >> 2 & 3) as u8,
            following: (v & 3) as u8,
            relay,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ladder_carries_what_the_model_says_in_a_two_block_frame() {
        let bytes: Vec<usize> = LADDER
            .iter()
            .map(|&r| Codeword::frame(r, 480).unwrap().payload_bytes())
            .collect();
        assert_eq!(bytes, [27, 117, 157, 237, 357, 397, 537, 597, 717, 797]);
    }

    #[test]
    fn every_rung_decodes_its_own_clean_codeword() {
        for &rung in &LADDER {
            let cw = Codeword::frame(rung, 480).unwrap();
            let payload: Vec<u8> = (0..cw.payload_bytes())
                .map(|i| (i * 37 + 5) as u8)
                .collect();
            let s = cw.encode(&payload, 3).unwrap();
            let got = cw.decode(&s, &vec![0.01; s.len()], 3).unwrap();
            assert_eq!(got.as_deref(), Some(payload.as_slice()), "{}", rung.name());
        }
    }

    #[test]
    fn every_constellation_has_unit_mean_power() {
        for m in ["pi2bpsk", "qpsk", "qam16", "qam64", "qam256"] {
            let c = Constellation::new(Modulation::from_name(m).unwrap());
            let p =
                c.points().iter().map(Complex64::norm_sqr).sum::<f64>() / c.points().len() as f64;
            assert!((p - 1.0).abs() < 1e-12, "{m}: {p}");
        }
    }
}
