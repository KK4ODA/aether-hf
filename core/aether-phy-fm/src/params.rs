//! The SC-FDE numerology (ADR-0116 §8.1; the model's `ScFdeParams`).

/// One symbol rate's numbers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScFdeParams {
    /// Symbol rate, Bd.
    pub rate: f64,
    /// The carrier, Hz.
    pub centre_hz: f64,
    /// The root-raised-cosine roll-off.
    pub alpha: f64,
    /// Block length in symbols, the unique word included.
    pub n: usize,
    /// The unique word's length: each block's cyclic prefix and pilot.
    pub guard: usize,
    /// Length of each of the preamble's two repeated sync sequences.
    pub sync: usize,
    /// Length of the frame word after the preamble (ADR-0116 §8.2), symbols; 0 for none.
    pub word: usize,
}

impl ScFdeParams {
    /// Data symbols a block.
    #[must_use]
    pub fn data(&self) -> usize {
        self.n - self.guard
    }

    /// Symbols the frame word's block takes, its unique word included (0 without a word).
    #[must_use]
    pub fn word_block(&self) -> usize {
        if self.word == 0 {
            0
        } else {
            self.word + self.guard
        }
    }

    /// A block's length, seconds.
    #[must_use]
    pub fn block_s(&self) -> f64 {
        self.n as f64 / self.rate
    }

    /// The preamble's length (prefix, two syncs, the first unique word), seconds.
    #[must_use]
    pub fn preamble_s(&self) -> f64 {
        (2 * self.guard + 2 * self.sync) as f64 / self.rate
    }
}

/// 2 000 Bd at 1 650 Hz: the voice-path numerology every station runs (ADR-0116 §8.1).
pub const VOICE: ScFdeParams = ScFdeParams {
    rate: 2000.0,
    centre_hz: 1650.0,
    alpha: 0.2,
    n: 512,
    guard: 32,
    sync: 64,
    word: 0,
};

/// [`VOICE`] with the frame word: what the FM link sends (ADR-0116 §8.2).
pub const VOICE_FRAMES: ScFdeParams = ScFdeParams { word: 64, ..VOICE };

/// 1 600 Bd, for a narrow audio path (ADR-0119 §2.3: offered later, per path).
pub const NARROW: ScFdeParams = ScFdeParams {
    rate: 1600.0,
    ..VOICE
};

/// 4 000 Bd at 2 700 Hz, for a flat (data port) path.
pub const FLAT: ScFdeParams = ScFdeParams {
    rate: 4000.0,
    centre_hz: 2700.0,
    ..VOICE
};
