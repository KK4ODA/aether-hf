// SPDX-License-Identifier: MIT OR Apache-2.0
//! The AGW port's connected-mode links, with no I/O (ADR-0125 §8, roadmap P10-10).
//!
//! A client registers callsigns (`X`) and the port answers calls to them; a client calls out
//! (`C`, `v`) as any callsign. Each link is one `aether_packet::connected::Link`, one station at
//! each end. A frame heard goes to the link with the same two stations; a call to a registered
//! callsign goes to that callsign's listener, which becomes the link when it answers, and a new
//! listener takes its place. So one callsign holds several links at once, one a station, as a
//! gateway does.
//!
//! What comes out is frames for the air, grouped by link so a link's window goes in one
//! keying, and AGWPE frames for the clients: `C` when a link comes up, `D` for what it
//! received, `d` when it ends. The wording of `C` and `d` is AGWPE's, which programs read.

use aether_packet::ax25::{self, Address};
use aether_packet::connected::{Config, End, Event, Link, State};

use super::frame::{Frame, PID_NONE};

/// Frames handed to the modem that it has not reported in this long count as gone: a modem
/// that lost its report must not hold a link still for good.
const UNSENT_GIVE_UP_S: f64 = 120.0;

/// Something the links want done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Out {
    /// Frames to put on the air in order, one link's, in one keying if they can.
    Air {
        /// The link they belong to, for the keying's group.
        link: u64,
        /// The AX.25 frames, without FCS.
        frames: Vec<Vec<u8>>,
    },
    /// A frame for one client.
    Client {
        /// The client.
        client: u64,
        /// The AGWPE frame.
        frame: Frame,
    },
}

/// One link up, or on its way up or down.
#[derive(Debug)]
struct Item {
    id: u64,
    client: u64,
    /// This end's callsign, as the client named it.
    me: String,
    /// The other end's.
    peer: String,
    link: Link,
    /// This end called.
    outgoing: bool,
    /// Frames handed to the modem and not yet reported sent ([`Links::sent`]). While any wait,
    /// the link's timers stand still: a repeat made then would only queue behind its frame.
    unsent: usize,
    /// When the oldest of them was handed over.
    unsent_since: f64,
}

/// A callsign a client registered, and the link that answers calls to it.
#[derive(Debug)]
struct Registration {
    client: u64,
    call: String,
    listener: Link,
}

/// Every link of the port.
#[derive(Debug)]
pub struct Links {
    config: Config,
    items: Vec<Item>,
    registered: Vec<Registration>,
    out: Vec<Out>,
    next_id: u64,
}

/// A callsign as AX.25 has it: upper case, no `-0`. `None` when it is not one.
#[must_use]
pub fn normal(call: &str) -> Option<String> {
    Address::parse(call.trim()).ok().map(|a| a.to_string())
}

impl Links {
    /// No links, no callsigns.
    #[must_use]
    pub fn new(config: Config) -> Self {
        Self {
            config,
            items: Vec::new(),
            registered: Vec::new(),
            out: Vec::new(),
            next_id: 1,
        }
    }

