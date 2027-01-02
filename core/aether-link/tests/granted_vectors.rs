//! Protocol 8's engine against the reference model's, input by input (ADR-0069 step 2).
//!
//! `tools/make_granted_vectors.py` ran the model's engines through sessions — clean and weak,
//! both airs, fading, outages, false detections, late decodes and late keying, aborts, probes,
//! identifiers, the Test's ladder — and recorded every input each engine was handed and every
//! action it drained. Here the port is handed the same inputs: its decodes are answered from
//! the record (and the HARQ buffer it hands each one is checked against the model's), every
//! action is compared, and after every input so is what the engine says of itself — state,
//! role, session, level, rung, queues, deadline, counters. The engines draw the same random
//! numbers from the same seed, so nothing is left to chance: a difference is a bug in the port,
//! found at the input it went wrong on.
//!
//! Regenerate with `python tools/make_granted_vectors.py`, and only for a deliberate change to
//! the model engine.

use std::{cell::RefCell, collections::VecDeque, fs, path::PathBuf};

use aether_link::{
    Action, Container, DigiAction, Digipeater, GrantConfig, GrantStats, GrantedEngine, HarqBuffer,
    IdentifyBy, PhyTiming, SoftFrame, State, TxFrame, frames::PROTOCOL_VERSION, granted::Role,
};
use serde_json::Value;

fn vectors(file: &str, generator: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(file);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "cannot read {} ({e}).\nGenerate it with: python tools/{generator}",
            path.display()
        )
    });
    serde_json::from_str(&text).expect("vector file is not valid JSON")
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

fn opt(v: &Value) -> Option<f64> {
    v.as_f64()
}

fn int(v: &Value) -> usize {
    usize::try_from(v.as_u64().unwrap_or_else(|| panic!("not an integer: {v}"))).expect("usize")
}

fn opt_int(v: &Value) -> Option<usize> {
    v.as_u64().map(|n| usize::try_from(n).expect("usize"))
}

fn from_hex(hex: &str) -> Vec<u8> {
    (0..hex.len() / 2)
        .map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).expect("bad hex"))
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

fn close_opt(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => close(a, b),
        _ => false,
    }
}

fn timing(doc: &Value) -> PhyTiming {
    PhyTiming {
        data_frame_s: num(&doc["data_frame_s"]),
        control_frame_s: num(&doc["control_frame_s"]),
        turnaround_s: num(&doc["turnaround_s"]),
        detect_latency_s: num(&doc["detect_latency_s"]),
        tx_latency_s: num(&doc["tx_latency_s"]),
        preamble_detect_s: opt(&doc["preamble_detect_s"]),
        data_capacity: doc["data_capacity"]
            .as_array()
            .expect("capacity")
            .iter()
            .map(int)
            .collect(),
        mode_threshold_db: doc["mode_threshold_db"]
            .as_array()
            .expect("thresholds")
            .iter()
            .map(num)
            .collect(),
        floor_data_frame_s: opt(&doc["floor_data_frame_s"]),
        floor_control_frame_s: opt(&doc["floor_control_frame_s"]),
        floor_modes: int(&doc["floor_modes"]),
        control_threshold_db: doc["control_threshold_db"]
            .as_array()
            .map(|pair| [num(&pair[0]), num(&pair[1])]),
        floor_preamble_detect_s: opt(&doc["floor_preamble_detect_s"]),
        call_lead_s: doc.get("call_lead_s").map_or(0.0, num),
        echo_limit: doc["echo_limit"]
            .as_array()
            .map(|limits| limits.iter().map(opt).collect())
            .unwrap_or_default(),
        common_modes: doc.get("common_modes").map(int),
        // the grid twins' capacities and R1's length (ADR-0170): written only for an air with them
        grid_capacity: doc
            .get("grid_capacity")
            .and_then(Value::as_array)
            .map(|caps| caps.iter().map(int).collect())
            .unwrap_or_default(),
        reply_control_s: doc.get("reply_control_s").and_then(Value::as_f64),
    }
}

