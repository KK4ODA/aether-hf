// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bench-only (02-overhead.md §16, P5): the 500 Hz grid rungs' baseband bursts, written for
//! `tools/make_occupancy.py`'s measure. Runs only with `P5_DUMP` set to a directory.
use aether_phy::Modem;
use aether_phy::waveform::NARROW_500;

#[test]
fn dump_the_grid_rungs() {
    let Ok(dir) = std::env::var("P5_DUMP") else { return };
    let mut modem = Modem::new(NARROW_500, false);
    let air = modem.air();
    let mut seed = 1u64;
    let mut byte = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 56) as u8
    };
    for rung in 5usize..=16 {
        for (name, twin) in [("long", None), ("grid", air.grid_twin(rung))] {
            if name == "long" && rung > 14 {
                continue;
            }
            let mut out = Vec::new();
            for rv in 0..8u8 {
                let bytes = match twin {
                    Some(m) => m.payload_bytes(&air.grid_layout()),
                    None => air.rung(rung).payload_bytes(),
                };
                let payload: Vec<u8> = (0..bytes).map(|_| byte()).collect();
                let burst = match twin {
                    Some(m) => modem.data_burst_following(&payload, m, rv % 4, 0),
                    None => modem.rung_burst(&payload, rung, rv % 4),
                }
                .expect("burst");
                out.extend(burst);
            }
            let text: String = out.iter().map(|(a, b)| format!("{a} {b}\n")).collect();
            std::fs::write(format!("{dir}/r{rung}-{name}.txt"), text).expect("write");
        }
    }
}
