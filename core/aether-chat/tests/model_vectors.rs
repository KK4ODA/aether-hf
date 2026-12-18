//! The port against the model: `tests/data/chat_vectors.json`, written by
//! `tools/make_chat_vectors.py` (ADR-0154). A mismatch means the port is wrong; regenerate the
//! vectors only for a deliberate change to the model.

#![allow(clippy::cast_possible_truncation)]
use aether_chat::records::{
    self, ChatDatagram, Error, FileOffer, Greeting, MAX_COUNTER, MAX_LENGTH, MAX_OFFSET, MAX_TO,
    Record, RollCall, StreamReader,
};
use serde_json::Value;

fn vectors() -> Value {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/data/chat_vectors.json"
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

fn record(v: &Value) -> Record {
    Record {
        kind: v["kind"].as_u64().expect("kind") as u8,
        counter: v["counter"].as_u64().expect("counter") as u32,
        payload: bytes(&v["payload"]),
        precedence: v["precedence"].as_u64().expect("precedence") as u8,
        ack_asked: v["ack_asked"].as_bool().expect("ack_asked"),
        refers: v["refers"].as_u64().map(|r| r as u32),
    }
}

fn error_name(e: &Error) -> &'static str {
    match e {
        Error::Incomplete => "incomplete",
        Error::Malformed(_) => "malformed",
        Error::Invalid(_) => "invalid",
    }
}

fn one(raw: &[u8]) -> Record {
    records::read_record(raw, 0).expect("a record").0
}

#[test]
fn limits_and_constants_are_the_models() {
    let v = vectors();
    assert_eq!(v["version"], u64::from(records::VERSION));
    assert_eq!(v["frame_type"], u64::from(records::FRAME_TYPE));
    assert_eq!(v["limits"]["max_counter"], u64::from(MAX_COUNTER));
    assert_eq!(v["limits"]["max_length"], MAX_LENGTH as u64);
    assert_eq!(v["limits"]["max_offset"], MAX_OFFSET);
    assert_eq!(v["limits"]["max_to"], MAX_TO as u64);
    assert_eq!(
        v["flags"]["ack_of_broadcast"],
        u64::from(records::ACK_OF_BROADCAST)
    );
    assert_eq!(
        v["flags"]["task_by_sender"],
        u64::from(records::TASK_BY_SENDER)
    );
}

#[test]
fn flagged_records_are_the_models() {
    use aether_chat::records::{AckKind, TaskState};
    let v = vectors();
    let made = [
        records::task_update(11, 9, TaskState::Done, false, "count passed"),
        records::task_update(12, 9, TaskState::Cancelled, true, ""),
        records::ack_of_broadcast(13, 4, AckKind::Understood, "copied"),
    ];
    for record in made {
        let want = v["records"]
            .as_array()
            .expect("records")
            .iter()
            .map(|case| bytes(&case["bytes"]))
            .find(|b| one(b).counter == record.counter)
            .expect("the model's record with that counter");
        assert_eq!(record.encode().expect("encodes"), want);
    }
}

#[test]
fn varints() {
    let v = vectors();
    for case in v["varints"].as_array().expect("varints") {
        let value = case["value"].as_u64().expect("value");
        let max = case["max"].as_u64().expect("max") as usize;
        let want = bytes(&case["bytes"]);
        assert_eq!(records::encode_varint(value, max).expect("encodes"), want);
        assert_eq!(
            records::decode_varint(&want, 0, max).expect("decodes"),
            (value, want.len())
        );
    }
    for case in v["bad_varints"].as_array().expect("bad varints") {
        let raw = bytes(&case["bytes"]);
        let max = case["max"].as_u64().expect("max") as usize;
        let got = records::decode_varint(&raw, 0, max).expect_err("refused");
        assert_eq!(error_name(&got), case["error"], "{raw:?}");
    }
}

