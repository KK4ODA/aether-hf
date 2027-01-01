//! Aether HF's air: the OFDM and tone-floor waveforms of `aether-phy`, at 2 300 or 500 Hz.
//!
//! Everything here was the station's own before ADR-0113 and works exactly as it did: the
//! station's audio goes to baseband through [`AudioToBaseband`], the streaming receiver finds
//! frames in it, the decoder is shared with every frame handed to the link engine, and a burst
//! is modulated in baseband and brought back to audio through [`BasebandToAudio`]. The busy
//! detector, which reads the channel in the same baseband, is the air's too.

use std::{any::Any, cell::RefCell, collections::VecDeque, rc::Rc};

use aether_link::{Container, HarqBuffer, PhyTiming, TxFrame};
use aether_phy::{
    AudioToBaseband, BasebandToAudio, Complex, DecodedFrame, Modem, PendingFrame, Received,
    StreamingReceiver,
    modes::{AirInterface, air_interface},
    waveform::WaveformParams,
};

use super::{
    Air, AirInfo, Arrival, ChannelSense, FrameDecoder, Heard, HeardFrame, Listening, Rendered,
    RungInfo,
};
use crate::busy::{BusyConfig, BusyDetector, BusyReason};

/// A piece of the block the receiver has still to be fed.
#[derive(Debug, Clone, Copy)]
enum Piece {
    /// Silence this long, in baseband samples: this station's own transmission.
    Muted(usize),
    /// The block from this baseband sample on.
    Heard(usize),
}

/// HF's physical layer for one waveform.
pub struct HfAir {
    params: WaveformParams,
    receiver: StreamingReceiver,
    /// Shared with every frame handed to the engine, for decoding and combining.
    decoder: Rc<RefCell<Modem>>,
    transmitter: Modem,
    to_audio: BasebandToAudio,
    from_audio: AudioToBaseband,
    /// Where the receiver's positions start in the station's baseband count: a move to the
    /// other bandwidth or a loss of captured audio builds another receiver, and what this one
    /// found is placed by its own count.
    rx_origin: usize,
    /// Baseband samples the station has heard since it started, lost ones included.
    baseband_seen: usize,
    /// The channel's occupancy, read in this air's baseband (ADR-0078, ADR-0088).
    busy: BusyDetector,
    /// The block of baseband taken last, and the pieces of it the receiver has still to be fed.
    block: Vec<Complex>,
    pieces: VecDeque<Piece>,
    /// Whether the receivers name grid twins (ADR-0170), kept for a receiver built afresh.
    grid_search: bool,
}

impl HfAir {
    /// The air for `params`, from nothing; `busy` the busy detector's settings, whose band
    /// this air sets.
    #[must_use]
    pub fn new(params: WaveformParams, busy: BusyConfig) -> Self {
        Self {
            params,
            receiver: StreamingReceiver::new(params, 6.0, true),
            decoder: Rc::new(RefCell::new(Modem::new(params, false))),
            transmitter: Modem::new(params, false),
            to_audio: BasebandToAudio::new(params),
            from_audio: AudioToBaseband::new(params),
            rx_origin: 0,
            baseband_seen: 0,
            busy: BusyDetector::new(BusyConfig {
                fs: params.fs_baseband,
                passband_hz: params.occupied_bandwidth_hz(),
                centre_hz: params.centre_hz,
                ..busy
            }),
            block: Vec::new(),
            pieces: VecDeque::new(),
            grid_search: true,
        }
    }

    /// The numerology.
    #[must_use]
    pub const fn params(&self) -> WaveformParams {
        self.params
    }

    /// The air interface: the ladder, the layouts, the acquisition threshold.
    #[must_use]
    pub fn interface(&self) -> AirInterface {
        air_interface(self.params)
    }

