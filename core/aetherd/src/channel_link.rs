//! The daemon's audio taken from a channel process, in lockstep (ADR-0042).
//!
//! A scenario harness runs two daemons through a simulated HF channel — fading, noise,
//! interference, static crashes, the radios' own switching — and wants a whole session to
//! take minutes, not the half hour it takes on the air. The station's clock is the audio it
//! has heard (`Station::now`), so nothing in a session depends on the wall clock: given its
//! audio a block at a time, as fast as it can take it, a daemon runs a session as fast as
//! its CPU allows. This backend is that: it connects to a channel server (`--channel`), and
//! every capture is one block the server sent, which the server sends only once both
//! stations have asked for their next one. What the station plays goes to the server as the
//! station hands it over, and the server plays each station's queue on the shared sample
//! clock, so the playback clock here is what the server says it consumed.
//!
//! The wire, little-endian:
//!
//! * station → server, once: `AEC4` (`AEC3` from a daemon that has no dial, `AEC2` from one that
//!   reads no skip either, `AEC1` from one that reads no gap), `u32` sample rate, `u16` length,
//!   the station's name;
//! * station → server: `2` `u32 n` then `n` `f32` samples to play; `3` ready for the next
//!   block (the last one has been processed); `4` drop what is queued and not yet played;
//!   `5` `u32 n` then `n` bytes of UTF-8: the account of the transmission whose samples come
//!   next (`AudioIo::annotate`), which the server puts on the air with them; `8` `u64` the radio
//!   was tuned to that dial, in hertz ([`ChannelRig`], ADR-0129);
//! * server → station: `1`, `u64` the playback clock — samples the station's device has
//!   played through this block, silence included, as a sound card counts them —, `u64` the
//!   samples of its queue played so far, `u32 n`, then `n` `f32` samples heard; and, to an
//!   `AEC2` station, `6` `u64 n` ahead of a block: `n` samples it heard were lost just before
//!   it, as a capture queue loses its oldest when the loop has fallen behind (a stall); and, to
//!   an `AEC3` station, `7` `u64 n` ahead of a block: the sound card's capture skipped `n`
//!   samples just before it, as its callback's timestamps say, which the station puts back as
//!   silence as the capture callback does (ADR-0089); and, to an `AEC4` station, `8` `u64` ahead
//!   of a block: the radio's dial is that, in hertz — where the scenario put it, and the knob
//!   turned at the radio — which the station reads back as a radio's dial (ADR-0129). The server
//!   joins only stations on one dial.
//!
//! Nothing here is used on the air: `--channel` is for the harness, and a daemon on it keys
//! no transmitter.

use std::{
    io::{Read as _, Write as _},
    net::TcpStream,
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::audio::AudioIo;

/// How long a station waits for its next block before it decides the server has gone: long
/// enough for the other daemon's slowest pass, short enough that a dead harness ends.
const BLOCK_WAIT: Duration = Duration::from_secs(120);

/// Audio from a channel server, a block at a time.
pub struct ChannelLink {
    stream: Option<TcpStream>,
    /// Samples handed over to play, in all.
    handed: u64,
    /// Samples of them the server has played, as its last block said.
    consumed: u64,
    /// The playback clock as the last block said: silence counts, as on a sound card.
    clock: u64,
    /// Samples heard and lost ahead of the blocks taken since `capture_gap` was last asked.
    gap: usize,
    /// Samples the capture skipped ahead of the next block, as its timestamps would say.
    skip: usize,
    /// The last block's length, for the skips' arithmetic.
    last_len: Option<usize>,
    /// What the skips came to ([`crate::audio::CaptureSkips`]).
    skips: crate::audio::CaptureSkips,
    /// The audio's sample rate.
    rate: f64,
    /// The radio's dial, as the server last said it or the station last set it.
    dial: Arc<Mutex<Option<u64>>>,
    /// Human-readable, for the log.
    pub description: String,
}

impl std::fmt::Debug for ChannelLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChannelLink")
            .field("description", &self.description)
            .finish_non_exhaustive()
    }
}

