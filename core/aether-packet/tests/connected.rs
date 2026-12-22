//! Two connected-mode links over a simulated half-duplex 1200 bit/s channel.

use aether_packet::ax25::{Address, decode};
use aether_packet::connected::{Config, End, Event, Link, State};

/// `SplitMix64`, so a run repeats.
struct Draws(u64);

impl Draws {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        #[allow(clippy::cast_precision_loss)]
        let u = (z >> 11) as f64 / (1u64 << 53) as f64;
        u
    }
}

/// One station: its link, and frames waiting for the channel.
struct Station {
    link: Link,
    waiting: Vec<Vec<u8>>,
    got: Vec<u8>,
    events: Vec<Event>,
    present: bool,
}

/// A channel only one station keys at a time, with a TNC's TXDELAY, a random wait before
/// keying, and frames lost at `loss`. `digi` marks every digipeater as having repeated.
struct Air {
    t: f64,
    busy_until: f64,
    loss: f64,
    draws: Draws,
    /// (arrival, to station, frame)
    flying: Vec<(f64, usize, Vec<u8>)>,
    stations: [Station; 2],
    keyed: u32,
}

const STEP: f64 = 0.05;
const TXDELAY: f64 = 0.3;

impl Air {
    fn new(a: Link, b: Link, loss: f64, seed: u64) -> Self {
        let station = |link| Station {
            link,
            waiting: Vec::new(),
            got: Vec::new(),
            events: Vec::new(),
            present: true,
        };
        Self {
            t: 0.0,
            busy_until: 0.0,
            loss,
            draws: Draws(seed),
            flying: Vec::new(),
            stations: [station(a), station(b)],
            keyed: 0,
        }
    }

    fn collect(&mut self) {
        for s in &mut self.stations {
            s.waiting.extend(s.link.take_frames());
            s.got.extend(s.link.take_received());
            s.events.extend(s.link.take_events());
        }
    }

    fn step(&mut self) {
        let now = self.t;
        let mut arrived = Vec::new();
        self.flying.retain(|(at, to, f)| {
            if *at <= now {
                arrived.push((*to, f.clone()));
                false
            } else {
                true
            }
        });
        for (to, f) in arrived {
            if self.stations[to].present {
                // A digipeater in the path has repeated it by the time it arrives.
                let f = repeated(&f);
                self.stations[to].link.on_frame(now, &f);
            }
        }
        for s in &mut self.stations {
            s.link.tick(now);
        }
        self.collect();
        if now >= self.busy_until {
            let first = usize::from(self.draws.unit() < 0.5);
            for who in [first, 1 - first] {
                let s = &mut self.stations[who];
                if s.waiting.is_empty() || !s.present {
                    s.waiting.clear();
                    continue;
                }
                let mut end = now + TXDELAY;
                for f in s.waiting.drain(..) {
                    #[allow(clippy::cast_precision_loss)]
                    let air = (f.len() + 4) as f64 * 8.0 / 1200.0;
                    end += air;
                    if self.draws.unit() >= self.loss {
                        self.flying.push((end + 0.01, 1 - who, f));
                    }
                }
                self.keyed += 1;
                self.busy_until = end + 0.05;
                break;
            }
        }
        self.t += STEP;
    }

    fn run_until(&mut self, limit: f64, mut done: impl FnMut(&Self) -> bool) -> bool {
        while self.t < limit {
            self.step();
            if done(self) {
                return true;
            }
        }
        false
    }
}

/// Set the "has been repeated" bit of every digipeater.
fn repeated(frame: &[u8]) -> Vec<u8> {
    let mut f = frame.to_vec();
    let mut i = 13;
    while f[i] & 1 == 0 && i + 7 < f.len() {
        i += 7;
        f[i] |= 0x80;
    }
    f
}

fn data(n: usize, seed: u8) -> Vec<u8> {
    (0..n)
        .map(|i| u8::try_from((i * 31 + usize::from(seed)) % 251).unwrap())
        .collect()
}