    /// A frame the receiver finished with, read out on the station's clock; `origin` is where
    /// the receiver that found it counts from in the station's baseband.
    #[must_use]
    pub fn read_out(&self, decoded: DecodedFrame, origin: usize) -> HeardFrame {
        let air = self.interface();
        let fs = self.params.fs_baseband;
        let frame = &decoded.frame;
        HeardFrame {
            control: frame.is_control(),
            floor: frame.is_tone(),
            rung: frame.rung(&air),
            start_s: (origin + frame.start()) as f64 / fs,
            length_s: frame.samples(&air) as f64 / fs,
            rv: frame.rv(),
            snr_3k_db: frame.snr_3k_db(),
            cfo_hz: frame.cfo_hz(),
            mode_confidence: frame.mode_confidence(),
            detect_confidence: frame.detect_confidence(&air),
            follows: frame.follows(),
            relay: false,
            echo: frame.echo(),
            data_noise: frame.data_noise().map(|tones| {
                tones
                    .into_iter()
                    .map(|(hz, noise)| (self.params.centre_hz + hz, noise))
                    .collect()
            }),
            symbols: frame
                .ofdm()
                .map_or_else(Vec::new, |ofdm| ofdm.symbols.clone()),
            grid: frame.grid(&air),
            doppler_hz: frame.doppler_hz(),
            payload: decoded.payload,
            soft: Box::new(decoded.frame),
        }
    }

    /// A frame announced, on the station's clock.
    fn arrival(&self, pending: &PendingFrame, origin: usize) -> Arrival {
        let fs = self.params.fs_baseband;
        Arrival {
            start_s: (origin + pending.start) as f64 / fs,
            end_s: (origin + pending.end) as f64 / fs,
            length_s: pending.end.saturating_sub(pending.start) as f64 / fs,
            floor: pending.tone,
            detect_confidence: pending.detect_confidence,
        }
    }

    /// A burst's baseband to audio, the filter's tail included.
    fn upconvert(&mut self, baseband: &[Complex]) -> Vec<f32> {
        let mut rendered = self.to_audio.process(baseband);
        rendered.extend(self.to_audio.flush());
        rendered
    }
}

impl Air for HfAir {
    fn info(&self) -> AirInfo {
        AirInfo {
            audio_rate: self.params.audio_rate,
            bandwidth_hz: self.params.bandwidth.hz(),
            data_frame_s: self.interface().long.duration_s(),
            rungs: self.interface().n_rungs(),
        }
    }

    fn timing(&self) -> PhyTiming {
        phy_timing(self.params)
    }

    fn ladder(&self) -> Vec<RungInfo> {
        self.interface()
            .ladder()
            .iter()
            .map(|rung| RungInfo {
                name: rung.name(),
                payload_bytes: rung.payload_bytes(),
                duration_s: rung.duration_s(),
                width_hz: rung.span_hz(),
            })
            .collect()
    }

    /// Deaf while transmitting: the receiver is still fed — with silence, the same length.
    /// Skipping the blocks outright would splice the stream either side of the transmission
    /// together, and a frame that straddled the join would be assembled from two pieces of
    /// signal that were never adjacent. Muted is not the same as paused. The deafness ends
    /// where the transmission did, though, not where the loop noticed: the card's clock says
    /// how much of the block came in after the last sample had left, and that much is heard.
    fn take_block(&mut self, audio: &[f32], how: Listening, now: f64) -> Option<f64> {
        let baseband = self.from_audio.process(audio);
        self.pieces.clear();
        let ended = match how {
            Listening::Transmitting {
                past,
                playback_empty,
            } => {
                self.busy.skip(&baseband);
                let after = after_transmission(past, audio.len(), baseband.len());
                if after == 0 || !playback_empty {
                    self.pieces.push_back(Piece::Muted(baseband.len()));
                    None
                } else {
                    let during = baseband.len() - after;
                    self.pieces.push_back(Piece::Muted(during));
                    self.pieces.push_back(Piece::Heard(during));
                    Some(now - after as f64 * self.params.fs_baseband.recip())
                }
            }
            Listening::Hearing { sense } => {
                if sense {
                    // the whole passband first: the radio's gain, which the channel's own
                    // blocks are judged at (ADR-0078)
                    self.busy
                        .hear_passband(audio, self.params.audio_rate as f64, now);
                    self.busy.push(&baseband, now);
                } else {
                    self.busy.skip(&baseband);
                }
                self.pieces.push_back(Piece::Heard(0));
                None
            }
        };
        self.block = baseband;
        ended
    }