impl ChannelLink {
    /// Connect to the channel server at `address` as `name`, retrying for thirty seconds:
    /// the harness may start the daemons before the server listens.
    ///
    /// # Errors
    /// If the server cannot be reached, or the greeting cannot be sent.
    pub fn open(address: &str, name: &str, sample_rate: u32) -> std::io::Result<Self> {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        let mut stream = loop {
            match TcpStream::connect(address) {
                Ok(stream) => break stream,
                Err(error) if std::time::Instant::now() >= deadline => return Err(error),
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        };
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(BLOCK_WAIT))?;
        let name = name.as_bytes();
        let mut hello = b"AEC4".to_vec();
        hello.extend_from_slice(&sample_rate.to_le_bytes());
        hello.extend_from_slice(&u16::try_from(name.len()).unwrap_or(0).to_le_bytes());
        hello.extend_from_slice(&name[..name.len().min(usize::from(u16::MAX))]);
        stream.write_all(&hello)?;
        Ok(Self {
            stream: Some(stream),
            handed: 0,
            consumed: 0,
            clock: 0,
            gap: 0,
            skip: 0,
            last_len: None,
            skips: crate::audio::CaptureSkips::default(),
            rate: f64::from(sample_rate),
            dial: Arc::new(Mutex::new(None)),
            description: format!("channel server at {address}, in lockstep"),
        })
    }

    /// The station's radio on this channel: it keys nothing (the transmission is the audio the
    /// server is handed) and has a dial, which the server joins stations by (ADR-0129).
    #[must_use]
    pub fn rig(&self) -> ChannelRig {
        ChannelRig {
            dial: Arc::clone(&self.dial),
            stream: self.stream.as_ref().and_then(|s| s.try_clone().ok()),
            readings: Vec::new(),
        }
    }

    /// Whether the server is still there.
    #[must_use]
    pub const fn connected(&self) -> bool {
        self.stream.is_some()
    }

    fn send(&mut self, bytes: &[u8]) {
        if let Some(stream) = self.stream.as_mut()
            && stream.write_all(bytes).is_err()
        {
            self.stream = None;
        }
    }

    /// The next block: `(clock, played of the queue so far, samples heard)`.
    fn read_block(&mut self) -> std::io::Result<(u64, u64, Vec<f32>)> {
        let Some(stream) = self.stream.as_mut() else {
            return Err(std::io::ErrorKind::NotConnected.into());
        };
        let mut head = [0u8; 21];
        stream.read_exact(&mut head[..1])?;
        // audio lost ahead of the block that follows: by the queue (6) or the capture (7); or
        // the radio's dial (8)
        while matches!(head[0], 6..=8) {
            let mut word = [0u8; 8];
            stream.read_exact(&mut word)?;
            let value = u64::from_le_bytes(word);
            let lost = usize::try_from(value).unwrap_or(0);
            match head[0] {
                6 => self.gap += lost,
                7 => self.skip += lost,
                _ => {
                    *self
                        .dial
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(value);
                }
            }
            stream.read_exact(&mut head[..1])?;
        }
        stream.read_exact(&mut head[1..])?;
        if head[0] != 1 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("the channel server sent message {}", head[0]),
            ));
        }
        let clock = u64::from_le_bytes(head[1..9].try_into().unwrap_or_default());
        let consumed = u64::from_le_bytes(head[9..17].try_into().unwrap_or_default());
        let n = u32::from_le_bytes(head[17..21].try_into().unwrap_or_default()) as usize;
        let mut body = vec![0u8; 4 * n];
        stream.read_exact(&mut body)?;
        let samples = body
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect();
        Ok((clock, consumed, samples))
    }
}

impl AudioIo for ChannelLink {
    fn capture(&mut self) -> Vec<f32> {
        // the last block has been processed, and whatever it set going has been handed over:
        // the server may move the clock on
        self.send(&[3]);
        let Ok((clock, consumed, samples)) = self.read_block() else {
            // gone, or stuck: the station hears nothing from now on, and the run loop's idle
            // pacing takes over
            self.stream = None;
            return Vec::new();
        };
        self.clock = clock;
        self.consumed = consumed.min(self.handed);
        // what the capture skipped, as a callback's timestamps say it: put back as silence before
        // the block where the skip is one the sound card's capture would put back
        let skipped = std::mem::take(&mut self.skip);
        let pad = match self.last_len {
            Some(last) if skipped > 0 => {
                let rate = self.rate;
                self.skips.note((last + skipped) as f64 / rate, last, rate)
            }
            _ => 0,
        };
        self.last_len = Some(samples.len());
        if pad == 0 {
            return samples;
        }
        let mut heard = vec![0.0; pad];
        heard.extend(samples);
        heard
    }

    fn capture_gap(&mut self) -> usize {
        std::mem::take(&mut self.gap)
    }

    fn capture_skips(&self) -> crate::audio::CaptureSkips {
        self.skips
    }

    fn playback(&mut self, samples: &[f32]) {
        if samples.is_empty() {
            return;
        }
        let mut bytes = Vec::with_capacity(5 + 4 * samples.len());
        bytes.push(2);
        bytes.extend_from_slice(&u32::try_from(samples.len()).unwrap_or(0).to_le_bytes());
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        self.send(&bytes);
        self.handed += samples.len() as u64;
    }

