//! The port against the model: `tests/data/packet_vectors.json`, written by
//! `tools/make_packet_vectors.py` (ADR-0125 K4). A mismatch means the port is wrong; regenerate
//! the vectors only for a deliberate change to the model.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
use aether_packet::{afsk, ax25, fx25, hdlc, il2p, rs};
use serde_json::Value;

fn vectors() -> Value {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/packet_vectors.json"
    ))
    .expect("vector file");
    serde_json::from_str(&text).expect("vector JSON")
}

fn bytes(v: &Value) -> Vec<u8> {
    v.as_array()
        .expect("an array")
        .iter()
        .map(|b| b.as_u64().expect("a byte") as u8)
        .collect()
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array()
        .expect("an array")
        .iter()
        .map(|x| x.as_f64().expect("a number"))
        .collect()
}

fn close(a: &[f64], b: &[f64], what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: lengths");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        assert!(
            (x - y).abs() <= 1e-9 * (1.0 + y.abs()),
            "{what}[{i}]: {x} against the model's {y}"
        );
    }
}

/// `SplitMix64` draws uniform in [−1, 1), as the generator makes them.
fn draws(n: usize, seed: u64) -> Vec<f64> {
    let mut state = seed;
    (0..n)
        .map(|_| {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            (z >> 11) as f64 * 2f64.powi(-53) * 2.0 - 1.0
        })
        .collect()
}

