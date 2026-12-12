//! Reed-Solomon over GF(256) as IL2P and FX.25 use it: the reducing polynomial `0x11D`, parity
//! after the data. The generator's first root is alpha^`first`: alpha^0 for IL2P (draft 0.6),
//! alpha^1 for FX.25. A shortened code is the caller's: IL2P drops the leading zeros, FX.25 puts
//! them between the data and the parity.
//!
//! The decoder is the textbook one: syndromes, Berlekamp-Massey for the error locator, a Chien
//! search over the word's own positions and Forney's formula. It corrects up to half the parity
//! symbols and never hands back a word that is not a codeword. The port of
//! `aether_model.packet.rs`.

/// The field's reducing polynomial, x^8 + x^4 + x^3 + x^2 + 1.
pub const POLY: u16 = 0x11D;

const fn tables() -> ([u8; 512], [u8; 256]) {
    let mut exp = [0u8; 512];
    let mut log = [0u8; 256];
    let mut x: u16 = 1;
    let mut i = 0;
    while i < 255 {
        exp[i] = x as u8;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= POLY;
        }
        i += 1;
    }
    while i < 512 {
        exp[i] = exp[i - 255];
        i += 1;
    }
    (exp, log)
}

const TABLES: ([u8; 512], [u8; 256]) = tables();
const EXP: [u8; 512] = TABLES.0;
const LOG: [u8; 256] = TABLES.1;

/// The product of two field elements.
#[must_use]
pub fn mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        0
    } else {
        EXP[usize::from(LOG[usize::from(a)]) + usize::from(LOG[usize::from(b)])]
    }
}

/// The multiplicative inverse of a nonzero element.
#[must_use]
pub fn inverse(a: u8) -> u8 {
    EXP[255 - usize::from(LOG[usize::from(a)])]
}

fn alpha_pow(power: usize) -> u8 {
    EXP[power % 255]
}

/// The generator polynomial, highest degree first: the product of (x - alpha^i), i from
/// `first`.
#[must_use]
pub fn generator(parity: usize, first: usize) -> Vec<u8> {
    let mut g = vec![1u8];
    for &root in &EXP[first..first + parity] {
        let mut next = vec![0u8; g.len() + 1];
        for (j, &c) in g.iter().enumerate() {
            next[j] ^= c;
            next[j + 1] ^= mul(c, root);
        }
        g = next;
    }
    g
}

/// The `parity` check symbols of `data`: the remainder of data * x^parity by the generator.
#[must_use]
pub fn encode(data: &[u8], parity: usize, first: usize) -> Vec<u8> {
    let g = generator(parity, first);
    let mut rem = vec![0u8; parity];
    for &d in data {
        let f = d ^ rem[0];
        rem.rotate_left(1);
        rem[parity - 1] = 0;
        if f != 0 {
            for j in 0..parity {
                rem[j] ^= mul(f, g[j + 1]);
            }
        }
    }
    rem
}

/// A polynomial, lowest degree first, at `x`.
fn eval(poly: &[u8], x: u8) -> u8 {
    poly.iter().rev().fold(0, |y, &c| mul(y, x) ^ c)
}

/// `word` (data then parity) corrected, data and parity both, or `None` past what it corrects.
///
/// Position k of the word is the coefficient of x^(n-1-k).
#[must_use]
pub fn decode(word: &[u8], parity: usize, first: usize) -> Option<Vec<u8>> {
    let n = word.len();
    if n > 255 || parity == 0 || n <= parity {
        return None;
    }
    let synd: Vec<u8> = (0..parity)
        .map(|j| {
            let a = EXP[first + j];
            word.iter().fold(0, |s, &c| mul(s, a) ^ c)
        })
        .collect();
    if synd.iter().all(|&s| s == 0) {
        return Some(word.to_vec());
    }
    let lam = locator(&synd);
    let errors = lam.len() - 1;
    if errors == 0 || 2 * errors > parity {
        return None;
    }
    let positions: Vec<usize> = (0..n)
        .filter(|&k| eval(&lam, alpha_pow(255 - (n - 1 - k) % 255)) == 0)
        .collect();
    if positions.len() != errors {
        return None;
    }
    // Forney: e = X^(1 - first) * Omega(X^-1) / Lambda'(X^-1)
    let mut omega = vec![0u8; parity];
    for (i, &s) in synd.iter().enumerate() {
        for (j, &lc) in lam.iter().enumerate() {
            if i + j < parity {
                omega[i + j] ^= mul(s, lc);
            }
        }
    }
    let deriv: Vec<u8> = (1..lam.len())
        .map(|i| if i % 2 == 1 { lam[i] } else { 0 })
        .collect();
    let mut fixed = word.to_vec();
    for k in positions {
        let power = n - 1 - k;
        let scale = alpha_pow((power * (256 - first % 255)) % 255);
        let x_inv = alpha_pow(255 - power % 255);
        let den = eval(&deriv, x_inv);
        if den == 0 {
            return None;
        }
        fixed[k] ^= mul(scale, mul(eval(&omega, x_inv), inverse(den)));
    }
    (encode(&fixed[..n - parity], parity, first) == fixed[n - parity..]).then_some(fixed)
}

/// Berlekamp-Massey: the error locator of the syndromes, lowest degree first, trailing zeros off.
fn locator(synd: &[u8]) -> Vec<u8> {
    let mut lam = vec![1u8];
    let mut prev = vec![1u8];
    let mut length = 0usize;
    let mut shift = 1usize;
    let mut b = 1u8;
    for k in 0..synd.len() {
        let mut d = synd[k];
        for i in 1..=length {
            if i < lam.len() {
                d ^= mul(lam[i], synd[k - i]);
            }
        }
        if d == 0 {
            shift += 1;
            continue;
        }
        let coef = mul(d, inverse(b));
        let t = lam.clone();
        let need = prev.len() + shift;
        if lam.len() < need {
            lam.resize(need, 0);
        }
        for (i, &p) in prev.iter().enumerate() {
            lam[i + shift] ^= mul(coef, p);
        }
        if 2 * length <= k {
            length = k + 1 - length;
            prev = t;
            b = d;
            shift = 1;
        } else {
            shift += 1;
        }
    }
    while lam.len() > 1 && lam[lam.len() - 1] == 0 {
        lam.pop();
    }
    lam
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrects_up_to_half_the_parity() {
        let data: Vec<u8> = (0..100u8).map(|i| i.wrapping_mul(37)).collect();
        let parity = encode(&data, 16, 0);
        let mut word = [data.clone(), parity].concat();
        let good = word.clone();
        for (i, at) in [0usize, 9, 33, 50, 70, 99, 105, 115]
            .into_iter()
            .enumerate()
        {
            word[at] ^= u8::try_from(i + 1).unwrap();
        }
        assert_eq!(decode(&word, 16, 0), Some(good));
    }
}
