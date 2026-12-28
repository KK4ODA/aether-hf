// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bench-only switches of the weak-signal study 3 (`docs/research/weak-signal/03-reply.md` §9).
//!
//! `AETHER_WS3` holds a comma-separated list of tokens, read once. Unset, nothing here changes
//! anything. `r1`: the 2 300 Hz air's floor control frame is [`R1`]. `l16`: a fast session's
//! largest room is 16 frames (read by `aether-link`). Never in a release.

use std::sync::OnceLock;

use crate::tone::ToneKind;

fn tokens() -> &'static [String] {
    static TOKENS: OnceLock<Vec<String>> = OnceLock::new();
    TOKENS.get_or_init(|| {
        std::env::var("AETHER_WS3")
            .unwrap_or_default()
            .split(',')
            .map(|t| t.trim().to_ascii_lowercase())
            .filter(|t| !t.is_empty())
            .collect()
    })
}

/// Whether the study's switch names `token`.
#[must_use]
pub fn ws3(token: &str) -> bool {
    tokens().iter().any(|t| t == token)
}

/// Study 3's R1: the floor's control frame with its data at the fast kinds' 100 Bd, 1.52 s.
/// Its sync pattern is the 500 Hz air's pattern 25, which the 2 300 Hz detector never looks for.
pub static R1: ToneKind = ToneKind {
    name: "tone100-control",
    payload_bytes: 7,
    data_symbols: 56,
    patterns: &[25],
    control: true,
    data_symbol_samples: 80,
    data_ramp_samples: 8,
    data_tones: 16,
};
