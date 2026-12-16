// SPDX-License-Identifier: MIT OR Apache-2.0
//! The RPMI port (ADR-0153): hosts on TCP on loopback (RP-4 §2), each given its own connection
//! to the control API and a [`Bridge`] between the two.
//!
//! A host's thread owns its bridge and its connection. It wakes every few milliseconds to read
//! the host's lines and the modem's events; a request the bridge makes of the modem is answered
//! before anything else is read, as a WebSocket client's is (`control/server.rs`), so the bridge
//! meets the same order of answers and events it met over the WebSocket.
//!
//! The host's socket is read through a [`PolledStream`], never with a read timeout on it: on
//! Windows a read whose timeout runs out can fail with os error 997 and lose data (`polled.rs`).
//!
//! The port listens on loopback only, whatever the control API's bind: RPMI authenticates
//! nobody (RP-4 §2). A `RadioPost` program on another computer reaches Aether through the
//! control API and its token, by `RadioPost`'s own translator, as before.

use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::bridge::{Bridge, Out};
use super::wire::line_of;
use crate::control::ControlHandle;
use crate::control::protocol::{ConnectionKind, Event, Request, Response};
use crate::polled::{Closer, PolledStream};

/// How long a read of the host waits before the modem's events are looked at again.
const POLL: Duration = Duration::from_millis(10);
/// The longest line a host may write: a `send` of `max_queue` bytes in base64 fits many times.
pub const MAX_LINE: usize = 1 << 20;
/// How long a host that left waits for the modem to take its abort.
const LEAVING: Duration = Duration::from_secs(2);
/// The RPMI port's distance from the control port: 8515 gives RP-4's own default, 8600, and each
/// added radio's control port (8525, 8535, …) a port of its own (8610, 8620, …).
pub const PORT_OVER_CONTROL: u16 = 85;

/// The RPMI port for a daemon whose control API listens on `control_bind`: its port plus
/// [`PORT_OVER_CONTROL`], on loopback. A control port of 0 (any free port, as the tests ask)
/// gives 0 here too. `None` when the bind does not parse.
#[must_use]
pub fn port_for(control_bind: &str) -> Option<SocketAddr> {
    let control: SocketAddr = control_bind.parse().ok()?;
    let port = match control.port() {
        0 => 0,
        port => port.checked_add(PORT_OVER_CONTROL)?,
    };
    Some(SocketAddr::from(([127, 0, 0, 1], port)))
}

/// A line for the daemon's log: what the port saw of its hosts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Whether it is a warning.
    pub warn: bool,
    /// What happened.
    pub text: String,
}

struct Shared {
    running: AtomicBool,
    hosts: AtomicUsize,
    next: AtomicUsize,
    notes: Mutex<Vec<Note>>,
    closers: Mutex<Vec<(usize, Closer)>>,
}

impl Shared {
    fn note(&self, warn: bool, text: String) {
        if let Ok(mut notes) = self.notes.lock() {
            notes.push(Note { warn, text });
        }
    }
}

/// The running RPMI port. Stops, and tells its hosts the modem has gone (RP-4 §2.1), when
/// dropped.
pub struct RpmiServer {
    shared: Arc<Shared>,
    /// Where it listens.
    pub address: SocketAddr,
    accept: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for RpmiServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RpmiServer")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl RpmiServer {
    /// Bind `address` and serve hosts through `handle`.
    ///
    /// # Errors
    /// The address will not bind: another program listens there, most often `RadioPost`'s own
    /// loopback test adapter or a second Aether started by hand on the same control port.
    pub fn start(address: SocketAddr, handle: ControlHandle) -> Result<Self, String> {
        let listener = TcpListener::bind(address).map_err(|e| {
            if e.kind() == io::ErrorKind::AddrInUse {
                format!(
                    "{address} is already in use, so RadioPost reaches this modem through its \
                     own adapter instead: another program listens there"
                )
            } else {
                format!("cannot listen on {address}: {e}")
            }
        })?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let shared = Arc::new(Shared {
            running: AtomicBool::new(true),
            hosts: AtomicUsize::new(0),
            next: AtomicUsize::new(1),
            notes: Mutex::new(Vec::new()),
            closers: Mutex::new(Vec::new()),
        });
        shared.note(false, format!("listening on {address}"));
        let for_accept = Arc::clone(&shared);
        let accept = std::thread::Builder::new()
            .name("aetherd-rpmi-accept".to_owned())
            .spawn(move || {
                for stream in listener.incoming() {
                    if !for_accept.running.load(Ordering::SeqCst) {
                        return;
                    }
                    let Ok(stream) = stream else { continue };
                    admit(stream, &for_accept, &handle);
                }
            })
            .map_err(|e| format!("cannot start the RPMI port: {e}"))?;
        Ok(Self {
            shared,
            address,
            accept: Some(accept),
        })
    }

