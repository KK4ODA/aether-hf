//! The FM air's control frame: the engine's seven bytes, the sender's callsign and the level's
//! reports, in the lowest rung's codeword (ADR-0119 §2.3, ADR-0117 §3). The port of
//! `model/aether_model/fm/frames.py`.
//!
//! After the engine's seven bytes the air adds:
//!
//! ```text
//! 7: report (1) | delta (1) | wide (1) | 0 (1) | callsign length (4)
//! 8…: the callsign, ASCII
//! then, when its bit is set, the report: the level offset (int8, 0.5 dB steps) and the SNDR
//! there (int8, whole decibels); then Δ (int8, 0.25 dB steps)
//! then, when `wide` is set, the engine's two more bytes (FM protocol 2, ADR-0151)
//! then zeros to the codeword's end.
//! ```
//!
//! The engine's two more bytes go last so that its first seven stay where a station of FM
//! protocol 1 reads them.
//!
//! The callsign identifies the transmission (ADR-0123); the report is Stage 1's answer to a
//! level ladder, Δ Stage 2's (ADR-0117 §8). Neither belongs to the engine.

use std::fmt;

/// The bytes the link engine's control frame fills (`aether_link::frames::CONTROL_BYTES`).
pub const ENGINE_BYTES: usize = 7;

/// The engine's two more bytes on FM protocol 2 (`aether_link::frames::GRANT_WIDE_BYTES`).
pub const ENGINE_WIDE_BYTES: usize = 2;

/// The longest callsign the length field names.
pub const MAX_CALLSIGN: usize = 15;

/// The bytes a control frame carries: the lowest rung's payload (π/2-BPSK 1/4 over two blocks).
pub const CONTROL_ROOM: usize = 27;

const REPORT: u8 = 0x80;
const DELTA: u8 = 0x40;
const WIDE: u8 = 0x20;

/// Stage 1's report (ADR-0117 §8): where the far station found the best level, as an offset from
/// the ladder's centre, and the SNDR it measured there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LevelReport {
    /// The best level's offset from the ladder's centre, dB (0.5 dB steps on the air).
    pub offset_db: f64,
    /// The SNDR measured there, dB (whole decibels on the air).
    pub sndr_db: f64,
}

/// An FM control frame as the air carries it.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlFrame {
    /// The engine's seven bytes, or nine with FM protocol 2's two more (ADR-0151).
    pub engine: Vec<u8>,
    /// The sender's callsign, ASCII.
    pub callsign: String,
    /// Stage 1's report, in an acceptance or the caller's first header.
    pub report: Option<LevelReport>,
    /// Stage 2's Δ, dB (0.25 dB steps on the air), in an answer.
    pub delta_db: Option<f64>,
}

/// Why a control frame could not be made or read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlError {
    /// The callsign is not ASCII or is longer than [`MAX_CALLSIGN`].
    Callsign,
    /// What is to be carried does not fit [`CONTROL_ROOM`].
    TooLong,
    /// A payload too short to hold what its flags say.
    Short,
    /// The engine's bytes are neither seven nor nine.
    Engine,
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Callsign => "a callsign of 15 ASCII characters at most",
            Self::TooLong => "the control frame does not fit the lowest rung",
            Self::Short => "short control frame",
            Self::Engine => "the engine's control frame is 7 or 9 bytes",
        })
    }
}

impl std::error::Error for ControlError {}

impl ControlFrame {
    /// The frame's [`CONTROL_ROOM`] bytes. A callsign of 15 characters with a report, Δ and
    /// the engine's two more bytes is 28 bytes, one over the rung: Δ goes first, then the
    /// report, the engine's bytes and the callsign never (ADR-0151 §3).
    ///
    /// # Errors
    /// [`ControlError::Callsign`] for a callsign that is not ASCII or too long,
    /// [`ControlError::Engine`] for an engine frame of another length,
    /// [`ControlError::TooLong`] when it does not fit.
    pub fn encode(&self) -> Result<Vec<u8>, ControlError> {
        match self.encode_whole() {
            Err(ControlError::TooLong) => {}
            other => return other,
        }
        let mut less = self.clone();
        less.delta_db = None;
        match less.encode_whole() {
            Err(ControlError::TooLong) => {}
            other => return other,
        }
        less.report = None;
        less.encode_whole()
    }

