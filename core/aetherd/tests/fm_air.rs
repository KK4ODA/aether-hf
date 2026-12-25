//! Two stations on Aether FM's air (ADR-0116, ADR-0117, ADR-0119; Phase D, step 10.4): the
//! daemon's station runs the native FM modem end to end. A call with its level ladder, an
//! acceptance with the called station's, both ways of data, and the end, through a channel that
//! limits the audio as an FM transmitter's limiter does. Each station must come out calibrated,
//! its level under the limit, and the two must never transmit at once.

use std::{cell::RefCell, f64::consts::PI, rc::Rc};

use aether_link::{PhyTiming, State, TxFrame};
use aetherd::{
    Station, StationConfig,
    air::{
        Air, AirInfo, ChannelSense, FrameDecoder, Heard, HeardFrame, Listening, Rendered, RungInfo,
        fm::FmAir,
    },
    ptt::NullPtt,
};

const RATE: usize = 48_000;
const BLOCK: usize = 960;

/// What a station's FM air says of its level, read after every block.
#[derive(Debug, Clone, Copy, Default)]
struct Seen {
    level_db: f64,
    calibrated: bool,
}

/// FM's air with its level watched from outside the station.
struct Watched {
    air: FmAir,
    seen: Rc<RefCell<Seen>>,
}

impl Watched {
    fn note(&self) {
        *self.seen.borrow_mut() = Seen {
            level_db: self.air.level_db(),
            calibrated: self.air.calibrated(),
        };
    }
}

impl Air for Watched {
    fn name(&self) -> &'static str {
        self.air.name()
    }
    fn info(&self) -> AirInfo {
        self.air.info()
    }
    fn timing(&self) -> PhyTiming {
        self.air.timing()
    }
    fn ladder(&self) -> Vec<RungInfo> {
        self.air.ladder()
    }
    fn take_block(&mut self, audio: &[f32], how: Listening, now: f64) -> Option<f64> {
        self.air.take_block(audio, how, now)
    }
    fn listen_next(&mut self) -> Heard {
        let heard = self.air.listen_next();
        self.note();
        heard
    }
    fn block_power(&self) -> Option<f64> {
        self.air.block_power()
    }
    fn rung_of(&self, frame: &HeardFrame) -> Option<usize> {
        self.air.rung_of(frame)
    }
    fn decoder(&self) -> Rc<RefCell<dyn FrameDecoder>> {
        self.air.decoder()
    }
    fn render(&mut self, frames: &[TxFrame], lead_s: f64) -> Result<Option<Rendered>, String> {
        let rendered = self.air.render(frames, lead_s);
        self.note();
        rendered
    }
    fn sense(&self) -> &dyn ChannelSense {
        self.air.sense()
    }
    fn sense_mut(&mut self) -> &mut dyn ChannelSense {
        self.air.sense_mut()
    }
    fn restart_front_end(&mut self) {
        self.air.restart_front_end();
    }
    fn lose_captured(&mut self, samples: usize) {
        self.air.lose_captured(samples);
    }
    fn identifies_every_transmission(&self) -> bool {
        self.air.identifies_every_transmission()
    }
    fn link_protocol(&self) -> Option<u8> {
        self.air.link_protocol()
    }
    fn capabilities(&self, offered: u8) -> u8 {
        self.air.capabilities(offered)
    }
    fn data_level_qdb(&self) -> Option<i16> {
        self.air.data_level_qdb()
    }
    fn beacon_levels(&self) -> Option<aether_link::BeaconLevels> {
        self.air.beacon_levels()
    }
    fn heard_beacon(
        &mut self,
        callsign: &str,
        start_s: f64,
        levels: Option<&aether_link::BeaconLevels>,
    ) {
        self.air.heard_beacon(callsign, start_s, levels);
        self.note();
    }
    fn take_packets(&mut self) -> Vec<aetherd::air::HeardPacket> {
        self.air.take_packets()
    }
    fn packet_audio(&self, frames: &[Vec<u8>], flags_s: f64) -> Option<Vec<f32>> {
        self.air.packet_audio(frames, flags_s)
    }
    fn set_packet_format(&mut self, format: aetherd::config::PacketFormat) {
        self.air.set_packet_format(format);
    }
    fn packet_format(&self) -> Option<aetherd::config::PacketFormat> {
        self.air.packet_format()
    }
}

