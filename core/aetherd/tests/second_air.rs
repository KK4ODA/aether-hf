//! A second air behind the station's boundary (ADR-0113, ADR-0119 §2.1): proof that the
//! boundary carries an air that is not HF's before Aether FM's exists.
//!
//! The air here is throwaway, and it is never on the air: plain BPSK at 1 000 baud on a 1 500 Hz
//! carrier, repetition-coded, one family of frames, the count of frames to follow in each
//! frame's header, and channel sense from a squelch-like level threshold, with none of HF's busy
//! detector. Its numbers are `aether_model.link.bpsk_air`'s, which the granted vectors carry to
//! the port. Two real stations run a granted session through it: called, both ways of data,
//! disconnected, with no tone floor anywhere.

use std::{any::Any, cell::RefCell, collections::VecDeque, f64::consts::PI, rc::Rc};

use aether_link::{Container, HarqBuffer, PhyTiming, State, TxFrame};
use aetherd::{
    Station, StationConfig,
    air::{
        Air, AirInfo, ChannelSense, FrameDecoder, Heard, HeardFrame, Listening, Rendered, RungInfo,
    },
    busy::BusyReason,
    ptt::NullPtt,
};

const RATE: usize = 48_000;
/// Audio samples a symbol: 1 000 baud.
const SPS: usize = 48;
const CARRIER_HZ: f64 = 1_500.0;
const PREAMBLE: usize = 64;
const HEADER_BITS: usize = 16;
const HEADER_REPEATS: usize = 4;
const CRC_REPEATS: usize = 4;
const REPEATS: [usize; 3] = [4, 2, 1];
const CAPACITY: [usize; 3] = [24, 48, 96];
const THRESHOLD_DB: [f64; 3] = [-2.0, 1.0, 4.0];
const CONTROL_BYTES: usize = 7;
const CONTROL_REPEATS: usize = 4;
/// The preamble's normalised correlation that announces a frame.
const DETECT: f64 = 0.5;
/// The amplitude a frame is rendered at, before the station's drive level.
const AMPLITUDE: f64 = 0.5;
/// How much matched-filter history the receiver keeps: the longest frame, its preamble and some.
const KEEP: usize = 60_000;

type Complex = (f64, f64);
/// Every frame an air rendered: whether a control frame, and its level.
type RenderLog = Rc<RefCell<Vec<(bool, i16)>>>;

fn preamble() -> [f64; PREAMBLE] {
    let mut state = 0x2545_f491_u32;
    let mut out = [0.0; PREAMBLE];
    for chip in &mut out {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        *chip = if state & 1 == 1 { 1.0 } else { -1.0 };
    }
    out
}

fn crc8(byte: u8) -> u8 {
    let mut crc = byte;
    for _ in 0..8 {
        crc = if crc & 0x80 == 0 {
            crc << 1
        } else {
            (crc << 1) ^ 0x07
        };
    }
    crc
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 == 0 {
                crc >> 1
            } else {
                (crc >> 1) ^ 0xedb8_8320
            };
        }
    }
    !crc
}

fn bits_of(bytes: &[u8]) -> impl Iterator<Item = bool> + '_ {
    bytes
        .iter()
        .flat_map(|&b| (0..8).rev().map(move |i| (b >> i) & 1 == 1))
}

fn bytes_of(bits: &[bool]) -> Vec<u8> {
    bits.chunks(8)
        .map(|c| c.iter().fold(0u8, |acc, &b| (acc << 1) | u8::from(b)))
        .collect()
}

/// A frame's payload and repetition: a control frame's, or its rung's.
const fn shape(control: bool, mode: usize) -> (usize, usize) {
    if control {
        (CONTROL_BYTES, CONTROL_REPEATS)
    } else {
        (CAPACITY[mode], REPEATS[mode])
    }
}

/// Symbols after the header: the payload, then its CRC-32.
const fn body_symbols(control: bool, mode: usize) -> usize {
    let (bytes, repeats) = shape(control, mode);
    bytes * 8 * repeats + 32 * CRC_REPEATS
}

