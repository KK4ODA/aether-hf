// SPDX-License-Identifier: MIT OR Apache-2.0
//! The advice's evidence over a recording (`aetherd --advice-trace`, ADR-0147).
//!
//! A live station reads whether a 500 Hz session would carry its reception better from the
//! session's gaps, the other station's data frames and the readings of its frames
//! ([`crate::advice`]). This feeds a recording through the same [`Advice`] the way the station
//! feeds it: the audio in 20 ms blocks, no gap while the sidecar says the transmitter was keyed
//! or the station deaf to its own tail, every frame's span when the station reported it, and
//! while a 2 300 Hz session was up the data frames, the noise under the fast tone frames' data
//! tones and the readings. It prints the numbers every
//! [`READING_EVERY_S`](crate::advice::READING_EVERY_S) and the advice where the station gives it.
//! A sidecar written before the station kept the tones' noise (beta.196) has it read again from
//! the audio by the replay's receiver.

use std::path::Path;

use serde_json::Value;

use crate::advice::Advice;
use crate::busy_trace::deaf_at;
use crate::record::read_wav;
use crate::replay::Expectation;
use crate::station::{params_for, trusted_measurement};

/// The audio a live station hands over at a time: 20 ms, as the daemon's loop does.
const FEED_S: f64 = 0.02;

/// The trace of one recording, a line each.
///
/// # Errors
/// If the files cannot be read, or the audio is not at the modem's rate.
#[allow(clippy::cast_precision_loss, clippy::too_many_lines)]
pub fn trace(wav: &Path, sidecar: &Path) -> Result<Vec<String>, String> {
    let expectation = Expectation::from_sidecar(sidecar)?;
    let states = session_states(sidecar)?;
    let audio = read_wav(wav).map_err(|e| format!("{}: {e}", wav.display()))?;
    let rate = f64::from(audio.sample_rate);
    let [wide, narrow] = [2300, 500].map(|hz| {
        params_for(hz).map(|params| {
            aether_link::rate_controller_for(&crate::air::hf::phy_timing(params), hz == 2300)
        })
    });
    let (Some(wide), Some(narrow)) = (wide, narrow) else {
        return Err("no waveform for 2300 or 500 Hz".to_owned());
    };
    if params_for(2300).map(|p| p.audio_rate as f64) != Some(rate) {
        return Err(format!(
            "{} is at {rate} Hz, not the modem's rate",
            wav.display()
        ));
    }
    let bandwidth_at = |t: f64| {
        expectation
            .airs
            .iter()
            .rfind(|a| a.at_s <= t)
            .map_or(expectation.bandwidth_hz, |a| a.bandwidth_hz)
    };
    let mut frames = expectation.frames.clone();
    if !frames.iter().any(|f| f.data_noise.is_some()) {
        read_tones(wav, &expectation, &mut frames)?;
    }
    frames.sort_by(|a, b| a.t_s.total_cmp(&b.t_s));
    let mut next_frame = 0;
    let mut advice = Advice::new(rate);
    let mut on = false;
    let mut judge_at = f64::NEG_INFINITY;
    let mut lines = Vec::new();
    let feed = (FEED_S * rate) as usize;
    let mut seen = 0usize;
    for chunk in audio.samples.chunks(feed) {
        let t = seen as f64 / rate;
        seen += chunk.len();
        let now = seen as f64 / rate;
        let now_on = connected_at(&states, now) && bandwidth_at(now) == 2300;
        if now_on != on {
            advice.reset();
            on = now_on;
            judge_at = now;
            lines.push(format!(
                "{now:8.2} {}",
                if on {
                    "a 2300 Hz session: the evidence starts"
                } else {
                    "no 2300 Hz session"
                }
            ));
        }
        if on {
            advice.hear(chunk, now, !deaf_at(&expectation.muted, t));
        }
        while let Some(frame) = frames.get(next_frame).filter(|f| f.t_s <= now) {
            next_frame += 1;
            if !on {
                continue;
            }
            let (Some(start), Some(end)) = (frame.start_s, frame.end_s) else {
                continue;
            };
            advice.frame(start, end);
            if frame.decoded || trusted_measurement(frame.confidence, frame.detect_confidence) {
                advice.reading(frame.t_s, frame.snr_3k_db);
            }
            if let (true, Some(share)) = (frame.decoded, frame.echo) {
                advice.echo(frame.t_s, share, frame.snr_3k_db);
            }
            if frame.kind == "data" && !frame.measure {
                let air = end - start;
                let bytes = if frame.decoded || frame.rescued {
                    wide.lossless(frame.mode) * air
                } else {
                    0.0
                };
                advice.data(frame.t_s, air, bytes);
                if let Some(tones) = &frame.data_noise {
                    let tones: Vec<(f64, f64)> = tones
                        .iter()
                        .map(|&[hz, db]| (hz, 10f64.powf(db / 10.0)))
                        .collect();
                    advice.tones(frame.t_s, &tones);
                }
            }
        }
        if on && now >= judge_at {
            judge_at = now + 1.0;
            if advice.reading_due(now) {
                lines.push(format!("{now:8.2} {}", advice.judge(now, &narrow).detail()));
            }
            if let Some(judged) = advice.advice(now, &narrow) {
                lines.push(format!(
                    "{now:8.2} ADVICE interference detected at {}; at 500 Hz this path should \
                     carry about {:.0} bit/s, against {:.0} now ({})",
                    judged.band().unwrap_or_default(),
                    judged.predicted_bps.unwrap_or(0.0),
                    judged.now_bps.unwrap_or(0.0),
                    judged.detail()
                ));
            }
        }
    }
    if !advice.given() {
        lines.push("no advice".to_owned());
    }
    Ok(lines)
}

/// The noise under each fast tone frame's data tones, read from the audio by the replay's
/// receiver as the station ran it, for a sidecar that does not keep it: each data frame the
/// replay finds within 50 ms of where the station did.
fn read_tones(
    wav: &Path,
    expectation: &Expectation,
    frames: &mut [crate::record::FrameRecord],
) -> Result<(), String> {
    let (found, _) = crate::replay::replay_expecting(wav, expectation, crate::replay::BLOCK_S)?;
    for frame in frames.iter_mut().filter(|f| f.kind == "data") {
        let Some(start) = frame.start_s else {
            continue;
        };
        frame.data_noise = found
            .iter()
            .filter(|r| r.start_s.is_some_and(|s| (s - start).abs() < 0.05))
            .find_map(|r| r.data_noise.clone());
    }
    Ok(())
}

/// The session's state after each of the sidecar's events, in order.
fn session_states(sidecar: &Path) -> Result<Vec<(f64, bool)>, String> {
    let text =
        std::fs::read_to_string(sidecar).map_err(|e| format!("{}: {e}", sidecar.display()))?;
    let document: Value =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", sidecar.display()))?;
    Ok(document["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| Some((e["t_s"].as_f64()?, e["state"].as_str()? == "Connected")))
        .collect())
}

/// Whether the session was up at `t`, by the last event at or before it.
fn connected_at(states: &[(f64, bool)], t: f64) -> bool {
    states
        .iter()
        .rfind(|(at, _)| *at <= t)
        .is_some_and(|&(_, connected)| connected)
}
