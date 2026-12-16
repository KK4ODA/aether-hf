//! A session through an Aether FM digipeater (ADR-0152), the daemon's stations end to end: A
//! calls B through C, and A and B never hear each other. C relays each transmission in the
//! relay slot after it, and nothing two stations send ever meets at a receiver.

use std::f64::consts::PI;

use aether_link::State;
use aetherd::{Station, StationConfig, air::fm::FmAir, ptt::NullPtt, station::CallAsked};

const RATE: usize = 48_000;
const BLOCK: usize = 960;

/// Three FM stations: A and B each hear only C, C hears both, through a limiting channel with
/// white noise.
struct Three {
    stations: Vec<Station<NullPtt>>,
    limit: f32,
    noise: f32,
    state: u64,
    played: [u64; 3],
    /// Blocks in which a station heard two others at once (only C can).
    collisions: usize,
    /// Blocks in which A or B played while C did: C would miss it.
    over_digi: usize,
}

const A: usize = 0;
const B: usize = 1;
const C: usize = 2;

impl Three {
    fn new(limit: f32, noise: f32, digipeater: Option<&str>) -> Self {
        let config = |call: &str, digi: Option<&str>| StationConfig {
            callsign: call.to_owned(),
            wait_for_clear: false,
            digipeater: digi.map(str::to_owned),
            ..StationConfig::default()
        };
        let station = |call: &str, digi: Option<&str>, seed: u64| {
            Station::with_air(
                config(call, digi),
                NullPtt::default(),
                seed,
                Box::new(FmAir::new(call)),
            )
        };
        Self {
            stations: vec![
                station("W4ODA", None, 1),
                station("KK4XYZ", None, 2),
                station("WD5EMA", digipeater, 3),
            ],
            limit,
            noise,
            state: 0x0bad_cafe_1234_5678,
            played: [0; 3],
            collisions: 0,
            over_digi: 0,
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

    fn run(&mut self, seconds: f64, mut done: impl FnMut(&[Station<NullPtt>]) -> bool) -> bool {
        let blocks = (seconds * RATE as f64 / BLOCK as f64) as usize;
        let mut sent = [
            vec![0.0f32; BLOCK],
            vec![0.0f32; BLOCK],
            vec![0.0f32; BLOCK],
        ];
        for _ in 0..blocks {
            for (i, station) in self.stations.iter_mut().enumerate() {
                let start = self.played[i];
                station.device_played(start);
                self.played[i] += BLOCK as u64;
                sent[i].fill(0.0);
                let handed = station.playback(&mut sent[i]).expect("playback");
                station.device_drains_at(start + handed as u64);
            }
            let loud = |audio: &[f32]| audio.iter().any(|s| s.abs() > 1e-6);
            let on = [loud(&sent[A]), loud(&sent[B]), loud(&sent[C])];
            if on[A] && on[B] {
                self.collisions += 1;
            }
            if on[C] && (on[A] || on[B]) {
                self.over_digi += 1;
            }
            let limit = self.limit;
            let clip = |s: f32| s.clamp(-limit, limit);
            let mut heard = [
                vec![0.0f32; BLOCK],
                vec![0.0f32; BLOCK],
                vec![0.0f32; BLOCK],
            ];
            for n in 0..BLOCK {
                let noise = [self.gauss(), self.gauss(), self.gauss()];
                heard[A][n] = clip(sent[C][n]) + noise[0] * self.noise;
                heard[B][n] = clip(sent[C][n]) + noise[1] * self.noise;
                heard[C][n] = clip(sent[A][n]) + clip(sent[B][n]) + noise[2] * self.noise;
            }
            for (station, audio) in self.stations.iter_mut().zip(&heard) {
                station.capture(audio).expect("capture");
            }
            if done(&self.stations) {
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

fn via(digi: &str) -> CallAsked {
    CallAsked {
        via: Some(digi.to_owned()),
        ..CallAsked::default()
    }
}

fn three(digipeater: Option<&str>) -> Three {
    let drive = 0.25f32;
    let limit = drive * 10f32.powf(-12.0 / 20.0);
    Three::new(limit, limit * 0.01, digipeater)
}

#[test]
fn a_session_goes_end_to_end_through_a_digipeater() {
    let mut air = three(Some("WD5EMA-5"));
    assert_eq!(air.stations[C].digipeater_callsign(), Some("WD5EMA-5"));
    air.stations[A]
        .connect_asked("KK4XYZ", None, &via("WD5EMA-5"))
        .expect("idle");
    assert!(
        air.run(120.0, |s| s[A].connected() && s[B].connected()),
        "never connected through the digipeater"
    );
    assert!(air.stations[A].engine().relayed() && air.stations[B].engine().relayed());
    assert_eq!(air.stations[A].engine().via(), Some("WD5EMA-5"));
    // the digipeater takes no part in the session itself
    assert_eq!(air.stations[C].state(), State::Idle);
    assert!(air.stations[C].digipeater_relaying());

    let (to_b, to_a) = (bytes(1500, 1), bytes(400, 2));
    air.stations[A].send(&to_b);
    air.stations[B].send(&to_a);
    let delivered = air.run(400.0, |s| {
        s[A].queued_bytes() == 0 && s[B].queued_bytes() == 0
    });
    let at_b = air.stations[B].take_received();
    let at_a = air.stations[A].take_received();
    assert!(delivered, "the data never went");
    assert_eq!(at_b, to_b, "what reached KK4XYZ");
    assert_eq!(at_a, to_a, "what reached W4ODA");
    air.stations[A].disconnect();
    assert!(
        air.run(180.0, |s| s
            .iter()
            .all(|x| x.state() == State::Idle && !x.transmitting())),
        "never idle"
    );
    assert_eq!(air.collisions, 0, "A and B keyed at once, into C");
    assert_eq!(air.over_digi, 0, "a station keyed over the digipeater");
    let status = air.stations[C].digipeater_status();
    assert!(
        status["relayed"].as_u64().is_some_and(|n| n >= 4),
        "{status}"
    );
}

#[test]
fn a_call_through_a_station_that_relays_nothing_is_not_answered() {
    // C is set to relay nothing: A's call through it reaches nobody, and B, which cannot hear
    // A, never answers
    let mut air = three(None);
    air.stations[A]
        .connect_asked("KK4XYZ", None, &via("WD5EMA-5"))
        .expect("idle");
    let connected = air.run(90.0, |s| s[A].connected() || s[B].connected());
    assert!(
        !connected,
        "a session came up through a station that relays nothing"
    );
    assert!(air.stations[C].take_tags().is_empty(), "C keyed");
}

#[test]
fn hf_refuses_a_call_through_a_digipeater() {
    let mut station = Station::new(
        StationConfig {
            callsign: "W4ODA".to_owned(),
            ..StationConfig::default()
        },
        NullPtt::default(),
        1,
    );
    assert!(
        station
            .connect_asked("KK4XYZ", None, &via("WD5EMA-5"))
            .is_err_and(|why| why.contains("digipeater"))
    );
}