/// Two FM stations joined by a limiting channel with white noise.
struct Pair {
    a: Station<NullPtt>,
    b: Station<NullPtt>,
    seen: [Rc<RefCell<Seen>>; 2],
    /// The limit, as a sample's magnitude.
    limit: f32,
    noise: f32,
    state: u64,
    played: [u64; 2],
    /// Blocks in which both stations played audio.
    overlaps: usize,
}

impl Pair {
    fn new(limit: f32, noise: f32) -> Self {
        let config = |call: &str| StationConfig {
            callsign: call.to_owned(),
            wait_for_clear: false,
            ..StationConfig::default()
        };
        let watched = |call: &str| {
            let seen = Rc::new(RefCell::new(Seen::default()));
            (
                Watched {
                    air: FmAir::new(call),
                    seen: Rc::clone(&seen),
                },
                seen,
            )
        };
        let (air_a, seen_a) = watched("W4ODA");
        let (air_b, seen_b) = watched("KK4XYZ");
        Self {
            a: Station::with_air(config("W4ODA"), NullPtt::default(), 1, Box::new(air_a)),
            b: Station::with_air(config("KK4XYZ"), NullPtt::default(), 2, Box::new(air_b)),
            seen: [seen_a, seen_b],
            limit,
            noise,
            state: 0x1234_5678_9abc_def0,
            played: [0, 0],
            overlaps: 0,
        }
    }

    fn gauss(&mut self) -> f32 {
        let mut draw = || {
            self.state ^= self.state >> 12;
            self.state ^= self.state << 25;
            self.state ^= self.state >> 27;
            ((self.state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64)
                .max(1e-12)
        };
        let (u1, u2) = (draw(), draw());
        ((-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()) as f32
    }

    fn run(
        &mut self,
        seconds: f64,
        mut done: impl FnMut(&Station<NullPtt>, &Station<NullPtt>) -> bool,
    ) -> bool {
        let blocks = (seconds * RATE as f64 / BLOCK as f64) as usize;
        let mut from_a = vec![0.0f32; BLOCK];
        let mut from_b = vec![0.0f32; BLOCK];
        for _ in 0..blocks {
            let [start_a, start_b] = self.played;
            self.a.device_played(start_a);
            self.b.device_played(start_b);
            self.played[0] += BLOCK as u64;
            self.played[1] += BLOCK as u64;
            from_a.fill(0.0);
            from_b.fill(0.0);
            let handed_a = self.a.playback(&mut from_a).expect("playback");
            let handed_b = self.b.playback(&mut from_b).expect("playback");
            self.a.device_drains_at(start_a + handed_a as u64);
            self.b.device_drains_at(start_b + handed_b as u64);
            let loud = |audio: &[f32]| audio.iter().any(|s| s.abs() > 1e-6);
            if loud(&from_a) && loud(&from_b) {
                self.overlaps += 1;
            }
            let mut to_a = vec![0.0f32; BLOCK];
            let mut to_b = vec![0.0f32; BLOCK];
            for i in 0..BLOCK {
                let (limit, na, nb) = (self.limit, self.gauss(), self.gauss());
                to_b[i] = from_a[i].clamp(-limit, limit) + na * self.noise;
                to_a[i] = from_b[i].clamp(-limit, limit) + nb * self.noise;
            }
            self.a.capture(&to_a).expect("capture");
            self.b.capture(&to_b).expect("capture");
            if done(&self.a, &self.b) {
                return true;
            }
        }
        false
    }
}

fn bytes(n: usize, seed: u8) -> Vec<u8> {
    (0..n)
        .map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed))
        .collect()
}

fn both_idle(a: &Station<NullPtt>, b: &Station<NullPtt>) -> bool {
    a.state() == State::Idle && b.state() == State::Idle && !a.transmitting() && !b.transmitting()
}

