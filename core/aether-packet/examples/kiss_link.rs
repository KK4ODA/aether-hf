// SPDX-License-Identifier: MIT OR Apache-2.0
//! An AX.25 packet program on a KISS port, for the P2 bench (`12-packet-ports.md` §3.1): the
//! crate's connected-mode [`Link`] set as Winlink Express sets its packet link (window 4,
//! PACLEN 128, FRACK 2 s, 5 retries), its frames sent with ACKMODE so it knows when each went.
//!
//! `kiss_link HOST:PORT ME PEER SEND_FILE EXPECT OUT_FILE SECONDS` calls PEER as ME, sends the
//! file's bytes, waits for EXPECT bytes back (written to `OUT_FILE`), disconnects, and prints one
//! line of JSON: what came back, how the link ended, and how many times each I frame went out.
//!
//! Like the AGW port's links, the program takes a link's next frames only once the modem has
//! said every frame handed over went: an N(R) taken late is the newest, and a window queued
//! behind a busy channel is not doubled by T1.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use aether_packet::connected::{Config, End, Event, Link, State};

const FEND: u8 = 0xC0;
const FESC: u8 = 0xDB;
const TFEND: u8 = 0xDC;
const TFESC: u8 = 0xDD;
const DATA: u8 = 0x00;
const ACK_MODE: u8 = 0x0C;

fn escaped(kind: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![FEND, kind];
    for &b in body {
        match b {
            FEND => out.extend([FESC, TFEND]),
            FESC => out.extend([FESC, TFESC]),
            _ => out.push(b),
        }
    }
    out.push(FEND);
    out
}

/// KISS frames out of a byte stream, each its type byte first.
#[derive(Default)]
struct Decoder {
    frame: Vec<u8>,
    escape: bool,
}

impl Decoder {
    fn push(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for &b in bytes {
            if b == FEND {
                if !self.frame.is_empty() {
                    out.push(std::mem::take(&mut self.frame));
                }
                self.escape = false;
            } else if self.escape {
                self.frame.push(match b {
                    TFEND => FEND,
                    TFESC => FESC,
                    other => other,
                });
                self.escape = false;
            } else if b == FESC {
                self.escape = true;
            } else {
                self.frame.push(b);
            }
        }
        out
    }
}

/// The information field of an I frame, for counting its transmissions; `None` for any other.
fn information(frame: &[u8]) -> Option<&[u8]> {
    let end = frame.iter().position(|b| b & 1 == 1)?;
    let control = *frame.get(end + 1)?;
    (control & 1 == 0).then(|| frame.get(end + 3..).unwrap_or(&[]))
}

#[allow(
    clippy::too_many_lines,
    reason = "one bench program, read top to bottom"
)]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let [_, address, me, peer, send_file, expect, out_file, seconds] = args.as_slice() else {
        eprintln!("usage: kiss_link HOST:PORT ME PEER SEND_FILE EXPECT OUT_FILE SECONDS");
        std::process::exit(2);
    };
    let send = std::fs::read(send_file).expect("the file to send");
    let expect: usize = expect.parse().expect("a byte count");
    let budget: f64 = seconds.parse().expect("seconds");
    let socket = TcpStream::connect(address).expect("the KISS port");
    socket.set_nodelay(true).ok();
    let mut writer = socket.try_clone().expect("a second handle");
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    let mut reader = socket;
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });

    let config = Config {
        t1_s: 2.0,
        retries: 5,
        ..Config::default()
    };
    let mut link = Link::new(me, config).expect("a callsign");
    let started = Instant::now();
    let now = || started.elapsed().as_secs_f64();
    link.connect(now(), peer, &[]).expect("a callsign to call");
    let mut decoder = Decoder::default();
    let mut unsent: HashMap<u16, Vec<u8>> = HashMap::new();
    let mut next_id: u16 = 0;
    let mut times: HashMap<Vec<u8>, u32> = HashMap::new();
    let mut got = Vec::new();
    let mut queued = false;
    let mut asked_end = false;
    let mut connected_at = None;
    let mut end: Option<End> = None;
    let mut frames_sent = 0u32;

    loop {
        let t = now();
        if t > budget {
            break;
        }
        let wait = link.deadline().map_or(0.05, |d| (d - t).clamp(0.0, 0.05));
        if let Ok(bytes) = rx.recv_timeout(Duration::from_secs_f64(wait)) {
            for frame in decoder.push(&bytes) {
                let Some((&kind, body)) = frame.split_first() else {
                    continue;
                };
                match kind & 0x0F {
                    DATA => link.on_frame(now(), body),
                    ACK_MODE if body.len() >= 2 => {
                        let id = u16::from_be_bytes([body[0], body[1]]);
                        if let Some(sent) = unsent.remove(&id) {
                            frames_sent += 1;
                            if let Some(info) = information(&sent) {
                                *times.entry(info.to_vec()).or_default() += 1;
                            }
                            if unsent.is_empty() {
                                link.on_sent(now());
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        link.tick(now());
        got.extend(link.take_received());
        for event in link.take_events() {
            match event {
                Event::Connected => connected_at = Some(now()),
                Event::Disconnected(why) => end = Some(why),
            }
        }
        if end.is_some() {
            break;
        }
        if link.state() == State::Connected && !queued {
            link.send(&send);
            queued = true;
        }
        if queued && !asked_end && got.len() >= expect && link.pending() == 0 {
            link.disconnect(now());
            asked_end = true;
        }
        if unsent.is_empty() {
            for frame in link.take_frames() {
                next_id = next_id.wrapping_add(1);
                let mut body = next_id.to_be_bytes().to_vec();
                body.extend(&frame);
                writer
                    .write_all(&escaped(ACK_MODE, &body))
                    .expect("the KISS port");
                unsent.insert(next_id, frame);
            }
        }
    }
    std::fs::write(out_file, &got).expect("the output file");
    let most = times.values().copied().max().unwrap_or(0);
    let twice_or_more = times.values().filter(|&&n| n > 1).count();
    let over_twice = times.values().filter(|&&n| n > 2).count();
    println!(
        "{{\"connected_s\": {}, \"ended\": {}, \"end_s\": {:.1}, \"got\": {}, \
         \"i_frames\": {}, \"frames_sent\": {frames_sent}, \"most_sends\": {most}, \
         \"sent_twice\": {twice_or_more}, \"sent_more_than_twice\": {over_twice}}}",
        connected_at.map_or("null".to_owned(), |t| format!("{t:.1}")),
        end.map_or("null".to_owned(), |e| format!("\"{e:?}\"")),
        now(),
        got.len(),
        times.len(),
    );
}
