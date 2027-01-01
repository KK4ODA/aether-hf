//! Frame layouts, the mode tables and the ladder — everything derives from
//! [`WaveformParams`].
//!
//! An OFDM *frame* is a preamble (two Schmidl–Cox symbols whose PN sequence encodes the frame
//! type) followed by `data_symbols` OFDM symbols, every `pilot_symbol_period`-th of which is
//! a full pilot symbol. A *mode* is a (modulation, code rate) pair; with a layout it fixes
//! the coded bits, information bits and payload bytes of a frame.
//!
//! Base-graph choice follows the public 5G rule (TS 38.212 §7.2.2), one code block per frame.
//!
//! Two air interfaces share this module (P7-0): the **wide** 2 300 Hz waveform with its
//! fourteen modes, and the **narrow** 500 Hz waveform — twelve carriers, the same symbol
//! timing and the same frame layouts, so the link layer's clocks do not change — with its own
//! table. A 500 Hz signal puts its power into a fifth of the band, ≈ 6.8 dB more per carrier
//! at the same 3 kHz-referenced SNR, so its control mode can be QPSK ½ where the wide table
//! starts at BPSK ⅕ and still reach the same floor; it has to be, because with eight data
//! carriers a control frame's seven bytes fit a SHORT frame at nothing slower.
//!
//! Below both tables is the **tone floor** (ADR-0013, [`crate::tone`]): a steady-envelope
//! sixteen-tone FSK family, sent at the OFDM frames' peak amplitude and detected by energy.
//! What the link layer calls "mode N" is a rung of the air's **ladder**: the tone floor's data
//! kinds — on the 2 300 Hz air with its fast kinds (ADR-0014) — then the air's OFDM modes,
//! most robust first ([`Rung`], [`AirInterface::ladder`]). An OFDM frame's chips carry its
//! OFDM mode index, which is not its rung: the wide ladder puts OFDM mode 0 at rung 6, the
//! narrow one skips the OFDM modes the floor replaced.
//! [`AirInterface`] bundles a waveform with its layouts, modes and ladder; [`air_interface`]
//! finds the one for a [`WaveformParams`].

use aether_fec::{
    CRC24A,
    ldpc::{select_base_graph, select_lifting_size},
};

use crate::{
    tone::{self, ToneKind},
    waveform::{Bandwidth, Modulation, NARROW_500, WIDE_2300, WaveformParams},
};

/// Symbols of preamble ahead of a frame.
pub const PREAMBLE_SYMBOLS: usize = 2;

/// How many OFDM symbols a frame carries, and which of them are full pilot symbols.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameLayout {
    /// `"long"`, `"short"` or `"dense"`.
    pub name: &'static str,
    /// Symbols after the preamble.
    pub data_symbols: usize,
    /// The numerology the layout is measured against.
    pub waveform: WaveformParams,
    /// Identical preamble symbols ahead of the data symbols: two on every layout since the
    /// OFDM floor family (ADR-0009, eight) gave way to the tone floor (ADR-0013).
    pub preamble_symbols: usize,
    /// Symbols either side over which the receiver averages its comb-pilot channel
    /// estimate: ±1.
    pub pilot_smoothing: usize,
    /// The dense layout (ADR-0164): one full pilot symbol, the first, and on the others a
    /// pilot every [`comb`](Self::comb)-th carrier, moved by half of that from one symbol to
    /// the next, both band edges always pilots. Over two symbols the pilots sit where the
    /// ordinary comb's do.
    pub dense: bool,
    /// A dense-family layout's comb: a pilot every `every`-th carrier (ADR-0164's 8, the
    /// 2 300 Hz grid's 12).
    pub every: usize,
    /// How far the comb moves from one symbol to the next.
    pub step: usize,
    /// A second full pilot symbol of a dense-family layout, carrying the mode's chips too.
    pub plain: Option<usize>,
}

/// Data frames: 34 symbols, about 1.05 s.
pub const LONG: FrameLayout = FrameLayout {
    name: "long",
    data_symbols: 32,
    waveform: WIDE_2300,
    preamble_symbols: PREAMBLE_SYMBOLS,
    pilot_smoothing: 1,
    dense: false,
    every: 0,
    step: 0,
    plain: None,
};
/// Control frames (ACK, connect, ping): 14 symbols, about 0.43 s.
pub const SHORT: FrameLayout = FrameLayout {
    name: "short",
    data_symbols: 12,
    waveform: WIDE_2300,
    preamble_symbols: PREAMBLE_SYMBOLS,
    pilot_smoothing: 1,
    dense: false,
    every: 0,
    step: 0,
    plain: None,
};

/// The fast rungs' data frames (ADR-0164): as long as [`LONG`], with 1 503 QAM symbols.
pub const DENSE: FrameLayout = FrameLayout {
    name: "dense",
    data_symbols: 32,
    waveform: WIDE_2300,
    preamble_symbols: PREAMBLE_SYMBOLS,
    pilot_smoothing: 1,
    dense: true,
    every: 8,
    step: 4,
    plain: None,
};

/// The 2 300 Hz grid (ADR-0170): a pilot every 12th carrier moved by 4 a symbol, both edges, and
/// full pilot symbols 0 and 16 for the twins' chips; 1 520 QAM symbols where LONG has 1 176.
/// Only for the grid twins of rungs 7 to 16, in a session whose other station asked for it.
pub const GRID12: FrameLayout = FrameLayout {
    name: "grid12",
    data_symbols: 32,
    waveform: WIDE_2300,
    preamble_symbols: PREAMBLE_SYMBOLS,
    pilot_smoothing: 1,
    dense: true,
    every: 12,
    step: 4,
    plain: Some(16),
};