fn pair(doc: &Value) -> [f64; 2] {
    [num(&doc[0]), num(&doc[1])]
}

fn config(doc: &Value) -> GrantConfig {
    let levels = doc["levels_s"].as_array().expect("levels");
    GrantConfig {
        max_data_frames: int(&doc["max_data_frames"]),
        max_burst_s: opt(&doc["max_burst_s"]),
        max_retries: int(&doc["max_retries"]),
        call_tries: int(&doc["call_tries"]),
        quick_first_tries: int(&doc["quick_first_tries"]),
        call_pause_s: num(&doc["call_pause_s"]),
        call_jitter_s: num(&doc["call_jitter_s"]),
        call_answer_margin_db: num(&doc["call_answer_margin_db"]),
        disc_retries: int(&doc["disc_retries"]),
        disc_patience_exchanges: num(&doc["disc_patience_exchanges"]),
        disc_patience_s: num(&doc["disc_patience_s"]),
        disc_drain_s: num(&doc["disc_drain_s"]),
        leave_repeats: int(&doc["leave_repeats"]),
        reply_wait_s: num(&doc["reply_wait_s"]),
        reply_quiet_s: num(&doc["reply_quiet_s"]),
        answer_floor_margin_db: num(&doc["answer_floor_margin_db"]),
        family_readings: int(&doc["family_readings"]),
        link_timeout_s: num(&doc["link_timeout_s"]),
        link_timeout_exchanges: num(&doc["link_timeout_exchanges"]),
        unheard_caller_s: num(&doc["unheard_caller_s"]),
        unheard_caller_exchanges: num(&doc["unheard_caller_exchanges"]),
        initial_mode: int(&doc["initial_mode"]),
        max_mode: int(&doc["max_mode"]),
        ceiling: opt_int(&doc["ceiling"]),
        silence_step: int(&doc["silence_step"]),
        max_combines: int(&doc["max_combines"]),
        reencode_early_after: int(&doc["reencode_early_after"]),
        reencode_hopeless_db: num(&doc["reencode_hopeless_db"]),
        capabilities: u8::try_from(int(&doc["capabilities"])).expect("caps"),
        // written only where it is not HF's, so HF's sessions read as before
        protocol: doc.get("protocol").map_or(PROTOCOL_VERSION, |v| {
            u8::try_from(int(v)).expect("protocol")
        }),
        first_grant: int(&doc["first_grant"]),
        first_grant_predicted: doc["first_grant_predicted"]
            .as_bool()
            .expect("first_grant_predicted"),
        window_doublings: int(&doc["window_doublings"]),
        elide: doc["elide"].as_bool().expect("elide"),
        header_above_recommendation: doc["header_above_recommendation"]
            .as_bool()
            .expect("header_above_recommendation"),
        turnaround_s: num(&doc["turnaround_s"]),
        identifier_s: num(&doc["identifier_s"]),
        identifiers: doc["identifiers"]
            .as_object()
            .expect("identifiers")
            .iter()
            .map(|(call, seconds)| (call.clone(), num(seconds)))
            .collect(),
        identify_by: match doc.get("identify_by").and_then(Value::as_str) {
            None | Some("morse") => IdentifyBy::Morse,
            Some("data") => IdentifyBy::Data,
            Some(other) => panic!("no identifier method {other}"),
        },
        answer_gap_s: num(&doc["answer_gap_s"]),
        relay_turnaround_s: doc.get("relay_turnaround_s").map_or(0.0, num),
        floor_answer_memory: int(&doc["floor_answer_memory"]),
        hold_unknown: doc["hold_unknown"].as_bool().expect("hold_unknown"),
        decode_budget_s: pair(&doc["decode_budget_s"]),
        key_s: num(&doc["key_s"]),
        guard_s: num(&doc["guard_s"]),
        slack_s: num(&doc["slack_s"]),
        levels_s: [
            num(&levels[0]),
            num(&levels[1]),
            num(&levels[2]),
            num(&levels[3]),
        ],
        open_window_s: pair(&doc["open_window_s"]),
        keepalive_s: num(&doc["keepalive_s"]),
        silence_levels_after: int(&doc["silence_levels_after"]),
        on_time_to_lower: int(&doc["on_time_to_lower"]),
        need_ease_after: int(&doc["need_ease_after"]),
    }
}

