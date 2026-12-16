//! AX.25 2.2's address field and UI frames (TAPR, AX.25 2.2 §3.12, §4.3.3.6).

use std::fmt;

/// The UI frame's control byte.
pub const UI: u8 = 0x03;
/// No layer 3 protocol.
pub const NO_LAYER3: u8 = 0xF0;

/// One address: a callsign of up to six characters, an SSID, and the C or H bit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// The callsign, upper case.
    pub call: String,
    /// The SSID, 0 to 15.
    pub ssid: u8,
    /// The command/response bit, or "has been repeated" in a digipeater's address.
    pub flag: bool,
}

/// Why a frame or an address could not be made or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ax25Error {
    /// Not an AX.25 callsign.
    Callsign(String),
    /// The frame ended inside its address field or before its control byte or PID.
    Short,
    /// More than eight digipeaters.
    TooManyHops,
}

impl std::fmt::Display for Ax25Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Callsign(call) => write!(f, "{call:?} is not an AX.25 callsign"),
            Self::Short => {
                f.write_str("it ends inside its address field or before its control byte")
            }
            Self::TooManyHops => f.write_str("it names more than eight digipeaters"),
        }
    }
}

impl std::error::Error for Ax25Error {}

impl Address {
    /// `CALL`, `CALL-SSID`, with a trailing `*` for a digipeater that has repeated.
    ///
    /// # Errors
    /// If the callsign is not one to six letters and digits, or the SSID not 0 to 15.
    pub fn parse(text: &str) -> Result<Self, Ax25Error> {
        let upper = text.to_ascii_uppercase();
        let (call, ssid) = upper.split_once('-').unwrap_or((&upper, ""));
        let repeated = call.ends_with('*');
        let call = call.trim_end_matches('*');
        let bad = || Ax25Error::Callsign(text.to_owned());
        if !(1..=6).contains(&call.len()) || !call.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(bad());
        }
        let ssid: u8 = if ssid.is_empty() {
            0
        } else {
            ssid.parse().map_err(|_| bad())?
        };
        if ssid > 15 {
            return Err(bad());
        }
        Ok(Self {
            call: call.to_owned(),
            ssid,
            flag: repeated,
        })
    }

    /// The seven bytes, the extension bit set when `last`.
    #[must_use]
    pub fn encode(&self, last: bool) -> [u8; 7] {
        let mut out = [b' ' << 1; 7];
        for (slot, c) in out.iter_mut().zip(self.call.bytes()) {
            *slot = c << 1;
        }
        out[6] =
            (if self.flag { 0x80 } else { 0 }) | 0x60 | (self.ssid & 0x0F) << 1 | u8::from(last);
        out
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.ssid == 0 {
            write!(f, "{}", self.call)
        } else {
            write!(f, "{}-{}", self.call, self.ssid)
        }
    }
}

/// A UI command frame with no layer 3 protocol (APRS and beacons).
///
/// # Errors
/// If an address is not one.
pub fn ui_frame(source: &str, dest: &str, info: &[u8], via: &[&str]) -> Result<Vec<u8>, Ax25Error> {
    let mut addrs = vec![
        Address {
            flag: true,
            ..Address::parse(dest)?
        },
        Address::parse(source)?,
    ];
    for v in via {
        addrs.push(Address {
            flag: false,
            ..Address::parse(v)?
        });
    }
    let last = addrs.len() - 1;
    let mut out: Vec<u8> = addrs
        .iter()
        .enumerate()
        .flat_map(|(i, a)| a.encode(i == last))
        .collect();
    out.extend([UI, NO_LAYER3]);
    out.extend_from_slice(info);
    Ok(out)
}

/// A frame read: its addresses, control byte, PID when it has one, and information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// The destination.
    pub dest: Address,
    /// The source.
    pub source: Address,
    /// The digipeaters.
    pub via: Vec<Address>,
    /// The control byte.
    pub control: u8,
    /// The PID, for I and UI frames.
    pub pid: Option<u8>,
    /// The information field.
    pub info: Vec<u8>,
}

impl Frame {
    /// `SRC>DST,VIA*:info`, the monitor form most programs print (the info as Latin-1).
    #[must_use]
    pub fn monitor(&self) -> String {
        let mut out = format!("{}>{}", self.source, self.dest);
        for a in &self.via {
            out.push(',');
            out.push_str(&a.to_string());
            if a.flag {
                out.push('*');
            }
        }
        out.push(':');
        out.extend(self.info.iter().map(|&b| char::from(b)));
        out
    }
}

/// Read a frame (without its FCS).
///
/// # Errors
/// If its address field or control byte is cut short, or it names more than eight digipeaters.
pub fn decode(frame: &[u8]) -> Result<Frame, Ax25Error> {
    let mut addrs = Vec::new();
    let mut i = 0;
    loop {
        let chunk = frame.get(i..i + 7).ok_or(Ax25Error::Short)?;
        let call: String = chunk[..6].iter().map(|&b| char::from(b >> 1)).collect();
        addrs.push(Address {
            call: call.trim_end().to_owned(),
            ssid: (chunk[6] >> 1) & 0x0F,
            flag: chunk[6] & 0x80 != 0,
        });
        i += 7;
        if chunk[6] & 1 == 1 {
            break;
        }
        if addrs.len() == 10 {
            return Err(Ax25Error::TooManyHops);
        }
    }
    if addrs.len() < 2 {
        return Err(Ax25Error::Short);
    }
    let control = *frame.get(i).ok_or(Ax25Error::Short)?;
    i += 1;
    let mut pid = None;
    if control & 0x01 == 0 || control & 0xEF == UI {
        pid = Some(*frame.get(i).ok_or(Ax25Error::Short)?);
        i += 1;
    }
    let mut addrs = addrs.into_iter();
    let dest = addrs.next().ok_or(Ax25Error::Short)?;
    let source = addrs.next().ok_or(Ax25Error::Short)?;
    Ok(Frame {
        dest,
        source,
        via: addrs.collect(),
        control,
        pid,
        info: frame[i..].to_vec(),
    })
}