#[test]
fn two_fm_stations_calibrate_and_carry_a_session() {
    // the limit 12 dB under the drive's sine (the station's `tx_level`, 0.25), and noise some
    // 40 dB under the limit
    let drive = 0.25f32;
    let limit = drive * 10f32.powf(-12.0 / 20.0);
    let mut pair = Pair::new(limit, limit * 0.01);
    pair.a.connect("KK4XYZ").expect("idle");
    assert!(
        pair.run(60.0, |a, b| a.connected() && b.connected()),
        "never connected"
    );
    let (to_b, to_a) = (bytes(3000, 1), bytes(800, 2));
    pair.a.send(&to_b);
    pair.b.send(&to_a);
    let delivered = pair.run(240.0, |a, b| a.queued_bytes() == 0 && b.queued_bytes() == 0);
    let (at_b, at_a) = (pair.b.take_received(), pair.a.take_received());
    assert!(delivered, "the data never went");
    assert_eq!(at_b, to_b, "what reached KK4XYZ");
    assert_eq!(at_a, to_a, "what reached W4ODA");
    pair.a.disconnect();
    assert!(pair.run(120.0, both_idle), "never idle");

    assert_eq!(pair.overlaps, 0, "both stations played at once");
    for (call, seen) in ["W4ODA", "KK4XYZ"].iter().zip(&pair.seen) {
        let seen = *seen.borrow();
        assert!(seen.calibrated, "{call} never calibrated: {seen:?}");
        // a frame's peaks stand some 8 dB over its RMS: under a -12 dB limit, the level the
        // ladder finds is well under it
        assert!(
            seen.level_db < -14.0 && seen.level_db > -30.0,
            "{call} at {seen:?}"
        );
    }
    for station in [&pair.a, &pair.b] {
        assert_eq!(station.engine().timing().floor_modes, 0);
        assert!(station.busy_detector().is_none());
        // `capabilities` is FM's own: its ladder, its width, its protocol
        let caps = station.air_capabilities().expect("FM's capabilities");
        assert_eq!(caps["phy"], "aether-fm");
        assert_eq!(caps["bandwidths_hz"], serde_json::json!([2400]));
        assert_eq!(caps["modes"].as_array().map(Vec::len), Some(10));
        assert_eq!(caps["link_protocol"], 35);
    }
    // ADR-0123: each transmission names its sender in its header or control frame, a call
    // in its body; no Morse identifier goes, and no transmission leaves its header out
    for (call, station) in ["W4ODA", "KK4XYZ"].iter().zip([&mut pair.a, &mut pair.b]) {
        assert!(
            station.identifier_for(call).is_none(),
            "{call} has an identifier"
        );
        let tags: Vec<serde_json::Value> = station
            .take_tags()
            .iter()
            .map(|tag| serde_json::from_str(tag).expect("a tag is JSON"))
            .collect();
        assert!(
            !tags.is_empty(),
            "{call} keyed nothing: {} tags",
            tags.len()
        );
        for tag in &tags {
            assert_eq!(tag["cw_id"], false, "{call}: {tag}");
            let frames = tag["frames"].as_array().expect("frames");
            let first = frames
                .first()
                .unwrap_or_else(|| panic!("{call} keyed nothing: {tag}"));
            assert!(
                first["c"] == "control" || first["kind"] == "ConnectReq",
                "{call} sent a transmission with no header: {tag}"
            );
        }
    }
}

#[test]
fn beacons_calibrate_two_stations_that_never_called() {
    // the network calibrates the newcomer (ADR-0149): A's beacon carries a ladder; B judges it
    // and names A in its own beacon with the level heard best; A takes it. Then A names B.
    let drive = 0.25f32;
    let limit = drive * 10f32.powf(-12.0 / 20.0);
    let mut pair = Pair::new(limit, limit * 0.01);
    let quiet = |a: &Station<NullPtt>, b: &Station<NullPtt>| !a.transmitting() && !b.transmitting();
    pair.a.beacon(None).expect("A beacons");
    pair.run(1.0, |_, _| false);
    assert!(pair.run(30.0, quiet), "A's beacon never ended");
    for seen in &pair.seen {
        assert!(
            !seen.borrow().calibrated,
            "nobody named yet: {:?}",
            seen.borrow()
        );
    }
    pair.b.beacon(None).expect("B beacons");
    pair.run(1.0, |_, _| false);
    assert!(pair.run(30.0, quiet), "B's beacon never ended");
    let a = *pair.seen[0].borrow();
    assert!(a.calibrated, "B's beacon named A: {a:?}");
    assert!(a.level_db < -14.0 && a.level_db > -30.0, "A at {a:?}");
    assert!(!pair.seen[1].borrow().calibrated, "nobody named B yet");
    pair.a.beacon(None).expect("A beacons again");
    pair.run(1.0, |_, _| false);
    assert!(pair.run(30.0, quiet), "A's second beacon never ended");
    let b = *pair.seen[1].borrow();
    assert!(b.calibrated, "A's beacon named B: {b:?}");
    assert!(b.level_db < -14.0 && b.level_db > -30.0, "B at {b:?}");
    assert_eq!(pair.overlaps, 0);
}