/// The 500 Hz grid (ADR-0170): ADR-0164's pattern on the twelve carriers, a pilot every 8th
/// carrier moved by 4 a symbol plus both edges (three a symbol where LONG has four), full pilot
/// symbols 0 and 16 for the twins' chips; 270 QAM symbols where LONG has 224.
pub const NARROW_GRID: FrameLayout = FrameLayout {
    name: "narrow-grid",
    data_symbols: 32,
    waveform: NARROW_500,
    preamble_symbols: PREAMBLE_SYMBOLS,
    pilot_smoothing: 1,
    dense: true,
    every: 8,
    step: 4,
    plain: Some(16),
};

/// The 500 Hz OFDM modes that have a grid twin: rungs 5 to 14.
pub const NARROW_GRID_MODES: core::ops::RangeInclusive<usize> = 3..=12;

const fn narrow_twin(j: usize) -> Mode {
    let m = NARROW_MODES[3 + j];
    Mode { index: 13 + j, ..m }
}

/// The 500 Hz grid twins: modes 3 to 12 on [`NARROW_GRID`], named by chip sequences of their
/// own, then the two rungs above rung 14 that only the grid has, 256-QAM ¾ and ⅞ (rungs 15 and
/// 16 of a session that asked for the grid).
pub const NARROW_TWINS: [Mode; 12] = [
    narrow_twin(0),
    narrow_twin(1),
    narrow_twin(2),
    narrow_twin(3),
    narrow_twin(4),
    narrow_twin(5),
    narrow_twin(6),
    narrow_twin(7),
    narrow_twin(8),
    narrow_twin(9),
    mode(23, Modulation::Qam256, 3, 4),
    mode(24, Modulation::Qam256, 7, 8),
];

/// How many of [`NARROW_TWINS`] are rungs of their own above the ladder, not twins of one.
pub const NARROW_TOP: usize = 2;

/// The ordinary OFDM modes that have a grid twin: rungs 7 to 16 of the 2 300 Hz air.
pub const GRID_MODES: core::ops::RangeInclusive<usize> = 1..=10;

const fn twin(j: usize) -> Mode {
    let m = MODES[1 + j];
    Mode { index: 20 + j, ..m }
}

/// The 2 300 Hz grid twins (ADR-0170): mode, rate and modulation of ordinary modes 1 to 10 on
/// [`GRID12`], named by chip sequences of their own after the dense ones.
pub const GRID_TWINS: [Mode; 10] = [
    twin(0),
    twin(1),
    twin(2),
    twin(3),
    twin(4),
    twin(5),
    twin(6),
    twin(7),
    twin(8),
    twin(9),
];

/// The largest LDPC information block, CRC included (TS 38.212 §5.2.2, base graph 1).
pub const MAX_BLOCK_BITS: usize = 8448;

impl FrameLayout {
    /// Carriers between two pilots of one symbol.
    #[must_use]
    pub const fn comb(&self) -> usize {
        if self.dense {
            self.every
        } else {
            self.waveform.pilot_carrier_spacing
        }
    }

    /// The pilot carriers of data symbol `symbol` when it is not a full pilot symbol.
    #[must_use]
    pub fn pilot_carriers(&self, symbol: usize) -> Vec<usize> {
        let n = self.waveform.n_carriers();
        if self.dense && self.plain == Some(symbol) {
            return (0..n).collect();
        }
        let first = if self.dense {
            (self.step * symbol) % self.every
        } else {
            0
        };
        (0..n)
            .filter(|&k| k == 0 || k == n - 1 || (k >= first && (k - first) % self.comb() == 0))
            .collect()
    }

    /// The carriers of data symbol `symbol` that carry coded bits.
    #[must_use]
    pub fn data_carriers(&self, symbol: usize) -> Vec<usize> {
        let held = self.pilot_carriers(symbol);
        (0..self.waveform.n_carriers())
            .filter(|k| held.binary_search(k).is_err())
            .collect()
    }

    /// Indices, within the data symbols, that are full pilot symbols.
    #[must_use]
    pub fn pilot_symbol_indices(&self) -> Vec<usize> {
        if self.dense {
            return core::iter::once(0).chain(self.plain).collect();
        }
        let period = self.waveform.pilot_symbol_period;
        if period == 0 {
            return Vec::new();
        }
        (0..self.data_symbols).step_by(period).collect()
    }

    /// How many full pilot symbols the frame has.
    #[must_use]
    pub fn n_pilot_symbols(&self) -> usize {
        self.pilot_symbol_indices().len()
    }

    /// Data symbols that carry payload rather than pilots.
    #[must_use]
    pub fn n_payload_symbols(&self) -> usize {
        self.data_symbols - self.n_pilot_symbols()
    }

    /// Data-carrier slots available for coded bits in one frame.
    #[must_use]
    pub fn qam_symbols(&self) -> usize {
        if self.dense {
            return (1..self.data_symbols)
                .filter(|&i| self.plain != Some(i))
                .map(|i| self.data_carriers(i).len())
                .sum();
        }
        self.n_payload_symbols() * self.waveform.n_data_carriers()
    }

    /// Symbols after which a dense-family comb is back on the same carriers.
    #[must_use]
    pub const fn period(&self) -> usize {
        if self.dense {
            self.every / self.step
        } else {
            1
        }
    }

    /// Preamble plus data symbols.
    #[must_use]
    pub fn total_symbols(&self) -> usize {
        self.preamble_symbols + self.data_symbols
    }

    /// Frame duration in seconds.
    #[must_use]
    pub fn duration_s(&self) -> f64 {
        self.total_symbols() as f64 * self.waveform.symbol_period_s()
    }

    /// Frame length in baseband samples.
    #[must_use]
    pub fn samples(&self) -> usize {
        self.total_symbols() * self.waveform.symbol_samples()
    }
}