const fn frame_symbols(control: bool, mode: usize) -> usize {
    PREAMBLE + HEADER_BITS * HEADER_REPEATS + body_symbols(control, mode)
}

fn timing() -> PhyTiming {
    PhyTiming {
        data_frame_s: frame_symbols(false, 0) as f64 / 1000.0,
        control_frame_s: frame_symbols(true, 0) as f64 / 1000.0,
        turnaround_s: 0.25,
        detect_latency_s: 0.15,
        tx_latency_s: 0.0,
        preamble_detect_s: None,
        data_capacity: CAPACITY.to_vec(),
        mode_threshold_db: THRESHOLD_DB.to_vec(),
        floor_data_frame_s: None,
        floor_control_frame_s: None,
        floor_modes: 0,
        control_threshold_db: Some([-2.0, -2.0]),
        floor_preamble_detect_s: None,
        call_lead_s: 0.0,
        echo_limit: Vec::new(),
        common_modes: None,
        grid_capacity: Vec::new(),
        reply_control_s: None,
    }
}

/// A frame as heard: its header, and a soft value for every symbol after it.
struct BpskFrame {
    control: bool,
    mode: usize,
    llrs: Vec<f64>,
}

struct Decoder;

impl FrameDecoder for Decoder {
    fn decode(
        &mut self,
        frame: &dyn Any,
        buffer: Option<&HarqBuffer>,
    ) -> (Option<Vec<u8>>, HarqBuffer) {
        let Some(frame) = frame.downcast_ref::<BpskFrame>() else {
            return (None, Vec::new());
        };
        let mut llrs = frame.llrs.clone();
        if let Some(before) = buffer.filter(|b| b.len() == llrs.len()) {
            for (l, b) in llrs.iter_mut().zip(before) {
                *l += b;
            }
        }
        let (bytes, repeats) = shape(frame.control, frame.mode);
        let sum = |from: usize, bits: usize, reps: usize| -> Vec<bool> {
            (0..bits)
                .map(|b| {
                    llrs[from + b * reps..from + (b + 1) * reps]
                        .iter()
                        .sum::<f64>()
                        > 0.0
                })
                .collect()
        };
        let payload = bytes_of(&sum(0, bytes * 8, repeats));
        let crc = bytes_of(&sum(bytes * 8 * repeats, 32, CRC_REPEATS));
        let ok = crc32(&payload).to_be_bytes() == crc.as_slice();
        (ok.then_some(payload), llrs)
    }
}

/// A squelch, for channel sense: open while the level is over a threshold, and for a moment
/// after; no floor learned, nothing of HF's busy detector.
struct Squelch {
    open_db: f64,
    level_db: f64,
    heard_s: f64,
    busy_until: f64,
    reason: Option<BusyReason>,
}

impl Squelch {
    const HANG_S: f64 = 0.5;

    fn hear(&mut self, power: f64, now: f64, seconds: f64) {
        self.level_db = 10.0 * power.max(1e-12).log10();
        self.heard_s += seconds;
        if self.level_db > self.open_db {
            self.busy_until = self.busy_until.max(now + Self::HANG_S);
            self.reason = Some(BusyReason::Level {
                level_db: self.level_db,
                floor_db: self.open_db,
            });
        }
    }
}

impl ChannelSense for Squelch {
    fn busy(&self, now: f64) -> bool {
        now < self.busy_until
    }

    fn settled(&self) -> bool {
        self.heard_s >= 1.0
    }

    fn reason(&self) -> Option<BusyReason> {
        self.reason
    }

    fn level_db(&self) -> f64 {
        self.level_db
    }

    fn mark_frame(&mut self, now: f64, detect_confidence: f64) {
        self.busy_until = self.busy_until.max(now + Self::HANG_S);
        self.reason = Some(BusyReason::Frame { detect_confidence });
    }
}

/// A preamble found, its header and body still to come.
struct Pending {
    /// The matched-filter index of the preamble's last symbol.
    at: usize,
    /// The channel's gain and phase, from the preamble.
    gain: Complex,
    noise: f64,
    confidence: f64,
    header: Option<(bool, usize, u8, u8)>,
}