#[test]
fn the_link_states_fm_s_protocol_and_no_hf_bandwidth() {
    let air = FmAir::new("W4ODA");
    assert_eq!(
        air.link_protocol(),
        Some(aether_link::frames::FM_PROTOCOL_BASE + 3)
    );
    // what an FM station states keeps none of HF's bandwidth bits
    assert_eq!(air.capabilities(0xff) & 0x06, 0);
}

#[test]
fn a_kiss_clients_ax25_frame_goes_as_packet_and_is_heard() {
    // ADR-0125 stage P-b: on the FM air a KISS client's AX.25 frame goes as 1200 Bd AFSK,
    // through the same limiting channel, and the other station's packet receiver reads it
    let drive = 0.25f32;
    let limit = drive * 10f32.powf(-12.0 / 20.0);
    let mut pair = Pair::new(limit, limit * 0.01);
    let frame = aether_packet::ax25::ui_frame("W4ODA", "APRS", b"!3349.00N/08419.00W-test", &[])
        .expect("an AX.25 frame");
    let queued = pair
        .a
        .send_datagram(aetherd::station::DatagramRequest {
            frame_type: 0,
            frame: frame.clone(),
            reference: Some("one".to_owned()),
            rung: None,
            wait_for_clear: true,
            persistence: 1.0,
            slot_s: 0.1,
            dial_hz: None,
            group: None,
            txdelay_s: 0.0,
        })
        .expect("queued");
    assert_eq!(queued.fragments, 1);
    // 45 flags of preamble, the frame with its FCS, 3 flags: about half a second
    assert!(queued.air_s > 0.4 && queued.air_s < 1.0, "{queued:?}");
    let quiet = |a: &Station<NullPtt>, _: &Station<NullPtt>| !a.transmitting();
    pair.run(1.0, |_, _| false);
    assert!(pair.run(10.0, quiet), "the packet never ended");
    pair.run(1.0, |_, _| false);
    let heard = pair.b.take_packets();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(heard[0].frame, frame);
    let reports = pair.a.take_datagram_reports();
    assert_eq!(reports.len(), 1);
    assert!(reports[0].sent, "{reports:?}");
    assert_eq!(pair.overlaps, 0);
}

#[test]
fn a_kiss_clients_window_goes_in_one_keying_and_each_frame_is_reported() {
    // ADR-0125 §7: a packet TNC sends a client's frames queued together as one transmission
    // (one preamble, frames back to back), and each is heard and reported on its own; a longer
    // TXDELAY lengthens the preamble
    let drive = 0.25f32;
    let limit = drive * 10f32.powf(-12.0 / 20.0);
    let mut pair = Pair::new(limit, limit * 0.01);
    let frames: Vec<Vec<u8>> = (0..3u8)
        .map(|n| {
            aether_packet::ax25::ui_frame("W4ODA", "APRS", &[b'a' + n; 60], &[])
                .expect("an AX.25 frame")
        })
        .collect();
    // the channel read clear first, so the first frame could leave the moment it is queued
    pair.run(4.0, |_, _| false);
    let mut air_s = Vec::new();
    for (n, frame) in frames.iter().enumerate() {
        let queued = pair
            .a
            .send_datagram(aetherd::station::DatagramRequest {
                frame_type: 0,
                frame: frame.clone(),
                reference: Some(format!("f{n}")),
                rung: None,
                wait_for_clear: true,
                persistence: 1.0,
                slot_s: 0.1,
                dial_hz: None,
                group: Some("kiss:1".to_owned()),
                txdelay_s: if n == 0 { 0.8 } else { 0.0 },
            })
            .expect("queued");
        air_s.push(queued.air_s);
        // a program hands its window over a frame at a time, a round trip apart
        pair.run(0.04, |_, _| false);
    }
    // 0.8 s of TXDELAY asks for more flags than the air's own preamble
    assert!(air_s[0] > air_s[1] + 0.2, "{air_s:?}");
    let mut keyings = 0;
    let mut was = false;
    let mut count = |a: &Station<NullPtt>, _: &Station<NullPtt>| {
        let now = a.transmitting();
        if now && !was {
            keyings += 1;
        }
        was = now;
        false
    };
    pair.run(8.0, &mut count);
    assert_eq!(keyings, 1, "the window went in one keying");
    let heard = pair.b.take_packets();
    assert_eq!(heard.len(), 3, "{heard:?}");
    for (got, sent) in heard.iter().zip(&frames) {
        assert_eq!(&got.frame, sent);
    }
    let reports = pair.a.take_datagram_reports();
    assert_eq!(reports.len(), 3, "{reports:?}");
    assert!(reports.iter().all(|r| r.sent), "{reports:?}");
    assert_eq!(pair.overlaps, 0);
}