/// One (modulation, code rate) pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    /// Position in [`MODES`] (the dense layout's modes follow them), and the value signalled
    /// in the pilot chips.
    pub index: usize,
    /// Constellation.
    pub modulation: Modulation,
    /// Code rate numerator.
    pub rate_num: usize,
    /// Code rate denominator.
    pub rate_den: usize,
}

impl Mode {
    /// Name as it appears in the mode table, e.g. `QAM16-3/4`.
    #[must_use]
    pub fn name(&self) -> String {
        format!(
            "{}-{}/{}",
            self.modulation.name(),
            self.rate_num,
            self.rate_den
        )
    }

    /// Code rate as a float.
    #[must_use]
    pub fn code_rate(&self) -> f64 {
        self.rate_num as f64 / self.rate_den as f64
    }

    /// Coded bits carried by one frame.
    #[must_use]
    pub fn coded_bits(&self, layout: &FrameLayout) -> usize {
        layout.qam_symbols() * self.modulation.bits_per_symbol()
    }

    /// LDPC blocks a frame carries: one, but for the fastest dense modes (ADR-0164).
    #[must_use]
    pub fn blocks(&self, layout: &FrameLayout) -> usize {
        (self.coded_bits(layout) * self.rate_num / self.rate_den).div_ceil(MAX_BLOCK_BITS)
    }

    /// Coded bits a block; a frame's blocks are equal.
    #[must_use]
    pub fn block_bits(&self, layout: &FrameLayout) -> usize {
        self.coded_bits(layout) / self.blocks(layout)
    }

    /// `K'` of one block — payload plus CRC, rounded down to a whole number of payload bytes.
    #[must_use]
    pub fn info_bits(&self, layout: &FrameLayout) -> usize {
        let raw = self.block_bits(layout) * self.rate_num / self.rate_den;
        let payload_bytes = (raw - CRC24A.width as usize) / 8;
        payload_bytes * 8 + CRC24A.width as usize
    }

    /// Payload bytes carried by one frame.
    #[must_use]
    pub fn payload_bytes(&self, layout: &FrameLayout) -> usize {
        self.blocks(layout) * ((self.info_bits(layout) - CRC24A.width as usize) / 8)
    }

    /// Base graph chosen by TS 38.212 §7.2.2.
    #[must_use]
    pub fn base_graph(&self, layout: &FrameLayout) -> u8 {
        select_base_graph(
            self.info_bits(layout) - CRC24A.width as usize,
            self.code_rate(),
        )
    }

    /// Lifting size for this mode's information block.
    ///
    /// # Panics
    /// If the information block does not fit the base graph, which the fixed mode table
    /// never produces.
    #[must_use]
    pub fn lifting_size(&self, layout: &FrameLayout) -> usize {
        select_lifting_size(self.base_graph(layout), self.info_bits(layout))
            .expect("mode table fits its base graph")
    }

    /// Payload bits per second of frame air time, ignoring ACK turnaround.
    #[must_use]
    pub fn net_bit_rate(&self, layout: &FrameLayout) -> f64 {
        8.0 * self.payload_bytes(layout) as f64 / layout.duration_s()
    }
}

const fn mode(index: usize, modulation: Modulation, rate_num: usize, rate_den: usize) -> Mode {
    Mode {
        index,
        modulation,
        rate_num,
        rate_den,
    }
}

/// The mode table, ordered from most robust to fastest; the rate controller steps along it.
pub const MODES: [Mode; 14] = [
    mode(0, Modulation::Bpsk, 1, 5),
    mode(1, Modulation::Bpsk, 1, 3),
    mode(2, Modulation::Bpsk, 1, 2),
    mode(3, Modulation::Qpsk, 1, 3),
    mode(4, Modulation::Qpsk, 1, 2),
    mode(5, Modulation::Qpsk, 2, 3),
    mode(6, Modulation::Psk8, 1, 2),
    mode(7, Modulation::Psk8, 2, 3),
    mode(8, Modulation::Qam16, 1, 2),
    mode(9, Modulation::Qam16, 2, 3),
    mode(10, Modulation::Qam16, 3, 4),
    mode(11, Modulation::Qam64, 2, 3),
    mode(12, Modulation::Qam64, 3, 4),
    mode(13, Modulation::Qam64, 5, 6),
];

/// The modes of the [`DENSE`] layout (ADR-0164), indexed after [`MODES`]. Two stations use them
/// only once both have said they can.
pub const DENSE_MODES: [Mode; 6] = [
    mode(14, Modulation::Qam64, 2, 3),
    mode(15, Modulation::Qam64, 3, 4),
    mode(16, Modulation::Qam256, 2, 3),
    mode(17, Modulation::Qam256, 3, 4),
    mode(18, Modulation::Qam256, 5, 6),
    mode(19, Modulation::Qam256, 7, 8),
];

/// Every control frame (ACK, connect, ping) uses the most robust mode on the SHORT layout.
pub const CONTROL_MODE: Mode = MODES[0];

/// 500 Hz data frames: the same 34 symbols; 28 payload symbols × 8 carriers = 224 slots.
pub const NARROW_LONG: FrameLayout = FrameLayout {
    name: "long",
    data_symbols: 32,
    waveform: NARROW_500,
    preamble_symbols: PREAMBLE_SYMBOLS,
    pilot_smoothing: 1,
    dense: false,
    every: 0,
    step: 0,
    plain: None,
};
/// 500 Hz control frames: the same 14 symbols; 10 × 8 = 80 slots → 7 payload bytes at QPSK ½.
pub const NARROW_SHORT: FrameLayout = FrameLayout {
    name: "short",
    data_symbols: 12,
    waveform: NARROW_500,
    preamble_symbols: PREAMBLE_SYMBOLS,
    pilot_smoothing: 1,
    dense: false,
    every: 0,
    step: 0,
    plain: None,
};