/// The throwaway air.
struct BpskAir {
    chips: [f64; PREAMBLE],
    /// Audio samples taken since the station started, lost ones included.
    seen: usize,
    /// The last symbol's worth of baseband, and its running sum: the matched filter.
    window: VecDeque<Complex>,
    /// Matched-filter outputs, `mf_base` the absolute index of the first.
    mf: VecDeque<Complex>,
    mf_base: usize,
    /// The best preamble candidate being climbed: its index and metric.
    climbing: Option<(usize, f64)>,
    /// No preamble is looked for before this index: a frame is being read.
    quiet_until: usize,
    pending: Vec<Pending>,
    block: Vec<f32>,
    pieces: VecDeque<(bool, usize)>,
    sense: Squelch,
    decoder: Rc<RefCell<Decoder>>,
    /// Every frame rendered: whether a control frame, and its level.
    rendered: RenderLog,
}

impl BpskAir {
    fn new() -> Self {
        Self {
            chips: preamble(),
            seen: 0,
            window: VecDeque::new(),
            mf: VecDeque::new(),
            mf_base: 0,
            climbing: None,
            quiet_until: 0,
            pending: Vec::new(),
            block: Vec::new(),
            pieces: VecDeque::new(),
            sense: Squelch {
                open_db: -45.0,
                level_db: f64::NEG_INFINITY,
                heard_s: 0.0,
                busy_until: f64::NEG_INFINITY,
                reason: None,
            },
            decoder: Rc::new(RefCell::new(Decoder)),
            rendered: Rc::default(),
        }
    }

    fn mf_at(&self, index: usize) -> Option<Complex> {
        index
            .checked_sub(self.mf_base)
            .and_then(|i| self.mf.get(i))
            .copied()
    }

    /// The preamble's normalised correlation ending at `index`, and its complex sum.
    fn correlate(&self, index: usize) -> Option<(f64, Complex)> {
        let mut sum = (0.0, 0.0);
        let mut energy = 0.0;
        for (k, chip) in self.chips.iter().enumerate() {
            let at = index.checked_sub((PREAMBLE - 1 - k) * SPS)?;
            let (re, im) = self.mf_at(at)?;
            sum.0 += chip * re;
            sum.1 += chip * im;
            energy += re * re + im * im;
        }
        if energy < 1e-12 {
            return None;
        }
        let metric = (sum.0 * sum.0 + sum.1 * sum.1) / (PREAMBLE as f64 * energy);
        Some((metric, sum))
    }

    /// Soft symbols `from` symbols after the preamble, `count` of them, against its gain.
    fn soft(&self, p: &Pending, from: usize, count: usize) -> Option<Vec<f64>> {
        let g2 = p.gain.0 * p.gain.0 + p.gain.1 * p.gain.1;
        (from..from + count)
            .map(|j| {
                self.mf_at(p.at + SPS * (j + 1))
                    .map(|(re, im)| (re * p.gain.0 + im * p.gain.1) / g2)
            })
            .collect()
    }

    fn feed(&mut self, audio: &[f32], heard: &mut Heard) {
        for &sample in audio {
            let n = self.seen;
            self.seen += 1;
            let phase = 2.0 * PI * CARRIER_HZ * (n % RATE) as f64 / RATE as f64;
            let x = f64::from(sample);
            self.window.push_back((x * phase.cos(), -x * phase.sin()));
            if self.window.len() > SPS {
                self.window.pop_front();
            }
            let sum = self
                .window
                .iter()
                .fold((0.0, 0.0), |(a, b), &(re, im)| (a + re, b + im));
            if self.mf.is_empty() {
                self.mf_base = n;
            }
            self.mf.push_back(sum);
            while self.mf.len() > KEEP {
                self.mf.pop_front();
                self.mf_base += 1;
            }
            self.look_for_preamble(n);
            self.read_pending(heard);
        }
    }

