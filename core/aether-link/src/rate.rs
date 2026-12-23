//! The rate controller (ADR-0094, ADR-0099): each station chooses the rung its own data goes at.
//!
//! Per rung, the data its frames delivered per second of the air they took — every copy, every
//! frame never detected — decayed, against a prior from the smoothed SNR the other station
//! reports; the choice is the best estimate per second of a whole exchange, and the rung above
//! is tried when it could beat it. Nothing recommends a rung to the other station: one
//! decision-maker, at the sender (the rate controller's second review,
//! `docs/research/rate-control-2/`). The model's `aether_model.link.rate`.
//!
//! The tables are the PHY's measurements: each rung's AWGN 10 % point, its payload and frame
//! length, the echo a rung cannot carry (ADR-0087), and the rungs worth offering at all.

/// Minimum usable SNR (3 kHz, 10 % frame error rate) per rung of the 2 300 Hz ladder on
/// AWGN.
///
/// Every entry is measured: the tone floor's six (rungs 0–5: its own two, ADR-0013, and the
/// fast kinds, ADR-0014) by `tools/bench_tone.py` (`bench/baselines/tone_floor.csv`), at
/// equal peak power and so in the OFDM frames' reference; the OFDM modes (rungs 6–19, OFDM
/// modes 0–13) and the dense ones (rungs 20–25, OFDM modes 14–19, ADR-0164) by
/// `bench_phy.py` (`bench/baselines/phy_fer_awgn14.csv`). Interpolated guesses used to sit
/// here and were optimistic by up to 1.4 dB on the 64-QAM modes, which the rate controller
/// had no way to discover except by losing frames. Mirrors the model; the vector test pins
/// it.
pub const AWGN_THRESHOLD_DB: [f64; 26] = [
    -19.0, -17.3, -16.0, -14.2, -13.1, -11.2, -5.1, -3.2, -1.8, -0.4, 1.4, 2.9, 4.7, 6.9, 6.0, 8.9,
    9.9, 13.9, 15.6, 16.9, 13.8, 14.9, 17.9, 19.9, 21.9, 22.9,
];

/// The echo share (`aether_phy::tone::echo_share`) above which each rung of the 2 300 Hz
/// ladder that has one is kept off it (ADR-0087), from `tools/bench_echo.py --limits`
/// (`bench/baselines/echo.csv`): tone100-153, whose 100-baud symbols a 7 ms echo breaks. A rung
/// without one is carried on some measured path that reads nearly as much echo as any path that
/// refuses it. Mirrors the model; the vector test pins it.
pub const ECHO_LIMIT: [Option<f64>; 26] = [
    None,
    None,
    None,
    None,
    None,
    Some(0.0073),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
];

/// The 500 Hz ladder's [`ECHO_LIMIT`]: the four-tone kinds' 10 ms symbols at their two higher
/// code rates, refused by two rays 5 ms apart and carried 4 ms apart. Rung 2 and the OFDM rungs
/// have none; the climb stops under rung 3 all the same. Mirrors the model.
pub const NARROW_ECHO_LIMIT: [Option<f64>; 15] = [
    None,
    None,
    None,
    Some(0.0038),
    Some(0.0038),
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
    None,
];

/// The frames a wait and a try are counted in: a wait is `probe_every` transmissions of at most
/// this many frames, and a try puts one frame at the rung tried in each this many of a
/// transmission's room. Six is the room a transmission had until FM protocol 2 granted 22
/// (ADR-0151): counted in rooms of 22, a wait was 132 frames, longer than a 50 kB transfer, and
/// the climb stopped where the session began.
pub const TRY_FRAMES_EVERY: usize = 6;

/// The tone floor's control frame's 10 % FER point on AWGN (ADR-0013,
/// `bench/baselines/tone_floor.csv`) — the same frame on both airs.
pub const TONE_CONTROL_THRESHOLD_DB: f64 = -19.5;

/// The 2 300 Hz control frames' 10 % FER points on AWGN, indexed by family (ordinary,
/// floor): the control mode on the SHORT layout, and the tone floor's control frame — what the
/// engine asks for the other station's control frames on the floor by (07-protocol-8.md §7),
/// and the model's lossy pipe judges a control frame by; the rate controller never reads it.
/// Mirrors the model; the vector test pins it.
pub const CONTROL_THRESHOLD_DB: [f64; 2] = [-5.1, TONE_CONTROL_THRESHOLD_DB];

/// The two 500 Hz control frames' 10 % FER points on AWGN, indexed by family: the ordinary
/// SHORT frame at the control mode (`bench/baselines/floor_500.csv`) and the tone floor's.
/// Mirrors the model.
pub const NARROW_CONTROL_THRESHOLD_DB: [f64; 2] = [-4.5, TONE_CONTROL_THRESHOLD_DB];

/// Payload bytes per frame of each rung of the 2 300 Hz ladder.
pub const PAYLOAD_BYTES: [usize; 26] = [
    24, 36, 51, 75, 105, 153, 26, 46, 70, 95, 144, 193, 217, 291, 291, 389, 438, 585, 658, 732,
    748, 842, 999, 1120, 1246, 1308,
];

/// Air time of each wide rung's DATA frame: 134 slots of 40 ms on the tone floor, its fast
/// kinds included, 34 symbols of 31 ms on the ordinary layout (the link layer's copy of the
/// frames; the vector test pins it) — what [`usable_modes_by_rate`] needs to compare the
/// floor's long frames with the ordinary ones.
pub const FRAME_S: [f64; 26] = [
    5.36, 5.36, 5.36, 5.36, 5.36, 5.36, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054,
    1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054,
];

/// The 2 300 Hz rungs every station has; the dense ones above them go between two stations that
/// offer [`CAP_FAST`](crate::frames::CAP_FAST) (ADR-0165).
pub const WIDE_COMMON_RUNGS: usize = 20;

/// The 500 Hz waveform's ladder (P7-0, ADR-0013, ADR-0015, ADR-0081), 3 kHz-referenced like
/// the wide one, so the two read as an operator would compare them: the tone floor's two rungs
/// (the same frames and thresholds as on the wide ladder) and its three four-tone middle kinds,
/// measured by `tools/bench_tone.py` (`bench/baselines/tone_floor.csv`), then the OFDM modes
/// from QPSK ½, measured by `tools/bench_phy.py --bandwidth 500` into
/// `bench/baselines/phy_fer_500.csv`, written by `tools/update_rate_table.py --bandwidth 500
/// --apply` into the model, and mirrored here (the vector test pins it).
pub const NARROW_AWGN_THRESHOLD_DB: [f64; 15] = [
    -19.0, -17.3, -14.3, -13.0, -11.1, -5.2, -3.6, -2.1, 0.5, -0.1, 2.0, 3.5, 6.9, 8.8, 10.4,
];