    fn listen_next(&mut self) -> Heard {
        let origin = self.rx_origin;
        let (frames, fed) = match self.pieces.pop_front().unwrap_or(Piece::Muted(0)) {
            Piece::Muted(samples) => (self.receiver.feed(&vec![(0.0, 0.0); samples]), samples),
            Piece::Heard(from) => {
                let heard = self.block.get(from..).unwrap_or_default();
                (self.receiver.feed(heard), heard.len())
            }
        };
        let preambles = self.receiver.take_preambles();
        self.baseband_seen += fed;
        Heard {
            frames: frames
                .into_iter()
                .map(|decoded| self.read_out(decoded, origin))
                .collect(),
            arrivals: preambles
                .iter()
                .map(|pending| self.arrival(pending, origin))
                .collect(),
        }
    }

    fn block_power(&self) -> Option<f64> {
        (!self.block.is_empty()).then(|| {
            self.block.iter().map(|&(i, q)| i * i + q * q).sum::<f64>() / self.block.len() as f64
        })
    }

    fn rung_of(&self, frame: &HeardFrame) -> Option<usize> {
        frame
            .soft
            .downcast_ref::<Received>()
            .and_then(|received| received.rung(&self.interface()))
    }

    fn decoder(&self) -> Rc<RefCell<dyn FrameDecoder>> {
        Rc::clone(&self.decoder) as Rc<RefCell<dyn FrameDecoder>>
    }

    fn render(&mut self, frames: &[TxFrame], _lead_s: f64) -> Result<Option<Rendered>, String> {
        let mut baseband: Vec<Complex> = Vec::new();
        let mut first = 0;
        for frame in frames {
            let burst = match frame.container {
                // a rung of the ladder: the tone floor's, at its peak, or an OFDM mode; an OFDM
                // frame says how many of the burst follow it (ADR-0041)
                // a frame the engine marked goes in its rung's grid twin (ADR-0170)
                Container::Data if frame.grid => match self.interface().grid_twin(frame.mode) {
                    Some(twin) => self.transmitter.data_burst_following(
                        &frame.payload,
                        twin,
                        frame.rv,
                        frame.follows,
                    ),
                    None => return Err(format!("rung {} has no grid twin", frame.mode)),
                },
                Container::Data => self.transmitter.rung_burst_following(
                    &frame.payload,
                    frame.mode,
                    frame.rv,
                    frame.follows,
                ),
                Container::Control => self.transmitter.control_burst_kind(
                    &frame.payload,
                    frame.rv,
                    frame.floor,
                    frame.r1,
                ),
            };
            match burst {
                Ok(samples) => {
                    baseband.extend(samples);
                    if first == 0 {
                        first = baseband.len();
                    }
                }
                // The engine only ever asks for payloads it sized from this same table, so
                // this cannot happen without a bug; dropping the burst keeps a bug off the
                // air rather than transmitting something malformed.
                Err(error) => return Err(error.to_string()),
            }
        }
        if baseband.is_empty() {
            return Ok(None);
        }
        // flush the chain after the burst, or its filters keep the tail of the last frame
        let audio = self.upconvert(&baseband);
        let first_frame = audio.len() * first / baseband.len();
        Ok(Some(Rendered { audio, first_frame }))
    }

    fn sense(&self) -> &dyn ChannelSense {
        &self.busy
    }

    fn sense_mut(&mut self) -> &mut dyn ChannelSense {
        &mut self.busy
    }

    fn busy_detector(&self) -> Option<&BusyDetector> {
        Some(&self.busy)
    }

    fn busy_detector_mut(&mut self) -> Option<&mut BusyDetector> {
        Some(&mut self.busy)
    }

    fn restart_front_end(&mut self) {
        self.from_audio = AudioToBaseband::new(self.params);
    }