fn pair(loss: f64, seed: u64) -> Air {
    let a = Link::new("KK4ODA", Config::default()).unwrap();
    let mut b = Link::new("WD5EMA-10", Config::default()).unwrap();
    b.listen(true);
    Air::new(a, b, loss, seed)
}

fn connected(air: &Air) -> bool {
    air.stations
        .iter()
        .all(|s| s.link.state() == State::Connected)
}

fn transfer(loss: f64, seed: u64) -> (f64, u32) {
    let mut air = pair(loss, seed);
    air.stations[0].link.connect(0.0, "WD5EMA-10", &[]).unwrap();
    air.collect();
    assert!(air.run_until(120.0, connected), "no link at loss {loss}");
    let up = data(6000, 1);
    let down = data(4000, 2);
    air.stations[0].link.send(&up);
    air.stations[1].link.send(&down);
    let ok = air.run_until(3000.0, |a| {
        a.stations[1].got.len() >= up.len() && a.stations[0].got.len() >= down.len()
    });
    assert!(
        ok,
        "transfer at loss {loss} seed {seed} stalled at {:.0} s: {:?} {:?}, got {} and {}",
        air.t,
        air.stations[0].events,
        air.stations[1].events,
        air.stations[1].got.len(),
        air.stations[0].got.len()
    );
    assert_eq!(air.stations[1].got, up);
    assert_eq!(air.stations[0].got, down);
    let t = air.t;
    let now = air.t;
    air.stations[0].link.disconnect(now);
    air.collect();
    let ended = air.run_until(air.t + 300.0, |a| {
        a.stations
            .iter()
            .all(|s| s.link.state() == State::Disconnected)
    });
    assert!(ended, "the link did not end at loss {loss} seed {seed}");
    assert_eq!(
        air.stations[0].events,
        vec![Event::Connected, Event::Disconnected(End::Asked)]
    );
    assert_eq!(
        air.stations[1].events,
        vec![Event::Connected, Event::Disconnected(End::ByPeer)]
    );
    (t, air.keyed)
}

#[test]
fn ten_kilobytes_cross_a_clean_channel_both_ways() {
    let (t, keyed) = transfer(0.0, 1);
    eprintln!("clean: {t:.0} s, {keyed} transmissions");
    // 10 000 bytes at 1200 bit/s are 67 s of air alone.
    assert!(t < 200.0, "took {t:.0} s");
}

#[test]
fn a_lossy_channel_delays_but_never_garbles() {
    for seed in 1..=6 {
        let (t, keyed) = transfer(0.2, seed);
        eprintln!("loss 0.2 seed {seed}: {t:.0} s, {keyed} transmissions");
    }
    for seed in 1..=3 {
        transfer(0.3, seed);
    }
}

#[test]
fn a_channel_too_lossy_to_carry_ends_the_link_with_a_prefix_delivered() {
    for seed in 1..=4 {
        let mut air = pair(0.6, seed);
        air.stations[0].link.connect(0.0, "WD5EMA-10", &[]).unwrap();
        air.collect();
        if !air.run_until(300.0, connected) {
            continue;
        }
        let up = data(6000, 1);
        air.stations[0].link.send(&up);
        let ended = air.run_until(20_000.0, |a| {
            a.stations[1].got.len() == up.len()
                || a.stations
                    .iter()
                    .any(|s| s.link.state() == State::Disconnected)
        });
        assert!(ended, "seed {seed}: neither carried nor ended");
        let got = &air.stations[1].got;
        assert_eq!(got[..], up[..got.len()], "seed {seed}: garbled");
    }
}

#[test]
fn a_station_that_does_not_listen_refuses() {
    let a = Link::new("KK4ODA", Config::default()).unwrap();
    let b = Link::new("WD5EMA-10", Config::default()).unwrap();
    let mut air = Air::new(a, b, 0.0, 3);
    air.stations[0].link.connect(0.0, "WD5EMA-10", &[]).unwrap();
    air.collect();
    air.run_until(30.0, |a| !a.stations[0].events.is_empty());
    assert_eq!(
        air.stations[0].events,
        vec![Event::Disconnected(End::Refused)]
    );
}

