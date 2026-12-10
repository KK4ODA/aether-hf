//! What the two stations say to each other in the level test, as bytes in one Aether HF frame.
//!
//! A ladder or a probe opens with a header frame saying what follows it; the far station
//! answers with a report frame. Each carries its sender's callsign. Levels go in half or
//! quarter decibels, as ADR-0117 §2.2 and §2.3 size them.

use crate::level::decide::Class;

/// The first two bytes of every message: "AL", Aether level.
const MAGIC: [u8; 2] = *b"AL";
/// This layout's version.
const VERSION: u8 = 1;
/// Callsigns, ASCII, zero padded.
const CALL: usize = 10;
/// The most steps one ladder or probe has.
pub const MOST_STEPS: usize = 16;

/// What a header introduces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// A ladder: steps 3 dB apart around the level in use (ADR-0117 §2.2).
    Ladder,
    /// A probe: steps alternating 1.5 dB under and over it (§2.3).
    Probe,
}

/// A ladder's or a probe's header.
#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    /// Which.
    pub stage: Stage,
    /// The exchange's number.
    pub round: u8,
    /// `voice` (0) or `flat` (1).
    pub flat: bool,
    /// The training signal's seed.
    pub seed: u16,
    /// Each step's length, in 10 ms.
    pub step_10ms: u8,
    /// The level in use, dBFS RMS, in half decibels.
    pub level_dbfs: f64,
    /// Each step's offset from it, dB, in half decibels.
    pub offsets_db: Vec<f64>,
    /// The sender.
    pub callsign: String,
}

/// The far station's answer.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The exchange it answers.
    pub round: u8,
    /// What it answers.
    pub stage: Stage,
    /// The class of a ladder (none for a probe).
    pub class: Option<Class>,
    /// The change asked for (a ladder) or Δ (a probe), dB, in quarter decibels.
    pub change_db: f64,
    /// The far station's sound card clipped.
    pub clipped: bool,
    /// Each step's SNDR, dB, in quarter decibels (NaN: not measured).
    pub sndr_db: Vec<f64>,
    /// Each step's level at the far station, dBFS, whole decibels.
    pub level_dbfs: Vec<f64>,
    /// The far station.
    pub callsign: String,
}

/// A message either way.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// A ladder's or probe's header.
    Header(Header),
    /// A report.
    Report(Report),
}

fn half(db: f64) -> u8 {
    (db * 2.0).round().clamp(-128.0, 127.0) as i8 as u8
}

fn unhalf(b: u8) -> f64 {
    f64::from(b as i8) / 2.0
}

fn quarter(db: f64) -> u8 {
    (db * 4.0).round().clamp(-128.0, 127.0) as i8 as u8
}

fn unquarter(b: u8) -> f64 {
    f64::from(b as i8) / 4.0
}

fn put_call(out: &mut Vec<u8>, call: &str) {
    let mut bytes: Vec<u8> = call
        .trim()
        .to_ascii_uppercase()
        .bytes()
        .filter(u8::is_ascii_graphic)
        .take(CALL)
        .collect();
    bytes.resize(CALL, 0);
    out.extend(bytes);
}

fn get_call(bytes: &[u8]) -> String {
    bytes
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| char::from(*b))
        .collect()
}