/// One decode the model's engine asked of a frame: the buffer it combined with, what came
/// out, and the buffer to keep.
type Decode = (Option<f64>, Option<Vec<u8>>, f64);

/// A frame as the model handed it to its engine, answering decodes from the record.
#[allow(clippy::struct_excessive_bools)]
struct Replayed {
    control: bool,
    mode: usize,
    floor: bool,
    rv: u8,
    snr_db: f64,
    trusted: bool,
    follows: Option<u8>,
    echo: Option<f64>,
    t_start: f64,
    t_end: f64,
    relay: bool,
    grid: bool,
    doppler_hz: Option<f64>,
    decodes: RefCell<VecDeque<Decode>>,
    at: String,
}

impl SoftFrame for Replayed {
    fn container(&self) -> Container {
        if self.control {
            Container::Control
        } else {
            Container::Data
        }
    }
    fn mode(&self) -> usize {
        self.mode
    }
    fn floor(&self) -> bool {
        self.floor
    }
    fn rv(&self) -> u8 {
        self.rv
    }
    fn snr_db(&self) -> f64 {
        self.snr_db
    }
    fn trusted(&self) -> bool {
        self.trusted
    }
    fn follows(&self) -> Option<u8> {
        self.follows
    }
    fn echo(&self) -> Option<f64> {
        self.echo
    }
    fn t_start(&self) -> f64 {
        self.t_start
    }
    fn t_end(&self) -> f64 {
        self.t_end
    }
    fn relay(&self) -> bool {
        self.relay
    }
    fn grid(&self) -> bool {
        self.grid
    }
    fn doppler_hz(&self) -> Option<f64> {
        self.doppler_hz
    }
    fn decode(&self, buffer: Option<&HarqBuffer>) -> (Option<Vec<u8>>, HarqBuffer) {
        let (want, payload, out) = self.decodes.borrow_mut().pop_front().unwrap_or_else(|| {
            panic!(
                "{}: the port decoded the frame more often than the model",
                self.at
            )
        });
        match (buffer, want) {
            (None, None) => {}
            (Some(got), Some(want)) => assert!(
                got.len() == 1 && close(got[0], want),
                "{}: combined with {got:?}, the model with {want}",
                self.at
            ),
            (got, want) => panic!("{}: decoded with {got:?}, the model with {want:?}", self.at),
        }
        (payload, vec![out])
    }
}

struct Replay<'a> {
    blobs: &'a [Vec<u8>],
}