#[test]
fn a_call_to_nobody_ends_after_its_tries() {
    let mut air = pair(0.0, 4);
    air.stations[1].present = false;
    air.stations[0].link.connect(0.0, "WD5EMA-10", &[]).unwrap();
    air.collect();
    let ended = air.run_until(200.0, |a| !a.stations[0].events.is_empty());
    assert!(ended, "the call never ended");
    assert_eq!(
        air.stations[0].events,
        vec![Event::Disconnected(End::NoAnswer)]
    );
    assert_eq!(air.keyed, 10, "one SABM a try");
}

#[test]
fn a_station_that_vanishes_mid_transfer_ends_the_link() {
    let mut air = pair(0.0, 5);
    air.stations[0].link.connect(0.0, "WD5EMA-10", &[]).unwrap();
    air.collect();
    assert!(air.run_until(60.0, connected));
    air.stations[0].link.send(&data(3000, 3));
    air.run_until(air.t + 5.0, |_| false);
    air.stations[1].present = false;
    let ended = air.run_until(air.t + 400.0, |a| {
        a.stations[0].link.state() == State::Disconnected
    });
    assert!(ended);
    assert_eq!(
        air.stations[0].events.last(),
        Some(&Event::Disconnected(End::NoAnswer))
    );
}

#[test]
fn an_idle_link_is_polled_and_stays_up() {
    let mut air = pair(0.0, 6);
    air.stations[0].link.connect(0.0, "WD5EMA-10", &[]).unwrap();
    air.collect();
    assert!(air.run_until(60.0, connected));
    let before = air.keyed;
    air.run_until(700.0, |_| false);
    assert!(connected(&air));
    assert!(air.keyed > before, "T3 polls the idle link");
}

#[test]
fn a_call_through_a_digipeater_names_it_and_is_answered_back_through_it() {
    let a = Link::new("KK4ODA", Config::default()).unwrap();
    let mut b = Link::new("WD5EMA-10", Config::default()).unwrap();
    b.listen(true);
    let mut air = Air::new(a, b, 0.0, 7);
    air.stations[0]
        .link
        .connect(0.0, "WD5EMA-10", &["KK4ODA-4"])
        .unwrap();
    let sabm = air.stations[0].link.take_frames();
    let d = decode(&sabm[0]).unwrap();
    assert_eq!(d.via, vec![Address::parse("KK4ODA-4").unwrap()]);
    // Not yet repeated: the station called ignores it.
    air.stations[1].link.on_frame(0.0, &sabm[0]);
    let answer = air.stations[1].link.take_frames();
    assert!(
        answer.is_empty(),
        "answered an unrepeated frame: {answer:?}"
    );
    air.stations[0].waiting.extend(sabm);
    assert!(air.run_until(60.0, connected));
    air.stations[1].link.send(b"[WL2K-5.0-B2FWIHJM$]\r");
    air.run_until(air.t + 30.0, |a| !a.stations[0].got.is_empty());
    assert_eq!(air.stations[0].got, b"[WL2K-5.0-B2FWIHJM$]\r");
}

#[test]
fn a_sabme_is_answered_with_dm() {
    let mut b = Link::new("WD5EMA-10", Config::default()).unwrap();
    b.listen(true);
    let mut sabme = Address {
        flag: true,
        ..Address::parse("WD5EMA-10").unwrap()
    }
    .encode(false)
    .to_vec();
    sabme.extend(Address::parse("KK4ODA").unwrap().encode(true));
    sabme.push(0x7F);
    b.on_frame(0.0, &sabme);
    let f = b.take_frames();
    assert_eq!(decode(&f[0]).unwrap().control, 0x1F, "DM with F");
    assert_eq!(b.state(), State::Disconnected);
}