/// Payload bytes per frame of each rung of the 500 Hz ladder: the tone floor's frames are
/// five times as long as the ordinary ones, which is why [`usable_modes_by_rate`] needs
/// [`NARROW_FRAME_S`] to compare them.
pub const NARROW_PAYLOAD_BYTES: [usize; 15] = [
    24, 36, 51, 75, 93, 25, 34, 39, 53, 53, 71, 81, 109, 123, 137,
];

/// Air time of each narrow rung's DATA frame: 134 slots of 40 ms on the tone floor, its
/// middle kinds included, 34 symbols of 31 ms on the ordinary layout (the link layer's copy
/// of the frames; the vector test pins it).
pub const NARROW_FRAME_S: [f64; 15] = [
    5.36, 5.36, 5.36, 5.36, 5.36, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054, 1.054,
    1.054,
];

/// Rungs on the throughput/threshold Pareto front, ascending, for the wide ladder.
///
/// A rung another rung beats on both counts is never worth choosing; rung 13 (8-PSK 2/3) is in
/// that position, beaten by rung 14 (16-QAM 1/2) on the same payload at a lower threshold.
#[must_use]
pub fn usable_modes() -> Vec<usize> {
    usable_modes_by_rate(&AWGN_THRESHOLD_DB, &PAYLOAD_BYTES, &FRAME_S)
}

/// Modes on the throughput/threshold Pareto front of any table, ascending, comparing
/// payload bytes per frame — right when every frame is the same length.
#[must_use]
pub fn usable_modes_of(thresholds: &[f64], payload: &[usize]) -> Vec<usize> {
    let frame_s = vec![1.0; thresholds.len()];
    usable_modes_by_rate(thresholds, payload, &frame_s)
}

/// Modes on the throughput/threshold Pareto front of any table, ascending, comparing bytes
/// per second — what tells the floor's long frames from the ordinary ones. `payload` is a
/// frame's PHY payload; a mode is worth the data a DATA frame carries in it after its 3-byte
/// header (ADR-0073): counted by the payload, the 500 Hz air's QPSK ⅓ (15 bytes in 1.054 s)
/// beat tone4x100-75 (75 bytes in 5.36 s), 114 bit/s to 112, and was offered from 7 dB further
/// up; after the header it carries 91 bit/s to the tone rung's 107.
#[must_use]
pub fn usable_modes_by_rate(thresholds: &[f64], payload: &[usize], frame_s: &[f64]) -> Vec<usize> {
    let worth =
        |m: usize| payload[m].saturating_sub(crate::frames::DATA_HEADER) as f64 / frame_s[m];
    (0..thresholds.len())
        .filter(|&m| {
            !(0..thresholds.len()).any(|other| {
                other != m && worth(other) >= worth(m) && thresholds[other] <= thresholds[m]
            })
        })
        .collect()
}

/// Six transmissions' air is a try's wait exactly when six such transmissions went: a sum that
/// lands on it counts as there whatever its last bit (the model's `WAIT_TOLERANCE_S`).
const WAIT_TOLERANCE_S: f64 = 1e-9;

/// Rate review 6, candidate A: transmissions a try waits for its blocks at most, since a block
/// re-encoded at another rung never closes at the tried one (the model's `JUDGE_TRIES_MAX`).
const JUDGE_TRIES_MAX: usize = 8;

/// One data frame of a transmission, as the receiving station saw it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameOutcome {
    /// The rung it was read at (or sent at, for one never detected).
    pub mode: usize,
    /// Its air time: a frame never detected took its slot all the same.
    pub air_s: f64,
    /// The data bytes a frame at this rung carries.
    pub capacity: usize,
    /// Reported by the PHY at all.
    pub detected: bool,
    /// Delivered by this copy, alone or combined with earlier ones.
    pub decoded: bool,
    /// Combined with copies held.
    pub combined: bool,
}

/// The prior's chance that a frame decodes at `snr_db`: a logistic through 90 % at the rung's
/// AWGN 10 % point, `slope_db` wide.
#[must_use]
pub fn decode_probability(snr_db: f64, threshold_db: f64, slope_db: f64) -> f64 {
    let x = (snr_db - threshold_db) / slope_db;
    if x < -40.0 {
        return 0.0;
    }
    1.0 / (1.0 + (-x).exp() / 9.0)
}

/// How far under the reading the prior is read on the 2 300 Hz air (ADR-0111): there a rung's 10 %
/// point arrives 0.2–0.8 dB over its AWGN point by the reading on a clean path, and 3 dB left a
/// strong path a rung or two low for a whole short transfer. The 500 Hz air keeps the controller's
/// 3: its rungs pay the larger fading penalty (the model's `WIDE_PRIOR_MARGIN_DB`).
pub const WIDE_PRIOR_MARGIN_DB: f64 = 1.0;

/// How far a frame moves its family's offset on the 2 300 Hz air (ADR-0111), twice the
/// controller's 0.5: with the smaller margin a failing family is walked down twice as fast (the
/// model's `WIDE_FAMILY_GAIN_DB`).
pub const WIDE_FAMILY_GAIN_DB: f64 = 1.0;

/// What each rung's 10 % point moves by on ITU-R F.1487's Good, Moderate and Poor channels, dB over
/// its AWGN point, on the 2 300 Hz ladder: the four channels' mean prior ADR-0128's first rung is
/// chosen by (the model's `WIDE_CLASS_PENALTY_DB`, held to it by the link vectors).
pub const WIDE_CLASS_PENALTY_DB: [[f64; 3]; 26] = [
    [7.3, 5.8, 4.5],
    [8.5, 7.0, 6.4],
    [7.4, 4.8, 4.2],
    [8.5, 6.0, 6.7],
    [6.6, 4.9, 4.7],
    [8.0, 6.9, 7.1],
    [7.1, 6.3, 4.8],
    [7.4, 7.4, 5.0],
    [7.3, 6.6, 4.1],
    [7.4, 7.4, 5.0],
    [7.3, 7.1, 4.6],
    [7.4, 7.4, 5.0],
    [7.0, 7.6, 5.0],
    [7.4, 7.4, 5.0],
    [7.7, 6.7, 6.5],
    [7.4, 7.4, 5.0],
    [7.8, 9.9, 5.0],
    [7.4, 7.4, 5.0],
    [7.4, 7.4, 5.0],
    [7.9, 7.4, 5.0],
    [6.8, 7.0, 4.8],
    [7.3, 8.1, 5.8],
    [7.4, 7.6, 5.6],
    [7.3, 7.6, 6.4],
    [7.6, 9.1, 9.1],
    [7.8, 9.6, 11.8],
];

