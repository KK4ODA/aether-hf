// SPDX-License-Identifier: MIT OR Apache-2.0
//! The decode budget of an FM frame on this machine (ADR-0119 §2.2): how long the receiver
//! takes from a frame's last sample to its payload, at each rung, one frame at a time.
//!
//! `cargo run --release -p aether-phy-fm --example decode_time [trials]`
//!
//! The time is the detector over the frame's audio, the receiver at the detection and the
//! decoder, with the frame 2 dB over its rung's 10 % point so the decoder iterates as it does
//! on a weak path. Prints each rung's median and worst time in milliseconds.

use std::time::Instant;

use aether_phy_fm::FS;
use aether_phy_fm::coding::{Codeword, FRAME_BLOCKS, FrameWord, LADDER};
use aether_phy_fm::detect;
use aether_phy_fm::params::VOICE_FRAMES;
use aether_phy_fm::scfde::ScFde;

/// `SplitMix64`, for noise without a dependency.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn uniform(&mut self) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        let u = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        u
    }

    fn normal(&mut self) -> f64 {
        let u = self.uniform().max(1e-300);
        let v = self.uniform();
        (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
    }
}

/// Each rung's 10 % point in dB of the noise added in a band as wide as the symbol rate
/// (`tools/fm_ladder_bench.py`), rounded.
const POINTS: [f64; 10] = [-2.5, 3.0, 4.5, 8.0, 12.0, 13.0, 17.0, 18.5, 22.0, 24.0];

fn main() {
    let trials: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(20);
    let sc = ScFde::new(VOICE_FRAMES).expect("whole-number ratios");
    let data = VOICE_FRAMES.data();
    let mut draw = Draw(7);
    println!("rung  name           median_ms  worst_ms  decoded");
    for (k, rung) in LADDER.iter().enumerate() {
        let cw = Codeword::frame(*rung, data).expect("a frame's codeword");
        let word = FrameWord {
            rung: Some(k),
            copy: 0,
            following: 0,
            relay: false,
        }
        .value();
        let snr = POINTS[k] + 2.0;
        let sigma = ((FS / 2.0) / VOICE_FRAMES.rate * 10f64.powf(-snr / 10.0)).sqrt();
        let mut times = Vec::new();
        let mut decoded = 0;
        for _ in 0..trials {
            #[allow(clippy::cast_possible_truncation)]
            let payload: Vec<u8> = (0..cw.payload_bytes()).map(|_| draw.next() as u8).collect();
            let s = cw.encode(&payload, 0).expect("encodes");
            let blocks = vec![s[..data].to_vec(), s[data..].to_vec()];
            let audio = sc.audio(&blocks, Some(word));
            let lead = 2400;
            let mut x = vec![0.0; lead];
            x.extend_from_slice(&audio);
            x.extend(std::iter::repeat_n(0.0, 2400));
            for v in &mut x {
                *v += sigma * draw.normal();
            }
            let t0 = Instant::now();
            let found = detect::detect(&sc, &x, detect::THRESHOLD);
            let ok = found.first().and_then(|d| {
                let r = sc.receive(&x, d.start, FRAME_BLOCKS)?;
                let symbols: Vec<_> = r.symbols.concat();
                let noise: Vec<f64> = r
                    .noise_var
                    .iter()
                    .flat_map(|&v| std::iter::repeat_n(v, data))
                    .collect();
                cw.decode(&symbols, &noise, 0).ok().flatten()
            });
            times.push(t0.elapsed().as_secs_f64() * 1e3);
            decoded += usize::from(ok.as_deref() == Some(&payload[..]));
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{k:4}  {:13}  {:9.1}  {:8.1}  {decoded}/{trials}",
            rung.name(),
            times[times.len() / 2],
            times[times.len() - 1]
        );
    }
}