    fn look_for_preamble(&mut self, n: usize) {
        if n < self.quiet_until {
            return;
        }
        let metric = self.correlate(n).map_or(0.0, |(m, _)| m);
        match self.climbing {
            None if metric > DETECT => self.climbing = Some((n, metric)),
            Some((_, best)) if metric > best => self.climbing = Some((n, metric)),
            Some((at, best)) if n >= at + SPS => {
                self.climbing = None;
                let Some((_, sum)) = self.correlate(at) else {
                    return;
                };
                let gain = (sum.0 / PREAMBLE as f64, sum.1 / PREAMBLE as f64);
                let g2 = gain.0 * gain.0 + gain.1 * gain.1;
                let noise = self
                    .chips
                    .iter()
                    .enumerate()
                    .filter_map(|(k, chip)| {
                        let (re, im) = self.mf_at(at - (PREAMBLE - 1 - k) * SPS)?;
                        let y = (re * gain.0 + im * gain.1) / g2;
                        Some((y - chip).powi(2))
                    })
                    .sum::<f64>()
                    / PREAMBLE as f64;
                self.pending.push(Pending {
                    at,
                    gain,
                    noise: noise.max(1e-6),
                    confidence: best / DETECT,
                    header: None,
                });
                // nothing is looked for until the header is read
                self.quiet_until = at + SPS * HEADER_BITS * HEADER_REPEATS + SPS;
            }
            _ => {}
        }
    }

    fn read_pending(&mut self, heard: &mut Heard) {
        let now = self.seen;
        let mut i = 0;
        while i < self.pending.len() {
            let p = &self.pending[i];
            let header_end = p.at + SPS * HEADER_BITS * HEADER_REPEATS;
            if p.header.is_none() {
                if now <= header_end {
                    i += 1;
                    continue;
                }
                let soft = self
                    .soft(p, 0, HEADER_BITS * HEADER_REPEATS)
                    .unwrap_or_default();
                let bits: Vec<bool> = soft
                    .chunks(HEADER_REPEATS)
                    .map(|c| c.iter().sum::<f64>() > 0.0)
                    .collect();
                let bytes = bytes_of(&bits);
                if bytes.len() != 2 || crc8(bytes[0]) != bytes[1] {
                    self.pending.remove(i);
                    continue;
                }
                let control = bytes[0] & 0x80 != 0;
                let mode = usize::from((bytes[0] >> 5) & 0x03);
                if !control && mode >= CAPACITY.len() {
                    self.pending.remove(i);
                    continue;
                }
                let rv = (bytes[0] >> 3) & 0x03;
                let follows = (bytes[0] >> 1) & 0x03;
                self.pending[i].header = Some((control, mode, rv, follows));
                let end = self.pending[i].at + SPS * (frame_symbols(control, mode) - PREAMBLE);
                self.quiet_until = self.quiet_until.max(end);
                continue;
            }
            let Some((control, mode, rv, follows)) = p.header else {
                unreachable!()
            };
            let body = body_symbols(control, mode);
            if now <= p.at + SPS * (HEADER_BITS * HEADER_REPEATS + body) {
                i += 1;
                continue;
            }
            let p = self.pending.remove(i);
            let soft = self
                .soft(&p, HEADER_BITS * HEADER_REPEATS, body)
                .unwrap_or_default();
            let llrs: Vec<f64> = soft.iter().map(|y| 2.0 * y / p.noise).collect();
            let frame = BpskFrame {
                control,
                mode,
                llrs,
            };
            let (payload, _) = self.decoder.borrow_mut().decode(&frame, None);
            let symbols = frame_symbols(control, mode);
            let start = (p.at + 1).saturating_sub(PREAMBLE * SPS);
            heard.frames.push(HeardFrame {
                control,
                floor: false,
                rung: (!control).then_some(mode),
                start_s: start as f64 / RATE as f64,
                length_s: (symbols * SPS) as f64 / RATE as f64,
                rv,
                // Es/N0 a symbol, referred to 3 kHz from the 1 kHz symbol rate
                snr_3k_db: 10.0 * (1.0 / p.noise).log10() - 10.0 * 3f64.log10(),
                cfo_hz: 0.0,
                mode_confidence: 1.0,
                detect_confidence: p.confidence,
                // the count of frames to follow is a header field (ADR-0119 §2.1)
                follows: (!control).then_some(follows),
                relay: false,
                echo: None,
                data_noise: None,
                symbols: Vec::new(),
                payload,
                soft: Box::new(frame),
                grid: false,
                doppler_hz: None,
            });
        }
    }