/// The 500 Hz ladder's [`WIDE_CLASS_PENALTY_DB`] (the model's `NARROW_CLASS_PENALTY_DB`).
pub const NARROW_CLASS_PENALTY_DB: [[f64; 3]; 15] = [
    [7.3, 5.8, 4.5],
    [8.5, 7.0, 6.4],
    [6.6, 4.1, 3.5],
    [9.4, 6.8, 5.8],
    [10.4, 8.9, 7.3],
    [9.2, 8.7, 5.2],
    [9.1, 8.6, 7.6],
    [9.1, 10.1, 6.6],
    [9.5, 9.8, 6.9],
    [9.1, 9.6, 8.1],
    [10.0, 12.0, 6.9],
    [10.5, 9.8, 6.9],
    [10.1, 9.8, 6.9],
    [9.2, 9.8, 6.9],
    [10.6, 9.8, 6.9],
];

/// The penalty table for a ladder of `rungs` rungs (the model's `CLASS_PENALTY_DB`), if there is one.
#[must_use]
pub fn class_penalty_db(rungs: usize) -> &'static [[f64; 3]] {
    match rungs {
        26 => &WIDE_CLASS_PENALTY_DB,
        WIDE_COMMON_RUNGS => &WIDE_CLASS_PENALTY_DB[..WIDE_COMMON_RUNGS],
        15 => &NARROW_CLASS_PENALTY_DB,
        _ => &[],
    }
}

/// The chance a frame decodes at `snr_db` on a path not yet measured: the mean of the steady
/// channel's curve and the three fading channels' (the model's `path_decode_probability`, added
/// in the same order).
#[must_use]
pub fn path_decode_probability(
    snr_db: f64,
    threshold_db: f64,
    penalties: &[f64],
    slope_db: f64,
) -> f64 {
    let mut total = decode_probability(snr_db, threshold_db, slope_db);
    for p in penalties {
        total += decode_probability(snr_db, threshold_db + p, slope_db);
    }
    #[allow(clippy::cast_precision_loss)]
    let n = (penalties.len() + 1) as f64;
    total / n
}

/// A rung's measured delivery, decayed: data bytes delivered, seconds of air spent, frames.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Account {
    /// Data bytes its frames delivered.
    pub bytes: f64,
    /// Seconds of air its frames took.
    pub air_s: f64,
    /// Frames sent at it.
    pub frames: f64,
}

/// C1: choose by measured delivery, at the receiver. Per rung, the data its frames delivered
/// per second of the air they took — every copy, every frame never detected — decayed with a
/// half-life of `half_life` of its own frames' air, whatever rung that air went at, against a
/// prior from the smoothed SNR (the AWGN curve `prior_margin_db` under the reading) worth
/// `prior_frames` frames. The recommendation is the best estimate of the rungs at or under the
/// current one and the rungs above it measured; the rung above is tried — one transmission
/// recommended at it — when its lossless rate beats the current rung's estimate and
/// `probe_every` transmissions have gone since the last try of it, or at once after a clean
/// transmission ([`clean_climb`](Self::clean_climb)); a try that delivered less doubles the
/// wait, one that delivered more moves there and tries the next at once. The prior of a family's rungs is read `family_gain_db`
/// times its surprises under the reading: every frame of the family, not combined, moves the
/// family's offset by `gain × (p − decoded)`. The OFDM family is refused as a whole
/// ([`refuses`](Self::refuses), D3) when the choice has gone to the floor after OFDM frames that
/// delivered nothing. The model's `RateController`.
#[derive(Debug, Clone)]
pub struct RateController {
    thresholds: Vec<f64>,
    modes: Vec<usize>,
    capacity: Vec<usize>,
    frame_s: Vec<f64>,
    floor_modes: usize,
    /// The families' offsets, `[floor, ordinary]`.
    family: [f64; 2],
    /// Each rung's own offset (ADR-0163), moved by its own frames as the family's is by all of
    /// the family's, started at the family's when the rung's first frame is observed; `None`
    /// until then, when the rung's prior reads its family's.
    rung_offset: Vec<Option<f64>>,
    family_gain_db: f64,
    echo_limit: Vec<Option<f64>>,
    echo: Option<f64>,
    smoothed_snr_db: Option<f64>,
    index: usize,
    accounts: Vec<Option<Account>>,
    /// Seconds of data air observed since each rung's last try ([`wait_s`](Self::wait_s)).
    since_probe: Vec<Option<f64>>,
    probe_wait: Vec<Option<usize>>,
    probing: Option<usize>,
    probe_tries: usize,
    /// Frames at the rung being tried since the try began: a try is decided once they outweigh
    /// the prior ([`try_over`](Self::try_over)).
    try_frames: usize,
    /// The rung the last transmission's frames went at, when every one of them there decoded
    /// alone ([`clean_climb`](Self::clean_climb)).
    clean_at: Option<usize>,
    /// Rate review 6, candidate A (bench only, `03-candidates.md` §2): a try's blocks are left
    /// to combine before the try is judged.
    try_resolve: bool,
    /// Rate review 6, candidate B (bench only, §3): the prior counts `harq_copies` copies.
    harq_prior: bool,
    /// The copies a block may take, in candidate B's prior and candidate A's wait; 1 today.
    harq_copies: usize,
    /// Candidate A: the rung whose try has sent its blocks and waits for them.
    judging: Option<usize>,
    blocks: usize,
    open: usize,
    judge_sends: usize,
    judge_tries: usize,
    half_life: f64,
    trace: u8,
    prior_frames: f64,
    probe_every: usize,
    probe_wait_max: usize,
    slope_db: f64,
    prior_margin_db: f64,
    echo_weight: f64,
    echo_min_snr_db: f64,
    /// A control frame's length, `[floor, ordinary]`: with `burst_frames` and `gap_s` the rungs
    /// are ranked per second of a whole exchange ([`value`](Self::value)); `None`, per second of
    /// frame air.
    control_s: Option<[f64; 2]>,
    /// The two gaps of an exchange: to the answer's slot, and to the next key after it.
    gap_s: f64,
    /// By rung, the data frames a full transmission at it carries; empty: none given.
    burst_frames: Vec<usize>,
    /// Whether this station's control frames go on the floor, and whether the other's do, as
    /// the engine last said; `None`: both in the data's family.
    families: Option<(bool, bool)>,
    /// The last OFDM frames observed delivered nothing ([`judge_family`](Self::judge_family)).
    ofdm_failed: bool,
    /// By rung, its fading channels' 10 % points over its AWGN one ([`class_penalty_db`]); empty
    /// for a table that has none.
    penalties: Vec<[f64; 3]>,
}