/// The 500 Hz OFDM mode table, most robust first. Modes 0 and 1 were the OFDM floor family's
/// (ADR-0009) until the tone floor (ADR-0013) replaced them; they stay in the table only
/// because an OFDM frame's chip sequence is indexed by its position in it, and are on no rung
/// of the ladder. Mode 2, QPSK ⅓, is the ladder's first OFDM rung. Mode 3 is QPSK ½: the
/// slowest mode whose SHORT frame carries a control frame and whose LONG frame carries a
/// connect request; ordinary control frames go out at it, and a connect request's ordinary
/// tries (beacons, probes and a request's first try go out on the tone floor, ADR-0016).
/// Thirteen modes is what the 32-chip sequence set holds at |ρ| ≤ 0.25.
pub const NARROW_MODES: [Mode; 13] = [
    mode(0, Modulation::Qpsk, 1, 10),
    mode(1, Modulation::Qpsk, 1, 5),
    mode(2, Modulation::Qpsk, 1, 3),
    mode(3, Modulation::Qpsk, 1, 2),
    mode(4, Modulation::Qpsk, 2, 3),
    mode(5, Modulation::Psk8, 1, 2),
    mode(6, Modulation::Psk8, 2, 3),
    mode(7, Modulation::Qam16, 1, 2),
    mode(8, Modulation::Qam16, 2, 3),
    mode(9, Modulation::Qam16, 3, 4),
    mode(10, Modulation::Qam64, 2, 3),
    mode(11, Modulation::Qam64, 3, 4),
    mode(12, Modulation::Qam64, 5, 6),
];

/// The narrow control mode's index: QPSK ½.
pub const NARROW_CONTROL_MODE_INDEX: usize = 3;
/// The narrow control mode.
pub const NARROW_CONTROL_MODE: Mode = NARROW_MODES[NARROW_CONTROL_MODE_INDEX];

/// The wide ladder's OFDM rungs: every mode of the table.
const WIDE_OFDM_LADDER: [usize; 14] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13];
/// The narrow ladder's OFDM rungs: the table from QPSK ½ up. QPSK ⅓ was the first until
/// tone4x100-93 took its place (ADR-0081).
const NARROW_OFDM_LADDER: [usize; 10] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 12];

/// One step of an air's ladder — what the link layer, the rate controller and the operator
/// call "mode N": a tone-floor kind, or an OFDM mode on the layout it goes out on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rung {
    /// A tone-floor data kind (ADR-0013, ADR-0014).
    Tone(&'static ToneKind),
    /// An OFDM mode on its data layout.
    Ofdm(Mode, FrameLayout),
}

impl Rung {
    /// Whether the rung is the tone floor's.
    #[must_use]
    pub const fn is_floor(&self) -> bool {
        matches!(self, Self::Tone(_))
    }

    /// Its name: the tone kind's (`tone-24`) or the OFDM mode's (`QPSK-1/2`).
    #[must_use]
    pub fn name(&self) -> String {
        match self {
            Self::Tone(kind) => kind.name.to_string(),
            // some dense rungs carry a modulation and rate the ordinary ones have too (ADR-0164)
            Self::Ofdm(mode, layout) if layout.dense => format!("{} dense", mode.name()),
            Self::Ofdm(mode, _) => mode.name(),
        }
    }

    /// Payload bytes a DATA frame at this rung carries.
    #[must_use]
    pub fn payload_bytes(&self) -> usize {
        match self {
            Self::Tone(kind) => kind.payload_bytes,
            Self::Ofdm(mode, layout) => mode.payload_bytes(layout),
        }
    }

    /// A DATA frame's length in seconds.
    #[must_use]
    pub fn duration_s(&self) -> f64 {
        match self {
            Self::Tone(kind) => kind.duration_s(),
            Self::Ofdm(_, layout) => layout.duration_s(),
        }
    }

    /// The width a frame of the rung takes on the air, in hertz: what its tones span, or the
    /// OFDM carriers. An operator reading "2300 Hz" for the station took it for the width of
    /// its beacon, which goes on the tone floor's 400 Hz at either bandwidth (2026-11-28).
    #[must_use]
    pub fn span_hz(&self) -> f64 {
        match self {
            Self::Tone(kind) => kind.span_hz(),
            Self::Ofdm(_, layout) => layout.waveform.occupied_bandwidth_hz(),
        }
    }

    /// Payload bits per second of frame air time.
    #[must_use]
    pub fn net_bps(&self) -> f64 {
        8.0 * self.payload_bytes() as f64 / self.duration_s()
    }

    /// The OFDM mode, if the rung is one.
    #[must_use]
    pub const fn ofdm_mode(&self) -> Option<Mode> {
        match self {
            Self::Tone(_) => None,
            Self::Ofdm(mode, _) => Some(*mode),
        }
    }
}

/// The tone floor's middle kinds an air's ladder carries between the floor's own two kinds
/// and its OFDM modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MiddleTones {
    /// The fast kinds (ADR-0014): sixteen tones at 50 and 100 Bd, 800 and 1 600 Hz across —
    /// the 2 300 Hz air's.
    Fast,
    /// The four-tone kinds (ADR-0015): 100 Bd inside the floor's own 400 Hz — the 500 Hz
    /// air's.
    Quad,
}

impl MiddleTones {
    /// The kinds, slowest first.
    #[must_use]
    pub fn kinds(self) -> &'static [ToneKind] {
        match self {
            Self::Fast => tone::fast_kinds(),
            Self::Quad => tone::narrow_kinds(),
        }
    }
}

