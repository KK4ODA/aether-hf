// SPDX-License-Identifier: MIT OR Apache-2.0
//! `afsk_wav FILE COUNT [il2p|fx25]`: COUNT UI frames, each its own transmission with a second of
//! silence after it, as a 48 kHz 16-bit mono WAV, for a packet decoder of another make to read
//! (ADR-0125 stage P-b: Dire Wolf's `atest` is the instrument). With `il2p` the frames go in IL2P
//! with its trailing CRC, every other one with a digipeater (so type 0 and type 1 headers both
//! go). With `fx25` they go in FX.25 blocks, the check bytes taking 16, 32 and 64 in turn; the
//! longest frames fit no block with 64 and go as plain AX.25.

use std::io::Write;

use aether_packet::{afsk, ax25};

const RATE: u32 = 48_000;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (Some(path), Some(count)) = (
        args.get(1),
        args.get(2).and_then(|c| c.parse::<usize>().ok()),
    ) else {
        eprintln!("usage: afsk_wav FILE COUNT [il2p|fx25]");
        std::process::exit(2);
    };
    let il2p = args.get(3).is_some_and(|a| a == "il2p");
    let fx25 = args.get(3).is_some_and(|a| a == "fx25");
    let mut samples: Vec<i16> = Vec::new();
    for n in 0..count {
        let info = format!(">Aether packet test frame {n:04} {}", "x".repeat(n % 200));
        let via: &[&str] = if il2p && n % 2 == 1 {
            &[]
        } else {
            &["WIDE1-1"]
        };
        let frame = ax25::ui_frame("W4ODA-7", "APZAET", info.as_bytes(), via).expect("a frame");
        let audio = if fx25 {
            let check = aether_packet::fx25::CHECKS[n % 3];
            afsk::modulate_fx25(&[frame], RATE, 32, 3, check, 0.5).expect("a check FX.25 sends")
        } else if il2p {
            afsk::modulate_il2p(&[frame], RATE, 64, true, 0.5).expect("a frame IL2P carries")
        } else {
            afsk::modulate(&[frame], RATE, 45, 3, 0.5)
        };
        #[allow(clippy::cast_possible_truncation)]
        samples.extend(audio.iter().map(|s| (s * 32767.0).round() as i16));
        samples.extend(std::iter::repeat_n(0, RATE as usize));
    }
    let data_len = u32::try_from(samples.len() * 2).expect("under 4 GB");
    let mut out = std::fs::File::create(path)?;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + data_len).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&RATE.to_le_bytes())?;
    out.write_all(&(RATE * 2).to_le_bytes())?;
    out.write_all(&2u16.to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&data_len.to_le_bytes())?;
    for s in samples {
        out.write_all(&s.to_le_bytes())?;
    }
    Ok(())
}