impl RateController {
    /// One for an air's table.
    ///
    /// # Panics
    /// If the table's columns differ in length or are empty.
    #[must_use]
    pub fn for_table(
        thresholds: &[f64],
        payload: &[usize],
        capacity: &[usize],
        frame_s: &[f64],
        floor_modes: usize,
        echo_limit: &[Option<f64>],
    ) -> Self {
        assert!(
            !thresholds.is_empty()
                && thresholds.len() == payload.len()
                && thresholds.len() == capacity.len()
                && thresholds.len() == frame_s.len(),
            "a mode table has one threshold, payload, capacity and air time per mode"
        );
        let n = thresholds.len();
        Self {
            thresholds: thresholds.to_vec(),
            modes: usable_modes_by_rate(thresholds, payload, frame_s),
            capacity: capacity.to_vec(),
            frame_s: frame_s.to_vec(),
            floor_modes,
            family: [0.0, 0.0],
            family_gain_db: 0.5,
            echo_limit: echo_limit.to_vec(),
            echo: None,
            smoothed_snr_db: None,
            index: 0,
            accounts: vec![None; n],
            since_probe: vec![None; n],
            rung_offset: vec![None; n],
            probe_wait: vec![None; n],
            probing: None,
            probe_tries: 0,
            try_frames: 0,
            clean_at: None,
            try_resolve: false,
            harq_prior: false,
            harq_copies: 1,
            judging: None,
            blocks: 0,
            open: 0,
            judge_sends: 0,
            judge_tries: 0,
            half_life: 12.0,
            trace: 0,
            prior_frames: 2.0,
            probe_every: 6,
            probe_wait_max: 48,
            slope_db: 0.5,
            prior_margin_db: 3.0,
            echo_weight: 0.4,
            echo_min_snr_db: -6.0,
            control_s: None,
            gap_s: 0.0,
            burst_frames: Vec::new(),
            families: None,
            ofdm_failed: false,
            penalties: class_penalty_db(n).to_vec(),
        }
    }

    /// The same controller with the guess's settings for its air (ADR-0111): on the 2 300 Hz air
    /// [`WIDE_PRIOR_MARGIN_DB`] and [`WIDE_FAMILY_GAIN_DB`]; on the 500 Hz air its own (the
    /// model's `GrantedEngine._air_guess`).
    #[must_use]
    pub const fn for_air(mut self, wide: bool) -> Self {
        if wide {
            self.prior_margin_db = WIDE_PRIOR_MARGIN_DB;
            self.family_gain_db = WIDE_FAMILY_GAIN_DB;
        }
        self
    }

    /// Rate review 6's candidates, bench only (`03-candidates.md` §5): bit 0 A (a try judged
    /// after its blocks combine), bit 1 B (the prior counts `copies` copies); 0 changes nothing.
    #[must_use]
    pub const fn with_review(mut self, bits: u8, copies: usize) -> Self {
        if bits != 0 {
            self.try_resolve = bits & 1 != 0;
            self.harq_prior = bits & 2 != 0;
            self.harq_copies = if copies == 0 { 1 } else { copies };
            self.trace = bits & 4;
            if bits & 16 != 0 {
                self.half_life = 48.0; // rate review 6's candidate E
            }
        }
        self
    }

    /// D3: whether `mode`'s family is refused on this path. The OFDM family is, when every rung
    /// of it is over its echo limit, or when the choice is a floor rung and the last OFDM frames
    /// delivered nothing (the model's `refuses`). The floor's family is never refused.
    #[must_use]
    pub fn refuses(&self, mode: usize) -> bool {
        if mode < self.floor_modes {
            return false;
        }
        if self.ofdm_failed && self.modes[self.index] < self.floor_modes {
            return true;
        }
        let mut ofdm = (0..self.modes.len()).filter(|&i| self.modes[i] >= self.floor_modes);
        let mut any = false;
        let all_out = ofdm.all(|i| {
            any = true;
            self.echo_out(i)
        });
        any && all_out
    }

    /// D3 from outcomes: the OFDM frames of a transmission delivered nothing, or some did.
    fn judge_family(&mut self, frames: &[FrameOutcome]) {
        let mut ofdm = frames
            .iter()
            .filter(|f| f.mode >= self.floor_modes)
            .peekable();
        if ofdm.peek().is_some() {
            self.ofdm_failed = !ofdm.any(|f| f.decoded);
        }
    }

    /// Ranks the rungs per second of a whole exchange: a full transmission's data frames
    /// (`burst_frames`, by rung), its header, the answer (`control_floor_s` or
    /// `control_ordinary_s` by their families) and the two gaps (`gap_s`).
    pub fn price_exchanges(
        &mut self,
        control_floor_s: f64,
        control_ordinary_s: f64,
        gap_s: f64,
        burst_frames: &[usize],
    ) {
        self.control_s = Some([control_floor_s, control_ordinary_s]);
        self.gap_s = gap_s;
        self.burst_frames = burst_frames.to_vec();
    }

    /// The families both stations' control frames go in now: this station's own, and the one
    /// it asks of the other.
    pub const fn set_families(&mut self, own_floor: bool, other_floor: bool) {
        self.families = Some((own_floor, other_floor));
    }

    /// The families the engine last said both stations' control frames go in.
    #[must_use]
    pub const fn families(&self) -> Option<(bool, bool)> {
        self.families
    }

    /// What the rungs are ranked by: [`estimate`](Self::estimate) per second of a full
    /// exchange at `mode`, or of its frames' air when no lengths were given.
    #[must_use]
    pub fn value(&self, mode: usize) -> f64 {
        self.priced(mode, self.estimate(mode))
    }

    #[allow(clippy::cast_precision_loss)]
    fn priced(&self, mode: usize, per_air: f64) -> f64 {
        let n = self.burst_frames.get(mode).copied().unwrap_or(0);
        let Some(control) = self.control_s else {
            return per_air;
        };
        if n == 0 {
            return per_air;
        }
        let floor = mode < self.floor_modes;
        let (own, other) = self.families.unwrap_or((floor, floor));
        let len = |fl: bool| control[usize::from(!fl)];
        let over = len(own) + len(other) + self.gap_s;
        let air = n as f64 * self.frame_s.get(mode).copied().unwrap_or(1.0);
        per_air * air / (air + over)
    }