impl Replay<'_> {
    fn blob(&self, v: &Value) -> Vec<u8> {
        self.blobs[int(v)].clone()
    }

    fn frame(&self, doc: &Value, at: &str) -> Replayed {
        let decodes = doc["decodes"]
            .as_array()
            .expect("decodes")
            .iter()
            .map(|d| {
                (
                    opt(&d["in"]),
                    (!d["payload"].is_null()).then(|| self.blob(&d["payload"])),
                    num(&d["out"]),
                )
            })
            .collect();
        Replayed {
            control: doc["control"].as_bool().expect("control"),
            mode: int(&doc["mode"]),
            floor: doc["floor"].as_bool().expect("floor"),
            rv: u8::try_from(int(&doc["rv"])).expect("rv"),
            snr_db: num(&doc["snr_db"]),
            trusted: doc["trusted"].as_bool().expect("trusted"),
            follows: opt_int(&doc["follows"]).map(|f| u8::try_from(f).expect("follows")),
            echo: opt(&doc["echo"]),
            t_start: num(&doc["t_start"]),
            t_end: num(&doc["t_end"]),
            // written only for a digipeater's relay (ADR-0152)
            relay: doc["relay"].as_bool().unwrap_or(false),
            // written only where set (ADR-0170)
            grid: doc["grid"].as_bool().unwrap_or(false),
            doppler_hz: doc.get("doppler_hz").and_then(Value::as_f64),
            decodes: RefCell::new(decodes),
            at: at.to_owned(),
        }
    }

    fn tx_frame_matches(&self, got: &TxFrame, want: &Value) -> bool {
        let control = want["control"].as_bool().expect("control");
        (got.container == Container::Control) == control
            && got.payload == self.blob(&want["payload"])
            && got.mode == int(&want["mode"])
            && usize::from(got.rv) == int(&want["rv"])
            && got.floor == want["floor"].as_bool().expect("floor")
            && usize::from(got.follows) == int(&want["follows"])
            // written only where a level was set (ADR-0117): absent is the drive level
            && i64::from(got.level_qdb) == want["level_qdb"].as_i64().unwrap_or(0)
            && got.relay == want["relay"].as_bool().unwrap_or(false)
            // protocol 14's forms (ADR-0170), written only where set
            && got.grid == want["grid"].as_bool().unwrap_or(false)
            && got.r1 == want["r1"].as_bool().unwrap_or(false)
    }

    fn check_actions(&self, got: &[Action], want: &[Value], at: &str) {
        assert_eq!(
            got.len(),
            want.len(),
            "{at}: {} actions, the model {}: {got:?}",
            got.len(),
            want.len()
        );
        for (index, (action, w)) in got.iter().zip(want).enumerate() {
            let ok = match action {
                Action::Transmit {
                    frames,
                    duration_s,
                    cause,
                    not_after,
                    not_before,
                    identifier_s,
                    ident_frames,
                    listen_first,
                    lead_s,
                } => w.get("transmit").is_some_and(|wf| {
                    let wf = wf.as_array().expect("frames");
                    frames.len() == wf.len()
                        && frames
                            .iter()
                            .zip(wf)
                            .all(|(f, x)| self.tx_frame_matches(f, x))
                        && close(*duration_s, num(&w["duration_s"]))
                        && *cause == w["cause"].as_str().expect("cause")
                        && close_opt(*not_after, opt(&w["not_after"]))
                        && close_opt(*not_before, opt(&w["not_before"]))
                        && close(*identifier_s, num(&w["identifier_s"]))
                        && Some(*ident_frames as u64)
                            == Some(w.get("ident_frames").and_then(Value::as_u64).unwrap_or(0))
                        && Some(*listen_first) == w["listen_first"].as_bool()
                        && close(*lead_s, w.get("lead_s").map_or(0.0, num))
                }),
                Action::Deliver(data) => w.get("deliver").is_some_and(|b| *data == self.blob(b)),
                Action::Event { name, detail } => {
                    w.get("event").is_some_and(|n| n.as_str() == Some(name))
                        && w["detail"].as_str() == Some(detail.as_str())
                }
            };
            assert!(ok, "{at}: action {index} is {action:?}, the model's {w}");
        }
    }
}

fn state_name(state: State) -> &'static str {
    match state {
        State::Idle => "idle",
        State::Connecting => "connecting",
        State::Connected => "connected",
        State::Disconnecting => "disconnecting",
    }
}

fn role_name(role: Role) -> &'static str {
    match role {
        Role::None => "none",
        Role::Master => "master",
        Role::Slave => "slave",
    }
}