/// One waveform with the layouts, modes and ladder that go with it — what a transmitter,
/// receiver, detector or link needs to know about the air it is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AirInterface {
    /// The numerology.
    pub params: WaveformParams,
    /// The data-frame layout.
    pub long: FrameLayout,
    /// The control-frame layout.
    pub short: FrameLayout,
    /// The OFDM mode table, most robust first: what an OFDM frame's chips index. The link
    /// runs the ladder.
    pub modes: &'static [Mode],
    /// Largest pairwise correlation allowed between the (mode, RV) chip sequences: 0.2 for
    /// the wide waveform's 56 sequences of 168 chips, 0.25 for the narrow one's 52 of 32.
    pub chip_correlation_bound: f64,
    /// The detector's normalised matched-filter peak above which a preamble is declared,
    /// set just above the statistic's maximum over 60 s of band-limited noise: 0.36 at
    /// 2 300 Hz, 0.56 at 500 Hz (a fifth of the degrees of freedom in a preamble's span,
    /// and the signal peaks rise by about as much, so the two floors coincide).
    pub acquisition_threshold: f64,
    /// The OFDM modes on the ladder, ascending, above the tone floor's rungs.
    pub ofdm_ladder: &'static [usize],
    /// The OFDM mode ordinary control frames and a connect request's ordinary tries go out
    /// at: the slowest whose SHORT frame carries a control frame.
    pub control_mode_index: usize,
    /// The middle kinds the ladder carries above the tone floor's own two: the fast ones
    /// (ADR-0014) on the 2 300 Hz air — their 800 and 1 600 Hz do not fit in 500 — and the
    /// four-tone ones (ADR-0015) on the 500 Hz air.
    pub middle_tones: MiddleTones,
    /// The dense layout, where the air has one (ADR-0164).
    pub dense: Option<FrameLayout>,
    /// The dense layout's modes: the ladder's last rungs.
    pub dense_modes: &'static [Mode],
}

impl AirInterface {
    /// The control mode: ordinary control frames and a connect request's ordinary tries go
    /// out at it.
    #[must_use]
    pub const fn control_mode(&self) -> Mode {
        self.modes[self.control_mode_index]
    }

