//! The physical layer as the station sees it: one air per station (ADR-0113).
//!
//! The station hands an air the sound card's audio and gets audio back; baseband, acquisition,
//! decoding and modulation stay inside it. What the station needs of an air is [`Air`]: what the
//! air is, a block of captured audio heard in the pieces the station names, a burst rendered,
//! and the channel's occupancy ([`ChannelSense`]). Aether HF's air is [`hf::HfAir`]; Aether FM's
//! will sit beside it (ADR-0112).

pub mod fm;
pub mod hf;

use std::{any::Any, cell::RefCell, rc::Rc};

use aether_link::{HarqBuffer, PhyTiming, TxFrame};

use crate::busy::{BusyConfig, BusyDetector, BusyReason};

pub use hf::{HfAir, phy_timing};

/// An in-phase and quadrature pair: a received symbol, for the constellation display.
pub type Iq = (f64, f64);

/// What an air is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirInfo {
    /// The sound card's rate this air runs at, samples a second.
    pub audio_rate: usize,
    /// The bandwidth it transmits in, hertz: what a call states and the rules judge.
    pub bandwidth_hz: usize,
    /// Its ordinary data frame's length, seconds: how long the receive lamp stays lit for a
    /// frame announced.
    pub data_frame_s: f64,
    /// The rungs of its ladder.
    pub rungs: usize,
}

/// One rung of an air's ladder, for the displays and the Test.
#[derive(Debug, Clone, PartialEq)]
pub struct RungInfo {
    /// Its name ("tone-36", "QPSK 1/2"), for the panel.
    pub name: String,
    /// The bytes one of its frames carries.
    pub payload_bytes: usize,
    /// One frame's length, seconds.
    pub duration_s: f64,
    /// The width one of its frames takes on the air, hertz: the tones' span or the OFDM
    /// carriers' (a beacon's 400 Hz on the tone floor, whatever bandwidth the station runs).
    pub width_hz: f64,
}

/// What the station knows of a block of captured audio that the air does not.
#[derive(Debug, Clone, Copy)]
pub enum Listening {
    /// This station is transmitting: what came in is its own sidetone, muted, except what the
    /// card captured after the transmission's last sample had played — `past` audio samples on
    /// the card's clock — once nothing more is queued behind it.
    Transmitting {
        /// Audio samples the card has played past the transmission's last sample.
        past: usize,
        /// Whether nothing more waits in the playback queue.
        playback_empty: bool,
    },
    /// Listening: the receiver hears everything; channel sense only when `sense`, which is
    /// false in the deafness a lead after the key is released.
    Hearing {
        /// Whether channel sense hears this block.
        sense: bool,
    },
}

/// A frame the receiver finished with, decoded or not, read out for the station. Every time is
/// on the station's clock, in seconds.
#[allow(clippy::struct_excessive_bools)]
pub struct HeardFrame {
    /// A control frame (an acknowledgement, a header, a disconnect), not a DATA frame.
    pub control: bool,
    /// Sent in the air's second, robust family (HF's tone floor).
    pub floor: bool,
    /// The rung of the air's ladder a DATA frame names; `None` for a control frame, and for
    /// chips naming no rung — noise, or a station on another version.
    pub rung: Option<usize>,
    /// Where the frame starts.
    pub start_s: f64,
    /// Its length.
    pub length_s: f64,
    /// Its redundancy version.
    pub rv: u8,
    /// Its SNR, referred to 3 kHz.
    pub snr_3k_db: f64,
    /// Its carrier offset as the receiver measured it, hertz.
    pub cfo_hz: f64,
    /// How surely the receiver read its mode and redundancy version.
    pub mode_confidence: f64,
    /// How strongly it was acquired, against the air's threshold.
    pub detect_confidence: f64,
    /// How many frames of its burst follow it, if it says (ADR-0068).
    pub follows: Option<u8>,
    /// A digipeater's relay, as its frame word says (FM, ADR-0152 §2.6); `false` on HF.
    pub relay: bool,
    /// The echo it read, if its family reads one (ADR-0087).
    pub echo: Option<f64>,
    /// A fast tone frame's data tones: each one's audio frequency as it arrived with the
    /// receiver centred on the dial, hertz, and the noise per bin read on it; `None` for every
    /// other frame (ADR-0147 §8). The station adds where its receiver was centred.
    pub data_noise: Option<Vec<(f64, f64)>>,
    /// Its equalised symbols, for the constellation; none for a frame detected by energy.
    pub symbols: Vec<Iq>,
    /// What it decoded to.
    pub payload: Option<Vec<u8>>,
    /// The air's own frame, which decodes through the air that heard it ([`Air::decoder`]).
    pub soft: Box<dyn Any>,
    /// An OFDM data frame in a grid twin's layout (ADR-0170).
    pub grid: bool,
    /// The Doppler the receiver picked for an ordinary OFDM data frame (ADR-0170), which the
    /// engine's wish for the grid reads.
    pub doppler_hz: Option<f64>,
}