#[test]
fn the_packet_format_setting_reaches_the_fm_air_and_every_format_is_heard() {
    // `[kiss] packet_format` is live: the next packet goes in it, and the other station's
    // packet receiver hears each of the three
    let frame = aether_packet::ax25::ui_frame("W4ODA", "APRS", b"!3349.00N/08419.00W-test", &[])
        .expect("an AX.25 frame");
    let mut air_s = Vec::new();
    for (word, format) in [
        ("hdlc", aetherd::config::PacketFormat::Hdlc),
        ("fx25", aetherd::config::PacketFormat::Fx25),
        ("il2p", aetherd::config::PacketFormat::Il2p),
    ] {
        let drive = 0.25f32;
        let limit = drive * 10f32.powf(-12.0 / 20.0);
        let mut pair = Pair::new(limit, limit * 0.01);
        assert_eq!(
            pair.a.packet_format(),
            Some(aetherd::config::PacketFormat::Fx25)
        );
        let mut config: aetherd::config::Config = toml::from_str(&format!(
            "callsign = \"W4ODA\"\n[radio]\nwait_for_clear = false\n\
             [regulatory]\nprofile = \"none\"\n[kiss]\npacket_format = \"{word}\"\n"
        ))
        .expect("a configuration");
        config.audio.tx_level = f64::from(drive);
        pair.a.apply_live(&config);
        assert_eq!(pair.a.packet_format(), Some(format));
        let queued = pair
            .a
            .send_datagram(aetherd::station::DatagramRequest {
                frame_type: 0,
                frame: frame.clone(),
                reference: None,
                rung: None,
                wait_for_clear: true,
                persistence: 1.0,
                slot_s: 0.1,
                dial_hz: None,
                group: None,
                txdelay_s: 0.0,
            })
            .expect("queued");
        air_s.push(queued.air_s);
        let quiet = |a: &Station<NullPtt>, _: &Station<NullPtt>| !a.transmitting();
        pair.run(1.0, |_, _| false);
        assert!(pair.run(10.0, quiet), "{word}: the packet never ended");
        pair.run(1.0, |_, _| false);
        let heard = pair.b.take_packets();
        assert_eq!(heard.len(), 1, "{word}: {heard:?}");
        assert_eq!(heard[0].frame, frame, "{word}");
    }
    // FX.25's tag and check bytes make it the longest of the three
    assert!(air_s[1] > air_s[0] && air_s[1] > air_s[2], "{air_s:?}");
}

#[test]
fn a_frame_that_is_not_ax25_is_refused_on_the_fm_air() {
    let mut pair = Pair::new(0.1, 0.001);
    let refused = pair.a.send_datagram(aetherd::station::DatagramRequest {
        frame_type: 0,
        frame: vec![1, 2, 3],
        reference: None,
        rung: None,
        wait_for_clear: true,
        persistence: 1.0,
        slot_s: 0.1,
        dial_hz: None,
        group: None,
        txdelay_s: 0.0,
    });
    assert!(
        matches!(&refused, Err(aetherd::station::DatagramRefusal::Invalid(why)) if why.contains("AX.25")),
        "{refused:?}"
    );
}

#[test]
fn an_fm_station_reports_its_level_and_floor_for_the_channel_chart() {
    // The panel's channel chart draws a reading only when both the level and the floor are
    // there; FM's squelch keeps a floor but the metrics once read only HF's busy detector's, so
    // an FM radio's window said "no audio measured yet" all session.
    let mut pair = Pair::new(0.06, 0.003);
    pair.run(3.0, |_, _| false);
    let metrics = aetherd::control::methods::metrics(&pair.a);
    let level = metrics["level_db"].as_f64().expect("a level");
    let floor = metrics["noise_floor_db"].as_f64().expect("a floor");
    assert!(
        floor.is_finite() && floor <= level + 1e-9,
        "level {level}, floor {floor}"
    );
}