    /// The tone floor's data kinds on this air, slowest first: the ladder's first rungs —
    /// the floor's own two, then the air's middle kinds (ADR-0014, ADR-0015).
    #[must_use]
    pub fn tone_data(&self) -> Vec<&'static ToneKind> {
        tone::data_kinds()
            .iter()
            .chain(self.middle_tones.kinds())
            .collect()
    }

    /// Every tone kind a receiver on this air looks for: the control frame, the reply frame
    /// where the air has one, and the data kinds of [`tone_data`](Self::tone_data).
    #[must_use]
    pub fn tone_kinds(&self) -> Vec<&'static ToneKind> {
        std::iter::once(self.tone_control())
            .chain(self.tone_reply())
            .chain(self.tone_data())
            .collect()
    }

    /// The tone floor's control frame: control frames while the link runs the floor.
    #[must_use]
    pub fn tone_control(&self) -> &'static ToneKind {
        tone::control_kind()
    }

    /// The reply frame R1 (ADR-0170), a fast session's floor control frame, where the air has
    /// one: the 2 300 Hz air.
    #[must_use]
    pub fn tone_reply(&self) -> Option<&'static ToneKind> {
        matches!(self.middle_tones, MiddleTones::Fast).then(tone::reply_kind)
    }

    /// How many of the ladder's leading rungs are the floor's: rung `floor_modes()` is the
    /// first OFDM one.
    #[must_use]
    pub fn floor_modes(&self) -> usize {
        tone::data_kinds().len() + self.middle_tones.kinds().len()
    }

    /// The OFDM mode a frame's chips name, on whichever layout.
    ///
    /// # Panics
    /// If the air has no such mode.
    #[must_use]
    pub fn mode(&self, index: usize) -> Mode {
        *self
            .modes
            .get(index)
            .or_else(|| self.dense_modes.get(index.wrapping_sub(self.modes.len())))
            .or_else(|| self.grid_twins().get(index.wrapping_sub(self.grid_base())))
            .unwrap_or_else(|| panic!("no OFDM mode {index}"))
    }

    /// The grid twins this air has (ADR-0170): [`GRID_TWINS`] on the 2 300 Hz air,
    /// [`NARROW_TWINS`] on the 500 Hz one.
    #[must_use]
    pub const fn grid_twins(&self) -> &'static [Mode] {
        if self.dense.is_some() {
            &GRID_TWINS
        } else {
            &NARROW_TWINS
        }
    }

    /// The layout this air's grid twins go on.
    #[must_use]
    pub fn grid_layout(&self) -> FrameLayout {
        if self.dense.is_some() {
            GRID12
        } else {
            NARROW_GRID
        }
    }

    /// The ordinary modes this air's grid twins double.
    #[must_use]
    pub fn grid_modes(&self) -> core::ops::RangeInclusive<usize> {
        if self.dense.is_some() {
            GRID_MODES
        } else {
            NARROW_GRID_MODES
        }
    }

    /// The first grid twin's mode index: after the ordinary and dense modes.
    #[must_use]
    pub const fn grid_base(&self) -> usize {
        self.modes.len() + self.dense_modes.len()
    }

    /// Whether an OFDM mode index is a grid twin's.
    #[must_use]
    pub fn is_grid(&self, mode: usize) -> bool {
        mode >= self.grid_base() && mode - self.grid_base() < self.grid_twins().len()
    }

    /// The grid twin of a rung, if the rung has one on this air.
    #[must_use]
    pub fn grid_twin(&self, rung: usize) -> Option<Mode> {
        if self.grid_twins().is_empty() || rung < self.floor_modes() {
            return None;
        }
        let above = self.common_rungs() + self.dense_modes.len();
        if rung >= above {
            let k = rung - above;
            return (k < self.top_rungs())
                .then(|| self.grid_twins()[self.grid_twins().len() - self.top_rungs() + k]);
        }
        if rung >= self.common_rungs() {
            return None;
        }
        let ordinary = self.ofdm_ladder[rung - self.floor_modes()];
        self.grid_modes()
            .contains(&ordinary)
            .then(|| self.grid_twins()[ordinary - self.grid_modes().start()])
    }

    /// The layout a DATA frame at `mode` goes out on.
    #[must_use]
    pub fn mode_layout(&self, mode: usize) -> FrameLayout {
        if self.is_grid(mode) {
            return self.grid_layout();
        }
        match self.dense {
            Some(dense) if mode >= self.modes.len() => dense,
            _ => self.long,
        }
    }

    /// The rungs every station of this air has: those under the dense ones.
    #[must_use]
    pub fn common_rungs(&self) -> usize {
        self.floor_modes() + self.ofdm_ladder.len()
    }

    /// Every rung, most robust first: the tone floor's data kinds, the OFDM modes of
    /// [`ofdm_ladder`](Self::ofdm_ladder) on the LONG layout, then the dense ones.
    #[must_use]
    pub fn ladder(&self) -> Vec<Rung> {
        self.tone_data()
            .into_iter()
            .map(Rung::Tone)
            .chain((self.floor_modes()..self.n_rungs()).map(|i| self.rung(i)))
            .collect()
    }

    /// The rung at `index`.
    ///
    /// # Panics
    /// If the ladder has no such rung.
    #[must_use]
    pub fn rung(&self, index: usize) -> Rung {
        let floor = self.floor_modes();
        if index < floor {
            return Rung::Tone(self.tone_data()[index]);
        }
        let top = self.grid_twins().len().saturating_sub(self.top_rungs());
        let mode = self
            .ofdm_ladder
            .iter()
            .map(|&m| self.modes[m])
            .chain(self.dense_modes.iter().copied())
            .chain(self.grid_twins()[top..].iter().copied())
            .nth(index - floor)
            .unwrap_or_else(|| panic!("the ladder has no rung {index}"));
        Rung::Ofdm(mode, self.mode_layout(mode.index))
    }

    /// Rungs on the ladder — the link layer's mode count.
    #[must_use]
    pub fn n_rungs(&self) -> usize {
        self.common_rungs() + self.dense_modes.len() + self.top_rungs()
    }

    /// Rungs above the ladder's others that only the grid has (ADR-0170): the 500 Hz air's 15
    /// and 16, none on the 2 300 Hz air.
    #[must_use]
    pub const fn top_rungs(&self) -> usize {
        if self.dense.is_none() { NARROW_TOP } else { 0 }
    }

    /// OFDM modes of the ordinary layouts — what their chip sequences are indexed by.
    #[must_use]
    pub const fn n_modes(&self) -> usize {
        self.modes.len()
    }

    /// Whether a rung is the tone floor's.
    #[must_use]
    pub fn is_floor(&self, rung: usize) -> bool {
        rung < self.floor_modes()
    }

    /// The rung an OFDM mode sits on, if it sits on one.
    #[must_use]
    pub fn rung_of(&self, ofdm_mode: usize) -> Option<usize> {
        if self.is_grid(ofdm_mode) {
            let j = ofdm_mode - self.grid_base();
            let twins = self.grid_twins().len() - self.top_rungs();
            if j >= twins {
                return Some(self.common_rungs() + self.dense_modes.len() + j - twins);
            }
            return self.rung_of(j + self.grid_modes().start());
        }
        if let Some(dense) = ofdm_mode.checked_sub(self.modes.len()) {
            return (dense < self.dense_modes.len()).then(|| self.common_rungs() + dense);
        }
        self.ofdm_ladder
            .iter()
            .position(|&m| m == ofdm_mode)
            .map(|j| self.floor_modes() + j)
    }

    /// The rung of the control mode.
    ///
    /// # Panics
    /// If the control mode is on no rung, which the fixed tables never produce.
    #[must_use]
    pub fn control_rung(&self) -> usize {
        self.rung_of(self.control_mode_index)
            .expect("the control mode is on the ladder")
    }

    /// The ordinary layout an OFDM frame of this kind has: every layout of a kind is as long.
    #[must_use]
    pub const fn layout_for(&self, data: bool) -> FrameLayout {
        if data { self.long } else { self.short }
    }

    /// Every OFDM layout of this air.
    #[must_use]
    pub fn layouts(&self) -> Vec<FrameLayout> {
        [self.long, self.short]
            .into_iter()
            .chain(self.dense)
            .collect()
    }

    /// The nominal bandwidth in hertz.
    #[must_use]
    pub const fn bandwidth_hz(&self) -> usize {
        self.params.bandwidth.hz()
    }
}

/// The 2 300 Hz air interface.
pub const WIDE: AirInterface = AirInterface {
    params: WIDE_2300,
    long: LONG,
    short: SHORT,
    modes: &MODES,
    chip_correlation_bound: 0.2,
    acquisition_threshold: 0.36,
    ofdm_ladder: &WIDE_OFDM_LADDER,
    control_mode_index: 0,
    middle_tones: MiddleTones::Fast,
    dense: Some(DENSE),
    dense_modes: &DENSE_MODES,
};

/// The 500 Hz air interface.
pub const NARROW: AirInterface = AirInterface {
    params: NARROW_500,
    long: NARROW_LONG,
    short: NARROW_SHORT,
    modes: &NARROW_MODES,
    chip_correlation_bound: 0.25,
    acquisition_threshold: 0.56,
    ofdm_ladder: &NARROW_OFDM_LADDER,
    control_mode_index: NARROW_CONTROL_MODE_INDEX,
    middle_tones: MiddleTones::Quad,
    dense: None,
    dense_modes: &[],
};