impl Message {
    /// Its bytes, padded to `size` (the frame's payload). `None` if it does not fit.
    #[must_use]
    pub fn encode(&self, size: usize) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(size);
        out.extend(MAGIC);
        out.push(VERSION);
        match self {
            Self::Header(h) => {
                if h.offsets_db.len() > MOST_STEPS {
                    return None;
                }
                out.push(match h.stage {
                    Stage::Ladder => 1,
                    Stage::Probe => 2,
                });
                out.push(h.round);
                out.push(u8::from(h.flat));
                out.extend(h.seed.to_le_bytes());
                out.push(h.step_10ms);
                out.push(half(h.level_dbfs));
                out.push(h.offsets_db.len() as u8);
                out.extend(h.offsets_db.iter().map(|o| half(*o)));
                put_call(&mut out, &h.callsign);
            }
            Self::Report(r) => {
                if r.sndr_db.len() > MOST_STEPS || r.level_dbfs.len() != r.sndr_db.len() {
                    return None;
                }
                out.push(3);
                out.push(r.round);
                out.push(match r.stage {
                    Stage::Ladder => 1,
                    Stage::Probe => 2,
                });
                out.push(r.class.map_or(0xFF, Class::code));
                out.push(quarter(r.change_db));
                out.push(u8::from(r.clipped));
                out.push(r.sndr_db.len() as u8);
                out.extend(r.sndr_db.iter().map(|s| {
                    if s.is_finite() {
                        (s * 4.0).round().clamp(0.0, 254.0) as u8
                    } else {
                        0xFF
                    }
                }));
                out.extend(r.level_dbfs.iter().map(|l| {
                    if l.is_finite() {
                        l.round().clamp(-127.0, 0.0) as i8 as u8
                    } else {
                        0x80
                    }
                }));
                put_call(&mut out, &r.callsign);
            }
        }
        if out.len() > size {
            return None;
        }
        out.resize(size, 0);
        Some(out)
    }

    /// Read one; `None` for bytes that are not a level-test message.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 4 || bytes[0..2] != MAGIC || bytes[2] != VERSION {
            return None;
        }
        let at = |i: usize| bytes.get(i).copied();
        match at(3)? {
            kind @ (1 | 2) => {
                let n = usize::from(at(10)?);
                if n > MOST_STEPS || bytes.len() < 11 + n + CALL {
                    return None;
                }
                Some(Self::Header(Header {
                    stage: if kind == 1 {
                        Stage::Ladder
                    } else {
                        Stage::Probe
                    },
                    round: at(4)?,
                    flat: at(5)? != 0,
                    seed: u16::from_le_bytes([at(6)?, at(7)?]),
                    step_10ms: at(8)?,
                    level_dbfs: unhalf(at(9)?),
                    offsets_db: bytes[11..11 + n].iter().map(|b| unhalf(*b)).collect(),
                    callsign: get_call(&bytes[11 + n..11 + n + CALL]),
                }))
            }
            3 => {
                let n = usize::from(at(9)?);
                if n > MOST_STEPS || bytes.len() < 10 + 2 * n + CALL {
                    return None;
                }
                Some(Self::Report(Report {
                    round: at(4)?,
                    stage: if at(5)? == 2 {
                        Stage::Probe
                    } else {
                        Stage::Ladder
                    },
                    class: Class::from_code(at(6)?),
                    change_db: unquarter(at(7)?),
                    clipped: at(8)? != 0,
                    sndr_db: bytes[10..10 + n]
                        .iter()
                        .map(|b| {
                            if *b == 0xFF {
                                f64::NAN
                            } else {
                                f64::from(*b) / 4.0
                            }
                        })
                        .collect(),
                    level_dbfs: bytes[10 + n..10 + 2 * n]
                        .iter()
                        .map(|b| {
                            if *b == 0x80 {
                                f64::NAN
                            } else {
                                f64::from(*b as i8)
                            }
                        })
                        .collect(),
                    callsign: get_call(&bytes[10 + 2 * n..10 + 2 * n + CALL]),
                }))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_and_a_report_cross_intact_in_a_frames_payload() {
        let header = Message::Header(Header {
            stage: Stage::Ladder,
            round: 3,
            flat: false,
            seed: 4242,
            step_10ms: 25,
            level_dbfs: -21.5,
            offsets_db: vec![-7.5, -4.5, -1.5, 1.5, 4.5, 7.5],
            callsign: "kk4oda".into(),
        });
        let bytes = header.encode(70).unwrap();
        assert_eq!(bytes.len(), 70);
        let Some(Message::Header(back)) = Message::decode(&bytes) else {
            panic!("not a header");
        };
        assert_eq!(back.callsign, "KK4ODA");
        assert_eq!(back.offsets_db, vec![-7.5, -4.5, -1.5, 1.5, 4.5, 7.5]);
        assert!((back.level_dbfs + 21.5).abs() < 1e-9);
        assert_eq!(back.seed, 4242);

        let report = Message::Report(Report {
            round: 3,
            stage: Stage::Ladder,
            class: Some(Class::Peaked),
            change_db: -3.25,
            clipped: true,
            sndr_db: vec![12.25, 15.0, f64::NAN, 20.5, 18.0, 11.75],
            level_dbfs: vec![-40.0, -37.0, -34.0, -31.0, -28.0, -25.0],
            callsign: "W4XYZ-1".into(),
        });
        let bytes = report.encode(70).unwrap();
        let Some(Message::Report(back)) = Message::decode(&bytes) else {
            panic!("not a report");
        };
        assert_eq!(back.class, Some(Class::Peaked));
        assert!((back.change_db + 3.25).abs() < 1e-9);
        assert!(back.sndr_db[2].is_nan());
        assert!((back.sndr_db[3] - 20.5).abs() < 1e-9);
        assert!((back.level_dbfs[0] + 40.0).abs() < 1e-9);
        assert!(back.clipped);
        assert_eq!(back.callsign, "W4XYZ-1");
    }

    #[test]
    fn other_bytes_are_not_a_message_and_too_much_does_not_fit() {
        assert!(Message::decode(&[0u8; 70]).is_none());
        assert!(Message::decode(b"AL\x09\x01").is_none());
        let long = Message::Header(Header {
            stage: Stage::Probe,
            round: 0,
            flat: true,
            seed: 0,
            step_10ms: 12,
            level_dbfs: 0.0,
            offsets_db: vec![1.5; 17],
            callsign: String::new(),
        });
        assert!(long.encode(70).is_none());
    }
}