    fn queued(&self) -> usize {
        usize::try_from(self.handed - self.consumed).unwrap_or(usize::MAX)
    }

    fn dropped(&self) -> usize {
        0
    }

    fn played(&self) -> u64 {
        self.clock
    }

    fn drains_at(&self) -> u64 {
        // the server plays a queue without a break from the next block on: it runs out what is
        // queued after the clock as it stands
        self.clock + self.handed - self.consumed
    }

    fn set_playing(&mut self, _playing: bool) {}

    fn starved(&self) -> usize {
        0
    }

    fn clear(&mut self) {
        self.send(&[4]);
        self.handed = self.consumed;
    }

    fn annotate(&mut self, tag: &str) {
        let tag = tag.as_bytes();
        let mut bytes = Vec::with_capacity(5 + tag.len());
        bytes.push(5);
        bytes.extend_from_slice(&u32::try_from(tag.len()).unwrap_or(0).to_le_bytes());
        bytes.extend_from_slice(tag);
        self.send(&bytes);
    }
}

/// The station's radio on a harness's channel (ADR-0129): it keys nothing, since the server puts
/// what the station hands it on the air, and it has a dial, which a scan or a tune moves and the
/// server joins stations by. The knob turned at the radio is the server's: a dial it says.
#[derive(Debug)]
pub struct ChannelRig {
    dial: Arc<Mutex<Option<u64>>>,
    stream: Option<TcpStream>,
    readings: Vec<crate::ptt::Readings>,
}

