// SPDX-License-Identifier: MIT OR Apache-2.0
//! The 500 Hz part's grid twins (docs/research/weak-signal/02-overhead.md §16): with
//! `AETHER_LAYOUT` naming `d12` and `narrow`, 500 Hz rungs 5 to 14 have a twin on the narrow grid
//! carrying more bytes; every rung and twin comes back named, at its own rung, and decoded on a
//! clean path, and the Doppler pick is read on the 500 Hz air too. Off, there are no twins.
//!
//! `AETHER_LAYOUT=d12,narrow cargo test --release -p aether-phy --test study_narrow_grid --
//! --nocapture` tries the twins.

use aether_phy::Modem;
use aether_phy::waveform::NARROW_500;

#[test]
fn the_narrow_grid_round_trips_and_names_its_frames() {
    let on = aether_phy::modes::layout_switch() && aether_phy::bench::narrow_switch();
    let mut modem = Modem::new(NARROW_500, false);
    let air = modem.air();
    assert_eq!(air.grid_twins().len(), if on { 12 } else { 0 });
    assert_eq!(air.n_rungs(), if on { 17 } else { 15 });
    let mut cases: Vec<(usize, Option<aether_phy::Mode>)> = (5..=14).map(|r| (r, None)).collect();
    cases.extend((5..air.n_rungs()).filter_map(|r| air.grid_twin(r).map(|m| (r, Some(m)))));
    for (rung, twin) in cases {
        let bytes = match twin {
            Some(mode) => mode.payload_bytes(&air.grid_layout()),
            None => air.rung(rung).payload_bytes(),
        };
        println!("rung {rung}: {bytes} B on {}", if twin.is_some() { "narrow grid" } else { "long" });
        let payload: Vec<u8> = (0..bytes).map(|i| (i * 31 + rung) as u8).collect();
        for follows in [0u8, 3] {
            let burst = match twin {
                Some(mode) => modem.data_burst_following(&payload, mode, 0, follows),
                None => modem.rung_burst_following(&payload, rung, 0, follows),
            }
            .expect("burst");
            let mut buffer = vec![(0.0, 0.0); 700];
            buffer.extend(burst);
            buffer.extend(std::iter::repeat_n((0.0, 0.0), 1200));
            let decoded = modem.decode_buffer(&buffer, 2);
            assert_eq!(decoded.len(), 1, "rung {rung} twin {}", twin.is_some());
            assert_eq!(decoded[0].payload.as_deref(), Some(payload.as_slice()), "rung {rung}");
            assert_eq!(decoded[0].frame.rung(&air), Some(rung));
            assert_eq!(decoded[0].frame.follows(), Some(follows), "rung {rung}");
            assert_eq!(decoded[0].frame.grid(&air), twin.is_some(), "rung {rung}");
            let long = !decoded[0].frame.is_tone() && twin.is_none();
            assert_eq!(decoded[0].frame.doppler_hz().is_some(), on && long, "rung {rung}");
        }
    }
}