impl HeardFrame {
    /// Whether it decoded.
    #[must_use]
    pub const fn ok(&self) -> bool {
        self.payload.is_some()
    }
}

/// A frame announced on its preamble, still arriving.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arrival {
    /// Where it starts.
    pub start_s: f64,
    /// Where it ends.
    pub end_s: f64,
    /// Its length, as the preamble named it.
    pub length_s: f64,
    /// Sent in the air's robust family, trusted without the acquisition gate.
    pub floor: bool,
    /// How strongly it was acquired.
    pub detect_confidence: f64,
}

/// An AX.25 frame the air's packet receiver decoded (ADR-0125), beside the air's own frames.
#[derive(Debug, Clone, PartialEq)]
pub struct HeardPacket {
    /// The frame, address field to information, without its FCS.
    pub frame: Vec<u8>,
    /// Where its last bit was read, on the station's clock, seconds.
    pub end_s: f64,
}

/// What the receiver found in a piece of a block.
pub struct Heard {
    /// Frames it finished with, in the order found.
    pub frames: Vec<HeardFrame>,
    /// Frames announced, still arriving.
    pub arrivals: Vec<Arrival>,
}

/// A burst rendered to audio.
pub struct Rendered {
    /// The audio, at unit level, the filters' tails included.
    pub audio: Vec<f32>,
    /// How much of it is the first frame.
    pub first_frame: usize,
}

/// What decodes the frames an air hears, for the link engine, which owns the HARQ buffers.
pub trait FrameDecoder {
    /// Decode `frame` — one of this air's [`HeardFrame::soft`] — combined with `buffer`.
    fn decode(
        &mut self,
        frame: &dyn Any,
        buffer: Option<&HarqBuffer>,
    ) -> (Option<Vec<u8>>, HarqBuffer);
}

/// Whether someone else is on the frequency: what the station decides by before it starts an
/// exchange, and what it tells the sense in return. HF reads it with its busy detector; an air
/// that has a squelch (FM) reads it from the squelch and keeps none of the detector's numbers.
/// The busy detector's own readings (its floor, threshold, shape, the radio's gain, a recording's
/// state and readings) are HF's: [`Air::busy_detector`].
pub trait ChannelSense {
    /// Whether the channel is occupied now.
    fn busy(&self, now: f64) -> bool;
    /// Whether it has heard enough to say.
    fn settled(&self) -> bool;
    /// What last marked it busy.
    fn reason(&self) -> Option<BusyReason>;
    /// The level heard, dB.
    fn level_db(&self) -> f64;
    /// The floor it judges the level against, dB, when it keeps one. HF's busy detector reports
    /// its own through [`Air::busy_detector`]; an air without that detector (FM's squelch) says
    /// it here, so the panel's channel chart has a floor to draw against.
    fn floor_db(&self) -> Option<f64> {
        None
    }
    /// A frame acquired at `detect_confidence` marks the channel busy.
    fn mark_frame(&mut self, now: f64, detect_confidence: f64);
    /// A frame's span, `from` to `until`: a frame's, not the noise's. A sense that learns no
    /// floor has nothing to take it out of.
    fn explain(&mut self, _from: f64, _until: f64) {}
    /// The dial moved: what was learned is another frequency's.
    fn retune(&mut self, _now: f64) {}
}

/// The highest dial the HF air works, hertz: the top of the 6 m band (ITU Region 2), the last
/// band Aether HF's SSB audio goes on. An FM channel's dial (145.530 MHz) sent to an HF radio's
/// station had reached the radio, which refused it (KK4ODA, 2027-01-01).
pub const HF_TOP_HZ: u64 = 54_000_000;

/// The lowest dial the FM air works, hertz: the 10 m band, whose FM segment is the lowest a
/// data signal on FM goes.
pub const FM_BOTTOM_HZ: u64 = 28_000_000;

/// Why a dial is outside the air `air` (`hf`, `fm`), in words for the operator, or `None` when it
/// is a dial of that air. Only the air is judged here: the bands and segments are the rules
/// check's.
#[must_use]
pub fn dial_outside(air: &str, hz: u64) -> Option<String> {
    let mhz = hz as f64 / 1e6;
    match air {
        "fm" if hz < FM_BOTTOM_HZ => Some(format!(
            "{mhz:.4} MHz is an HF dial, and this station runs Aether FM (28 MHz and up): \
             an HF channel goes through the Aether HF radio"
        )),
        "fm" => None,
        _ if hz > HF_TOP_HZ => Some(format!(
            "{mhz:.4} MHz is not an HF dial, and this station runs Aether HF (up to 54 MHz): \
             an FM channel goes through the Aether FM radio"
        )),
        _ => None,
    }
}