#[test]
fn the_fcs_stuffing_and_nrzi_are_the_models() {
    let v = vectors();
    for case in v["fcs"].as_array().unwrap() {
        assert_eq!(
            hdlc::fcs(&bytes(&case["data"])).to_vec(),
            bytes(&case["fcs"])
        );
    }
    for case in v["stuffed"].as_array().unwrap() {
        assert_eq!(hdlc::stuffed(&bytes(&case["data"])), bytes(&case["bits"]));
    }
    let frames: Vec<Vec<u8>> = v["frame_bits"]["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(bytes)
        .collect();
    let bits = hdlc::frame_bits(&frames, 3, 2);
    assert_eq!(bits, bytes(&v["frame_bits"]["bits"]));
    assert_eq!(hdlc::deframe(&bits), frames);
    assert_eq!(
        hdlc::nrzi_encode(&bytes(&v["nrzi"]["bits"]), 1),
        bytes(&v["nrzi"]["levels"])
    );
}

#[test]
fn ui_frames_and_their_monitor_form_are_the_models() {
    let v = vectors();
    for case in v["ui"].as_array().unwrap() {
        let via: Vec<&str> = case["via"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s.as_str().unwrap())
            .collect();
        let frame = ax25::ui_frame(
            case["source"].as_str().unwrap(),
            case["dest"].as_str().unwrap(),
            &bytes(&case["info"]),
            &via,
        )
        .expect("a frame");
        assert_eq!(frame, bytes(&case["frame"]));
        assert_eq!(
            ax25::decode(&frame).expect("decodes").monitor(),
            case["monitor"].as_str().unwrap()
        );
    }
}

#[test]
fn the_filters_are_the_models() {
    let v = vectors();
    close(
        &afsk::lowpass_taps(afsk::DECIM_CUTOFF_HZ, 48_000.0, afsk::DECIM_TAPS),
        &floats(&v["taps"]["decim_48k"]),
        "decimation taps",
    );
    close(
        &afsk::bandpass_taps(afsk::BAND_HZ, f64::from(afsk::DEMOD_RATE), afsk::BAND_TAPS),
        &floats(&v["taps"]["band"]),
        "band taps",
    );
}

#[test]
fn the_modem_reads_what_the_model_reads() {
    let v = vectors();
    let frames: Vec<Vec<u8>> = v["frame_bits"]["frames"]
        .as_array()
        .unwrap()
        .iter()
        .map(bytes)
        .collect();
    for case in v["modems"].as_array().unwrap() {
        let rate = case["rate"].as_u64().unwrap() as u32;
        let noise = case["noise"].as_f64().unwrap();
        let seed = case["seed"].as_u64().unwrap();
        let clean = afsk::modulate(&frames, rate, 8, 2, 0.5);
        assert_eq!(clean.len() as u64, case["audio_len"].as_u64().unwrap());
        let audio: Vec<f64> = clean
            .iter()
            .zip(draws(clean.len(), seed))
            .map(|(a, d)| a + noise * d)
            .collect();
        close(&audio[..400], &floats(&case["audio_head"]), "audio");

        // fed in uneven blocks: what is found must not depend on how the audio is cut
        let mut rx = afsk::Receiver::new(rate).expect("a rate it takes").traced();
        let mut heard = Vec::new();
        let mut at = 0;
        for size in [1, 7, 480, 1001, 64].iter().cycle() {
            if at >= audio.len() {
                break;
            }
            let end = (at + size).min(audio.len());
            heard.extend(rx.push(&audio[at..end]));
            at = end;
        }
        let trace = rx.trace();
        let step = |pick: fn(&afsk::Trace) -> f64| -> Vec<f64> {
            trace.iter().step_by(7).map(|(t, _)| pick(t)).collect()
        };
        close(
            &step(|t| t.front_end),
            &floats(&case["front_end"]),
            "front end",
        );
        close(&step(|t| t.mark), &floats(&case["mark"]), "mark");
        close(&step(|t| t.space), &floats(&case["space"]), "space");
        for (j, slicer) in case["slicers"].as_array().unwrap().iter().enumerate() {
            let k = j * 3; // the generator keeps every third slicer
            let mut bits = Vec::new();
            let mut ats = Vec::new();
            for (n, (_, b)) in trace.iter().enumerate() {
                if let Some(bit) = b[k] {
                    bits.push(bit);
                    ats.push(n as u64);
                }
            }
            assert_eq!(bits, bytes(&slicer["bits"]), "slicer {k}'s bits");
            let model_at: Vec<u64> = slicer["at"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_u64().unwrap())
                .collect();
            assert_eq!(ats, model_at, "slicer {k}'s clock");
        }
        let model: Vec<afsk::Heard> = case["heard"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| afsk::Heard {
                frame: bytes(&h["frame"]),
                end: h["end"].as_u64().unwrap(),
            })
            .collect();
        assert_eq!(heard, model, "frames heard at {rate} Hz, noise {noise}");
        assert_eq!(afsk::demodulate(&audio, rate).unwrap(), model);
    }
}

fn frames_of(v: &Value) -> Vec<Vec<u8>> {
    v.as_array().unwrap().iter().map(bytes).collect()
}

#[test]
fn il2p_codes_and_packets_are_the_models() {
    let v = &vectors()["il2p"];
    let hamming: Vec<u8> = (0..128).map(il2p::hamming_decode).collect();
    assert_eq!(hamming, bytes(&v["hamming"]), "hamming decode");
    for case in v["rs"].as_array().unwrap() {
        let parity = case["parity"].as_u64().unwrap() as usize;
        assert_eq!(
            rs::encode(&bytes(&case["data"]), parity, 0),
            bytes(&case["check"])
        );
        let decoded = rs::decode(&bytes(&case["damaged"]), parity, 0);
        let model = (!case["decoded"].is_null()).then(|| bytes(&case["decoded"]));
        assert_eq!(decoded, model, "a correction");
    }
    for case in v["scramble"].as_array().unwrap() {
        assert_eq!(il2p::scramble(&bytes(&case["data"])), bytes(&case["out"]));
    }
    for case in v["descramble"].as_array().unwrap() {
        assert_eq!(il2p::descramble(&bytes(&case["data"])), bytes(&case["out"]));
    }
    for case in v["packets"].as_array().unwrap() {
        let packet = il2p::encode(
            &bytes(&case["frame"]),
            case["crc"].as_bool().unwrap(),
            case["max_fec"].as_bool().unwrap(),
        )
        .unwrap();
        assert_eq!(packet, bytes(&case["packet"]), "a packet");
    }
    let frames = frames_of(&v["bits"]["frames"]);
    assert_eq!(
        il2p::packet_bits(&frames, 16, true, true).unwrap(),
        bytes(&v["bits"]["bits"])
    );
    let levels = bytes(&v["deframed"]["levels"]);
    assert_eq!(il2p::deframe(&levels), frames_of(&v["deframed"]["frames"]));
    let inverted: Vec<u8> = levels.iter().map(|b| b ^ 1).collect();
    assert_eq!(
        il2p::deframe(&inverted),
        frames_of(&v["deframed"]["inverted_frames"])
    );
    assert_eq!(
        il2p::deframe(&bytes(&v["deframed"]["sync_hit"])),
        frames_of(&v["deframed"]["sync_hit_frames"]),
        "sync words one bit wrong"
    );
}

#[test]
fn the_modem_reads_il2p_as_the_model_does() {
    let v = &vectors()["il2p"];
    let frames = frames_of(&v["bits"]["frames"]);
    let case = &v["modem"];
    let rate = case["rate"].as_u64().unwrap() as u32;
    let noise = case["noise"].as_f64().unwrap();
    let clean = afsk::modulate_il2p(&frames[..2], rate, 32, true, 0.5).unwrap();
    assert_eq!(clean.len() as u64, case["audio_len"].as_u64().unwrap());
    let audio: Vec<f64> = clean
        .iter()
        .zip(draws(clean.len(), case["seed"].as_u64().unwrap()))
        .map(|(a, d)| a + noise * d)
        .collect();
    close(&audio[..400], &floats(&case["audio_head"]), "IL2P audio");
    let model: Vec<afsk::Heard> = case["heard"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| afsk::Heard {
            frame: bytes(&h["frame"]),
            end: h["end"].as_u64().unwrap(),
        })
        .collect();
    assert_eq!(afsk::demodulate(&audio, rate).unwrap(), model);
    let mut rx = afsk::Receiver::new(rate).unwrap();
    let heard: Vec<afsk::Heard> = audio.chunks(733).flat_map(|c| rx.push(c)).collect();
    assert_eq!(heard, model, "fed in blocks");
}

#[test]
fn fx25_codes_and_blocks_are_the_models() {
    let v = &vectors()["fx25"];
    for (tag, model) in fx25::TAGS.iter().zip(v["tags"].as_array().unwrap()) {
        assert_eq!(u64::from(tag.number), model[0].as_u64().unwrap());
        assert_eq!(tag.value, model[1].as_u64().unwrap());
        assert_eq!(tag.data as u64, model[2].as_u64().unwrap());
        assert_eq!(tag.check as u64, model[3].as_u64().unwrap());
    }
    for case in v["rs"].as_array().unwrap() {
        let parity = case["parity"].as_u64().unwrap() as usize;
        assert_eq!(
            rs::encode(&bytes(&case["data"]), parity, fx25::FIRST_ROOT),
            bytes(&case["check"])
        );
        let decoded = rs::decode(&bytes(&case["damaged"]), parity, fx25::FIRST_ROOT);
        let model = (!case["decoded"].is_null()).then(|| bytes(&case["decoded"]));
        assert_eq!(decoded, model, "a correction");
    }
    for case in v["blocks"].as_array().unwrap() {
        let check = case["check"].as_u64().unwrap() as usize;
        let made = fx25::block(&bytes(&case["frame"]), check);
        let model = (!case["block"].is_null())
            .then(|| (case["tag"].as_u64().unwrap() as u8, bytes(&case["block"])));
        assert_eq!(made.map(|(t, b)| (t.number, b)), model, "a block");
    }
    let frames = frames_of(&v["frames"]);
    for check in fx25::CHECKS {
        assert_eq!(
            fx25::frame_bits(&frames, 8, 2, check).unwrap(),
            bytes(&v["bits"][check.to_string()]),
            "bits with {check} check bytes"
        );
    }
    let damaged = bytes(&v["deframed"]["bits"]);
    assert_eq!(fx25::deframe(&damaged), frames_of(&v["deframed"]["frames"]));
    assert_eq!(hdlc::deframe(&damaged), frames_of(&v["deframed"]["plain"]));
}

#[test]
fn the_modem_reads_fx25_once_each_as_the_model_does() {
    let v = &vectors()["fx25"];
    let frames = frames_of(&v["frames"]);
    let case = &v["modem"];
    let rate = case["rate"].as_u64().unwrap() as u32;
    let noise = case["noise"].as_f64().unwrap();
    let clean = afsk::modulate_fx25(&frames[..3], rate, 32, 2, 16, 0.5).unwrap();
    assert_eq!(clean.len() as u64, case["audio_len"].as_u64().unwrap());
    let audio: Vec<f64> = clean
        .iter()
        .zip(draws(clean.len(), case["seed"].as_u64().unwrap()))
        .map(|(a, d)| a + noise * d)
        .collect();
    close(&audio[..400], &floats(&case["audio_head"]), "FX.25 audio");
    let model: Vec<afsk::Heard> = case["heard"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| afsk::Heard {
            frame: bytes(&h["frame"]),
            end: h["end"].as_u64().unwrap(),
        })
        .collect();
    assert_eq!(afsk::demodulate(&audio, rate).unwrap(), model);
    let mut rx = afsk::Receiver::new(rate).unwrap();
    let heard: Vec<afsk::Heard> = audio.chunks(733).flat_map(|c| rx.push(c)).collect();
    assert_eq!(heard, model, "fed in blocks");
}
