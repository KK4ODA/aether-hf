// SPDX-License-Identifier: MIT OR Apache-2.0
//! One direction of IONOS SIM for the channel server (`tools/channel_server.py`, a path with
//! `ionos = "MPG"`): ARSFI's Appendix A asks for the open-source port of the firmware,
//! `ion_dsp::ionos`, run at its own 44.1 kHz with its 3 kHz setting.
//!
//! ionos-stream --mode MPG --seed 7 [--noise POWER] [--paths 2] [--block 960]
//!
//! Lockstep on stdin and stdout, 48 kHz mono `f32` little-endian. Each block in is `block`
//! samples of the sender's audio; each block out is `2 × block` samples: the faded signal with
//! no noise, then the noise alone, both a fixed `DELAY` behind. The caller adds them, and
//! measures each apart, which is how A2 measures S:N (the signal with the noise disabled, the
//! noise with the signal muted). The noise comes from a second box of the same firmware fed
//! silence: its paths give nothing, so what comes out is the firmware's noise through the same
//! 3 kHz low-pass. `--noise` is its power in that 3 kHz band, in full-scale units squared;
//! without it there is none.

use std::collections::VecDeque;
use std::io::{self, Read, Write};

use ion_dsp::ionos::{Ionos, Mode, SIM_RATE, StreamResampler};

const RATE: u32 = 48_000;
/// Output delay at 48 kHz: covers both resamplers' half filters with room to spare (40 ms, as
/// the upstream `ionos_pipe` example).
const DELAY: usize = 1_920;

struct Stage {
    up: StreamResampler,
    box_: Ionos,
    down: StreamResampler,
    out: VecDeque<f32>,
}

impl Stage {
    fn new(mode: Mode, paths: usize, seed: u64) -> Self {
        Self {
            up: StreamResampler::new(RATE, SIM_RATE as u32),
            box_: Ionos::new(mode, paths, 3000, seed),
            down: StreamResampler::new(SIM_RATE as u32, RATE),
            out: std::iter::repeat_n(0.0, DELAY).collect(),
        }
    }

    fn run(&mut self, x: &[f32], noise: Option<(f32, f32)>, y: &mut [f32]) {
        let sim_in = self.up.push(x);
        let sim_out = self.box_.process_sim(&sim_in, noise);
        self.out.extend(self.down.push(&sim_out));
        for v in y.iter_mut() {
            *v = self.out.pop_front().expect("the IONOS stream ran dry");
        }
    }
}

fn arg<T: std::str::FromStr>(args: &[String], k: &str) -> Option<T> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let name: String = arg(&args, "--mode").unwrap_or_else(|| "WGN".into());
    let mode = *Mode::ALL
        .iter()
        .find(|m| m.name().eq_ignore_ascii_case(&name))
        .expect("--mode WGN, MPG, MPM, MPP or MPD");
    let paths: usize = arg(&args, "--paths").unwrap_or(2);
    let seed: u64 = arg(&args, "--seed").unwrap_or(1);
    let block: usize = arg(&args, "--block").unwrap_or(960);
    // the firmware's noise is set as (reference power, S:N); a reference of the wanted noise
    // power and an S:N of 0 dB gives that power in 3 kHz
    let noise: Option<(f32, f32)> = arg::<f32>(&args, "--noise").map(|p| (p, 0.0));
    let mut signal = Stage::new(mode, paths, seed);
    let mut floor = Stage::new(mode, paths, seed ^ 0x6E6F_6973_65);
    let silence = vec![0.0f32; block];

    let mut stdin = io::stdin().lock();
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    let mut raw = vec![0u8; 4 * block];
    let mut x = vec![0.0f32; block];
    let mut y = vec![0.0f32; block];
    let mut n = vec![0.0f32; block];
    let mut out = vec![0u8; 8 * block];
    while stdin.read_exact(&mut raw).is_ok() {
        for (v, b) in x.iter_mut().zip(raw.as_chunks::<4>().0) {
            *v = f32::from_le_bytes(*b);
        }
        signal.run(&x, None, &mut y);
        floor.run(&silence, noise, &mut n);
        for (b, v) in out.as_chunks_mut::<4>().0.iter_mut().zip(y.iter().chain(&n)) {
            *b = v.to_le_bytes();
        }
        if stdout.write_all(&out).and_then(|()| stdout.flush()).is_err() {
            break;
        }
    }
}