    fn lose_captured(&mut self, samples: usize) {
        let rate = self.params.audio_rate as f64;
        self.baseband_seen += (samples as f64 * self.params.fs_baseband / rate).round() as usize;
        self.receiver = StreamingReceiver::new(self.params, 6.0, true);
        self.receiver.modem_mut().set_grid_search(self.grid_search);
        self.rx_origin = self.baseband_seen;
    }

    /// The silence is fed to the new receiver as a muted transmission is: a tone frame that
    /// began in it is found by its middle and end sync blocks (ADR-0070) and read with its
    /// first part erased, as a receiver never started again would read it with another dial's
    /// noise there (`docs/research/scanning/02-sense-and-stay.md` §6).
    fn listen_after_silence(&mut self, silence_s: f64) {
        let lead = ((silence_s.max(0.0) * self.params.fs_baseband).round() as usize)
            .min(self.baseband_seen);
        self.receiver = StreamingReceiver::new(self.params, 6.0, true);
        self.receiver.modem_mut().set_grid_search(self.grid_search);
        self.rx_origin = self.baseband_seen - lead;
        // silence finds nothing; whatever it would say is not this dial's
        let _ = self.receiver.feed(&vec![(0.0, 0.0); lead]);
        let _ = self.receiver.take_preambles();
    }

    /// Every part new, the station's baseband count carried on, the new receiver counting from
    /// it. The busy detector learns its floor again through the new band filter, at the
    /// threshold it had, and keeps the radio's levels on quiet (ADR-0078 §5). What is left of
    /// the block being heard goes to the new receiver: a move made while a block is heard in
    /// pieces.
    fn moves_bandwidth(&self) -> bool {
        true
    }

    fn set_grid_search(&mut self, on: bool) {
        if on != self.grid_search {
            self.grid_search = on;
            self.receiver.modem_mut().set_grid_search(on);
            self.decoder.borrow_mut().set_grid_search(on);
        }
    }

    fn moved_to(&mut self, bandwidth_hz: usize, busy: BusyConfig) -> Option<Box<dyn Air>> {
        let params = crate::station::params_for(bandwidth_hz)?;
        let mut moved = Self::new(
            params,
            BusyConfig {
                threshold_db: self.busy.config().threshold_db,
                ..busy
            },
        );
        moved.busy.keep_levels_from(&self.busy);
        moved.rx_origin = self.baseband_seen;
        moved.baseband_seen = self.baseband_seen;
        moved.block = std::mem::take(&mut self.block);
        moved.pieces = std::mem::take(&mut self.pieces);
        Some(Box::new(moved))
    }

    fn receive_offset_hz(&self) -> f64 {
        self.from_audio.offset_hz()
    }

    fn set_receive_offset_hz(&mut self, hz: f64) {
        self.from_audio.set_offset_hz(hz);
    }
}

impl FrameDecoder for Modem {
    fn decode(
        &mut self,
        frame: &dyn Any,
        buffer: Option<&HarqBuffer>,
    ) -> (Option<Vec<u8>>, HarqBuffer) {
        let Some(frame) = frame.downcast_ref::<Received>() else {
            return (None, Vec::new());
        };
        match self.decode_received(frame, buffer.map(Vec::as_slice)) {
            Ok((payload, llrs)) => (payload, llrs),
            // A frame the codec will not even look at is not a frame; there is nothing to
            // keep for a later combine either.
            Err(_) => (None, Vec::new()),
        }
    }
}

impl ChannelSense for BusyDetector {
    fn busy(&self, now: f64) -> bool {
        Self::busy(self, now)
    }

    fn settled(&self) -> bool {
        Self::settled(self)
    }

    fn reason(&self) -> Option<BusyReason> {
        Self::reason(self)
    }

    fn level_db(&self) -> f64 {
        self.level_db
    }

    fn mark_frame(&mut self, now: f64, detect_confidence: f64) {
        Self::mark_frame(self, now, detect_confidence);
    }

    fn explain(&mut self, from: f64, until: f64) {
        Self::explain(self, from, until);
    }

    fn retune(&mut self, now: f64) {
        Self::retune(self, now);
    }
}

