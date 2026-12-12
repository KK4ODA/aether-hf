//! Counts the frames the receiver decodes in a recording: `count_frames RATE FILE`, the file
//! raw little-endian `f64` samples. The K1 bench (ADR-0125) runs it on the WA8LMF test tracks.

use aether_packet::afsk::Receiver;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, rate, path] = args.as_slice() else {
        eprintln!("usage: count_frames RATE FILE");
        std::process::exit(2);
    };
    let rate: u32 = rate.parse().expect("a rate");
    let raw = std::fs::read(path).expect("the file");
    let audio: Vec<f64> = raw
        .chunks_exact(8)
        .map(|c| f64::from_le_bytes(c.try_into().expect("eight bytes")))
        .collect();
    let mut rx = Receiver::new(rate).expect("a rate the receiver takes");
    let started = std::time::Instant::now();
    let heard: usize = audio.chunks(960).map(|block| rx.push(block).len()).sum();
    #[allow(clippy::cast_precision_loss)]
    let seconds = audio.len() as f64 / f64::from(rate);
    println!(
        "{heard} frames in {seconds:.0} s of audio, decoded in {:.1} s",
        started.elapsed().as_secs_f64()
    );
}
