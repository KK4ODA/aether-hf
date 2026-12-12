//! Aether FM physical layer (ADR-0116 §8.1).
//!
//! The production port of `model/aether_model/fm/waveform.py` (candidate A, SC-FDE),
//! `fm/coding.py` and `fm/detect.py`. The Python model is the specification (ADR-0001);
//! `tests/model_vectors.rs` checks this crate against vectors the model generates
//! (`tools/make_fm_vectors.py`). Integer things (codewords' bits, the interleaver, bit labels,
//! payload sizes) are bit-exact; the DSP agrees to a stated tolerance.
//!
//! # What is here
//!
//! - [`params`]: the numerology (2 000 Bd, roll-off 0.2, 512-symbol blocks, a 32-symbol unique
//!   word, two 64-symbol sync sequences) and the other symbol rates a call may offer.
//! - [`coding`]: TS 38.211 constellations with π/2-BPSK and 256-QAM, the ladder, and one NR
//!   LDPC codeword a frame of two blocks.
//! - [`scfde`]: the transmitter (symbols to 48 kHz audio) and the receiver (timing, clock,
//!   channel, noise, MMSE equalisation).
//! - [`detect`]: the preamble detector.
//! - [`control`]: the control frame's air bytes (the callsign, the level's report and Δ).
//! - [`level`]: the level's calibration (ADR-0117): Stage 1's judgement and Stage 2's loop.
//! - [`ladder`]: Stage 1's ladder on the air: its training signal and the far station's
//!   measurement of each step.

// the model's names (z, y, h, w, p, …) are kept, so the port reads line for line against it
#![allow(clippy::many_single_char_names)]

pub mod coding;
pub mod control;
pub mod detect;
pub mod ladder;
pub mod level;
pub mod numeric;
pub mod params;
pub mod scfde;

pub use rustfft::num_complex::Complex64;

/// The audio sample rate everything here runs at, Hz.
pub const FS: f64 = 48_000.0;