#[test]
fn records_encode_and_read_as_the_model_does() {
    let v = vectors();
    for case in v["records"].as_array().expect("records") {
        let want = bytes(&case["bytes"]);
        let rec = record(&case["record"]);
        assert_eq!(rec.encode().expect("encodes"), want, "{rec:?}");
        let (back, end) = records::read_record(&want, 0).expect("reads");
        assert_eq!(back, rec);
        assert_eq!(end, want.len());
    }
    for case in v["refused_to_encode"].as_array().expect("refused") {
        let rec = record(case);
        assert!(rec.encode().is_err(), "{rec:?} must be refused");
    }
    for case in v["bad_records"].as_array().expect("bad records") {
        let raw = bytes(&case["bytes"]);
        let got = records::read_record(&raw, 0).expect_err("refused");
        assert_eq!(error_name(&got), case["error"], "{raw:?}");
    }
}

#[test]
fn the_stream_reads_whole_however_it_is_cut() {
    let v = vectors();
    let stream = bytes(&v["stream"]);
    let want: Vec<Record> = v["records"]
        .as_array()
        .expect("records")
        .iter()
        .map(|c| record(&c["record"]))
        .collect();
    assert_eq!(records::read_all(&stream).expect("reads"), want);
    // cuts that a SplitMix64 draw places, as a link's deliveries would
    let mut state: u64 = 11;
    for _ in 0..40 {
        let mut reader = StreamReader::new();
        let mut got = Vec::new();
        let mut pos = 0;
        while pos < stream.len() {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            let step = 1 + (z % 60) as usize;
            let end = (pos + step).min(stream.len());
            got.extend(reader.feed(&stream[pos..end]).expect("feeds"));
            pos = end;
        }
        assert_eq!(got, want);
        assert_eq!(reader.pending(), 0);
    }
}

#[test]
fn greetings() {
    let v = vectors();
    for case in v["greetings"].as_array().expect("greetings") {
        let g = Greeting::read(&one(&bytes(&case["bytes"]))).expect("a greeting");
        assert_eq!(u64::from(g.store), case["store"]);
        assert_eq!(u64::from(g.have_up_to), case["have_up_to"]);
        assert_eq!(u64::from(g.version), case["version"]);
        assert_eq!(g.tactical.as_deref(), case["tactical"].as_str());
        assert_eq!(g.incident.as_deref(), case["incident"].as_str());
        assert_eq!(g.exercise.as_deref(), case["exercise"].as_str());
    }
    for case in v["bad_greetings"].as_array().expect("bad greetings") {
        let got = Greeting::read(&one(&bytes(&case["bytes"]))).expect_err("refused");
        assert_eq!(error_name(&got), case["error"]);
    }
    // one written here is the model's
    let first = &v["greetings"][0];
    let mut g = Greeting::new(
        first["store"].as_u64().expect("store") as u32,
        first["have_up_to"].as_u64().expect("have") as u32,
    );
    assert_eq!(
        g.record().expect("record").encode().expect("encodes"),
        bytes(&first["bytes"])
    );
    let second = &v["greetings"][1];
    g = Greeting::read(&one(&bytes(&second["bytes"]))).expect("a greeting");
    assert_eq!(
        g.record().expect("record").encode().expect("encodes"),
        bytes(&second["bytes"])
    );
}

