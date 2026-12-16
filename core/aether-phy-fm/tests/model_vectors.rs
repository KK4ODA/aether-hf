//! The port against the model: `tests/data/fm_vectors.json`, written by
//! `tools/make_fm_vectors.py`. A mismatch means the port is wrong; regenerate the vectors only
//! for a deliberate change to the model.

#![allow(clippy::many_single_char_names)] // the generator's names, kept to compare line by line
use aether_phy_fm::Complex64;
use aether_phy_fm::coding::{Codeword, Constellation, FrameWord, LADDER, Modulation, Rung};
use aether_phy_fm::detect::{self, THRESHOLD};
use aether_phy_fm::params::{FLAT, NARROW, VOICE, VOICE_FRAMES};
use aether_phy_fm::scfde::{ScFde, word_codebook};
use serde_json::Value;

fn vectors() -> Value {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/fm_vectors.json"
    ))
    .expect("vector file");
    serde_json::from_str(&text).expect("vector JSON")
}

fn f(v: &Value) -> f64 {
    v.as_f64().expect("a number")
}

fn u(v: &Value) -> usize {
    v.as_u64().expect("a whole number") as usize
}

fn floats(v: &Value) -> Vec<f64> {
    v.as_array().expect("an array").iter().map(f).collect()
}

fn complexes(v: &Value) -> Vec<Complex64> {
    v.as_array()
        .expect("an array")
        .iter()
        .map(|p| Complex64::new(f(&p[0]), f(&p[1])))
        .collect()
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

fn close(a: f64, b: f64, tol: f64, what: &str) {
    assert!(
        (a - b).abs() <= tol * (1.0 + b.abs()),
        "{what}: port {a} model {b}"
    );
}

fn close_c(a: Complex64, b: Complex64, tol: f64, what: &str) {
    assert!(
        (a - b).norm() <= tol * (1.0 + b.norm()),
        "{what}: port {a} model {b}"
    );
}

fn rung(name: &str) -> Rung {
    *LADDER.iter().find(|r| r.name() == name).expect("a rung")
}

/// `SplitMix64` draws mapped to `[−1, 1)`, as the generator makes them.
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

fn payload(n: usize, seed: u64) -> Vec<u8> {
    draws(n, seed)
        .into_iter()
        .map(|d| (((d + 1.0) * 128.0) as i64 & 0xFF) as u8)
        .collect()
}

fn frame(sc: &ScFde, rung: Rung, seed: u64) -> (Vec<u8>, Vec<Vec<Complex64>>) {
    let cw = Codeword::frame(rung, sc.params().data()).unwrap();
    let data = payload(cw.payload_bytes(), seed);
    let s = cw.encode(&data, 0).unwrap();
    let d = sc.params().data();
    (data, vec![s[..d].to_vec(), s[d..].to_vec()])
}

#[allow(clippy::too_many_arguments)]
fn impaired(
    audio: &[f64],
    lead: usize,
    gain: f64,
    clock_ppm: f64,
    echo: (usize, f64),
    noise: f64,
    seed: u64,
    tail: usize,
) -> Vec<f64> {
    let mut x = vec![0.0; lead];
    x.extend(audio.iter().map(|v| v * gain));
    x.extend(std::iter::repeat_n(0.0, tail));
    let step = 1.0 + clock_ppm * 1e-6;
    let n = ((x.len() - 1) as f64 / step).floor() as usize + 1;
    let mut y: Vec<f64> = (0..n)
        .map(|k| {
            let t = k as f64 * step;
            let i = t.floor() as usize;
            let j = (i + 1).min(x.len() - 1);
            x[i] + (t - i as f64) * (x[j] - x[i])
        })
        .collect();
    let (d, a) = echo;
    if d > 0 {
        let before = y.clone();
        for k in d..n {
            y[k] += a * before[k - d];
        }
    }
    let w = draws(n, seed);
    y.iter().zip(w).map(|(v, e)| v + noise * e).collect()
}

#[test]
fn the_numerology_matches() {
    let v = vectors();
    for case in v["numerology"].as_array().unwrap() {
        let p = match case["name"].as_str().unwrap() {
            "voice" => VOICE,
            "narrow" => NARROW,
            _ => FLAT,
        };
        let sc = ScFde::new(p).unwrap();
        assert_eq!(sc.audio_sps(), u(&case["audio_sps"]));
        assert_eq!(sc.sps(), u(&case["sps"]));
        assert_eq!(sc.decimation(), u(&case["decimation"]));
        assert_eq!(sc.taps_len(), u(&case["taps_len"]));
        assert_eq!(sc.length(2), u(&case["length_2"]));
    }
}

#[test]
fn the_filter_matches() {
    let v = vectors();
    let case = &v["numerology"][0];
    let taps = aether_phy_fm::numeric::rrc_taps(0.2, u(&case["audio_sps"]), 12);
    let want = floats(&case["audio_taps"]);
    assert_eq!(taps.len(), want.len());
    for (a, b) in taps.iter().zip(&want) {
        close(*a, *b, 1e-12, "tap");
    }
}

#[test]
fn constellations_map_and_demap_as_the_model() {
    let v = vectors();
    let tol = f(&v["llr_tolerance"]);
    for case in v["constellations"].as_array().unwrap() {
        let name = case["modulation"].as_str().unwrap();
        let con = Constellation::new(Modulation::from_name(name).unwrap());
        for (a, b) in con.points().iter().zip(complexes(&case["points"])) {
            close_c(*a, b, 1e-15, name);
        }
        let bits: Vec<u8> = case["bits"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b.as_u64().unwrap() as u8)
            .collect();
        let first = u(&case["first"]);
        for (a, b) in con.map(&bits, first).iter().zip(complexes(&case["mapped"])) {
            close_c(*a, b, 1e-15, name);
        }
        let y = complexes(&case["received"]);
        let nv = floats(&case["noise_var"]);
        for (a, b) in con
            .track_noise(&y, &nv, first)
            .iter()
            .zip(floats(&case["tracked"]))
        {
            close(*a, b, tol, name);
        }
        let llr = con.llr(&y, &nv, first);
        let want = floats(&case["llr"]);
        assert_eq!(llr.len(), want.len());
        for (a, b) in llr.iter().zip(&want) {
            close(*a, *b, tol, name);
        }
    }
}

#[test]
fn every_rung_codes_the_models_bits() {
    let v = vectors();
    for case in v["codewords"].as_array().unwrap() {
        let name = case["rung"].as_str().unwrap();
        let cw = Codeword::frame(rung(name), VOICE.data()).unwrap();
        assert_eq!(cw.payload_bytes(), u(&case["payload_bytes"]), "{name}");
        assert_eq!(cw.coded_bits(), u(&case["coded_bits"]), "{name}");
        let bits = cw
            .encode_bits(&hex(case["payload"].as_str().unwrap()))
            .unwrap();
        let packed: Vec<u8> = bits
            .chunks(8)
            .map(|c| c.iter().fold(0u8, |a, &b| (a << 1) | b) << (8 - c.len()))
            .collect();
        assert_eq!(packed, hex(case["bits"].as_str().unwrap()), "{name}");
    }
}

#[test]
fn the_payloads_are_the_generators() {
    let v = vectors();
    let case = &v["codewords"][0];
    assert_eq!(
        payload(u(&case["payload_bytes"]), 100),
        hex(case["payload"].as_str().unwrap())
    );
}

#[test]
fn the_transmitter_makes_the_models_audio() {
    let v = vectors();
    let case = &v["transmit"];
    let tol = f(&v["sample_tolerance"]);
    let sc = ScFde::new(VOICE).unwrap();
    let (_, blocks) = frame(&sc, rung(case["rung"].as_str().unwrap()), 7);
    let audio = sc.audio(&blocks, None);
    assert_eq!(audio.len(), u(&case["length"]));
    let stride = u(&case["stride"]);
    for (k, want) in floats(&case["samples"]).iter().enumerate() {
        close(audio[k * stride], *want, tol, "audio");
    }
    close(
        audio.iter().map(|a| a * a).sum(),
        f(&case["energy"]),
        tol,
        "energy",
    );
}

#[test]
fn the_receiver_reads_what_the_model_reads() {
    let v = vectors();
    let tol = f(&v["receive_tolerance"]);
    let sc = ScFde::new(VOICE).unwrap();
    for case in v["receive"].as_array().unwrap() {
        let name = case["rung"].as_str().unwrap();
        let r = rung(name);
        let (sent, blocks) = frame(&sc, r, case["payload_seed"].as_u64().unwrap());
        assert_eq!(sent, hex(case["sent"].as_str().unwrap()), "{name}: payload");
        let heard = impaired(
            &sc.audio(&blocks, None),
            u(&case["lead"]),
            f(&case["gain"]),
            f(&case["clock_ppm"]),
            (u(&case["echo"][0]), f(&case["echo"][1])),
            f(&case["noise"]),
            case["noise_seed"].as_u64().unwrap(),
            u(&case["tail"]),
        );
        assert_eq!(heard.len(), u(&case["audio_len"]), "{name}: audio length");
        let z = sc.baseband(&heard);
        assert_eq!(z.len(), u(&case["baseband_len"]), "{name}: baseband length");
        let from = u(&case["baseband_from"]);
        for (k, want) in complexes(&case["baseband"]).iter().enumerate() {
            close_c(z[from + 7 * k], *want, tol, "baseband");
        }
        let got = sc
            .receive_baseband(&z, f(&case["given_start"]), 2)
            .expect("received");
        close(got.start, f(&case["start"]), tol, "start");
        close(got.clock_ppm, f(&case["found_ppm"]), 1e-5, "clock");
        close(got.snr_db, f(&case["snr_db"]), tol, "snr");
        for (a, b) in got.noise_var.iter().zip(floats(&case["noise_var"])) {
            close(*a, b, tol, "noise");
        }
        let stride = u(&case["stride"]);
        for (b, want) in case["symbols"].as_array().unwrap().iter().enumerate() {
            for (k, w) in complexes(want).iter().enumerate() {
                close_c(got.symbols[b][k * stride], *w, tol, name);
            }
        }
        let cw = Codeword::frame(r, VOICE.data()).unwrap();
        let symbols: Vec<Complex64> = got.symbols.concat();
        let noise: Vec<f64> = got
            .noise_var
            .iter()
            .flat_map(|&n| std::iter::repeat_n(n, VOICE.data()))
            .collect();
        let decoded = cw.decode(&symbols, &noise, 0).unwrap();
        let want = case["decoded"].as_str().map(hex);
        assert_eq!(decoded, want, "{name}: decoded");
    }
}

#[test]
fn the_detector_finds_what_the_model_finds() {
    let v = vectors();
    let case = &v["detect"];
    let tol = f(&v["receive_tolerance"]);
    let sc = ScFde::new(VOICE).unwrap();
    let mut x = Vec::new();
    for (i, (gain, gap)) in floats(&case["frame_gains"])
        .into_iter()
        .zip(case["gaps"].as_array().unwrap().iter().map(u))
        .enumerate()
    {
        let (_, blocks) = frame(&sc, LADDER[0], 50 + i as u64);
        x.extend(std::iter::repeat_n(0.0, gap));
        x.extend(sc.audio(&blocks, None).iter().map(|a| a * gain));
    }
    x.extend(std::iter::repeat_n(0.0, u(&case["after"])));
    let noise = f(&case["noise"]);
    let w = draws(x.len(), case["noise_seed"].as_u64().unwrap());
    for (a, d) in x.iter_mut().zip(w) {
        *a += noise * d;
    }
    let z = sc.baseband(&x);
    let rho2 = detect::correlation(&sc, &z);
    assert_eq!(rho2.len(), u(&case["rho2_len"]));
    let stride = u(&case["stride"]);
    for (k, want) in floats(&case["rho2"]).iter().enumerate() {
        close(rho2[k * stride], *want, tol, "rho2");
    }
    let found = detect::detect(&sc, &x, THRESHOLD);
    let want = case["detections"].as_array().unwrap();
    assert_eq!(found.len(), want.len(), "detections");
    for (d, w) in found.iter().zip(want) {
        close(d.start, f(&w[0]), tol, "detection start");
        close(d.rho2, f(&w[1]), tol, "detection rho2");
    }
}

#[test]
fn silence_is_heard_as_nothing() {
    let v = vectors();
    let case = &v["silence"];
    let sc = ScFde::new(VOICE).unwrap();
    let n = case["audio_len"].as_u64().unwrap() as usize;
    let got = sc.receive(&vec![0.0; n], f(&case["start"]), 2);
    assert_eq!(got.is_some(), case["received"].as_bool().unwrap());
}

fn bits_hex(bits: &[u8]) -> String {
    use std::fmt::Write;
    bits.chunks(8).fold(String::new(), |mut out, c| {
        let byte = c.iter().fold(0u8, |acc, &b| (acc << 1) | b) << (8 - c.len());
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn spread(noise_var: &[f64], per_block: usize) -> Vec<f64> {
    noise_var
        .iter()
        .flat_map(|&n| std::iter::repeat_n(n, per_block))
        .collect()
}

#[test]
fn the_frame_words_are_the_models() {
    let v = vectors();
    let w = &v["frame_words"];
    let tol = f(&v["sample_tolerance"]);
    let words = word_codebook(u(&w["length"]));
    assert_eq!(words.len(), 8 * u(&w["length"]));
    for (row, want) in w["rows"]
        .as_array()
        .unwrap()
        .iter()
        .zip(w["words"].as_array().unwrap())
    {
        for (a, b) in words[u(row)].iter().zip(complexes(want)) {
            close_c(*a, b, tol, "word");
        }
    }
    for (value, entry) in w["table"].as_array().unwrap().iter().enumerate() {
        let got = FrameWord::of(value);
        if entry.is_null() {
            assert_eq!(got, None, "value {value}");
            continue;
        }
        let got = got.expect("a word");
        assert_eq!(
            got.rung,
            entry["rung"].as_u64().map(|r| r as usize),
            "{value}"
        );
        assert_eq!(
            u64::from(got.copy),
            entry["copy"].as_u64().unwrap(),
            "{value}"
        );
        assert_eq!(
            u64::from(got.following),
            entry["following"].as_u64().unwrap(),
            "{value}"
        );
        assert_eq!(got.relay, entry["relay"].as_bool().unwrap(), "{value}");
        assert_eq!(got.value(), value);
    }
}

#[test]
fn every_copy_codes_the_models_bits() {
    let v = vectors();
    let w = &v["frame_words"];
    let cw = Codeword::frame(rung(w["copies_rung"].as_str().unwrap()), VOICE.data()).unwrap();
    let data = hex(w["copies_payload"].as_str().unwrap());
    for (c, want) in w["copies"].as_array().unwrap().iter().enumerate() {
        let bits = cw.encode_copy_bits(&data, c as u8).unwrap();
        assert_eq!(bits_hex(&bits), want.as_str().unwrap(), "copy {c}");
    }
}

#[test]
fn frames_with_words_are_read_as_the_model_reads_them() {
    let v = vectors();
    let tol = f(&v["receive_tolerance"]);
    let sc = ScFde::new(VOICE_FRAMES).unwrap();
    let data = VOICE_FRAMES.data();
    for case in v["frame_words"]["frames"].as_array().unwrap() {
        let word = FrameWord::of(u(&case["word"])).unwrap();
        let r = LADDER[word.rung.unwrap_or(0)];
        let cw = Codeword::frame(r, data).unwrap();
        let sent = payload(cw.payload_bytes(), case["payload_seed"].as_u64().unwrap());
        assert_eq!(sent, hex(case["sent"].as_str().unwrap()));
        let symbols = cw.encode_copy(&sent, 0, word.copy).unwrap();
        let blocks = vec![symbols[..data].to_vec(), symbols[data..].to_vec()];
        let heard = impaired(
            &sc.audio(&blocks, Some(word.value())),
            u(&case["lead"]),
            f(&case["gain"]),
            f(&case["clock_ppm"]),
            (u(&case["echo"][0]), f(&case["echo"][1])),
            f(&case["noise"]),
            case["noise_seed"].as_u64().unwrap(),
            u(&case["tail"]),
        );
        assert_eq!(heard.len(), u(&case["audio_len"]));
        let got = sc
            .receive(&heard, f(&case["given_start"]), 2)
            .expect("received");
        assert_eq!(got.word, Some(u(&case["found_word"])));
        close(got.word_margin, f(&case["word_margin"]), tol, "margin");
        close(got.start, f(&case["start"]), tol, "start");
        close(got.snr_db, f(&case["snr_db"]), tol, "snr");
        for (a, b) in got.noise_var.iter().zip(floats(&case["noise_var"])) {
            close(*a, b, tol, "noise");
        }
        for (b, want) in case["symbols"].as_array().unwrap().iter().enumerate() {
            for (k, w) in complexes(want).iter().enumerate() {
                close_c(got.symbols[b][k * 13], *w, tol, "symbols");
            }
        }
        let full = cw
            .soft(
                &got.symbols.concat(),
                &spread(&got.noise_var, data),
                0,
                word.copy,
                None,
            )
            .unwrap();
        let stride = u(&case["soft_stride"]);
        for (k, want) in floats(&case["soft"]).iter().enumerate() {
            close(
                full[k * stride],
                *want,
                f(&v["llr_tolerance"]).max(tol),
                "soft",
            );
        }
        let decoded = cw.decode_soft(&full).unwrap();
        assert_eq!(decoded, case["decoded"].as_str().map(hex));
    }
}

#[test]
fn two_copies_combine_where_one_does_not() {
    let v = vectors();
    let w = &v["frame_words"];
    let sc = ScFde::new(VOICE_FRAMES).unwrap();
    let data = VOICE_FRAMES.data();
    let cw = Codeword::frame(rung(w["copies_rung"].as_str().unwrap()), data).unwrap();
    let sent = hex(w["copies_payload"].as_str().unwrap());
    let mut buffer: Option<Vec<f64>> = None;
    for case in w["harq"].as_array().unwrap() {
        let copy = case["copy"].as_u64().unwrap() as u8;
        let symbols = cw.encode_copy(&sent, 0, copy).unwrap();
        let blocks = vec![symbols[..data].to_vec(), symbols[data..].to_vec()];
        let heard = impaired(
            &sc.audio(&blocks, Some(u(&case["word"]))),
            3000,
            0.4,
            0.0,
            (0, 0.0),
            f(&w["harq_noise"]),
            case["noise_seed"].as_u64().unwrap(),
            2400,
        );
        let got = sc.receive(&heard, 3000.0, 2).expect("received");
        let sym = got.symbols.concat();
        let nv = spread(&got.noise_var, data);
        let alone = cw
            .decode_soft(&cw.soft(&sym, &nv, 0, copy, None).unwrap())
            .unwrap();
        assert_eq!(alone, case["alone"].as_str().map(hex), "copy {copy} alone");
        let full = cw.soft(&sym, &nv, 0, copy, buffer.as_deref()).unwrap();
        assert_eq!(
            cw.decode_soft(&full).unwrap(),
            case["combined"].as_str().map(hex),
            "copy {copy} combined"
        );
        buffer = Some(full);
    }
}

#[test]
fn the_control_frames_are_the_models() {
    use aether_phy_fm::control::{ControlFrame, LevelReport};
    let v = vectors();
    let cases = v["control_frames"].as_array().unwrap();
    assert_eq!(cases.len(), 8, "the model's control frame cases");
    for case in cases {
        let engine = hex(case["engine"].as_str().unwrap());
        let report = case["report"].as_array().map(|r| LevelReport {
            offset_db: f(&r[0]),
            sndr_db: f(&r[1]),
        });
        let frame = ControlFrame {
            engine,
            callsign: case["callsign"].as_str().unwrap().into(),
            report,
            delta_db: case["delta_db"].as_f64(),
        };
        let bytes = frame.encode().unwrap();
        assert_eq!(bytes, hex(case["bytes"].as_str().unwrap()), "{case}");
        let back = ControlFrame::decode(&bytes).unwrap();
        assert_eq!(back.engine, frame.engine);
        assert_eq!(back.callsign, frame.callsign);
        let read = case["read_report"].as_array().map(|r| (f(&r[0]), f(&r[1])));
        assert_eq!(
            back.report.map(|r| (r.offset_db, r.sndr_db)),
            read,
            "{case}"
        );
        assert_eq!(back.delta_db, case["read_delta_db"].as_f64(), "{case}");
    }
}

#[test]
fn the_ladder_is_made_measured_and_judged_as_the_model_does() {
    use aether_phy_fm::{ladder, level};
    let v = vectors();
    let l = &v["ladder"];
    assert_eq!(l["seed"].as_u64().unwrap(), ladder::SEED);
    let head = ladder::training(ladder::SEED, 600);
    for (a, b) in head.iter().zip(floats(&l["training_head"])) {
        close(*a, b, 1e-9, "training");
    }
    let paths = l["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    let reference = ladder::training(ladder::SEED, ladder::ladder_samples());
    for p in paths {
        let levels = level::ladder_levels(f(&p["centre"]), f(&p["ceiling"]), level::STEP_DB);
        for (a, b) in levels.iter().zip(floats(&p["levels"])) {
            close(*a, b, 1e-12, "levels");
        }
        // the path, in the generator's closed form
        let x = ladder::ladder_audio(&levels, f(&p["rms"]));
        let (clip, delay) = (f(&p["clip"]), u(&p["delay"]));
        let mut y = vec![0.0; x.len() + delay + 2000];
        let mut st = 0.0;
        for (i, v) in x.iter().enumerate() {
            st = 0.7 * st + 0.3 * v;
            y[i + delay] = 0.3 * st.clamp(-clip, clip);
        }
        let noise = draws(y.len(), p["seed"].as_u64().unwrap());
        for (yi, w) in y.iter_mut().zip(noise) {
            *yi += f(&p["noise"]) * w;
        }
        let (found, _) = ladder::locate(
            &y,
            &reference[..ladder::step_samples() / 4],
            delay - 200,
            delay + 200,
        )
        .unwrap();
        assert_eq!(found, u(&p["found"]));
        let r = ladder::measure(&y, found, &reference, &ladder::steps(), ladder::BAND);
        let sndr: Vec<f64> = r.iter().map(|q| q.sndr_db).collect();
        let heard: Vec<f64> = r.iter().map(|q| q.level_db).collect();
        for (k, q) in r.iter().enumerate() {
            close(q.sndr_db, f(&p["sndr_db"][k]), 1e-3, "step sndr");
            close(q.level_db, f(&p["level_db"][k]), 1e-6, "step level");
            assert_eq!(q.clipped, p["clipped"][k].as_bool().unwrap());
        }
        let j = level::judge_ladder(&levels, &sndr, Some(&heard), None);
        close(j.level, f(&p["level"]), 1e-3, "judged level");
        close(j.sndr_db, f(&p["judged_sndr_db"]), 1e-3, "judged sndr");
        assert_eq!(
            format!("{:?}", j.fault).to_uppercase(),
            p["fault"].as_str().unwrap()
        );
    }
    let lp = &l["loop"];
    let mut lo = level::LevelLoop::new(f(&lp["start"]), f(&lp["start"]), f(&lp["ceiling"]));
    for (d, want) in lp["deltas"]
        .as_array()
        .unwrap()
        .iter()
        .zip(floats(&lp["levels"]))
    {
        close(lo.update(d.as_f64(), false), want, 1e-12, "loop");
    }
    let rl = &l["room_loop"];
    let mut room = level::LevelLoop::new(f(&rl["start"]), f(&rl["start"]), f(&rl["ceiling"]));
    for ((d, n), want) in floats(&rl["deltas"])
        .into_iter()
        .zip(rl["frames"].as_array().unwrap())
        .zip(floats(&rl["levels"]))
    {
        let n = usize::try_from(n.as_u64().unwrap()).unwrap();
        close(
            room.update_over(Some(d), false, n),
            want,
            1e-12,
            "room loop",
        );
    }
    for pair in l["deltas"].as_array().unwrap() {
        close(
            level::quantise_delta(f(&pair[0])),
            f(&pair[1]),
            1e-12,
            "delta",
        );
    }
}
