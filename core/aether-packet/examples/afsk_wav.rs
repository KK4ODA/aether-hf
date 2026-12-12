// SPDX-License-Identifier: MIT OR Apache-2.0
//! `afsk_wav FILE COUNT`: COUNT UI frames, each its own transmission with a second of silence
//! after it, as a 48 kHz 16-bit mono WAV, for a packet decoder of another make to read (ADR-0125
//! stage P-b: Dire Wolf's `atest` is the instrument).

use std::io::Write;

use aether_packet::{afsk, ax25};

const RATE: u32 = 48_000;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (Some(path), Some(count)) = (
        args.get(1),
        args.get(2).and_then(|c| c.parse::<usize>().ok()),
    ) else {
        eprintln!("usage: afsk_wav FILE COUNT");
        std::process::exit(2);
    };
    let mut samples: Vec<i16> = Vec::new();
    for n in 0..count {
        let info = format!(">Aether packet test frame {n:04} {}", "x".repeat(n % 200));
        let frame =
            ax25::ui_frame("W4ODA-7", "APZAET", info.as_bytes(), &["WIDE1-1"]).expect("a frame");
        let audio = afsk::modulate(&[frame], RATE, 45, 3, 0.5);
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