    /// The hosts connected now.
    #[must_use]
    pub fn hosts(&self) -> usize {
        self.shared.hosts.load(Ordering::SeqCst)
    }

    /// What it has to say for the log since it was last asked.
    #[must_use]
    pub fn take_notes(&self) -> Vec<Note> {
        self.shared
            .notes
            .lock()
            .map(|mut notes| std::mem::take(&mut *notes))
            .unwrap_or_default()
    }

    /// What `status.rpmi` says of it.
    #[must_use]
    pub fn json(&self) -> Value {
        serde_json::json!({
            "listening": true,
            "address": self.address.to_string(),
            "hosts": self.hosts(),
        })
    }
}

impl Drop for RpmiServer {
    fn drop(&mut self) {
        self.shared.running.store(false, Ordering::SeqCst);
        // each host's thread sees `running` fall within its poll and tells its host the modem
        // has gone before it closes the connection (RP-4 §2.1); a host that waits for nothing
        // is let go here
        let deadline = Instant::now() + Duration::from_secs(1);
        while self.hosts() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        if let Ok(closers) = self.shared.closers.lock() {
            for (_, closer) in closers.iter() {
                closer.close();
            }
        }
        // the accept loop is blocked in accept(): a connection of our own wakes it to stop
        let _ = TcpStream::connect_timeout(&self.address, Duration::from_millis(200));
        if let Some(accept) = self.accept.take() {
            let deadline = Instant::now() + Duration::from_secs(1);
            while !accept.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            if accept.is_finished() {
                let _ = accept.join();
            }
        }
    }
}