/// One air: the physical layer and channel sense, as the station sees them (ADR-0113 §2.2).
pub trait Air {
    /// Its name as `[radio] air` writes it (`hf`, `fm`): the panel's Setup and the window's title
    /// follow it.
    fn name(&self) -> &'static str {
        "hf"
    }
    /// What it is.
    fn info(&self) -> AirInfo;
    /// The link engine's numbers.
    fn timing(&self) -> PhyTiming;
    /// Its ladder.
    fn ladder(&self) -> Vec<RungInfo>;

    /// Take a block of captured audio: channel sense fed or spared, and the block cut into
    /// what the receiver hears muted and what it hears as it came. Returns, when the block
    /// holds the end of this station's transmission, the time it ended: the station ends the
    /// transmission between the two pieces ([`Self::listen_next`]).
    fn take_block(&mut self, audio: &[f32], how: Listening, now: f64) -> Option<f64>;
    /// Feed the receiver the next piece of the block taken last, and take what it found.
    fn listen_next(&mut self) -> Heard;
    /// The mean power of the block taken last, as the receiver sees it; `None` for none.
    fn block_power(&self) -> Option<f64>;
    /// The rung `frame` names on this air's ladder: one heard on another air (a move between
    /// them) read again.
    fn rung_of(&self, frame: &HeardFrame) -> Option<usize>;
    /// The decoder every frame handed to the engine decodes through.
    fn decoder(&self) -> Rc<RefCell<dyn FrameDecoder>>;

    /// Render a burst; `Ok(None)` when there is nothing to send, `Err` with what would not
    /// modulate.
    ///
    /// `lead_s` is the engine's lead before the frames (`Action::Transmit::lead_s`): FM's level
    /// ladder ahead of a call's try or an acceptance; 0 on HF.
    ///
    /// # Errors
    /// A frame the air cannot modulate.
    fn render(&mut self, frames: &[TxFrame], lead_s: f64) -> Result<Option<Rendered>, String>;

    /// Render a digipeater's relay (ADR-0152): each frame at its offset after the lead, the
    /// places of frames the digipeater missed silent, the whole as long as the transmission it
    /// repeats. Only FM relays.
    ///
    /// # Errors
    /// On an air that relays nothing, or a frame the air cannot modulate.
    fn render_relay(
        &mut self,
        _relay: &aether_link::digipeater::Relay,
    ) -> Result<Option<Rendered>, String> {
        Err("this air relays nothing".to_owned())
    }

    /// The link protocol this air speaks, where it is not HF's.
    fn link_protocol(&self) -> Option<u8> {
        None
    }
    /// The capability byte the station states: what it offers, with this air's bandwidth and, on
    /// the 2 300 Hz air, the dense rungs and the longer transmissions (ADR-0165).
    fn capabilities(&self, offered: u8) -> u8 {
        let bandwidth = self.info().bandwidth_hz;
        // every HF session is fast from protocol 14 (ADR-0170), the 500 Hz air's too
        let fast = if bandwidth == 2300 || bandwidth == 500 {
            aether_link::frames::CAP_FAST
        } else {
            0
        };
        aether_link::frames::with_bandwidth(offered, bandwidth) | fast
    }
    /// The level the engine's data frames go at, in quarter decibels, on an air that sets its
    /// own (FM's level loop, ADR-0117); `None` where the level is the station's drive.
    fn data_level_qdb(&self) -> Option<i16> {
        None
    }
    /// The air's own level against the drive, where it sets one (FM's level loop, ADR-0117):
    /// the panel's *Running at* reading and its hint. `None` where the level is the drive.
    fn drive(&self) -> Option<DriveReading> {
        None
    }
    /// The drive (the slider, the air's ceiling) moved by `change_db`: an air that sets its own
    /// level under it keeps the level it sends at, inside the new ceiling.
    fn drive_moved(&mut self, _change_db: f64) {}
    /// What this station's next beacon says of levels (ADR-0149): the middle step of the ladder
    /// that goes ahead of it and the stations it heard best where; `None` on an air with no
    /// level calibration.
    fn beacon_levels(&self) -> Option<aether_link::BeaconLevels> {
        None
    }
    /// A beacon heard from `callsign`, its frame beginning at `start_s` on the station's clock,
    /// with what it said of levels (ADR-0149).
    fn heard_beacon(
        &mut self,
        _callsign: &str,
        _start_s: f64,
        _levels: Option<&aether_link::BeaconLevels>,
    ) {
    }

    /// What the air's level calibration did since the last call (ADR-0117): ladders sent and
    /// judged, reports and deltas told and heard, the levels frames went at. One line each, for
    /// the recording's `level` events, so a session on real radios can be judged against the
    /// model afterwards (Phase E). Empty on an air with no level calibration.
    fn take_level_notes(&mut self) -> Vec<String> {
        Vec::new()
    }

    /// AX.25 frames heard since the last call, for an air that listens for legacy packet too
    /// (ADR-0125).
    fn take_packets(&mut self) -> Vec<HeardPacket> {
        Vec::new()
    }

    /// The audio of AX.25 `frames` sent as legacy packet, for an air that sends it (ADR-0125
    /// stage P-b); `None` where packet is not this air's. `flags_s` is the time of flags a
    /// program asked for ahead of the first frame (KISS `TXDELAY`); the air sends at least its
    /// own.
    fn packet_audio(&self, _frames: &[Vec<u8>], _flags_s: f64) -> Option<Vec<f32>> {
        None
    }

    /// Send packet as `format` from the next transmission on (`[kiss] packet_format`); an air
    /// that sends no packet ignores it.
    fn set_packet_format(&mut self, _format: crate::config::PacketFormat) {}

    /// How this air sends packet now; `None` for an air that sends none.
    fn packet_format(&self) -> Option<crate::config::PacketFormat> {
        None
    }

    /// Whether someone else is on the frequency.
    fn sense(&self) -> &dyn ChannelSense;
    /// The same, to tell it what the station knows.
    fn sense_mut(&mut self) -> &mut dyn ChannelSense;
    /// HF's busy detector, whose floor, threshold and readings the panel, the log and a
    /// recording show; `None` on an air that senses the channel another way.
    fn busy_detector(&self) -> Option<&BusyDetector> {
        None
    }
    /// The same, to set its threshold and start its peak reading again.
    fn busy_detector_mut(&mut self) -> Option<&mut BusyDetector> {
        None
    }

    /// Build the receive front end again from nothing, after captured audio was lost.
    fn restart_front_end(&mut self);
    /// Move on past `samples` of lost captured audio and start the receiver again after it.
    fn lose_captured(&mut self, samples: usize);
    /// Start the receiver again as if the station had heard silence for `silence_s` up to now:
    /// nothing the old receiver held is kept, and a frame that began in that time can still be
    /// found by what of it is heard from now on (a scan's move, ADR-0129 §12). An air that
    /// cannot read a frame from part of it starts the receiver again with nothing behind it.
    fn listen_after_silence(&mut self, silence_s: f64) {
        let _ = silence_s;
        self.lose_captured(0);
    }

    /// Whether every transmission of this air names its sender, so that no identifier of its own
    /// goes out (ADR-0123: FM's header and control frame carry the callsign). HF identifies at
    /// a session's end (ADR-0075).
    fn identifies_every_transmission(&self) -> bool {
        false
    }

    /// Whether the air runs more than one bandwidth and the station may move it between them
    /// (ADR-0026): HF's. FM runs one channel width.
    fn moves_bandwidth(&self) -> bool {
        false
    }
    /// The same air in another bandwidth (ADR-0026), carrying over what carries; `None` where
    /// the air runs one bandwidth.
    fn moved_to(&mut self, _bandwidth_hz: usize, _busy: BusyConfig) -> Option<Box<dyn Air>> {
        None
    }
    /// Where the receive mixer is centred, hertz from the dial (ADR-0079); 0 on an air that
    /// does not follow an offset.
    fn receive_offset_hz(&self) -> f64 {
        0.0
    }
    /// Centre the receive mixer `hz` from the dial, on an air that can.
    fn set_receive_offset_hz(&mut self, _hz: f64) {}
    /// Whether the receiver names grid twins (ADR-0170): only while the session asked for the
    /// grid, so a frame of the long layout is never named a twin; nothing on an air without it.
    fn set_grid_search(&mut self, _on: bool) {}
}

/// The level an air sends at under the drive, in dB of the drive (0 is the slider).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DriveReading {
    /// The level data frames go at now, before the ±1.5 dB probe.
    pub running_db: f64,
    /// Whether a ladder's report has set it.
    pub calibrated: bool,
    /// The level the other station asks for, when it is above what the drive allows.
    pub asks_db: Option<f64>,
}

#[cfg(test)]
mod dial_tests {
    use super::dial_outside;

    #[test]
    fn each_air_refuses_the_other_airs_dials() {
        assert_eq!(dial_outside("hf", 7_101_000), None);
        assert_eq!(dial_outside("hf", 50_690_000), None);
        let said = dial_outside("hf", 145_530_000).expect("a 2 m dial on HF");
        assert!(said.starts_with("145.5300 MHz is not an HF dial"), "{said}");
        assert_eq!(dial_outside("fm", 145_530_000), None);
        assert_eq!(dial_outside("fm", 29_600_000), None);
        let said = dial_outside("fm", 7_101_000).expect("a 40 m dial on FM");
        assert!(said.starts_with("7.1010 MHz is an HF dial"), "{said}");
    }
}