#[test]
fn typed_payloads() {
    let v = vectors();
    let t = &v["typed"];
    for case in t["text"].as_array().expect("text") {
        assert_eq!(
            records::read_text(&one(&bytes(&case["bytes"]))),
            case["words"]
        );
    }
    for case in t["receipt"].as_array().expect("receipt") {
        let rec = one(&bytes(&case["bytes"]));
        let up_to = records::read_receipt(&rec).expect("a receipt");
        assert_eq!(u64::from(up_to), case["up_to"]);
        let again = match rec.refers {
            Some(refers) => records::receipt_for(up_to, refers),
            None => records::receipt(up_to),
        };
        assert_eq!(
            again.expect("writes").encode().expect("encodes"),
            bytes(&case["bytes"])
        );
    }
    for case in t["ack"].as_array().expect("ack") {
        let (kind, comment) = records::read_ack(&one(&bytes(&case["bytes"]))).expect("an ack");
        assert_eq!(u64::from(kind), case["ack"]);
        assert_eq!(comment, case["comment"]);
    }
    for case in t["form"].as_array().expect("form") {
        let (fp, values) = records::read_form(&one(&bytes(&case["bytes"]))).expect("a form");
        assert_eq!(fp.to_vec(), bytes(&case["fingerprint"]));
        assert_eq!(values, bytes(&case["values"]));
    }
    for case in t["file_offer"].as_array().expect("file offer") {
        let rec = one(&bytes(&case["bytes"]));
        let offer = FileOffer::read(&rec).expect("an offer");
        assert_eq!(offer.size, case["size"].as_u64().expect("size"));
        assert_eq!(offer.sha256.to_vec(), bytes(&case["sha256"]));
        assert_eq!(offer.media_type, case["media_type"]);
        assert_eq!(offer.name, case["name"]);
        let again = offer
            .record(rec.counter)
            .expect("writes")
            .with_precedence(records::Precedence::of(rec.precedence));
        assert_eq!(again, rec);
    }
    for case in t["file_data"].as_array().expect("file data") {
        let (offset, chunk) =
            records::read_file_data(&one(&bytes(&case["bytes"]))).expect("a piece");
        assert_eq!(offset, case["offset"].as_u64().expect("offset"));
        assert_eq!(chunk, bytes(&case["chunk"]));
    }
    for case in t["file_end"].as_array().expect("file end") {
        let why = records::read_file_end(&one(&bytes(&case["bytes"]))).expect("an end");
        assert_eq!(u64::from(why), case["why"]);
    }
    for case in t["coded"].as_array().expect("coded") {
        let (code, words) = records::read_coded(&one(&bytes(&case["bytes"]))).expect("coded");
        assert_eq!(u64::from(code), case["code"]);
        assert_eq!(words, case["words"]);
    }
}

#[test]
fn roll_calls() {
    let v = vectors();
    let t = &v["typed"];
    for case in t["roll_call"].as_array().expect("roll call") {
        let rec = one(&bytes(&case["bytes"]));
        let roll = RollCall::read(&rec).expect("a roll call");
        assert_eq!(
            roll.stations,
            case["stations"]
                .as_array()
                .expect("stations")
                .iter()
                .map(|c| c.as_str().expect("callsign").to_owned())
                .collect::<Vec<_>>()
        );
        assert_eq!(u64::from(roll.slot_ds), case["slot_ds"]);
        assert_eq!(u64::from(roll.gap_ds), case["gap_ds"]);
        for (call, start) in roll
            .stations
            .iter()
            .zip(case["starts_s"].as_array().expect("starts"))
        {
            let got = roll.slot_start_s(call).expect("named");
            assert!(
                (got - start.as_f64().expect("a time")).abs() < 1e-9,
                "{call}: {got} against {start}"
            );
        }
        assert_eq!(roll.slot_start_s("NOBODY"), None);
        let again = roll
            .record(rec.counter)
            .expect("writes")
            .with_precedence(records::Precedence::of(rec.precedence));
        assert_eq!(again, rec);
    }
    for case in t["bad_roll_calls"].as_array().expect("bad roll calls") {
        let got = match records::read_record(&bytes(&case["bytes"]), 0) {
            Ok((rec, _)) => RollCall::read(&rec).err(),
            Err(e) => Some(e),
        };
        assert_eq!(
            got.as_ref().map_or("ok", error_name),
            case["error"],
            "{case}"
        );
    }
}

#[test]
fn chat_datagrams() {
    let v = vectors();
    for case in v["datagrams"].as_array().expect("datagrams") {
        let raw = bytes(&case["bytes"]);
        let d = ChatDatagram::decode(&raw).expect("a datagram");
        assert_eq!(u64::from(d.store), case["store"]);
        assert_eq!(d.to, case["to"]);
        let want: Vec<Record> = case["records"]
            .as_array()
            .expect("records")
            .iter()
            .map(record)
            .collect();
        assert_eq!(d.records, want);
        assert_eq!(d.encode().expect("encodes"), raw);
    }
    for case in v["bad_datagrams"].as_array().expect("bad datagrams") {
        let raw = bytes(&case["bytes"]);
        let got = ChatDatagram::decode(&raw).expect_err("refused");
        assert_eq!(error_name(&got), case["error"], "{raw:?}");
    }
}