fn admit(stream: TcpStream, shared: &Arc<Shared>, handle: &ControlHandle) {
    let Ok(reader) = PolledStream::new(&stream, POLL, "aetherd-rpmi-read") else {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    };
    let _ = stream.set_nodelay(true);
    let number = shared.next.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut closers) = shared.closers.lock() {
        closers.push((number, reader.closer()));
    }
    shared.hosts.fetch_add(1, Ordering::SeqCst);
    let for_thread = Arc::clone(shared);
    let handle = handle.clone();
    let spawned = std::thread::Builder::new()
        .name("aetherd-rpmi-host".to_owned())
        .spawn(move || {
            let shared = for_thread;
            let mut connection = handle.open(ConnectionKind::Rpmi);
            let events = connection.handle().subscribe();
            let mut host = Host {
                reader,
                writer: stream,
                bridge: Bridge::new(),
                handle: connection.handle().clone(),
                events,
                held: Vec::new(),
            };
            let why = host.run(&shared.running);
            match &why {
                Some(why) => {
                    shared.note(false, format!("host {number} has gone: {why}"));
                    connection.ended_because(why.clone());
                }
                None => shared.note(false, format!("host {number} has gone")),
            }
            drop(connection);
            if let Ok(mut closers) = shared.closers.lock() {
                closers.retain(|(n, _)| *n != number);
            }
            shared.hosts.fetch_sub(1, Ordering::SeqCst);
        });
    if spawned.is_err() {
        shared.hosts.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One host's connection, its bridge and its control connection.
struct Host {
    reader: PolledStream,
    writer: TcpStream,
    bridge: Bridge,
    handle: ControlHandle,
    events: Receiver<Event>,
    /// Bytes read and not yet ended by an LF.
    held: Vec<u8>,
}

/// Why the port ended a host's connection itself.
enum Ended {
    /// The bridge closed it, as RP-4 says (an unsupported version, a line too long).
    Closed,
    /// Writing to the host failed.
    Failed(String),
}

/// How a host's lines ended this pass.
enum HostInput {
    Lines(Vec<String>),
    TooLong,
    Closed(Option<String>),
}

impl Host {
    /// Carry the host until it leaves or the modem stops: then why, when it was not the host's
    /// own close.
    fn run(&mut self, running: &AtomicBool) -> Option<String> {
        loop {
            if !running.load(Ordering::SeqCst) {
                let outs = self.bridge.modem_lost("the modem is stopping");
                let _ = self.act(outs);
                return Some("the modem is stopping".to_owned());
            }
            let mut outs = Vec::new();
            match self.read_lines() {
                HostInput::Lines(lines) => {
                    for line in lines {
                        outs.extend(self.bridge.from_host(&line));
                    }
                }
                HostInput::TooLong => {
                    outs.extend(self.bridge.from_host("a line longer than the modem takes"));
                    outs.push(Out::CloseHost);
                }
                HostInput::Closed(why) => {
                    self.leave();
                    return why;
                }
            }
            for event in self.events.try_iter().collect::<Vec<_>>() {
                if let Ok(text) = serde_json::to_string(&event) {
                    outs.extend(self.bridge.from_aether(&text));
                }
            }
            if let Some(ended) = self.act(outs) {
                self.leave();
                return match ended {
                    Ended::Closed => None,
                    Ended::Failed(why) => Some(why),
                };
            }
        }
    }

    /// Lines the host wrote since the last pass, waiting at most a poll for the first.
    fn read_lines(&mut self) -> HostInput {
        let mut buffer = [0u8; 8192];
        match self.reader.read(&mut buffer) {
            Ok(0) => return HostInput::Closed(None),
            Ok(count) => self.held.extend_from_slice(&buffer[..count]),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => {}
            Err(e) => return HostInput::Closed(Some(format!("a read failed: {e}"))),
        }
        let mut lines = Vec::new();
        while let Some(end) = self.held.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.held.drain(..=end).collect();
            let line = &line[..line.len() - 1];
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            // a line that is not UTF-8 is no JSON: the bridge refuses it as `malformed`
            lines.push(String::from_utf8(line.to_vec()).unwrap_or_else(|_| "\u{0}".to_owned()));
        }
        if self.held.len() > MAX_LINE {
            return HostInput::TooLong;
        }
        HostInput::Lines(lines)
    }

    /// Do what the bridge asked: lines to the host, requests to the modem, whose answers it
    /// is handed at once, and their own asks after. `Some` when the host's connection ends.
    fn act(&mut self, outs: Vec<Out>) -> Option<Ended> {
        let mut queue: std::collections::VecDeque<Out> = outs.into();
        while let Some(out) = queue.pop_front() {
            match out {
                Out::Host(message) => {
                    let mut line = line_of(&message);
                    line.push('\n');
                    if let Err(e) = self.writer.write_all(line.as_bytes()) {
                        return Some(Ended::Failed(format!("a line could not be written: {e}")));
                    }
                }
                Out::Aether(request) => {
                    let text = self.ask(request);
                    queue.extend(self.bridge.from_aether(&text));
                }
                Out::CloseHost => {
                    let _ = self.writer.shutdown(Shutdown::Both);
                    return Some(Ended::Closed);
                }
            }
        }
        None
    }

    /// One request to the modem, answered as the WebSocket would have answered it: the reply's
    /// text.
    fn ask(&self, request: Value) -> String {
        let response = match serde_json::from_value::<Request>(request) {
            Ok(request) => self.handle.call_and_deliver(request, |response| response),
            Err(e) => Response::failed(
                None,
                crate::control::protocol::ApiError::new(
                    "bad_request",
                    format!("That is not a request this version understands: {e}"),
                    false,
                ),
            ),
        };
        serde_json::to_string(&response).unwrap_or_default()
    }

    /// The host has gone: its call and its link end as `abort` would (RP-4 §1.1), and the
    /// modem is given a moment to take that before the connection, and its claim, go.
    fn leave(&mut self) {
        let outs = self.bridge.host_left();
        let deadline = Instant::now() + LEAVING;
        let mut queue: std::collections::VecDeque<Out> = outs.into();
        while let Some(out) = queue.pop_front() {
            if Instant::now() >= deadline {
                break;
            }
            if let Out::Aether(request) = out {
                let text = self.ask(request);
                queue.extend(self.bridge.from_aether(&text));
            }
        }
    }
}