fn stats(s: &GrantStats) -> [(&'static str, usize); 19] {
    [
        ("frames_sent", s.frames_sent),
        ("frames_resent", s.frames_resent),
        ("frames_received", s.frames_received),
        ("frames_failed", s.frames_failed),
        ("harq_rescues", s.harq_rescues),
        ("bytes_delivered", s.bytes_delivered),
        ("bytes_acked", s.bytes_acked),
        ("probes_sent", s.probes_sent),
        ("probes_answered", s.probes_answered),
        ("probe_replies", s.probe_replies),
        ("frames_reencoded", s.frames_reencoded),
        ("frames_split", s.frames_split),
        ("frames_missed", s.frames_missed),
        ("left_answered", s.left_answered),
        ("transmissions", s.transmissions),
        ("headers_elided", s.headers_elided),
        ("silent_slots", s.silent_slots),
        ("forfeits", s.forfeits),
        ("dropped", s.dropped),
    ]
}

/// What the engine says of itself against what the model's said.
#[allow(clippy::too_many_lines)] // a check a field of the digest
fn check_digest(e: &GrantedEngine, want: &Value, at: &str) {
    let mut wrong = Vec::new();
    let mut check = |name: &str, ok: bool, got: String| {
        if !ok {
            wrong.push(format!("{name}: {got}, the model {}", want[name]));
        }
    };
    check(
        "state",
        want["state"].as_str() == Some(state_name(e.state())),
        state_name(e.state()).to_owned(),
    );
    check(
        "relayed",
        want["relayed"].as_bool().unwrap_or(false) == e.relayed(),
        e.relayed().to_string(),
    );
    check(
        "call_held",
        want["call_held"].as_str() == e.call_held(),
        format!("{:?}", e.call_held()),
    );
    check(
        "signing_off",
        want["signing_off"].as_bool().unwrap_or(false) == e.signing_off(),
        e.signing_off().to_string(),
    );
    let grid = [e.expects_grid(), e.grid_tx()];
    let want_grid = want.get("grid").map_or([false, false], |g| {
        [g[0].as_bool().expect("grid"), g[1].as_bool().expect("grid")]
    });
    check("grid", want_grid == grid, format!("{grid:?}"));
    let peer_chat = e.peer_capabilities() & aether_link::frames::CAP_CHAT != 0;
    check(
        "peer_chat",
        want["peer_chat"].as_bool().unwrap_or(false) == peer_chat,
        peer_chat.to_string(),
    );
    check(
        "role",
        want["role"].as_str() == Some(role_name(e.role())),
        role_name(e.role()).to_owned(),
    );
    check(
        "session",
        int(&want["session"]) == usize::from(e.session()),
        e.session().to_string(),
    );
    check(
        "level",
        int(&want["level"]) == e.level(),
        e.level().to_string(),
    );
    check(
        "current_mode",
        int(&want["current_mode"]) == e.current_mode(),
        e.current_mode().to_string(),
    );
    check(
        "tx_pending",
        int(&want["tx_pending"]) == e.tx_pending_bytes(),
        e.tx_pending_bytes().to_string(),
    );
    check(
        "tx_undelivered",
        int(&want["tx_undelivered"]) == e.tx_undelivered_bytes(),
        e.tx_undelivered_bytes().to_string(),
    );
    check(
        "ended_undelivered",
        int(&want["ended_undelivered"]) == e.ended_undelivered_bytes(),
        e.ended_undelivered_bytes().to_string(),
    );
    check(
        "session_rate",
        close_opt(e.session_rate(), opt(&want["session_rate"])),
        format!("{:?}", e.session_rate()),
    );
    check(
        "queue_finish_s",
        close_opt(e.queue_finish_s(), opt(&want["queue_finish_s"])),
        format!("{:?}", e.queue_finish_s()),
    );
    check(
        "next_deadline",
        close_opt(e.next_deadline(), opt(&want["next_deadline"])),
        format!("{:?}", e.next_deadline()),
    );
    check(
        "connect_tries",
        int(&want["connect_tries"]) == e.connect_tries(),
        e.connect_tries().to_string(),
    );
    check(
        "probing",
        want["probing"].as_bool() == Some(e.probing()),
        e.probing().to_string(),
    );
    check(
        "peer_snr_db",
        close_opt(e.peer_snr_db(), opt(&want["peer_snr_db"])),
        format!("{:?}", e.peer_snr_db()),
    );
    check(
        "echo",
        close_opt(e.echo(), opt(&want["echo"])),
        format!("{:?}", e.echo()),
    );
    check(
        "identifier_owed",
        want["identifier_owed"].as_bool() == Some(e.identifier_owed()),
        e.identifier_owed().to_string(),
    );
    check(
        "measuring",
        want["measuring"].as_bool() == Some(e.measuring()),
        e.measuring().to_string(),
    );
    let model = want["families"]
        .as_array()
        .map(|f| (f[0].as_bool() == Some(true), f[1].as_bool() == Some(true)));
    check(
        "families",
        model == e.rate_families(),
        format!("{:?}", e.rate_families()),
    );
    let missed = want["peer_missed"].as_u64().map(|m| m as u8);
    check(
        "peer_missed",
        missed == e.peer_missed(),
        format!("{:?}", e.peer_missed()),
    );
    let note = &want["last_data"];
    check(
        "last_data",
        match e.last_data() {
            None => note.is_null(),
            Some(heard) => {
                note["seq"].as_u64().map(|s| s as u8) == heard.seq
                    && note["combined"].as_bool() == Some(heard.combined)
                    && note["rescued"].as_bool() == Some(heard.rescued)
            }
        },
        format!("{:?}", e.last_data()),
    );
    for (name, value) in stats(&e.stats) {
        if int(&want["stats"][name]) != value {
            wrong.push(format!(
                "stats.{name}: {value}, the model {}",
                want["stats"][name]
            ));
        }
    }
    assert!(wrong.is_empty(), "{at}: {}", wrong.join("; "));
}

/// A digipeater's inputs and actions (ADR-0152), replayed against the port.
fn replay_digipeater(replay: &Replay<'_>, session: &str, doc: &Value) {
    let call = doc["call"].as_str().expect("call");
    let mut digi = Digipeater::new(call, timing(&doc["timing"]), config(&doc["config"]));
    let mut said: Option<&Value> = None;
    for (step, entry) in doc["trace"].as_array().expect("trace").iter().enumerate() {
        let at = format!("{session}/{call} step {step}");
        if let Some(want) = entry.get("drain") {
            let got = digi.drain();
            let want = want.as_array().expect("actions");
            assert_eq!(got.len(), want.len(), "{at}: {got:?} against {want:?}");
            for (g, w) in got.iter().zip(want) {
                let ok = match g {
                    DigiAction::Event { name, detail } => {
                        w["event"].as_str() == Some(name) && w["detail"].as_str() == Some(detail)
                    }
                    DigiAction::Relay(r) => w.get("relay").is_some_and(|wf| {
                        let wf = wf.as_array().expect("frames");
                        let offsets = w["offsets"].as_array().expect("offsets");
                        r.frames.len() == wf.len()
                            && r.frames
                                .iter()
                                .zip(wf)
                                .all(|(f, x)| replay.tx_frame_matches(f, x))
                            && r.offsets.len() == offsets.len()
                            && r.offsets
                                .iter()
                                .zip(offsets)
                                .all(|(a, b)| close(*a, num(b)))
                            && close(r.duration_s, num(&w["duration_s"]))
                            && close(r.not_before, num(&w["not_before"]))
                            && close(r.not_after, num(&w["not_after"]))
                            && close(r.lead_s, num(&w["lead_s"]))
                    }),
                };
                assert!(ok, "{at}: {g:?}, the model's {w}");
            }
            continue;
        }
        let name = entry["in"].as_str().expect("input");
        let at = format!("{at} ({name})");
        let now = num(&entry["now"]);
        match name {
            "tick" => digi.tick(now),
            "on_frame" => {
                let frame = replay.frame(&entry["frame"], &at);
                digi.on_frame(&frame, now);
                assert!(
                    frame.decodes.borrow().is_empty(),
                    "{at}: the port decoded the frame less often than the model"
                );
            }
            "on_preamble" => digi.on_preamble(num(&entry["t_start"]), now, None),
            "on_tx_done" => digi.on_tx_done(now, None),
            "on_tx_cut_unread" => digi.on_tx_cut_unread(now),
            "on_tx_dropped" => digi.on_tx_dropped(now),
            other => panic!("{at}: unknown input {other}"),
        }
        if let Some(after) = entry.get("after") {
            said = Some(after);
        }
        if let Some(want) = said {
            assert_eq!(digi.relayed, int(&want["relayed"]), "{at}: relayed");
            assert_eq!(digi.dropped, int(&want["dropped"]), "{at}: dropped");
            assert!(
                close_opt(digi.next_deadline(), opt(&want["next_deadline"])),
                "{at}: next deadline {:?}, the model {}",
                digi.next_deadline(),
                want["next_deadline"]
            );
        }
    }
}

#[allow(clippy::too_many_lines)]
fn replay_station(replay: &Replay<'_>, session: &str, doc: &Value) {
    let call = doc["call"].as_str().expect("call");
    let seed = doc["seed"].as_u64().expect("seed");
    let mut engine = GrantedEngine::new(call, timing(&doc["timing"]), config(&doc["config"]), seed);
    let mut said: Option<&Value> = None;
    for (step, entry) in doc["trace"].as_array().expect("trace").iter().enumerate() {
        let at = format!("{session}/{call} step {step}");
        if let Some(want) = entry.get("drain") {
            let got = engine.drain();
            replay.check_actions(&got, want.as_array().expect("actions"), &at);
            continue;
        }
        let name = entry["in"].as_str().expect("input");
        let at = format!("{at} ({name})");
        match name {
            "connect" => engine
                .connect_via(
                    entry["remote"].as_str().expect("remote"),
                    entry["as"].as_str(),
                    opt(&entry["heard"]),
                    opt(&entry["call_s"]),
                    entry["tries"]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok()),
                    entry["via"].as_str(),
                )
                .unwrap_or_else(|e| panic!("{at}: {e}")),
            "probe" => engine
                .probe(
                    entry["remote"].as_str().expect("remote"),
                    entry["as"].as_str(),
                )
                .expect("probe"),
            "disconnect" => engine.disconnect_within(opt(&entry["drain_s"])),
            "abort" => engine.abort(),
            "send" => engine.send(&replay.blob(&entry["data"])),
            "set_callsigns" => {
                let calls: Vec<&str> = entry["calls"]
                    .as_array()
                    .expect("calls")
                    .iter()
                    .map(|c| c.as_str().expect("call"))
                    .collect();
                engine.set_callsigns(&calls).expect("callsigns");
            }
            "set_identifier_s" => engine.set_identifier_s(num(&entry["seconds"])),
            "set_identifiers" => {
                let lengths: Vec<(String, f64)> = entry["lengths"]
                    .as_object()
                    .expect("lengths")
                    .iter()
                    .map(|(call, seconds)| (call.clone(), num(seconds)))
                    .collect();
                engine.set_identifiers(&lengths);
            }
            "set_answer_gap" => engine.set_answer_gap(num(&entry["seconds"])),
            "set_data_level" => engine.set_data_level(
                i16::try_from(entry["level_qdb"].as_i64().expect("level")).expect("level"),
            ),
            "pin_mode" => engine
                .pin_mode(opt_int(&entry["mode"]), opt_int(&entry["body"]))
                .expect("pin"),
            "measure" => engine
                .measure(int(&entry["mode"]), int(&entry["frames"]))
                .expect("measure"),
            "take_ladder" => {
                let rungs = engine.take_ladder();
                let want = entry["rungs"].as_array().expect("rungs");
                assert_eq!(rungs.len(), want.len(), "{at}: ladder {rungs:?}");
                for (rung, w) in rungs.iter().zip(want) {
                    assert!(
                        rung.mode == int(&w["mode"])
                            && rung.frames == int(&w["frames"])
                            && rung.decoded == int(&w["decoded"])
                            && close_opt(rung.snr_db, opt(&w["snr_db"])),
                        "{at}: rung {rung:?}, the model's {w}"
                    );
                }
            }
            "set_ceiling" => engine.set_ceiling(opt_int(&entry["rung"])),
            "set_max_burst_s" => engine.set_max_burst_s(opt(&entry["seconds"])),
            "set_max_mode" => engine.set_max_mode(int(&entry["rung"])),
            "tick" => engine.tick(num(&entry["now"])),
            "on_frame" => {
                let frame = replay.frame(&entry["frame"], &at);
                engine.on_frame(&frame, num(&entry["now"]));
                assert!(
                    frame.decodes.borrow().is_empty(),
                    "{at}: the port decoded the frame fewer times than the model"
                );
            }
            "on_preamble" => engine.on_preamble(
                num(&entry["t_start"]),
                num(&entry["now"]),
                opt(&entry["frame_s"]),
            ),
            "on_tx_done" => engine.on_tx_done(num(&entry["now"]), opt(&entry["frames_end"])),
            "on_tx_dropped" => engine.on_tx_dropped(num(&entry["now"])),
            "on_tx_cut_unread" => engine.on_tx_cut_unread(num(&entry["now"])),
            "on_tx_delayed" => engine.on_tx_delayed(num(&entry["seconds"])),
            other => panic!("{at}: unknown input {other}"),
        }
        if let Some(after) = entry.get("after") {
            said = Some(after);
        }
        if let Some(want) = said {
            check_digest(&engine, want, &at);
        }
    }
}