/// How many of a block's `baseband` samples came in after the transmission now running had
/// wholly left the sound card, `past` audio samples ago on its clock. The card's playback clock
/// and the capture run at one rate, so what the card has played past the transmission's last
/// sample is what the capture holds past it — near enough: a card captures its own tail a
/// little later still, and that is silence either way. `captured` audio samples became
/// `baseband` baseband ones.
fn after_transmission(past: usize, captured: usize, baseband: usize) -> usize {
    if past == 0 || captured == 0 {
        return 0;
    }
    let after = past.min(captured) as f64 * baseband as f64 / captured as f64;
    (after.round() as usize).min(baseband)
}

/// Link-layer timing derived from the waveform tables — what the model's harness
/// (`phy_timing`) hands its engines.
///
/// Every number here comes from [`WaveformParams`] or a measurement, never a guess: the frame
/// durations are what the frames actually occupy, and the capacities are what the rungs of
/// the air's ladder — the tone floor's two, then its OFDM modes (ADR-0013) — actually carry.
///
/// # Panics
/// If the air's tone floor has data kinds of different lengths, which the link layer cannot
/// time: the fixed tables never have.
#[must_use]
pub fn phy_timing(params: WaveformParams) -> PhyTiming {
    let air = aether_phy::modes::air_interface(params);
    let narrow = params.bandwidth == aether_phy::waveform::Bandwidth::Narrow500;
    // the thresholds the air's benchmarks measured, so the rate controller steps whichever
    // ladder the air has (empty: the wide one), and its control frames' for the family
    let (thresholds, controls) = if narrow {
        (
            aether_link::rate::NARROW_AWGN_THRESHOLD_DB.to_vec(),
            aether_link::rate::NARROW_CONTROL_THRESHOLD_DB,
        )
    } else {
        (Vec::new(), aether_link::rate::CONTROL_THRESHOLD_DB)
    };
    let top = air.common_rungs() + air.dense_modes.len();
    let floor_s = air.tone_data()[0].duration_s();
    assert!(
        air.tone_data()
            .iter()
            .all(|k| (k.duration_s() - floor_s).abs() < 1e-12),
        "the link layer takes one floor data-frame length"
    );
    PhyTiming {
        data_frame_s: air.long.duration_s(),
        control_frame_s: air.short.duration_s(),
        // PTT, the radio's own transmit delay, and the audio buffers at both ends
        turnaround_s: 0.25,
        detect_latency_s: 0.15,
        // the station fills this in from its keying lead and the daemon's playback backlog
        tx_latency_s: 0.0,
        // acquisition reports an OFDM frame once its preamble is in, plus the sidelobe guard
        // and the search block: four symbols
        preamble_detect_s: Some(
            (aether_phy::PREAMBLE_SYMBOLS + 2) as f64 * params.symbol_period_s(),
        ),
        // a rung only the grid has carries nothing until the session asks for the grid
        data_capacity: air
            .ladder()
            .iter()
            .enumerate()
            .map(|(r, rung)| if r >= top { 0 } else { rung.payload_bytes() })
            .collect(),
        mode_threshold_db: thresholds,
        // the tone floor (ADR-0013): its frames' air times and how many rungs are its
        floor_data_frame_s: Some(floor_s),
        floor_control_frame_s: Some(air.tone_control().duration_s()),
        floor_modes: air.floor_modes(),
        control_threshold_db: Some(controls),
        // a tone frame is announced once its first sync block is in and has beaten its
        // neighbours, plus this receiver's own lateness (blanker, filter and a block)
        floor_preamble_detect_s: Some(aether_phy::tone::announce_delay_s(0.1)),
        call_lead_s: 0.0,
        // rungs a path's echo breaks, against what the tone floor's frames read of it (ADR-0087)
        echo_limit: if narrow {
            aether_link::rate::NARROW_ECHO_LIMIT.to_vec()
        } else {
            aether_link::rate::ECHO_LIMIT.to_vec()
        },
        // the dense rungs go only between two stations that offer them (ADR-0165)
        common_modes: (air.common_rungs() < air.n_rungs()).then(|| air.common_rungs()),
        // each rung's grid twin's payload, 0 where it has none (ADR-0170)
        grid_capacity: if air.grid_twins().is_empty() {
            Vec::new()
        } else {
            (0..air.n_rungs())
                .map(|r| {
                    air.grid_twin(r)
                        .map_or(0, |twin| twin.payload_bytes(&air.grid_layout()))
                })
                .collect()
        },
        // the reply frame R1 on the air that has it, the 2 300 Hz one (ADR-0170)
        reply_control_s: air.tone_reply().map(aether_phy::ToneKind::duration_s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tone frame at the floor's first rung, rendered to the radio's audio with a second of
    /// silence before it and after.
    fn a_try(params: WaveformParams) -> (Vec<f32>, usize) {
        let mut sender = HfAir::new(params, BusyConfig::default());
        let rung = sender.interface().ladder()[0].payload_bytes();
        let frame = TxFrame {
            container: Container::Data,
            payload: (0..rung).map(|i| (i * 37 % 251) as u8).collect(),
            mode: 0,
            rv: 0,
            floor: true,
            follows: 0,
            level_qdb: 0,
            relay: false,
            grid: false,
            r1: false,
        };
        let audio = sender
            .render(std::slice::from_ref(&frame), 0.0)
            .expect("modulates")
            .expect("a frame")
            .audio;
        let second = params.audio_rate;
        let mut heard = vec![0.0f32; second];
        heard.extend(&audio);
        heard.extend(vec![0.0f32; 2 * second]);
        (heard, second)
    }

    /// What a receiver started `into` seconds into the frame finds of it, given `silence_s` of
    /// silence behind it: the frames it decoded, on the station's clock.
    fn started_into(params: WaveformParams, into: f64, silence_s: f64) -> Vec<f64> {
        let (heard, start) = a_try(params);
        let mut air = HfAir::new(params, BusyConfig::default());
        let block = params.audio_rate / 50;
        let restart = start + (into * params.audio_rate as f64) as usize;
        let mut decoded = Vec::new();
        let mut restarted = false;
        for (k, chunk) in heard.chunks(block).enumerate() {
            if !restarted && k * block >= restart {
                air.restart_front_end();
                air.listen_after_silence(silence_s);
                restarted = true;
            }
            // the old dial's audio: another signal's, which nothing may be read from
            let other: Vec<f32> = if restarted {
                chunk.to_vec()
            } else {
                chunk.iter().map(|_| 0.0).collect()
            };
            air.take_block(&other, Listening::Hearing { sense: false }, 0.0);
            let found = air.listen_next();
            decoded.extend(found.frames.iter().filter(|f| f.ok()).map(|f| f.start_s));
        }
        decoded
    }

    /// A try begun on a dial before a scanning station got there is read from its later sync
    /// blocks once the receiver has silence behind it, and only noticed without (ADR-0129 §12).
    /// Where the frame is placed is where it began, on the station's clock.
    #[test]
    fn a_receiver_given_silence_behind_it_reads_a_try_begun_before_it() {
        for params in [
            crate::station::params_for(2300),
            crate::station::params_for(500),
        ] {
            let params = params.expect("an air");
            let begins = 1.0;
            for into in [0.6, 1.5] {
                assert!(
                    started_into(params, into, 0.0).is_empty(),
                    "{} Hz: a receiver with nothing behind it read a frame begun {into} s before it",
                    params.bandwidth.hz()
                );
                let lead = HfAir::new(params, BusyConfig::default())
                    .timing()
                    .floor_data_frame_s
                    .expect("a floor");
                let read = started_into(params, into, lead);
                assert_eq!(read.len(), 1, "{} Hz, {into} s in", params.bandwidth.hz());
                let fs = params.fs_baseband;
                assert!(
                    (read[0] - begins).abs() < 0.1 + 200.0 / fs,
                    "{} Hz: placed at {} s, not where it began",
                    params.bandwidth.hz(),
                    read[0]
                );
            }
        }
    }
}