    fn symbols_of(frame: &TxFrame) -> Vec<f64> {
        let control = frame.container == Container::Control;
        let mode = if control { 0 } else { frame.mode };
        let (bytes, repeats) = shape(control, mode);
        let mut payload = frame.payload.clone();
        payload.resize(bytes, 0);
        let head = (u8::from(control) << 7)
            | ((u8::try_from(mode).unwrap_or(0) & 3) << 5)
            | ((frame.rv & 3) << 3)
            | ((frame.follows.min(3)) << 1);
        let sign = |b: bool| if b { 1.0 } else { -1.0 };
        let mut out: Vec<f64> = preamble().to_vec();
        for bit in bits_of(&[head, crc8(head)]) {
            out.extend(std::iter::repeat_n(sign(bit), HEADER_REPEATS));
        }
        for bit in bits_of(&payload) {
            out.extend(std::iter::repeat_n(sign(bit), repeats));
        }
        for bit in bits_of(&crc32(&payload).to_be_bytes()) {
            out.extend(std::iter::repeat_n(sign(bit), CRC_REPEATS));
        }
        out
    }
}

impl Air for BpskAir {
    fn info(&self) -> AirInfo {
        AirInfo {
            audio_rate: RATE,
            bandwidth_hz: 2300,
            data_frame_s: timing().data_frame_s,
            rungs: CAPACITY.len(),
        }
    }

    fn timing(&self) -> PhyTiming {
        timing()
    }

    fn ladder(&self) -> Vec<RungInfo> {
        (0..CAPACITY.len())
            .map(|m| RungInfo {
                name: format!("BPSK x{}", REPEATS[m]),
                payload_bytes: CAPACITY[m],
                duration_s: timing().data_frame_s,
                width_hz: 2000.0,
            })
            .collect()
    }

    fn take_block(&mut self, audio: &[f32], how: Listening, now: f64) -> Option<f64> {
        self.pieces.clear();
        let power =
            audio.iter().map(|&s| f64::from(s).powi(2)).sum::<f64>() / audio.len().max(1) as f64;
        let ended = match how {
            Listening::Transmitting {
                past,
                playback_empty,
            } => {
                let after = past.min(audio.len());
                if after == 0 || !playback_empty {
                    self.pieces.push_back((false, audio.len()));
                    None
                } else {
                    let during = audio.len() - after;
                    self.pieces.push_back((false, during));
                    self.pieces.push_back((true, during));
                    Some(now - after as f64 / RATE as f64)
                }
            }
            Listening::Hearing { sense } => {
                if sense {
                    self.sense
                        .hear(power, now, audio.len() as f64 / RATE as f64);
                }
                self.pieces.push_back((true, 0));
                None
            }
        };
        self.block = audio.to_vec();
        ended
    }

    fn listen_next(&mut self) -> Heard {
        let mut heard = Heard {
            frames: Vec::new(),
            arrivals: Vec::new(),
        };
        match self.pieces.pop_front() {
            Some((false, muted)) => self.feed(&vec![0.0; muted], &mut heard),
            Some((true, from)) => {
                let rest = self.block.get(from..).unwrap_or_default().to_vec();
                self.feed(&rest, &mut heard);
            }
            None => {}
        }
        heard
    }

    fn block_power(&self) -> Option<f64> {
        (!self.block.is_empty()).then(|| {
            self.block
                .iter()
                .map(|&s| f64::from(s).powi(2))
                .sum::<f64>()
                / self.block.len() as f64
        })
    }