impl ChannelRig {
    fn dial(&self) -> Option<u64> {
        *self
            .dial
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl crate::ptt::Ptt for ChannelRig {
    fn key(&mut self) -> Result<(), crate::ptt::PttError> {
        Ok(())
    }

    fn unkey(&mut self) -> Result<(), crate::ptt::PttError> {
        Ok(())
    }

    fn describe(&self) -> String {
        "the harness's radio (keys nothing; has a dial)".to_owned()
    }

    fn frequency_hz(&mut self) -> Option<u64> {
        self.dial()
    }

    fn can_tune(&self) -> bool {
        self.stream.is_some()
    }

    fn set_frequency_hz(&mut self, hz: u64) -> Result<(), crate::ptt::PttError> {
        let Some(stream) = self.stream.as_mut() else {
            return Err(crate::ptt::PttError::Backend(
                "the channel server has gone".into(),
            ));
        };
        let mut bytes = vec![8u8];
        bytes.extend_from_slice(&hz.to_le_bytes());
        stream
            .write_all(&bytes)
            .map_err(|e| crate::ptt::PttError::Backend(format!("the channel server: {e}")))?;
        *self
            .dial
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(hz);
        Ok(())
    }

    fn request_readings(&mut self, asked: crate::ptt::Asked) {
        self.readings.push(crate::ptt::Readings {
            at: std::time::Instant::now(),
            asked,
            meter: None,
            dial_hz: if asked.dial { self.dial() } else { None },
            settings: Vec::new(),
            transmitting: None,
            power_w: None,
            mode: None,
            mode_set: None,
        });
    }

    fn take_readings(&mut self) -> Vec<crate::ptt::Readings> {
        std::mem::take(&mut self.readings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// Samples the mirror says were lost ahead of its fourth block, as a stall's are.
    const LOST: u64 = 37;
    /// Samples it says the capture skipped ahead of its fifth: 12.5 ms, a skip put back.
    const SKIPPED: u64 = 600;
    /// The dial it says the radio is on, ahead of its second block, and the one the station
    /// tunes to after.
    const DIAL: u64 = 7_101_000;
    const TUNED: u64 = 3_590_000;

    /// A server that plays the station's queue back to it a block later, as a mirror, and
    /// says [`LOST`] samples went missing ahead of its fourth block and that the capture
    /// skipped [`SKIPPED`] ahead of its fifth.
    fn mirror(listener: &TcpListener, blocks: usize, block: usize) -> Vec<f32> {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut hello = [0u8; 10];
        stream.read_exact(&mut hello).expect("hello");
        assert_eq!(
            &hello[..4],
            b"AEC4",
            "a daemon that reads gaps, skips and dials"
        );
        let name_len = u16::from_le_bytes([hello[8], hello[9]]) as usize;
        let mut name = vec![0u8; name_len];
        stream.read_exact(&mut name).expect("name");
        assert_eq!(name, b"W4ODA");
        let mut queue: std::collections::VecDeque<f32> = std::collections::VecDeque::new();
        let mut consumed = 0u64;
        let mut clock = 0u64;
        let mut heard_back = Vec::new();
        let mut last = vec![0.0f32; block];
        for index in 0..blocks {
            // read until ready
            loop {
                let mut kind = [0u8; 1];
                stream.read_exact(&mut kind).expect("message");
                match kind[0] {
                    2 => {
                        let mut n = [0u8; 4];
                        stream.read_exact(&mut n).expect("n");
                        let mut body = vec![0u8; 4 * u32::from_le_bytes(n) as usize];
                        stream.read_exact(&mut body).expect("body");
                        queue.extend(
                            body.chunks_exact(4)
                                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
                        );
                    }
                    3 => break,
                    4 => queue.clear(),
                    5 => {
                        let mut n = [0u8; 4];
                        stream.read_exact(&mut n).expect("n");
                        let mut tag = vec![0u8; u32::from_le_bytes(n) as usize];
                        stream.read_exact(&mut tag).expect("tag");
                    }
                    8 => {
                        // the station tuned its radio: the mirror's own dial follows
                        let mut hz = [0u8; 8];
                        stream.read_exact(&mut hz).expect("dial");
                        assert_eq!(u64::from_le_bytes(hz), TUNED);
                    }
                    other => panic!("message {other}"),
                }
            }
            let mut message = Vec::new();
            if index == 1 {
                // the radio's dial, as the scenario puts it (ADR-0129)
                message.push(8u8);
                message.extend_from_slice(&DIAL.to_le_bytes());
            }
            if index == 3 {
                message.push(6u8);
                message.extend_from_slice(&LOST.to_le_bytes());
            }
            if index == 4 {
                message.push(7u8);
                message.extend_from_slice(&SKIPPED.to_le_bytes());
            }
            message.push(1u8);
            message.extend_from_slice(&clock.to_le_bytes());
            message.extend_from_slice(&consumed.to_le_bytes());
            message.extend_from_slice(&(block as u32).to_le_bytes());
            for &sample in &last {
                message.extend_from_slice(&sample.to_le_bytes());
            }
            heard_back.extend_from_slice(&last);
            stream.write_all(&message).expect("block");
            last = (0..block)
                .map(|_| queue.pop_front().inspect(|_| consumed += 1).unwrap_or(0.0))
                .collect();
            clock += block as u64;
        }
        heard_back
    }

    #[test]
    fn the_clock_is_the_servers_and_a_block_comes_only_when_asked_for() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("addr").to_string();
        let server = std::thread::spawn(move || mirror(&listener, 6, 100));
        let mut link = ChannelLink::open(&address, "W4ODA", 48_000).expect("open");
        let mut rig = link.rig();
        assert_eq!(
            crate::ptt::Ptt::frequency_hz(&mut rig),
            None,
            "no dial said yet"
        );
        assert!(link.capture().iter().all(|&s| s == 0.0), "silence first");
        let burst: Vec<f32> = (1..=150).map(|i| i as f32).collect();
        link.playback(&burst);
        assert_eq!(link.queued(), 150);
        assert_eq!(link.drains_at(), 150);
        let mut heard = Vec::new();
        let mut gaps = Vec::new();
        for i in 0..5 {
            heard.extend(link.capture());
            gaps.push(link.capture_gap());
            if i == 0 {
                // the server said where the radio is; the station tunes it elsewhere
                assert_eq!(crate::ptt::Ptt::frequency_hz(&mut rig), Some(DIAL));
                assert!(crate::ptt::Ptt::can_tune(&rig));
                crate::ptt::Ptt::set_frequency_hz(&mut rig, TUNED).expect("tuned");
                assert_eq!(crate::ptt::Ptt::frequency_hz(&mut rig), Some(TUNED));
            }
        }
        // the loss is said ahead of the block it preceded, once
        assert_eq!(gaps, [0, 0, LOST as usize, 0, 0]);
        // and the capture's skip is put back as silence before the block it preceded (ADR-0089)
        assert_eq!(heard.len(), 5 * 100 + SKIPPED as usize);
        assert!(heard[300..300 + SKIPPED as usize].iter().all(|&s| s == 0.0));
        let skips = link.capture_skips();
        assert_eq!((skips.lost, skips.padded), (1, 1));
        // the server played it on its clock, silence and all: four blocks on, all of it gone
        assert_eq!(link.played(), 500);
        assert_eq!(link.queued(), 0);
        assert_eq!(link.drains_at(), 500);
        let echoed: Vec<f32> = heard.into_iter().filter(|&s| s != 0.0).collect();
        assert_eq!(echoed, burst, "played in order, without a break");
        drop(link);
        let _ = server.join();
    }
}