    fn encode_whole(&self) -> Result<Vec<u8>, ControlError> {
        if self.engine.len() != ENGINE_BYTES
            && self.engine.len() != ENGINE_BYTES + ENGINE_WIDE_BYTES
        {
            return Err(ControlError::Engine);
        }
        let call = self.callsign.as_bytes();
        if !self.callsign.is_ascii() || call.len() > MAX_CALLSIGN {
            return Err(ControlError::Callsign);
        }
        let mut flags = u8::try_from(call.len()).map_err(|_| ControlError::Callsign)?;
        let mut tail = Vec::new();
        if let Some(r) = self.report {
            flags |= REPORT;
            tail.push(int8(r.offset_db * 2.0));
            tail.push(int8(r.sndr_db));
        }
        if let Some(d) = self.delta_db {
            flags |= DELTA;
            tail.push(int8(d * 4.0));
        }
        if self.engine.len() > ENGINE_BYTES {
            flags |= WIDE;
            tail.extend_from_slice(&self.engine[ENGINE_BYTES..]);
        }
        let mut out = Vec::with_capacity(CONTROL_ROOM);
        out.extend_from_slice(&self.engine[..ENGINE_BYTES]);
        out.push(flags);
        out.extend_from_slice(call);
        out.extend_from_slice(&tail);
        if out.len() > CONTROL_ROOM {
            return Err(ControlError::TooLong);
        }
        out.resize(CONTROL_ROOM, 0);
        Ok(out)
    }

    /// Read a control frame's payload.
    ///
    /// # Errors
    /// [`ControlError::Short`] for a payload shorter than its flags say,
    /// [`ControlError::Callsign`] for a callsign that is not ASCII.
    pub fn decode(payload: &[u8]) -> Result<Self, ControlError> {
        if payload.len() < ENGINE_BYTES + 1 {
            return Err(ControlError::Short);
        }
        let flags = payload[ENGINE_BYTES];
        let n = usize::from(flags & 0x0F);
        let mut at = ENGINE_BYTES + 1;
        let call = payload.get(at..at + n).ok_or(ControlError::Short)?;
        if !call.is_ascii() {
            return Err(ControlError::Callsign);
        }
        at += n;
        let mut report = None;
        if flags & REPORT != 0 {
            let b = payload.get(at..at + 2).ok_or(ControlError::Short)?;
            report = Some(LevelReport {
                offset_db: f64::from(signed(b[0])) / 2.0,
                sndr_db: f64::from(signed(b[1])),
            });
            at += 2;
        }
        let mut delta_db = None;
        if flags & DELTA != 0 {
            let b = *payload.get(at).ok_or(ControlError::Short)?;
            delta_db = Some(f64::from(signed(b)) / 4.0);
            at += 1;
        }
        let mut engine = payload[..ENGINE_BYTES].to_vec();
        if flags & WIDE != 0 {
            let more = payload
                .get(at..at + ENGINE_WIDE_BYTES)
                .ok_or(ControlError::Short)?;
            engine.extend_from_slice(more);
        }
        Ok(Self {
            engine,
            callsign: String::from_utf8_lossy(call).into_owned(),
            report,
            delta_db,
        })
    }
}

/// `value` rounded half to even (Python's `round`) and held to an int8, as a byte.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn int8(value: f64) -> u8 {
    (value.round_ties_even().clamp(-128.0, 127.0) as i8) as u8
}

#[allow(clippy::cast_possible_wrap)]
const fn signed(byte: u8) -> i8 {
    byte as i8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_reads_back_as_written() {
        let f = ControlFrame {
            engine: vec![1, 2, 3, 4, 5, 6, 7],
            callsign: "KK4ODA-15".into(),
            report: Some(LevelReport {
                offset_db: -3.5,
                sndr_db: 14.0,
            }),
            delta_db: Some(-0.75),
        };
        let bytes = f.encode().unwrap();
        assert_eq!(bytes.len(), CONTROL_ROOM);
        assert_eq!(ControlFrame::decode(&bytes).unwrap(), f);
    }

    #[test]
    fn a_long_callsign_is_refused() {
        let f = ControlFrame {
            engine: vec![0; ENGINE_BYTES],
            callsign: "ABCDEFGHIJKLMNOP".into(),
            report: None,
            delta_db: None,
        };
        assert_eq!(f.encode(), Err(ControlError::Callsign));
    }

    #[test]
    fn a_wide_frame_keeps_the_first_seven_in_place_and_drops_delta_when_full() {
        let engine = vec![1, 2, 3, 4, 5, 6, 7, 0x40, 0x81];
        let f = ControlFrame {
            engine: engine.clone(),
            callsign: "VE3/KK4ODA-15".into(),
            report: Some(LevelReport {
                offset_db: -1.0,
                sndr_db: 20.0,
            }),
            delta_db: Some(0.75),
        };
        let bytes = f.encode().unwrap();
        assert_eq!(bytes.len(), CONTROL_ROOM);
        assert_eq!(bytes[..ENGINE_BYTES], engine[..ENGINE_BYTES]);
        assert_eq!(ControlFrame::decode(&bytes).unwrap(), f);
        let longest = ControlFrame {
            callsign: "A".repeat(15),
            ..f.clone()
        };
        let read = ControlFrame::decode(&longest.encode().unwrap()).unwrap();
        assert_eq!(read.engine, engine);
        assert_eq!(read.report, f.report);
        assert_eq!(read.delta_db, None);
    }
}