    fn rung_of(&self, frame: &HeardFrame) -> Option<usize> {
        frame.rung
    }

    fn decoder(&self) -> Rc<RefCell<dyn FrameDecoder>> {
        Rc::clone(&self.decoder) as Rc<RefCell<dyn FrameDecoder>>
    }

    /// Each frame at its own level from the drive level (ADR-0117): the field the engine keeps
    /// for every block, which HF's air ignores.
    fn render(&mut self, frames: &[TxFrame], _lead_s: f64) -> Result<Option<Rendered>, String> {
        let mut audio = Vec::new();
        let mut first = 0;
        let mut n = 0usize;
        for frame in frames {
            if frame.container == Container::Data && frame.mode >= CAPACITY.len() {
                return Err(format!("no rung {}", frame.mode));
            }
            self.rendered
                .borrow_mut()
                .push((frame.container == Container::Control, frame.level_qdb));
            let level = AMPLITUDE * 10f64.powf(f64::from(frame.level_qdb) / 80.0);
            for symbol in Self::symbols_of(frame) {
                for _ in 0..SPS {
                    let phase = 2.0 * PI * CARRIER_HZ * (n % RATE) as f64 / RATE as f64;
                    audio.push((level * symbol * phase.cos()) as f32);
                    n += 1;
                }
            }
            if first == 0 {
                first = audio.len();
            }
        }
        if audio.is_empty() {
            return Ok(None);
        }
        Ok(Some(Rendered {
            audio,
            first_frame: first,
        }))
    }

    fn sense(&self) -> &dyn ChannelSense {
        &self.sense
    }

    fn sense_mut(&mut self) -> &mut dyn ChannelSense {
        &mut self.sense
    }

    fn restart_front_end(&mut self) {
        self.window.clear();
    }

    fn lose_captured(&mut self, samples: usize) {
        self.seen += samples;
        self.window.clear();
        self.mf.clear();
        self.pending.clear();
        self.climbing = None;
        self.quiet_until = self.seen;
    }
}

/// Two stations on the throwaway air, joined by a channel of `gain` and white noise.
struct Pair {
    a: Station<NullPtt>,
    b: Station<NullPtt>,
    noise: f32,
    state: u64,
    played: [u64; 2],
    /// What each station's air rendered: control or not, and each frame's level.
    rendered: [RenderLog; 2],
}

impl Pair {
    fn new(noise: f32) -> Self {
        let config = |call: &str| {
            let mut config = StationConfig {
                callsign: call.to_owned(),
                wait_for_clear: false,
                ..StationConfig::default()
            };
            config.link.max_mode = CAPACITY.len() - 1;
            config
        };
        let (air_a, air_b) = (BpskAir::new(), BpskAir::new());
        let rendered = [Rc::clone(&air_a.rendered), Rc::clone(&air_b.rendered)];
        Self {
            a: Station::with_air(config("W4ODA"), NullPtt::default(), 1, Box::new(air_a)),
            b: Station::with_air(config("KK4XYZ"), NullPtt::default(), 2, Box::new(air_b)),
            noise,
            state: 0x1234_5678_9abc_def0,
            played: [0, 0],
            rendered,
        }
    }