/// The air interface a waveform belongs to, by bandwidth.
///
/// The numerology of a bandwidth is fixed by ADR-0002, so a [`WaveformParams`] with the
/// same bandwidth and different numbers is not a waveform this modem has.
///
/// # Panics
/// If the bandwidth has no air interface (2 750 Hz is P9-3, not yet) or the numbers differ
/// from the air interface's: a programming error, not a runtime condition.
#[must_use]
pub fn air_interface(params: WaveformParams) -> AirInterface {
    let air = match params.bandwidth {
        Bandwidth::Wide2300 => WIDE,
        Bandwidth::Narrow500 => NARROW,
        Bandwidth::Wide2750 => panic!("no air interface for 2750 Hz yet"),
    };
    assert!(
        air.params == params,
        "{:?} numerology differs from the air interface's",
        params.bandwidth
    );
    air
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layouts_are_the_specification() {
        assert_eq!(LONG.total_symbols(), 34);
        assert_eq!(LONG.samples(), 8432);
        assert_eq!(LONG.qam_symbols(), 1176);
        assert_eq!(LONG.pilot_symbol_indices(), vec![0, 8, 16, 24]);
        assert_eq!(SHORT.total_symbols(), 14);
        assert_eq!(SHORT.qam_symbols(), 420);
        assert_eq!(SHORT.pilot_symbol_indices(), vec![0, 8]);
        assert!((LONG.duration_s() - 1.054).abs() < 1e-9);
    }

    #[test]
    fn the_dense_layout_has_one_full_pilot_symbol_and_a_moving_comb() {
        assert_eq!(DENSE.samples(), LONG.samples());
        assert_eq!(DENSE.pilot_symbol_indices(), vec![0]);
        assert_eq!(DENSE.qam_symbols(), 1503);
        assert_eq!(DENSE.pilot_carriers(2), vec![0, 8, 16, 24, 32, 40, 48, 56]);
        assert_eq!(
            DENSE.pilot_carriers(3),
            vec![0, 4, 12, 20, 28, 36, 44, 52, 56]
        );
        assert_eq!(
            LONG.pilot_carriers(3),
            (0..57).step_by(4).collect::<Vec<_>>()
        );
        for (m, blocks) in DENSE_MODES.iter().zip([1, 1, 1, 2, 2, 2]) {
            assert_eq!(m.blocks(&DENSE), blocks, "{}", m.name());
            assert_eq!(m.block_bits(&DENSE) * blocks, m.coded_bits(&DENSE));
            assert!(m.info_bits(&DENSE) <= MAX_BLOCK_BITS);
        }
    }

    #[test]
    fn payload_grows_monotonically_with_mode() {
        let payloads: Vec<usize> = MODES.iter().map(|m| m.payload_bytes(&LONG)).collect();
        assert!(payloads.windows(2).all(|w| w[0] <= w[1]), "{payloads:?}");
        assert_eq!(payloads[0], 26);
        assert_eq!(payloads[13], 732);
    }

    #[test]
    fn coded_bits_are_the_slots_times_the_constellation() {
        for m in &MODES {
            assert_eq!(m.coded_bits(&LONG), 1176 * m.modulation.bits_per_symbol());
        }
    }

    #[test]
    fn every_mode_fits_its_lifting_size() {
        for m in &MODES {
            let z = m.lifting_size(&LONG);
            let kb = if m.base_graph(&LONG) == 1 { 22 } else { 10 };
            assert!(kb * z >= m.info_bits(&LONG), "{}", m.name());
        }
    }

    #[test]
    fn the_control_mode_carries_seven_bytes() {
        assert_eq!(CONTROL_MODE.payload_bytes(&SHORT), 7);
        assert_eq!(NARROW_CONTROL_MODE.payload_bytes(&NARROW_SHORT), 7);
        assert_eq!(WIDE.tone_control().payload_bytes, 7);
    }

    #[test]
    fn the_narrow_table_is_the_specification() {
        // the same clock as the wide waveform: the link layer's timers do not change
        assert_eq!(NARROW_LONG.samples(), LONG.samples());
        assert!((NARROW_SHORT.duration_s() - SHORT.duration_s()).abs() < 1e-12);
        assert_eq!(NARROW_LONG.qam_symbols(), 28 * 8);
        assert_eq!(NARROW_SHORT.qam_symbols(), 10 * 8);
        let payloads: Vec<usize> = NARROW_MODES
            .iter()
            .map(|m| m.payload_bytes(&NARROW_LONG))
            .collect();
        assert_eq!(
            payloads,
            vec![2, 8, 15, 25, 34, 39, 53, 53, 71, 81, 109, 123, 137],
            "the narrow table's payloads are the model's"
        );
        assert!((NARROW_MODES[12].net_bit_rate(&NARROW_LONG) - 1040.0).abs() < 1.0);
        assert_eq!(NARROW.control_mode(), NARROW_MODES[3]);
        for (i, m) in NARROW_MODES.iter().enumerate() {
            assert_eq!(m.index, i);
            let z = m.lifting_size(&NARROW_LONG);
            let kb = if m.base_graph(&NARROW_LONG) == 1 {
                22
            } else {
                10
            };
            assert!(kb * z >= m.info_bits(&NARROW_LONG), "{}", m.name());
        }
        assert_eq!(air_interface(NARROW_500), NARROW);
        assert_eq!(air_interface(WIDE_2300), WIDE);
        assert_eq!(NARROW.n_modes(), 13);
        assert_eq!(WIDE.control_mode(), CONTROL_MODE);
        assert_eq!(NARROW.layout_for(false), NARROW_SHORT);
    }

    #[test]
    fn each_rung_says_the_width_it_takes_on_the_air() {
        let width = |air: &AirInterface, rung: usize| air.rung(rung).span_hz().round() as i64;
        // the floor's kinds on both airs: sixteen tones 25 Hz apart, where a beacon goes
        for air in [&WIDE, &NARROW] {
            assert_eq!((width(air, 0), width(air, 1)), (400, 400));
        }
        // the fast kinds at 50 and 100 Bd (ADR-0014), the four tones 100 Hz apart (ADR-0015)
        assert_eq!((width(&WIDE, 2), width(&WIDE, 5)), (800, 1600));
        assert_eq!(width(&NARROW, 4), 400);
        // the OFDM carriers: each air's own
        let wide_ofdm = width(&WIDE, WIDE.floor_modes());
        let narrow_ofdm = width(&NARROW, NARROW.floor_modes());
        assert!((2200..=2300).contains(&wide_ofdm), "{wide_ofdm}");
        assert!((450..=500).contains(&narrow_ofdm), "{narrow_ofdm}");
    }

    #[test]
    fn the_ladders_are_the_models() {
        // ADR-0013: the tone floor's two data kinds under each air's OFDM rungs; ADR-0014:
        // on the wide air its four fast kinds between them; ADR-0015: on the narrow air its two
        // four-tone kinds
        let wide: Vec<(String, usize)> = WIDE
            .ladder()
            .iter()
            .map(|r| (r.name(), r.payload_bytes()))
            .collect();
        assert_eq!(wide.len(), 26);
        assert_eq!((WIDE.common_rungs(), WIDE.n_rungs()), (20, 26));
        // ADR-0170: the 500 Hz air's two rungs only its grid has
        assert_eq!((NARROW.common_rungs(), NARROW.n_rungs()), (15, 17));
        assert_eq!(wide[0], ("tone-24".to_string(), 24));
        assert_eq!(wide[1], ("tone-36".to_string(), 36));
        assert_eq!(wide[2], ("tone50-51".to_string(), 51));
        assert_eq!(wide[5], ("tone100-153".to_string(), 153));
        assert_eq!(wide[6], ("BPSK-1/5".to_string(), 26));
        assert_eq!(wide[19], ("QAM64-5/6".to_string(), 732));
        // ADR-0164: the dense layout's rungs
        let dense: Vec<usize> = wide[20..].iter().map(|(_, bytes)| *bytes).collect();
        assert_eq!(dense, vec![748, 842, 999, 1120, 1246, 1308]);
        assert_eq!(wide[25].0, "QAM256-7/8 dense");
        assert_eq!((WIDE.rung_of(14), WIDE.rung_of(19)), (Some(20), Some(25)));
        // ADR-0170: a grid twin sits on its ordinary mode's rung; the 500 Hz air's last two
        // twins are the rungs only its grid has
        assert_eq!((WIDE.rung_of(20), NARROW.rung_of(13)), (Some(7), Some(5)));
        assert_eq!(
            (NARROW.rung_of(23), NARROW.rung_of(24)),
            (Some(15), Some(16))
        );
        assert_eq!(WIDE.rung_of(30), None);
        assert_eq!(
            NARROW
                .ladder()
                .iter()
                .map(Rung::payload_bytes)
                .collect::<Vec<_>>(),
            vec![
                24, 36, 51, 75, 93, 25, 34, 39, 53, 53, 71, 81, 109, 123, 137, 199, 233
            ]
        );
        assert_eq!(NARROW.n_rungs(), 17);
        assert_eq!(NARROW.rung(16).name(), "QAM256-7/8 dense");
        assert_eq!(NARROW.rung(2).name(), "tone4x100-51");
        assert_eq!(NARROW.rung(3).name(), "tone4x100-75");
        assert_eq!(NARROW.rung(4).name(), "tone4x100-93");
        assert_eq!((WIDE.floor_modes(), NARROW.floor_modes()), (6, 5));
        assert_eq!((WIDE.control_rung(), NARROW.control_rung()), (6, 5));
        assert_eq!(NARROW.rung_of(0), None);
        assert_eq!(NARROW.rung_of(2), None);
        assert_eq!(NARROW.rung_of(3), Some(5));
        assert!(WIDE.is_floor(5) && !WIDE.is_floor(6));
        assert!(NARROW.is_floor(4) && !NARROW.is_floor(5));
        assert_eq!(WIDE.rung(6).ofdm_mode(), Some(MODES[0]));
        assert!(NARROW.rung(0).is_floor());
        // ADR-0170: the 2 300 Hz air looks for the reply frame R1 too
        assert_eq!(WIDE.tone_kinds().len(), 8);
        assert_eq!(NARROW.tone_kinds().len(), 6);
        // bytes per second climb the ladder, which is what the rate controller steps along —
        // but for the first OFDM rung of the wide air, which its fastest tone kind beats and
        // which stays on the ladder as the ordinary family's robust mode
        for air in [WIDE, NARROW] {
            let rates: Vec<f64> = air
                .ladder()
                .iter()
                .enumerate()
                .filter(|&(i, _)| {
                    !(air.middle_tones == MiddleTones::Fast && i == air.floor_modes())
                })
                .map(|(_, r)| r.net_bps())
                .collect();
            assert!(rates.windows(2).all(|w| w[0] <= w[1] + 1e-9), "{rates:?}");
        }
    }

    #[test]
    fn mode_names_match_the_table() {
        assert_eq!(MODES[0].name(), "BPSK-1/5");
        assert_eq!(MODES[10].name(), "QAM16-3/4");
        assert_eq!(MODES[13].name(), "QAM64-5/6");
    }
}