fn replay_file(file: &str, generator: &str, at_least: usize) {
    let doc = vectors(file, generator);
    let blobs: Vec<Vec<u8>> = doc["blobs"]
        .as_array()
        .expect("blobs")
        .iter()
        .map(|b| from_hex(b.as_str().expect("hex")))
        .collect();
    let replay = Replay { blobs: &blobs };
    let sessions = doc["sessions"].as_array().expect("sessions");
    assert!(
        sessions.len() >= at_least,
        "too few sessions to mean anything"
    );
    for session in sessions {
        let name = session["name"].as_str().expect("name");
        for station in session["stations"].as_array().expect("stations") {
            if station["digipeater"].as_bool() == Some(true) {
                replay_digipeater(&replay, name, station);
            } else {
                replay_station(&replay, name, station);
            }
        }
    }
}

#[test]
fn the_port_does_what_the_model_does_input_by_input() {
    replay_file("granted_vectors.json", "make_granted_vectors.py", 10);
}

/// A call's own timing (ADR-0129): every plan's try starts, the longest gaps a scanning station's
/// dwell and linger come from, and the tries a call asked to last makes, each air with and
/// without a turnaround, an answer gap and a keying latency.
#[test]
fn the_port_times_a_call_as_the_model_does() {
    let doc = vectors("granted_vectors.json", "make_granted_vectors.py");
    let cases = doc["call_timing"].as_array().expect("call_timing");
    assert!(cases.len() >= 4, "too few call timings to mean anything");
    for (k, case) in cases.iter().enumerate() {
        let call = case["call"].as_str().expect("call");
        let engine = GrantedEngine::new(call, timing(&case["timing"]), config(&case["config"]), 1);
        for (key, paused) in [("offsets", false), ("paused", true)] {
            for (plan, want) in case[key].as_object().expect("offsets") {
                let got = engine.call_offsets(plan.as_bytes(), paused);
                let want: Vec<f64> = want.as_array().expect("starts").iter().map(num).collect();
                assert_eq!(got.len(), want.len(), "case {k}, {key}, plan {plan}");
                for (i, (g, w)) in got.iter().zip(&want).enumerate() {
                    assert!(
                        close(*g, *w),
                        "case {k}, {key}, plan {plan}, try {i}: {g} against {w}"
                    );
                }
            }
        }
        let (gap, silence) = engine.jitter_room();
        assert!(close(gap, num(&case["room"][0])), "case {k}: {gap}");
        assert!(close(silence, num(&case["room"][1])), "case {k}: {silence}");
        let (before, longest) = engine.call_gaps();
        assert!(close(before, num(&case["gaps"][0])), "case {k}: {before}");
        assert!(close(longest, num(&case["gaps"][1])), "case {k}: {longest}");
        let deferral = engine.call_deferral_s();
        assert!(
            close(deferral, num(&case["deferral"])),
            "case {k}: {deferral}"
        );
        for row in case["lasting"].as_array().expect("lasting") {
            let tries = engine.tries_lasting(
                opt(&row["call_s"]),
                opt(&row["heard"]),
                row["least"].as_u64().and_then(|n| usize::try_from(n).ok()),
            );
            assert_eq!(tries, int(&row["tries"]), "case {k}: {row}");
        }
    }
}