#[test]
fn broadcast_files_code_and_decode_as_the_model() {
    use aether_chat::coding::{self, Decoder};
    let v = vectors();
    let b = &v["broadcast"];
    for (x, want) in b["exp"].as_array().expect("exp").iter().enumerate() {
        assert_eq!(
            u64::from(coding::mul(2, x as u8)),
            want.as_u64().expect("byte")
        );
    }
    for (x, want) in b["inverse"]
        .as_array()
        .expect("inverse")
        .iter()
        .enumerate()
        .skip(1)
    {
        assert_eq!(
            u64::from(coding::inverse(x as u8).expect("inverse")),
            want.as_u64().expect("byte")
        );
    }
    for case in b["rows"].as_array().expect("rows") {
        let index = case["index"].as_u64().expect("index") as u32;
        let k = case["k"].as_u64().expect("k") as usize;
        assert_eq!(
            coding::coefficients(index, k),
            bytes(&case["row"]),
            "row {index} of {k}"
        );
    }
    let data = bytes(&b["file"]);
    let size = b["piece"].as_u64().expect("piece") as usize;
    let own = coding::pieces_of(&data, size).expect("pieces");
    for case in b["pieces"].as_array().expect("pieces") {
        let index = case["index"].as_u64().expect("index") as u32;
        assert_eq!(
            coding::make_piece(&own, index),
            bytes(&case["bytes"]),
            "piece {index}"
        );
    }
    let mut decoder = Decoder::new(own.len(), size).expect("decoder");
    for step in b["decode"]["steps"].as_array().expect("steps") {
        let index = step["index"].as_u64().expect("index") as u32;
        let new = decoder.add(index, &coding::make_piece(&own, index));
        assert_eq!(new, step["new"].as_bool().expect("new"), "step {index}");
        assert_eq!(
            decoder.needs() as u64,
            step["needs"].as_u64().expect("needs")
        );
    }
    assert_eq!(
        decoder.file(data.len()).expect("whole"),
        bytes(&b["decode"]["file"])
    );
}

#[test]
fn broadcast_records_read_as_the_model() {
    use aether_chat::coding;
    use aether_chat::records::{Seal, read_piece, read_repair, repair};
    let v = vectors();
    let b = &v["broadcast"];
    let data = bytes(&b["file"]);
    let size = b["piece"].as_u64().expect("piece") as usize;
    let own = coding::pieces_of(&data, size).expect("pieces");
    let s = &b["seal"];
    let mut fid = [0u8; 4];
    fid.copy_from_slice(&bytes(&s["file"]));
    let mut hash = [0u8; 32];
    hash[..4].copy_from_slice(&fid);
    assert_eq!(records::file_id(&hash), fid);
    let seal = Seal {
        file: fid,
        pieces: s["pieces"].as_u64().expect("pieces") as u16,
        piece: s["piece"].as_u64().expect("piece") as u16,
        sent: s["sent"].as_u64().expect("sent"),
        window_ds: s["window_ds"].as_u64().expect("window") as u16,
    };
    let raw = b["records"].as_array().expect("records");
    assert_eq!(
        seal.record().expect("seal").encode().expect("encodes"),
        bytes(&raw[0])
    );
    assert_eq!(Seal::read(&one(&bytes(&raw[0]))).expect("reads"), seal);
    assert_eq!(
        repair(fid, 3).expect("repair").encode().expect("encodes"),
        bytes(&raw[1])
    );
    assert_eq!(read_repair(&one(&bytes(&raw[1]))).expect("reads"), (fid, 3));
    let p = coding::make_piece(&own, 70_000);
    assert_eq!(
        records::piece(fid, 70_000, &p)
            .expect("piece")
            .encode()
            .expect("encodes"),
        bytes(&raw[2])
    );
    let third = one(&bytes(&raw[2]));
    assert_eq!(
        read_piece(&third).expect("reads"),
        (fid, 70_000, p.as_slice())
    );

    for case in b["bad"].as_array().expect("bad") {
        let rec = one(&bytes(&case["bytes"]));
        let got = match records::Kind::of(rec.kind) {
            Some(records::Kind::Seal) => Seal::read(&rec).map(|_| ()),
            Some(records::Kind::Repair) => read_repair(&rec).map(|_| ()),
            _ => read_piece(&rec).map(|_| ()),
        };
        let name = got.as_ref().map_or_else(error_name, |()| "ok");
        assert_eq!(name, case["error"], "{:?}", bytes(&case["bytes"]));
    }
}