    /// What to do, in order, since the last call.
    pub fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }

    /// Register `call` for `client`: calls to it are answered. False when it is not a
    /// callsign or another client holds it.
    pub fn register(&mut self, client: u64, call: &str) -> bool {
        let Some(call) = normal(call) else {
            return false;
        };
        if let Some(held) = self.registered.iter().find(|r| r.call == call) {
            return held.client == client;
        }
        let Ok(mut listener) = Link::new(&call, self.config) else {
            return false;
        };
        listener.listen(true);
        self.registered.push(Registration {
            client,
            call,
            listener,
        });
        true
    }

    /// Stop answering calls to `call` for `client`. Links already up stay up.
    pub fn unregister(&mut self, client: u64, call: &str) {
        let call = normal(call);
        self.registered
            .retain(|r| !(r.client == client && Some(&r.call) == call.as_ref()));
    }

    /// The callsigns `client` holds.
    #[must_use]
    pub fn registrations(&self, client: u64) -> Vec<String> {
        self.registered
            .iter()
            .filter(|r| r.client == client)
            .map(|r| r.call.clone())
            .collect()
    }

    /// A client gone: its callsigns released and its links ended at once.
    pub fn client_gone(&mut self, client: u64, now: f64) {
        self.registered.retain(|r| r.client != client);
        for item in self.items.iter_mut().filter(|i| i.client == client) {
            item.link.abort();
        }
        self.settle(now);
        self.items.retain(|i| i.client != client);
    }

    /// Call `to` as `from` through `via`, for `client`.
    ///
    /// # Errors
    /// A callsign is not one, or a link between the two is up already.
    pub fn connect(
        &mut self,
        client: u64,
        now: f64,
        from: &str,
        to: &str,
        via: &[String],
    ) -> Result<(), String> {
        let (Some(me), Some(peer)) = (normal(from), normal(to)) else {
            return Err(format!("{from} or {to} is not an AX.25 callsign"));
        };
        if self.find(&me, &peer).is_some() {
            return Err(format!("a link from {me} to {peer} is up already"));
        }
        let mut link = Link::new(&me, self.config).map_err(|e| e.to_string())?;
        let via: Vec<&str> = via.iter().map(String::as_str).collect();
        link.connect(now, &peer, &via).map_err(|e| e.to_string())?;
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Item {
            id,
            client,
            me,
            peer,
            link,
            outgoing: true,
            unsent: 0,
            unsent_since: now,
        });
        self.settle(now);
        Ok(())
    }

    /// Queue data on the link from `from` to `to`. False when there is none.
    pub fn send(&mut self, now: f64, from: &str, to: &str, data: &[u8]) -> bool {
        let Some(index) = self.index(from, to) else {
            return false;
        };
        self.items[index].link.send(data);
        self.items[index].link.tick(now);
        self.settle(now);
        true
    }

    /// End the link from `from` to `to` once what is queued has gone. False when there is none.
    pub fn disconnect(&mut self, now: f64, from: &str, to: &str) -> bool {
        let Some(index) = self.index(from, to) else {
            return false;
        };
        self.items[index].link.disconnect(now);
        self.settle(now);
        true
    }

    /// Frames waiting on the link from `from` to `to`: queued and not yet acknowledged, in
    /// frames of the link's size (AGWPE's `Y`).
    #[must_use]
    pub fn outstanding(&self, from: &str, to: &str) -> u32 {
        self.index(from, to).map_or(0, |i| {
            let bytes = self.items[i].link.pending();
            u32::try_from(bytes.div_ceil(self.config.paclen.max(1))).unwrap_or(u32::MAX)
        })
    }

    /// Frames waiting on every link (AGWPE's `y`).
    #[must_use]
    pub fn outstanding_all(&self) -> u32 {
        self.items
            .iter()
            .map(|i| i.link.pending().div_ceil(self.config.paclen.max(1)))
            .sum::<usize>()
            .try_into()
            .unwrap_or(u32::MAX)
    }

    /// Links up or on their way.
    #[must_use]
    pub fn count(&self) -> usize {
        self.items.len()
    }

    /// A frame heard on the channel, without its FCS.
    pub fn heard(&mut self, now: f64, bytes: &[u8]) {
        let Ok(frame) = ax25::decode(bytes) else {
            return;
        };
        let (me, peer) = (frame.dest.to_string(), frame.source.to_string());
        let found = self.find(&me, &peer);
        for (index, item) in self.items.iter_mut().enumerate() {
            if Some(index) != found {
                item.link.channel_busy(now);
            }
        }
        if let Some(index) = found {
            self.items[index].link.on_frame(now, bytes);
            self.settle(now);
            return;
        }
        let Some(at) = self.registered.iter().position(|r| r.call == me) else {
            return;
        };
        let registration = &mut self.registered[at];
        registration.listener.on_frame(now, bytes);
        let frames = registration.listener.take_frames();
        if registration.listener.state() == State::Disconnected {
            // a DM to a stray frame, or nothing
            if !frames.is_empty() {
                let link = self.next_id;
                self.next_id += 1;
                self.out.push(Out::Air { link, frames });
            }
            registration.listener.take_events();
            return;
        }
        // it answered a call: it becomes the link, and a new listener takes its place
        let client = registration.client;
        let Ok(mut fresh) = Link::new(&me, self.config) else {
            return;
        };
        fresh.listen(true);
        let mut link = std::mem::replace(&mut registration.listener, fresh);
        let id = self.next_id;
        self.next_id += 1;
        // what it already made goes out first, in order
        let mut pending = frames;
        pending.extend(link.take_frames());
        let events = link.take_events();
        self.items.push(Item {
            id,
            client,
            me,
            peer,
            link,
            outgoing: false,
            unsent: pending.len(),
            unsent_since: now,
        });
        if !pending.is_empty() {
            self.out.push(Out::Air {
                link: id,
                frames: pending,
            });
        }
        let index = self.items.len() - 1;
        self.handle_events(index, events);
        self.settle(now);
    }

    /// When [`Links::tick`] next has something to do: links with frames still waiting for the
    /// air have nothing to do until they go, or until the modem is given up on.
    #[must_use]
    pub fn deadline(&self) -> Option<f64> {
        self.items
            .iter()
            .filter_map(|i| {
                if i.unsent == 0 {
                    i.link.deadline()
                } else {
                    Some(i.unsent_since + UNSENT_GIVE_UP_S)
                }
            })
            .min_by(f64::total_cmp)
    }

    /// Run the timers due at `now`.
    pub fn tick(&mut self, now: f64) {
        for item in &mut self.items {
            if item.unsent > 0 && now >= item.unsent_since + UNSENT_GIVE_UP_S {
                // the modem never said: the frames count as gone, and the link's own repeats
                // recover what did not go
                item.unsent = 0;
                item.link.on_sent(now);
            }
            if item.unsent == 0 && item.link.deadline().is_some_and(|d| now >= d) {
                item.link.tick(now);
            }
        }
        self.settle(now);
    }

    /// One frame of `link`'s left the transmitter, or will never go (the modem refused it or
    /// cut it short: the link's own repeats then recover it). When the link has none left
    /// waiting, its T1 counts from now.
    pub fn sent(&mut self, now: f64, link: u64) {
        let Some(item) = self.items.iter_mut().find(|i| i.id == link) else {
            return;
        };
        item.unsent = item.unsent.saturating_sub(1);
        if item.unsent == 0 {
            item.link.on_sent(now);
        }
        self.settle(now);
    }

    fn find(&self, me: &str, peer: &str) -> Option<usize> {
        self.items.iter().position(|i| i.me == me && i.peer == peer)
    }

    fn index(&self, from: &str, to: &str) -> Option<usize> {
        let (me, peer) = (normal(from)?, normal(to)?);
        self.find(&me, &peer)
    }

    /// Collect every link's frames, data and events, and drop the links that ended. A link
    /// whose last frames have not gone keeps its next ones until they have: they are made
    /// as they leave, with what the link knows then (`Link::take_frames`), one keying at a time.
    fn settle(&mut self, now: f64) {
        for index in 0..self.items.len() {
            let frames = if self.items[index].unsent == 0 {
                self.items[index].link.take_frames()
            } else {
                Vec::new()
            };
            if !frames.is_empty() {
                self.items[index].unsent = frames.len();
                self.items[index].unsent_since = now;
                self.out.push(Out::Air {
                    link: self.items[index].id,
                    frames,
                });
            }
            let received = self.items[index].link.take_received();
            if !received.is_empty() {
                let item = &self.items[index];
                let mut frame = Frame::new(0, b'D')
                    .calls(&item.peer, &item.me)
                    .data(&received);
                frame.pid = PID_NONE;
                self.out.push(Out::Client {
                    client: item.client,
                    frame,
                });
            }
            let events = self.items[index].link.take_events();
            self.handle_events(index, events);
        }
        self.items.retain(|i| i.link.state() != State::Disconnected);
    }

    fn handle_events(&mut self, index: usize, events: Vec<Event>) {
        let item = &self.items[index];
        for event in events {
            let (kind, text) = match event {
                Event::Connected if item.outgoing => {
                    (b'C', format!("*** CONNECTED With Station {}\r", item.peer))
                }
                Event::Connected => (b'C', format!("*** CONNECTED To Station {}\r", item.peer)),
                Event::Disconnected(End::NoAnswer) => (
                    b'd',
                    format!("*** DISCONNECTED RETRYOUT With {}\r", item.peer),
                ),
                Event::Disconnected(End::Refused) => {
                    (b'd', format!("*** {} busy, disconnected\r", item.peer))
                }
                Event::Disconnected(_) => (
                    b'd',
                    format!("*** DISCONNECTED From Station {}\r", item.peer),
                ),
            };
            let mut bytes = text.into_bytes();
            bytes.push(0);
            let frame = Frame::new(0, kind).calls(&item.peer, &item.me).data(&bytes);
            self.out.push(Out::Client {
                client: item.client,
                frame: Frame { pid: 0, ..frame },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two link tables joined by a perfect channel: every frame one puts out the other hears
    /// at once, and every client frame is kept by side.
    struct Pair {
        a: Links,
        b: Links,
        now: f64,
        to_a: Vec<Frame>,
        to_b: Vec<Frame>,
        keyings: usize,
    }

    impl Pair {
        fn new() -> Self {
            Self {
                a: Links::new(Config::default()),
                b: Links::new(Config::default()),
                now: 0.0,
                to_a: Vec::new(),
                to_b: Vec::new(),
                keyings: 0,
            }
        }

        /// Pass frames both ways and run the timers until nothing moves, for `seconds`.
        fn run(&mut self, seconds: f64) {
            let end = self.now + seconds;
            loop {
                let mut moved = false;
                for (from_a, out) in [(true, self.a.take_out()), (false, self.b.take_out())] {
                    for o in out {
                        moved = true;
                        match o {
                            Out::Air { link, frames } => {
                                self.keyings += 1;
                                for f in frames {
                                    if from_a {
                                        self.a.sent(self.now, link);
                                        self.b.heard(self.now, &f);
                                    } else {
                                        self.b.sent(self.now, link);
                                        self.a.heard(self.now, &f);
                                    }
                                }
                            }
                            Out::Client { frame, .. } => {
                                if from_a {
                                    self.to_a.push(frame);
                                } else {
                                    self.to_b.push(frame);
                                }
                            }
                        }
                    }
                }
                if moved {
                    continue;
                }
                let next = [self.a.deadline(), self.b.deadline()]
                    .into_iter()
                    .flatten()
                    .min_by(f64::total_cmp);
                match next {
                    Some(t) if t <= end => {
                        self.now = t.max(self.now);
                        self.a.tick(self.now);
                        self.b.tick(self.now);
                    }
                    _ => {
                        self.now = end;
                        return;
                    }
                }
            }
        }
    }

    fn data_of(frames: &[Frame]) -> Vec<u8> {
        frames
            .iter()
            .filter(|f| f.kind == b'D')
            .flat_map(|f| f.data.clone())
            .collect()
    }

    #[test]
    fn a_call_to_a_registered_callsign_comes_up_and_carries_data_both_ways() {
        let mut p = Pair::new();
        assert!(p.b.register(7, "n0gw-10"));
        p.a.connect(3, 0.0, "KK4ODA", "N0GW-10", &[])
            .expect("connect");
        p.run(10.0);
        assert!(
            p.to_a
                .iter()
                .any(|f| f.kind == b'C' && f.text() == "*** CONNECTED With Station N0GW-10"),
            "{:?}",
            p.to_a
        );
        assert!(
            p.to_b.iter().any(|f| f.kind == b'C'
                && f.text() == "*** CONNECTED To Station KK4ODA"
                && f.from == "KK4ODA"
                && f.to == "N0GW-10"),
            "{:?}",
            p.to_b
        );
        let one: Vec<u8> = (0..2000u32).map(|i| (i % 251) as u8).collect();
        let two: Vec<u8> = (0..1500u32).map(|i| (i % 241) as u8).collect();
        assert!(p.a.send(p.now, "KK4ODA", "N0GW-10", &one));
        assert!(p.b.send(p.now, "N0GW-10", "KK4ODA", &two));
        p.run(120.0);
        assert_eq!(data_of(&p.to_b), one);
        assert_eq!(data_of(&p.to_a), two);
        assert_eq!(p.a.outstanding("KK4ODA", "N0GW-10"), 0);
        assert!(p.a.disconnect(p.now, "KK4ODA", "N0GW-10"));
        p.run(30.0);
        assert!(p.to_a.iter().any(|f| f.kind == b'd'), "{:?}", p.to_a);
        assert!(p.to_b.iter().any(|f| f.kind == b'd'), "{:?}", p.to_b);
        assert_eq!((p.a.count(), p.b.count()), (0, 0));
    }

    #[test]
    fn one_callsign_holds_links_to_two_stations_at_once() {
        let mut p = Pair::new();
        assert!(p.b.register(7, "N0GW-10"));
        p.a.connect(3, 0.0, "KK4ODA", "N0GW-10", &[])
            .expect("connect");
        p.a.connect(4, 0.0, "WD5EMA", "N0GW-10", &[])
            .expect("connect");
        p.run(10.0);
        assert_eq!(p.b.count(), 2);
        assert!(p.a.send(p.now, "KK4ODA", "N0GW-10", b"first"));
        assert!(p.a.send(p.now, "WD5EMA", "N0GW-10", b"second"));
        p.run(30.0);
        let from = |who: &str| -> Vec<u8> {
            p.to_b
                .iter()
                .filter(|f| f.kind == b'D' && f.from == who)
                .flat_map(|f| f.data.clone())
                .collect()
        };
        assert_eq!(from("KK4ODA"), b"first");
        assert_eq!(from("WD5EMA"), b"second");
    }

    #[test]
    fn a_call_to_a_callsign_nobody_registered_gets_no_link() {
        let mut p = Pair::new();
        p.a.connect(3, 0.0, "KK4ODA", "N0GW-10", &[])
            .expect("connect");
        p.run(80.0);
        assert_eq!(p.b.count(), 0);
        assert!(
            p.to_a
                .iter()
                .any(|f| f.kind == b'd' && f.text().contains("RETRYOUT")),
            "{:?}",
            p.to_a
        );
    }

    #[test]
    fn a_callsign_is_held_by_one_client_and_released_when_it_goes() {
        let mut links = Links::new(Config::default());
        assert!(links.register(1, "N0GW-10"));
        assert!(links.register(1, "n0gw-10"), "the same client again");
        assert!(!links.register(2, "N0GW-10"), "another client");
        assert!(!links.register(2, "not a call"));
        links.client_gone(1, 0.0);
        assert!(links.register(2, "N0GW-10"));
        assert_eq!(links.registrations(2), vec!["N0GW-10".to_owned()]);
    }

    #[test]
    fn a_window_of_frames_comes_out_as_one_group() {
        let mut p = Pair::new();
        assert!(p.b.register(7, "N0GW-10"));
        p.a.connect(3, 0.0, "KK4ODA", "N0GW-10", &[])
            .expect("connect");
        p.run(10.0);
        let _ = p.a.take_out();
        assert!(p.a.send(p.now, "KK4ODA", "N0GW-10", &[7u8; 512]));
        let out = p.a.take_out();
        let groups: Vec<usize> = out
            .iter()
            .filter_map(|o| match o {
                Out::Air { frames, .. } => Some(frames.len()),
                Out::Client { .. } => None,
            })
            .collect();
        assert_eq!(groups, vec![4], "four I frames of 128 bytes, one group");
    }
}
