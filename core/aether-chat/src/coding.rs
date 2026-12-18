// SPDX-License-Identifier: MIT OR Apache-2.0
//! Broadcast files in coded pieces (ADR-0160): a random linear code over GF(256), the port of
//! `aether_model.chat.coding`.
//!
//! A file of `size` bytes is cut into `k` pieces of `piece` bytes, the last padded with zeros. A
//! piece is named by its index. Pieces `0` to `k - 1` are the file's own bytes; a piece of index
//! `k` or more is a sum of all `k`, each multiplied by a coefficient drawn from the index
//! ([`coefficients`]). A receiver that holds any `k` pieces whose coefficient rows are independent
//! has the file, whichever stations sent them and in whatever order.
//!
//! Nothing is hidden: the coefficients come from a published generator (`SplitMix64`, seeded by
//! the index). GF(256) is the field of x^8 + x^4 + x^3 + x^2 + 1 (0x11d).

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The field's polynomial.
pub const POLY: u16 = 0x11D;

/// The most pieces a broadcast file is cut into: elimination costs `k` cubed.
pub const MAX_PIECES: usize = 256;

struct Tables {
    exp: [u8; 512],
    log: [u8; 256],
}

fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut exp = [0u8; 512];
        let mut log = [0u8; 256];
        let mut x: u16 = 1;
        for i in 0..255u16 {
            exp[usize::from(i)] = x as u8;
            log[usize::from(x)] = i as u8;
            x <<= 1;
            if x & 0x100 != 0 {
                x ^= POLY;
            }
        }
        for i in 255..512 {
            exp[i] = exp[i - 255];
        }
        Tables { exp, log }
    })
}

/// The product of two field elements.
#[must_use]
pub fn mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    let t = tables();
    t.exp[usize::from(t.log[usize::from(a)]) + usize::from(t.log[usize::from(b)])]
}

/// The element whose product with `a` is 1; `None` for 0.
#[must_use]
pub fn inverse(a: u8) -> Option<u8> {
    if a == 0 {
        return None;
    }
    let t = tables();
    Some(t.exp[255 - usize::from(t.log[usize::from(a)])])
}

fn splitmix(state: u64) -> (u64, u64) {
    let state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (state, z ^ (z >> 31))
}

/// The coefficient of each of the `k` file pieces in piece `index`: a file piece (`index < k`)
/// is itself, a repair piece's coefficients are drawn from `SplitMix64` seeded with the index,
/// eight bytes a draw, least significant first, a zero byte skipped.
///
/// # Panics
/// When `k` is 0 or over [`MAX_PIECES`].
#[must_use]
pub fn coefficients(index: u32, k: usize) -> Vec<u8> {
    assert!((1..=MAX_PIECES).contains(&k), "a file is 1 to 256 pieces");
    if (index as usize) < k {
        let mut row = vec![0u8; k];
        row[index as usize] = 1;
        return row;
    }
    let mut out = Vec::with_capacity(k);
    let mut state = u64::from(index);
    while out.len() < k {
        let (next, mut word) = splitmix(state);
        state = next;
        for _ in 0..8 {
            let byte = (word & 0xFF) as u8;
            word >>= 8;
            if byte != 0 && out.len() < k {
                out.push(byte);
            }
        }
    }
    out
}

/// The file's own pieces: `piece` bytes each, the last padded with zeros; `None` for an empty
/// file, a piece of no bytes, or a file that needs more than [`MAX_PIECES`] pieces.
#[must_use]
pub fn pieces_of(data: &[u8], piece: usize) -> Option<Vec<Vec<u8>>> {
    if piece == 0 || data.is_empty() {
        return None;
    }
    let k = data.len().div_ceil(piece);
    if k > MAX_PIECES {
        return None;
    }
    Some(
        (0..k)
            .map(|i| {
                let mut p = data[i * piece..data.len().min((i + 1) * piece)].to_vec();
                p.resize(piece, 0);
                p
            })
            .collect(),
    )
}