    /// Data bytes a second of a rung's frames carries, nothing lost.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn lossless(&self, mode: usize) -> f64 {
        self.capacity.get(mode).copied().unwrap_or(0) as f64
            / self.frame_s.get(mode).copied().unwrap_or(1.0)
    }

    /// Data bytes a second of air at `mode` delivers, measured and prior together.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn estimate(&self, mode: usize) -> f64 {
        self.estimate_at(mode, self.smoothed_snr_db)
    }

    #[allow(clippy::cast_precision_loss)]
    fn estimate_at(&self, mode: usize, snr_db: Option<f64>) -> f64 {
        let cap = self.capacity.get(mode).copied().unwrap_or(0) as f64;
        let air = self.frame_s.get(mode).copied().unwrap_or(1.0);
        let prior = snr_db.map_or(0.0, |snr| cap * self.delivery(mode, snr, false));
        let acc = self.account(mode);
        let w = self.prior_frames;
        (acc.bytes + w * prior) / (acc.air_s + w * air)
    }

    /// The prior's share of a frame's capacity a send at `mode` delivers: one copy's chance, or
    /// with candidate B a block's chance through `harq_copies` copies, each adding its energy,
    /// over the copies it takes (the model's `_delivery`). `mean`: the four channels' prior.
    #[allow(clippy::cast_precision_loss)]
    fn delivery(&self, mode: usize, snr_db: f64, mean: bool) -> f64 {
        let p = |snr: f64| {
            if mean {
                self.mean_prior_p(mode, snr)
            } else {
                self.prior_p(mode, snr)
            }
        };
        if !self.harq_prior || self.harq_copies <= 1 {
            return p(snr_db);
        }
        let mut through = 0.0;
        let mut sends = 0.0;
        for k in 1..=self.harq_copies {
            sends += 1.0 - through;
            through = p(snr_db + 10.0 * (k as f64).log10());
        }
        through / sends
    }

    /// The prior's chance a frame at `mode` decodes at `snr_db`, its family's offset under the
    /// reading.
    fn prior_p(&self, mode: usize, snr_db: f64) -> f64 {
        self.prior_p_at(mode, snr_db, self.offset(mode))
    }

    /// The offset `mode`'s prior is read under: its own once it has one, else its family's.
    fn offset(&self, mode: usize) -> f64 {
        self.rung_offset
            .get(mode)
            .copied()
            .flatten()
            .unwrap_or(self.family[usize::from(mode >= self.floor_modes)])
    }

    /// [`prior_p`](Self::prior_p) under a given offset.
    fn prior_p_at(&self, mode: usize, snr_db: f64, offset: f64) -> f64 {
        decode_probability(
            snr_db - offset - self.prior_margin_db,
            self.thresholds[mode],
            self.slope_db,
        )
    }

    /// The four channels' mean prior (the model's `_prior_p` with `prior_margin_db` `None`).
    fn mean_prior_p(&self, mode: usize, snr_db: f64) -> f64 {
        let offset = self.offset(mode);
        let penalties = self.penalties.get(mode).map_or(&[][..], |p| &p[..]);
        path_decode_probability(
            snr_db - offset,
            self.thresholds[mode],
            penalties,
            self.slope_db,
        )
    }

    /// The four channels' mean chance a frame at `mode` decodes at `snr_db`: what
    /// [`safe_first_mode`](Self::safe_first_mode) ranks the rungs by, for a station predicting
    /// what an air it is not running would carry (ADR-0147).
    #[must_use]
    pub fn path_prior(&self, mode: usize, snr_db: f64) -> f64 {
        self.mean_prior_p(mode, snr_db)
    }

    /// The families' offsets, `[floor, ordinary]`.
    #[must_use]
    pub const fn family_offsets(&self) -> [f64; 2] {
        self.family
    }

    /// A rung's account so far (zero for one never sent at).
    #[must_use]
    pub fn account(&self, mode: usize) -> Account {
        self.accounts
            .get(mode)
            .copied()
            .flatten()
            .unwrap_or_default()
    }

    /// The usable rungs, ascending.
    #[must_use]
    pub fn modes(&self) -> &[usize] {
        &self.modes
    }

    /// The rung to use: the one being tried, else the choice.
    #[must_use]
    pub fn recommend(&self) -> usize {
        self.probing.unwrap_or(self.modes[self.index])
    }

    /// The choice, whatever is being tried.
    #[must_use]
    pub fn choice(&self) -> usize {
        self.modes[self.index]
    }

    /// The rung being tried, if one is.
    #[must_use]
    pub const fn probing(&self) -> Option<usize> {
        self.probing
    }

    /// A transmission of this station's went unanswered (C1 at the sender): the choice steps
    /// down, as the engine steps its own (R9), to a rung the echo allows, and a try ends.
    pub fn silent(&mut self, steps: usize) {
        self.cancel_try();
        let to = self.index.saturating_sub(steps);
        self.index = (0..=to).rev().find(|&i| self.usable(i)).unwrap_or(0);
    }

    /// The smoothed SNR.
    #[must_use]
    pub const fn snr_db(&self) -> Option<f64> {
        self.smoothed_snr_db
    }

    /// The path's echo as the frames have read it, smoothed.
    #[must_use]
    pub const fn echo(&self) -> Option<f64> {
        self.echo
    }

    /// The threshold of a rung, if the table has one.
    #[must_use]
    pub fn threshold_db(&self, mode: usize) -> Option<f64> {
        self.thresholds.get(mode).copied()
    }

    /// Take an SNR reading and nothing else.
    pub fn observe_snr(&mut self, snr_db: Option<f64>) {
        if let Some(value) = snr_db {
            self.smoothed_snr_db = Some(
                self.smoothed_snr_db
                    .map_or(value, |prev| 0.7 * prev + 0.3 * value),
            );
        }
    }

    /// A burst's counts: only its SNR is read; a silent slot is no news.
    pub fn observe(&mut self, snr_db: Option<f64>) {
        self.observe_snr(snr_db);
    }

    fn usable(&self, index: usize) -> bool {
        index < self.modes.len() && !self.echo_out(index)
    }

    fn echo_out(&self, index: usize) -> bool {
        match (
            self.echo_limit.get(self.modes[index]).copied().flatten(),
            self.echo,
        ) {
            (Some(limit), Some(echo)) => echo > limit,
            _ => false,
        }
    }

    fn since(&self, mode: usize) -> f64 {
        self.since_probe.get(mode).copied().flatten().unwrap_or(0.0)
    }

    /// The air to let go by before trying `mode`: its wait, in full transmissions at `mode`
    /// (the model's `_wait_s`). Counted in transmissions of whatever was sent, it was six floor
    /// transmissions before a try of OFDM.
    #[allow(clippy::cast_precision_loss)]
    fn wait_s(&self, mode: usize) -> f64 {
        let n = self
            .burst_frames
            .get(mode)
            .copied()
            .unwrap_or(1)
            .min(TRY_FRAMES_EVERY);
        self.wait(mode) as f64 * (n as f64 * self.frame_s.get(mode).copied().unwrap_or(1.0))
    }

    fn wait(&self, mode: usize) -> usize {
        self.probe_wait
            .get(mode)
            .copied()
            .flatten()
            .unwrap_or(self.probe_every)
    }

    /// A transmission's data frames: each rung's account takes its frames, a try ends, and the
    /// recommendation is the best estimate around the current rung.
    pub fn observe_frames(&mut self, frames: &[FrameOutcome], snr_db: Option<f64>) {
        self.observe_snr(snr_db);
        if frames.is_empty() {
            return;
        }
        if self.family_gain_db != 0.0
            && let Some(snr) = self.smoothed_snr_db
        {
            for f in frames {
                if f.combined || f.mode >= self.thresholds.len() {
                    continue;
                }
                let slot = usize::from(f.mode >= self.floor_modes);
                let hit = if f.decoded { 1.0 } else { 0.0 };
                let own = self.offset(f.mode);
                let p_own = self.prior_p(f.mode, snr);
                self.rung_offset[f.mode] =
                    Some((own + self.family_gain_db * (p_own - hit)).clamp(-5.0, 20.0));
                let p = self.prior_p_at(f.mode, snr, self.family[slot]);
                let offset = self.family[slot] + self.family_gain_db * (p - hit);
                self.family[slot] = offset.clamp(-5.0, 20.0);
            }
        }
        let decay = 0.5_f64.powf(1.0 / self.half_life);
        #[allow(clippy::cast_precision_loss)]
        for f in frames {
            for (mode, old) in self.accounts.iter_mut().enumerate() {
                if mode == f.mode {
                    continue;
                }
                if let Some(old) = old {
                    // a rung's account ages with the air sent at any rung, in frames of its own
                    // (the model's `observe_frames`)
                    let aged = 0.5_f64.powf(f.air_s / (self.half_life * self.frame_s[mode]));
                    old.bytes *= aged;
                    old.air_s *= aged;
                    old.frames *= aged;
                }
            }
            let Some(slot) = self.accounts.get_mut(f.mode) else {
                continue;
            };
            let acc = slot.get_or_insert_with(Account::default);
            acc.bytes *= decay;
            acc.air_s *= decay;
            acc.frames *= decay;
            acc.air_s += f.air_s;
            acc.frames += 1.0;
            if f.decoded {
                acc.bytes += f.capacity as f64;
            }
        }
        self.judge_family(frames);
        let mut sent: Vec<usize> = frames.iter().map(|f| f.mode).collect();
        sent.sort_unstable();
        sent.dedup();
        let air = frames.iter().map(|f| f.air_s).sum::<f64>();
        for i in 0..self.modes.len() {
            let mode = self.modes[i];
            self.since_probe[mode] = Some(self.since(mode) + air);
        }
        let here = self.modes[self.index];
        let mut at_here = frames.iter().filter(|f| f.mode == here).peekable();
        let clean = at_here.peek().is_some() && at_here.all(|f| f.decoded && !f.combined);
        self.clean_at = clean.then_some(here);
        for &mode in &sent {
            // frames at a rung above, sent for another reason (a copy still at its first rung,
            // the Test's measurement): news of it, as a try would be
            if Some(mode) != self.probing
                && Some(mode) != self.judging
                && mode != here
                && mode > here
            {
                self.judge_try(mode);
            }
        }
        self.advance_try(frames);
        self.decide();
    }

    /// A transmission's frames for the try under way: a try sends its blocks, then (candidate A)
    /// waits for them to combine, then is judged (the model's tail of `observe_frames`).
    fn advance_try(&mut self, frames: &[FrameOutcome]) {
        if let Some(probe) = self.probing {
            self.probe_tries += 1;
            let at = frames.iter().filter(|f| f.mode == probe).count();
            let failed = frames
                .iter()
                .filter(|f| f.mode == probe && !f.decoded)
                .count();
            self.try_frames += at;
            self.open += failed;
            if self.try_over() {
                if self.try_resolve && self.try_frames > 0 && self.open > 0 {
                    self.judging = Some(probe);
                    self.blocks = self.try_frames;
                    self.judge_sends = self.try_frames;
                    self.judge_tries = 0;
                    self.probing = None;
                    self.probe_tries = 0;
                    self.try_frames = 0;
                } else {
                    self.end_probe(self.try_frames > 0);
                }
            }
        } else if let Some(judged) = self.judging {
            self.judge_tries += 1;
            self.judge_sends += frames.iter().filter(|f| f.mode == judged).count();
            let closed = frames
                .iter()
                .filter(|f| f.mode == judged && f.decoded)
                .count();
            self.open = self.open.saturating_sub(closed);
            if self.open == 0
                || self.judge_sends >= self.harq_copies.max(1) * self.blocks
                || self.judge_tries >= JUDGE_TRIES_MAX
            {
                self.cancel_try();
                self.conclude_try(judged);
            }
        }
    }

    /// A try is decided once its own frames outweigh the prior — more than `prior_frames` of
    /// them — or, a frame or none a transmission, after twice the transmissions that takes: one
    /// frame is a coin toss either way (the model's `_try_over`).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    const fn try_over(&self) -> bool {
        let enough = self.prior_frames as usize + 1;
        self.try_frames >= enough || self.probe_tries >= 2 * enough
    }

    const fn cancel_try(&mut self) {
        self.probing = None;
        self.probe_tries = 0;
        self.try_frames = 0;
        self.judging = None;
        self.open = 0;
    }

    fn end_probe(&mut self, measured: bool) {
        let Some(mode) = self.probing else {
            return;
        };
        self.cancel_try();
        if !measured {
            return;
        }
        self.conclude_try(mode);
    }

    /// A try's verdict: a try that delivered more moves there and tries the next at once.
    fn conclude_try(&mut self, mode: usize) {
        if self.judge_try(mode) {
            self.index = self
                .modes
                .iter()
                .position(|&m| m == mode)
                .unwrap_or(self.index);
            if self.usable(self.index + 1) {
                // a climb that works goes on: the rung above is tried at the next transmission
                let above = self.modes[self.index + 1];
                self.since_probe[above] = Some(self.wait_s(above));
            }
        }
    }

    /// What frames at `mode`, above the current rung, said: whether it now beats the current
    /// rung. If not, the next try of it waits twice as long.
    fn judge_try(&mut self, mode: usize) -> bool {
        let here = self.modes[self.index];
        if self.trace != 0 {
            eprintln!(
                "rr6 verdict {mode} vs {here}: {:.0} vs {:.0} B/s, wait {}",
                self.value(mode),
                self.value(here),
                self.wait(mode)
            );
        }
        if self.value(mode) > self.value(here) {
            self.probe_wait[mode] = Some(self.probe_every);
            return true;
        }
        let wait = self.wait(mode);
        self.probe_wait[mode] = Some(self.probe_wait_max.min(2 * wait));
        self.since_probe[mode] = Some(0.0);
        false
    }

    fn decide(&mut self) {
        let before = self.index;
        self.decide_inner();
        if self.trace != 0 && self.index != before {
            self.say("move", before);
        }
    }

    /// Rate review 6's trace, bench only: the move, every usable rung's value, account frames.
    fn say(&self, what: &str, before: usize) {
        use std::fmt::Write as _;
        let mut line = format!(
            "rr6 {what} {}->{} snr {:.1}",
            self.modes[before],
            self.modes[self.index],
            self.smoothed_snr_db.unwrap_or(f64::NAN)
        );
        for i in 0..self.modes.len() {
            let m = self.modes[i];
            let a = self.account(m);
            if a.frames > 0.05 || i + 1 >= self.index && i <= self.index + 1 {
                let _ = write!(
                    line,
                    " | {m}:{:.0}B/s f{:.1} b{:.0} a{:.1}",
                    self.value(m),
                    a.frames,
                    a.bytes,
                    a.air_s
                );
            }
        }
        eprintln!("{line}");
    }

    fn decide_inner(&mut self) {
        // down to any rung (the estimate of one never sent is the prior); up only to a rung
        // whose own frames outweigh its prior — a try's, or frames the sender put there itself
        let mut best: Option<(usize, f64)> = None;
        for i in 0..self.modes.len() {
            if !self.usable(i) {
                continue;
            }
            if i > self.index && self.account(self.modes[i]).frames <= self.prior_frames {
                continue;
            }
            let value = self.value(self.modes[i]);
            if best.is_none_or(|(_, b)| value > b) {
                best = Some((i, value));
            }
        }
        let Some((index, _)) = best else {
            self.index = 0;
            self.cancel_try();
            return;
        };
        self.index = index;
        let up = self.index + 1;
        if let Some(judged) = self.judging {
            if !(self.usable(up) && self.modes[up] == judged) {
                self.cancel_try(); // the choice moved from under the try
            }
            return;
        }
        if let Some(probe) = self.probing {
            if !(self.usable(up) && self.modes[up] == probe) {
                self.cancel_try(); // the choice moved from under the try
            }
            return;
        }
        if !self.usable(up) {
            return;
        }
        let mode = self.modes[up];
        if self.priced(mode, self.lossless(mode)) <= self.value(self.modes[self.index]) {
            return;
        }
        let waited = self.since(mode) >= self.wait_s(mode) - WAIT_TOLERANCE_S;
        if waited || self.clean_climb(mode) {
            self.probing = Some(mode);
            self.since_probe[mode] = Some(0.0);
            if self.trace != 0 {
                eprintln!("rr6 try {mode} from {}", self.modes[self.index]);
            }
        }
    }

    /// Whether the rung above, `mode`, is tried without its wait: of the current rung's family,
    /// rated above the current rung, no try of it failed since it last carried, and every frame
    /// of the last transmission at the current rung decoded alone (the model's `_clean_climb`).
    fn clean_climb(&self, mode: usize) -> bool {
        let here = self.modes[self.index];
        self.clean_at == Some(here)
            && (mode < self.floor_modes) == (here < self.floor_modes)
            && self.wait(mode) == self.probe_every
            && self.value(mode) > self.value(here)
    }

    /// A frame's echo reading (ADR-0087): a try of a rung it rules out ends, and a choice it
    /// rules out goes to the best estimate below that it allows.
    pub fn observe_echo(&mut self, share: Option<f64>, snr_db: f64) {
        let Some(share) = share else {
            return;
        };
        if snr_db < self.echo_min_snr_db {
            return;
        }
        let w = self.echo_weight;
        self.echo = Some(self.echo.map_or(share, |prev| (1.0 - w) * prev + w * share));
        if let Some(probe) = self.probing.or(self.judging)
            && let Some(at) = self.modes.iter().position(|&m| m == probe)
            && self.echo_out(at)
        {
            self.cancel_try();
        }
        if self.echo_out(self.index) {
            let mut best: Option<(usize, f64)> = None;
            for i in 0..self.index {
                if !self.usable(i) {
                    continue;
                }
                let value = self.value(self.modes[i]);
                if best.is_none_or(|(_, b)| value > b) {
                    best = Some((i, value));
                }
            }
            self.index = best.map_or(0, |(i, _)| i);
        }
    }

    /// The rung a session starts at from one reading, no steps in hand: the optimistic prior's
    /// best. (A cautious start, by the four fading channels' mean, was rejected on the harness
    /// and deleted: `04-results.md` §3.6.)
    #[must_use]
    pub fn first_mode(&self, snr_db: f64) -> usize {
        let mut best: Option<(usize, f64)> = None;
        for i in 0..self.modes.len() {
            if self.echo_out(i) {
                continue;
            }
            let value = self.priced(self.modes[i], self.estimate_at(self.modes[i], Some(snr_db)));
            if best.is_none_or(|(_, b)| value > b) {
                best = Some((i, value));
            }
        }
        self.modes[best.map_or(0, |(i, _)| i)]
    }

    /// The best rung by the four channels' mean prior at `snr_db`, never above
    /// [`first_mode`](Self::first_mode)'s: what the master sizes a slave's first room by
    /// (ADR-0144). ADR-0128 proposed it as every session's first rung; ADR-0145 closed that, and
    /// a session starts at `first_mode` (the model's `safe_first_mode`).
    #[must_use]
    pub fn safe_first_mode(&self, snr_db: f64) -> usize {
        let mut best: Option<(usize, f64)> = None;
        for i in 0..self.modes.len() {
            if self.echo_out(i) {
                continue;
            }
            let mode = self.modes[i];
            let cap = self.capacity.get(mode).copied().unwrap_or(0);
            let air = self.frame_s.get(mode).copied().unwrap_or(1.0);
            #[allow(clippy::cast_precision_loss)]
            let prior = cap as f64 * self.delivery(mode, snr_db, true);
            let acc = self.account(mode);
            let w = self.prior_frames;
            let value = self.priced(mode, (acc.bytes + w * prior) / (acc.air_s + w * air));
            if best.is_none_or(|(_, b)| value > b) {
                best = Some((i, value));
            }
        }
        self.modes[best.map_or(0, |(i, _)| i)].min(self.first_mode(snr_db))
    }

    /// Start from the connect frame's reading, before anything has been observed.
    pub fn seed(&mut self, snr_db: f64) {
        if self.smoothed_snr_db.is_some() {
            return;
        }
        self.smoothed_snr_db = Some(snr_db);
        let first = self.first_mode(snr_db);
        self.index = self.modes.iter().position(|&m| m == first).unwrap_or(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prior_passes_ninety_per_cent_at_the_threshold() {
        assert!((decode_probability(-3.2, -3.2, 0.5) - 0.9).abs() < 1e-12);
        assert!(decode_probability(-6.2, -3.2, 0.5) < 0.05);
        assert!(decode_probability(0.0, -3.2, 0.5) > 0.99);
        assert!(decode_probability(-50.0, -3.2, 0.5).abs() < f64::MIN_POSITIVE);
    }

    /// A step down after silence passes the rungs the echo rules out, as the model's does.
    #[test]
    fn a_silent_step_lands_on_a_rung_the_echo_allows() {
        let payload = [10, 20, 30, 40, 50, 60];
        let limit = [None, None, None, Some(0.0038), Some(0.0038), None];
        let mut ctl = RateController::for_table(
            &[-10.0, -8.0, -6.0, -4.0, -2.0, 0.0],
            &payload,
            &payload,
            &[1.0; 6],
            5,
            &limit,
        );
        assert_eq!(ctl.modes(), &[0, 1, 2, 3, 4, 5]);
        ctl.observe_echo(Some(0.012), 0.0);
        ctl.index = 5;
        ctl.silent(1);
        assert_eq!(ctl.recommend(), 2);
        ctl.echo = None;
        ctl.index = 5;
        ctl.silent(1);
        assert_eq!(ctl.recommend(), 4);
    }

    /// D3 (ADR-0099 §2.3): OFDM frames that delivered nothing refuse the family once the
    /// choice is a floor rung; an OFDM frame that delivers lifts it; an echo over every OFDM
    /// rung's limit refuses it whatever the choice. The model's `test_d3_*`.
    #[test]
    fn d3_refuses_the_ofdm_family_by_outcomes_and_by_the_echo() {
        let payload = [10, 20, 30, 40, 50, 60];
        let limit = [None, None, None, Some(0.004), Some(0.004), Some(0.004)];
        let mut ctl = RateController::for_table(
            &[-10.0, -8.0, -6.0, -4.0, -2.0, 0.0],
            &payload,
            &payload,
            &[1.0; 6],
            3,
            &limit,
        );
        let frames = |mode: usize, decoded: bool| {
            vec![
                FrameOutcome {
                    mode,
                    air_s: 1.0,
                    capacity: payload[mode],
                    detected: true,
                    decoded,
                    combined: false,
                };
                3
            ]
        };
        ctl.seed(6.0);
        ctl.observe_frames(&frames(4, false), Some(6.0));
        ctl.index = 2;
        assert!(ctl.refuses(3) && ctl.refuses(5) && !ctl.refuses(2));
        ctl.index = 4;
        assert!(!ctl.refuses(4), "the choice on OFDM refuses nothing");
        ctl.observe_frames(&frames(3, true), Some(6.0));
        ctl.index = 2;
        assert!(!ctl.refuses(4), "an OFDM frame that delivers lifts it");
        ctl.observe_echo(Some(0.012), 6.0);
        assert!(ctl.refuses(5), "an echo over every OFDM rung's limit");
    }

    /// Rate review 6's candidates (bench only, `03-candidates.md`): A reads a try once its
    /// blocks have combined, where today's reads three failed first copies and doubles the
    /// wait; B rates a rung whose first copies seldom decode by what its copies deliver.
    #[test]
    fn rate_review_six_candidates_read_a_try_after_combining_and_count_copies() {
        let payload = [10, 20, 30, 90, 100, 110];
        let table = |bits: u8| {
            let mut ctl = RateController::for_table(
                &[-10.0, -8.0, -6.0, 4.0, 6.0, 8.0],
                &payload,
                &payload,
                &[1.0; 6],
                0,
                &[None; 6],
            )
            .with_review(bits, 4);
            ctl.seed(0.0);
            ctl.index = 2;
            ctl.probing = Some(3);
            ctl
        };
        let frame = |mode: usize, decoded: bool| FrameOutcome {
            mode,
            air_s: 1.0,
            capacity: payload[mode],
            detected: true,
            decoded,
            combined: false,
        };
        let mut today = table(0);
        let mut a = table(1);
        for _ in 0..3 {
            let first = [frame(2, true), frame(3, false)];
            today.observe_frames(&first, Some(0.0));
            a.observe_frames(&first, Some(0.0));
        }
        assert_eq!(today.wait(3), 12, "today's try is lost on its first copies");
        assert_eq!(a.judging, Some(3), "A waits for the try's blocks");
        assert_eq!(a.wait(3), 6);
        assert_eq!(
            a.probing(),
            None,
            "no new block goes at the tried rung while it waits"
        );
        for _ in 0..3 {
            a.observe_frames(&[frame(2, true), frame(3, true)], Some(0.0));
        }
        assert_eq!(a.judging, None);
        assert_eq!(a.choice(), 3, "the copies delivered: A's verdict moves up");
        let b = table(2);
        let one = table(0);
        assert!(
            b.estimate(4) > 2.0 * one.estimate(4),
            "B: {} against {}",
            b.estimate(4),
            one.estimate(4)
        );
        assert!(
            (b.estimate(0) - one.estimate(0)).abs() < 1e-6,
            "a rung one copy carries"
        );
    }
}