    fn gauss(&mut self) -> f32 {
        let mut draw = || {
            self.state ^= self.state >> 12;
            self.state ^= self.state << 25;
            self.state ^= self.state >> 27;
            ((self.state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64)
                .max(1e-12)
        };
        let (u1, u2) = (draw(), draw());
        ((-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()) as f32
    }

    fn run(
        &mut self,
        seconds: f64,
        mut done: impl FnMut(&Station<NullPtt>, &Station<NullPtt>) -> bool,
    ) -> bool {
        let size = 960;
        let blocks = (seconds * RATE as f64 / size as f64) as usize;
        let mut from_a = vec![0.0f32; size];
        let mut from_b = vec![0.0f32; size];
        for _ in 0..blocks {
            let [start_a, start_b] = self.played;
            self.a.device_played(start_a);
            self.b.device_played(start_b);
            self.played[0] += size as u64;
            self.played[1] += size as u64;
            let handed_a = self.a.playback(&mut from_a).expect("playback");
            let handed_b = self.b.playback(&mut from_b).expect("playback");
            self.a.device_drains_at(start_a + handed_a as u64);
            self.b.device_drains_at(start_b + handed_b as u64);
            let mut to_a = vec![0.0f32; size];
            let mut to_b = vec![0.0f32; size];
            for i in 0..size {
                to_b[i] = from_a[i] + self.gauss() * self.noise;
                to_a[i] = from_b[i] + self.gauss() * self.noise;
            }
            self.a.capture(&to_a).expect("capture");
            self.b.capture(&to_b).expect("capture");
            if done(&self.a, &self.b) {
                return true;
            }
        }
        false
    }
}

fn bytes(n: usize, seed: u8) -> Vec<u8> {
    (0..n)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn both_idle(a: &Station<NullPtt>, b: &Station<NullPtt>) -> bool {
    a.state() == State::Idle && b.state() == State::Idle && !a.transmitting() && !b.transmitting()
}

fn session(noise: f32) -> Pair {
    let mut pair = Pair::new(noise);
    pair.a.connect("KK4XYZ").expect("idle");
    assert!(
        pair.run(120.0, |a, b| a.connected() && b.connected()),
        "never connected"
    );
    let (to_b, to_a) = (bytes(1500, 1), bytes(400, 2));
    pair.a.send(&to_b);
    pair.b.send(&to_a);
    let mut at_b = Vec::new();
    let mut at_a = Vec::new();
    let delivered = pair.run(400.0, |a, b| {
        // `take_received` needs the stations mutably: read what the queues say instead
        a.queued_bytes() == 0 && b.queued_bytes() == 0
    });
    at_b.extend(pair.b.take_received());
    at_a.extend(pair.a.take_received());
    assert!(delivered, "the data never went");
    assert_eq!(at_b, to_b, "what reached KK4XYZ");
    assert_eq!(at_a, to_a, "what reached W4ODA");
    pair.a.disconnect();
    assert!(pair.run(120.0, both_idle), "never idle");
    pair
}

#[test]
fn a_session_runs_on_a_second_air_of_one_family() {
    let pair = session(0.002);
    for station in [&pair.a, &pair.b] {
        let timing = station.engine().timing();
        assert_eq!(timing.floor_modes, 0);
        assert!(timing.floor_data_frame_s.is_none() && timing.floor_control_frame_s.is_none());
        // the panel's busy detector readings are HF's: this air has none
        assert!(station.busy_detector().is_none());
    }
}

#[test]
fn a_session_runs_on_a_second_air_through_noise() {
    // about 3 dB in 3 kHz: under the fastest rung, with frames lost and sent again
    session(0.25);
}

#[test]
fn the_level_the_engine_sets_reaches_the_air() {
    // set before the call: the call's frames are cut by no block, so they go at the drive
    // level; every block of data, and every copy of one, at the level set (ADR-0117 §2.3)
    let mut pair = Pair::new(0.0);
    pair.a.set_data_level(-24);
    pair.a.connect("KK4XYZ").expect("idle");
    assert!(pair.run(120.0, |a, b| a.connected() && b.connected()));
    pair.a.send(&bytes(800, 3));
    assert!(pair.run(200.0, |a, _| a.queued_bytes() == 0));
    assert_eq!(pair.b.take_received(), bytes(800, 3));
    let rendered = pair.rendered[0].borrow();
    let data: Vec<i16> = rendered.iter().filter(|f| !f.0).map(|f| f.1).collect();
    assert!(data.len() > 2, "{rendered:?}");
    // the call (a DATA frame of its own) at the drive level, then the blocks
    assert_eq!(data[0], 0);
    assert!(data[1..].iter().all(|&l| l == -24), "{data:?}");
    assert!(rendered.iter().filter(|f| f.0).all(|f| f.1 == 0));
    // the other station set nothing
    assert!(pair.rendered[1].borrow().iter().all(|f| f.1 == 0));
}