/// Piece `index` of the file whose own pieces are `own`.
///
/// # Panics
/// When `own` is empty or holds more than [`MAX_PIECES`] pieces.
#[must_use]
pub fn make_piece(own: &[Vec<u8>], index: u32) -> Vec<u8> {
    let k = own.len();
    if (index as usize) < k {
        return own[index as usize].clone();
    }
    let mut out = vec![0u8; own[0].len()];
    for (c, src) in coefficients(index, k).into_iter().zip(own) {
        axpy(&mut out, src, c);
    }
    out
}

fn axpy(target: &mut [u8], source: &[u8], c: u8) {
    for (t, &s) in target.iter_mut().zip(source) {
        if s != 0 {
            *t ^= mul(c, s);
        }
    }
}

/// What a receiver holds of a broadcast file: rows kept reduced as pieces come, so it knows at
/// each piece how many more it needs.
#[derive(Debug, Clone)]
pub struct Decoder {
    k: usize,
    piece: usize,
    /// Pivot column to (coefficient row, data); each row is 1 at its pivot and 0 at every other
    /// row's pivot.
    rows: BTreeMap<usize, (Vec<u8>, Vec<u8>)>,
}

impl Decoder {
    /// A decoder for a file of `k` pieces of `piece` bytes; `None` out of range.
    #[must_use]
    pub fn new(k: usize, piece: usize) -> Option<Self> {
        if !(1..=MAX_PIECES).contains(&k) || piece == 0 {
            return None;
        }
        Some(Self {
            k,
            piece,
            rows: BTreeMap::new(),
        })
    }

    /// The file's piece count.
    #[must_use]
    pub const fn k(&self) -> usize {
        self.k
    }

    /// The piece size.
    #[must_use]
    pub const fn piece(&self) -> usize {
        self.piece
    }

    /// Independent pieces held.
    #[must_use]
    pub fn rank(&self) -> usize {
        self.rows.len()
    }

    /// Pieces still needed.
    #[must_use]
    pub fn needs(&self) -> usize {
        self.k - self.rank()
    }

    /// Take piece `index`; true when it brought something new. A piece of another size brings
    /// nothing.
    pub fn add(&mut self, index: u32, data: &[u8]) -> bool {
        if data.len() != self.piece || self.rank() == self.k {
            return false;
        }
        let mut row = coefficients(index, self.k);
        let mut body = data.to_vec();
        for (&col, (prow, pdata)) in &self.rows {
            let c = row[col];
            if c != 0 {
                axpy(&mut row, prow, c);
                axpy(&mut body, pdata, c);
            }
        }
        let Some(lead) = row.iter().position(|&c| c != 0) else {
            return false;
        };
        let inv = inverse(row[lead]).unwrap_or(1);
        for c in &mut row {
            *c = mul(*c, inv);
        }
        for b in &mut body {
            *b = mul(*b, inv);
        }
        for (prow, pdata) in self.rows.values_mut() {
            let c = prow[lead];
            if c != 0 {
                axpy(prow, &row, c);
                axpy(pdata, &body, c);
            }
        }
        self.rows.insert(lead, (row, body));
        true
    }

    /// The file's first `size` bytes, once every piece is held.
    #[must_use]
    pub fn file(&self, size: usize) -> Option<Vec<u8>> {
        if self.rank() < self.k {
            return None;
        }
        let mut out: Vec<u8> = self
            .rows
            .values()
            .flat_map(|(_, d)| d.iter().copied())
            .collect();
        out.truncate(size);
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_nonzero_element_has_an_inverse() {
        for a in 1..=255u8 {
            assert_eq!(mul(a, inverse(a).expect("an inverse")), 1);
        }
        assert_eq!(inverse(0), None);
    }

    #[test]
    fn any_k_pieces_decode() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 7 + 3) as u8).collect();
        let own = pieces_of(&data, 64).expect("pieces");
        let mut d = Decoder::new(own.len(), 64).expect("decoder");
        for index in [
            500u32, 3, 70_000, 9, 1, 2, 300, 301, 302, 303, 304, 305, 306, 307, 308, 309,
        ] {
            d.add(index, &make_piece(&own, index));
        }
        assert_eq!(d.needs(), 0, "sixteen pieces left {}", d.needs());
        assert_eq!(d.file(data.len()).expect("whole"), data);
    }
}
