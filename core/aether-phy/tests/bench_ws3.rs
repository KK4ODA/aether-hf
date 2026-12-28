// SPDX-License-Identifier: MIT OR Apache-2.0
//! Study 3's R1 (bench only): with `AETHER_WS3=r1` the 2 300 Hz air's floor control frame is
//! 1.52 s long and comes back whole; the 500 Hz air keeps its own. Run with the variable set:
//! `AETHER_WS3=r1 cargo test --release -p aether-phy --test bench_ws3 -- --ignored`.

use aether_phy::{
    modem::Modem,
    waveform::{NARROW_500, WIDE_2300},
};

#[test]
#[ignore = "needs AETHER_WS3=r1"]
fn r1_replaces_the_wide_floor_control_frame() {
    assert!(aether_phy::bench::ws3("r1"), "run with AETHER_WS3=r1");
    let mut modem = Modem::new(WIDE_2300, true);
    let kind = modem.air().tone_control();
    assert_eq!(kind.name, "tone100-control");
    assert!(
        (kind.duration_s() - 1.52).abs() < 1e-9,
        "{}",
        kind.duration_s()
    );
    let payload = [0x41, 0x7e, 0x03, 0x99, 0x00, 0xc5, 0x12];
    let burst = modem.control_burst_of(&payload, 0, true).expect("burst");
    let mut buffer = vec![(0.0, 0.0); 4000];
    buffer.extend(burst);
    buffer.extend(vec![(0.0, 0.0); 4000]);
    let frames = modem.decode_buffer(&buffer, 4);
    assert_eq!(frames.len(), 1, "one frame");
    assert!(frames[0].frame.is_control());
    assert_eq!(frames[0].payload.as_deref(), Some(&payload[..]));
    let narrow = Modem::new(NARROW_500, true);
    assert_eq!(narrow.air().tone_control().name, "tone-control");
}
