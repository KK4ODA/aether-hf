//! The passcode, the cookie it earns and the lock after wrong tries.
//!
//! The passcode is kept only as a PBKDF2-HMAC-SHA256 hash (600 000 iterations, RadioPost's
//! figure for a station's passcodes), so a copy of the box's settings does not give it away.
//! A right passcode earns a cookie that carries its own expiry and an HMAC of it under a secret
//! the box keeps: the box needs no list of sessions, and a new passcode draws a new secret, which
//! ends every cookie issued before.

use std::num::NonZeroU32;

use ring::rand::{SecureRandom, SystemRandom};
use ring::{hmac, pbkdf2};

/// PBKDF2 iterations for a new passcode.
pub const ITERATIONS: u32 = 600_000;
/// The shortest passcode taken.
pub const MIN_PASSCODE: usize = 8;
/// How long a cookie lasts: 30 days, so a phone signs in about once a month.
pub const COOKIE_S: u64 = 30 * 24 * 3600;
/// The cookie's name.
pub const COOKIE: &str = "aether_box";
/// Wrong tries allowed before sign-in locks.
pub const TRIES: u32 = 5;
/// The first lock, doubled at each further wrong try.
pub const FIRST_LOCK_S: u64 = 30;

/// What the box keeps of the passcode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Passcode {
    /// The PBKDF2 salt.
    pub salt: Vec<u8>,
    /// PBKDF2 iterations.
    pub iterations: u32,
    /// The derived hash.
    pub hash: Vec<u8>,
    /// The key the cookies are signed with, drawn afresh with each passcode.
    pub secret: Vec<u8>,
}

fn random(n: usize) -> Vec<u8> {
    let mut bytes = vec![0; n];
    // the system's generator does not fail on a working Linux; a box without one has no safe
    // passcode to keep, so stopping there is right
    SystemRandom::new()
        .fill(&mut bytes)
        .expect("the system's random numbers");
    bytes
}

fn derive(salt: &[u8], iterations: u32, passcode: &str) -> Vec<u8> {
    let mut out = vec![0; 32];
    let n = NonZeroU32::new(iterations.max(1)).unwrap_or(NonZeroU32::MIN);
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        n,
        salt,
        passcode.as_bytes(),
        &mut out,
    );
    out
}

impl Passcode {
    /// A new passcode, with a new salt and a new cookie secret.
    ///
    /// # Errors
    /// A passcode shorter than [`MIN_PASSCODE`] characters.
    pub fn new(passcode: &str, iterations: u32) -> Result<Self, String> {
        if passcode.chars().count() < MIN_PASSCODE {
            return Err(format!(
                "the passcode needs {MIN_PASSCODE} characters or more"
            ));
        }
        let salt = random(16);
        let hash = derive(&salt, iterations, passcode);
        Ok(Self {
            salt,
            iterations,
            hash,
            secret: random(32),
        })
    }

    /// Whether `passcode` is this one, compared in constant time.
    #[must_use]
    pub fn matches(&self, passcode: &str) -> bool {
        pbkdf2::verify(
            pbkdf2::PBKDF2_HMAC_SHA256,
            NonZeroU32::new(self.iterations.max(1)).unwrap_or(NonZeroU32::MIN),
            &self.salt,
            passcode.as_bytes(),
            &self.hash,
        )
        .is_ok()
    }

    /// A cookie value good until `now + COOKIE_S`.
    #[must_use]
    pub fn cookie(&self, now: u64) -> String {
        let until = now + COOKIE_S;
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.secret);
        let tag = hmac::sign(&key, until.to_string().as_bytes());
        format!("{until}.{}", hex(tag.as_ref()))
    }

    /// Whether a cookie value is one of ours and not expired.
    #[must_use]
    pub fn cookie_good(&self, value: &str, now: u64) -> bool {
        let Some((until, tag)) = value.split_once('.') else {
            return false;
        };
        let Ok(until_s) = until.parse::<u64>() else {
            return false;
        };
        let Some(tag) = unhex(tag) else { return false };
        let key = hmac::Key::new(hmac::HMAC_SHA256, &self.secret);
        until_s > now && hmac::verify(&key, until.as_bytes(), &tag).is_ok()
    }

    /// As the box's settings file keeps it.
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "salt": hex(&self.salt), "iterations": self.iterations,
            "hash": hex(&self.hash), "secret": hex(&self.secret),
        })
    }

    /// Read back from [`Passcode::to_json`].
    #[must_use]
    pub fn from_json(v: &serde_json::Value) -> Option<Self> {
        Some(Self {
            salt: unhex(v["salt"].as_str()?)?,
            iterations: u32::try_from(v["iterations"].as_u64()?).ok()?,
            hash: unhex(v["hash"].as_str()?)?,
            secret: unhex(v["secret"].as_str()?)?,
        })
    }
}

/// Lower-case hex.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Hex read back; `None` for anything else.
#[must_use]
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// The lock on sign-in after wrong tries: the whole box's, not one phone's, since a box has
/// one operator and an attacker can change address at will.
#[derive(Debug, Default, Clone)]
pub struct Lock {
    wrong: u32,
    until: u64,
}

impl Lock {
    /// Seconds until a try is taken again; 0 when it is now.
    #[must_use]
    pub fn wait(&self, now: u64) -> u64 {
        self.until.saturating_sub(now)
    }

    /// Note a try's outcome.
    pub fn tried(&mut self, right: bool, now: u64) {
        if right {
            *self = Self::default();
            return;
        }
        self.wrong += 1;
        if self.wrong >= TRIES {
            let doublings = (self.wrong - TRIES).min(10);
            self.until = now + (FIRST_LOCK_S << doublings);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passcode_matches_itself_and_nothing_else() {
        let p = Passcode::new("correct horse", 1000).expect("long enough");
        assert!(p.matches("correct horse"));
        assert!(!p.matches("correct horsE"));
        assert!(Passcode::new("short", 1000).is_err());
        let back = Passcode::from_json(&p.to_json()).expect("reads back");
        assert_eq!(back, p);
        assert!(back.matches("correct horse"));
    }

    #[test]
    fn a_cookie_holds_until_it_expires_and_only_under_its_own_secret() {
        let p = Passcode::new("correct horse", 1000).expect("long enough");
        let c = p.cookie(1_000);
        assert!(p.cookie_good(&c, 1_000 + COOKIE_S - 1));
        assert!(!p.cookie_good(&c, 1_000 + COOKIE_S));
        let other = Passcode::new("correct horse", 1000).expect("long enough");
        assert!(
            !other.cookie_good(&c, 1_000),
            "a new passcode ends the old cookies"
        );
        let (until, tag) = c.split_once('.').expect("two parts");
        let later = format!("{}.{tag}", until.parse::<u64>().expect("number") + 1000);
        assert!(!p.cookie_good(&later, 1_000), "the expiry cannot be moved");
        assert!(!p.cookie_good("", 1_000));
        assert!(!p.cookie_good("x.y", 1_000));
    }

    #[test]
    fn five_wrong_tries_lock_for_thirty_seconds_doubling() {
        let mut lock = Lock::default();
        for _ in 0..4 {
            lock.tried(false, 100);
            assert_eq!(lock.wait(100), 0);
        }
        lock.tried(false, 100);
        assert_eq!(lock.wait(100), 30);
        lock.tried(false, 130);
        assert_eq!(lock.wait(130), 60);
        lock.tried(true, 190);
        assert_eq!(lock.wait(190), 0);
    }
}
