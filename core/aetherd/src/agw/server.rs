// SPDX-License-Identifier: MIT OR Apache-2.0
//! The AGW TCP port, wired to the modem through its own control API (ADR-0125 §8).
//!
//! Like the KISS port it is a *client* of the control API: frames go out by `datagram.send`
//! (type 0, which the FM air sends as 1200 Bd packet), and what the radio hears comes in as
//! `packet` events. The port itself runs AX.25 connected mode for its clients
//! ([`super::links`]), as AGWPE and Dire Wolf do, so a program that asks `C` gets a link
//! without knowing AX.25.
//!
//! * One radio port, port 0, 1200 Bd.
//! * Several clients at once. A callsign is registered by one client at a time; calls to it
//!   are answered for that client, as many at once as stations call.
//! * Each link's frames go to the modem as one group, so a window goes in one keying.
//! * UI (`M`, `V`) and raw (`K`) frames from a client go as they are.
//! * Monitoring: `k` gives a client every frame heard, raw; `m` gives UI frames heard as
//!   AGWPE's `U` text.
//! * The port is the FM air's packet TNC: an Aether FM session holds its frames at the
//!   station, as it holds the KISS port's (ADR-0125 §7).

use std::{
    io::{Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use aether_packet::ax25;
use aether_packet::connected::Config as LinkConfig;
use serde::Serialize;
use serde_json::json;

use super::frame::{Frame, Reader};
use super::links::{Links, Out};
use crate::control::{
    methods::{from_base64, to_base64},
    protocol::{ControlHandle, Request},
};
use crate::polled::{Closer, PolledStream};

/// AGWPE's port, which RMS Packet, Winlink Express, Pat and the APRS programs assume.
pub const DEFAULT_PORT: u16 = 8000;

/// The most programs connected at once.
pub const MAX_CLIENTS: usize = 8;

/// How long a reader or the hub waits before checking whether it should stop, and how often
/// the links' timers are looked at.
const POLL: Duration = Duration::from_millis(50);

/// How often a full queue is tried again.
const RETRY: Duration = Duration::from_millis(250);

/// How long a refusal of the same kind stays out of the log once said.
const QUIET: Duration = Duration::from_secs(60);

/// The version the port says it is (`R`): AGWPE 2005.127, as Dire Wolf answers, which every
/// client takes.
const VERSION: (u32, u32) = (2005, 127);

/// How the AGW port is set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgwConfig {
    /// Whether to listen at all.
    pub enabled: bool,
    /// Where to listen.
    pub bind: String,
    /// Log what each client asks and each link does, never what it carries.
    pub trace: bool,
}

impl Default for AgwConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            bind: format!("127.0.0.1:{DEFAULT_PORT}"),
            trace: false,
        }
    }
}

/// One connected client, as the status shows it.
#[derive(Debug, Clone, Serialize)]
pub struct ClientInfo {
    /// The port's number for it.
    pub id: u64,
    /// Where it connected from.
    pub peer: String,
    /// When, ms since the epoch.
    pub since_ms: u64,
    /// The callsigns it registered.
    pub callsigns: Vec<String>,
}

/// The port's state, for `status`.
#[derive(Debug, Clone, Default, Serialize)]
pub struct AgwStatus {
    /// Whether it listens.
    pub listening: bool,
    /// Where.
    pub address: Option<String>,
    /// Why it does not, when it was asked to.
    pub error: Option<String>,
    /// The clients connected.
    pub clients: Vec<ClientInfo>,
    /// Connected-mode links up or on their way.
    pub links: usize,
    /// Frames handed to the modem.
    pub frames_out: u64,
    /// Frames heard and handed to the links or the clients.
    pub frames_in: u64,
}

/// A line for the daemon's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// A warning rather than information.
    pub warn: bool,
    /// What to say.
    pub text: String,
}

struct Client {
    id: u64,
    peer: String,
    since_ms: u64,
    writer: TcpStream,
    closer: Closer,
    /// `m`: UI frames heard, as text.
    monitor: bool,
    /// `k`: every frame heard, raw.
    raw: bool,
}

struct Shared {
    config: Mutex<AgwConfig>,
    running: AtomicBool,
    clients: Mutex<Vec<Client>>,
    links: Mutex<Links>,
    /// The links' clock: seconds since the port started.
    started: Instant,
    status: Mutex<AgwStatus>,
    notes: Mutex<Vec<Note>>,
    quiet: Mutex<Vec<(String, Instant)>>,
    next_id: AtomicU64,
    /// The next frame's reference, by which the modem's `datagram-sent` names it.
    next_ref: AtomicU64,
    /// Frames for the modem, a link's (or a client's) at a time, to the sending thread.
    air: Mutex<mpsc::Sender<(String, Vec<Vec<u8>>)>>,
}

impl Shared {
    fn config(&self) -> AgwConfig {
        self.config
            .lock()
            .map_or_else(|poisoned| poisoned.into_inner().clone(), |c| c.clone())
    }

    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    fn note(&self, warn: bool, text: impl Into<String>) {
        if let Ok(mut notes) = self.notes.lock() {
            if notes.len() >= 512 {
                notes.remove(0);
            }
            notes.push(Note {
                warn,
                text: text.into(),
            });
        }
    }

    fn note_once(&self, key: &str, warn: bool, text: impl Into<String>) {
        let now = Instant::now();
        if let Ok(mut quiet) = self.quiet.lock() {
            quiet.retain(|(_, at)| now.duration_since(*at) < QUIET);
            if quiet.iter().any(|(k, _)| k == key) {
                return;
            }
            quiet.push((key.to_owned(), now));
        }
        self.note(warn, text);
    }

    fn trace(&self, text: impl FnOnce() -> String) {
        if self.config().trace {
            self.note(false, text());
        }
    }

    fn with_status(&self, change: impl FnOnce(&mut AgwStatus)) {
        if let Ok(mut status) = self.status.lock() {
            change(&mut status);
        }
    }

    /// Run `act` on the links, then carry out what they want done.
    fn with_links<T>(&self, act: impl FnOnce(&mut Links, f64) -> T) -> T {
        let now = self.now();
        let (value, out) = {
            let mut links = match self.links.lock() {
                Ok(links) => links,
                Err(poisoned) => poisoned.into_inner(),
            };
            let value = act(&mut links, now);
            (value, links.take_out())
        };
        self.carry_out(out);
        value
    }

    fn carry_out(&self, out: Vec<Out>) {
        for o in out {
            match o {
                Out::Air { link, frames } => {
                    self.trace(|| {
                        let said: Vec<String> = frames.iter().map(|f| describe(f)).collect();
                        format!("link {link}: to the modem {}", said.join(", "))
                    });
                    self.to_air(format!("agw:link:{link}"), frames);
                }
                Out::Client { client, frame } => {
                    self.trace(|| {
                        format!(
                            "client {client}: '{}' {} to {}",
                            char::from(frame.kind),
                            frame.from,
                            frame.to
                        )
                    });
                    self.write_to(client, &frame);
                }
            }
        }
    }

    fn to_air(&self, group: String, frames: Vec<Vec<u8>>) {
        if let Ok(air) = self.air.lock() {
            let _ = air.send((group, frames));
        }
    }

    fn write_to(&self, client: u64, frame: &Frame) {
        let wire = frame.encode();
        if let Ok(clients) = self.clients.lock()
            && let Some(target) = clients.iter().find(|c| c.id == client)
            && (&target.writer).write_all(&wire).is_err()
        {
            target.closer.close();
        }
    }
}

/// A frame as a trace line names it: `SRC>DST` and its kind, with N(S), N(R) and P/F, the way
/// AX.25 2.0 §4.3 lays out the control byte.
fn describe(bytes: &[u8]) -> String {
    let Ok(frame) = aether_packet::ax25::decode(bytes) else {
        return format!("{} undecodable bytes", bytes.len());
    };
    let c = frame.control;
    let pf = if c & 0x10 == 0 { "" } else { " P/F" };
    let kind = if c & 0x01 == 0 {
        format!("I ns={} nr={} {}B", (c >> 1) & 7, c >> 5, frame.info.len())
    } else if c & 0x03 == 0x01 {
        let name = match c & 0x0F {
            0x01 => "RR",
            0x05 => "RNR",
            0x09 => "REJ",
            _ => "S?",
        };
        format!("{name} nr={}", c >> 5)
    } else {
        match c & !0x10 {
            0x2F => "SABM".to_owned(),
            0x43 => "DISC".to_owned(),
            0x63 => "UA".to_owned(),
            0x0F => "DM".to_owned(),
            0x87 => "FRMR".to_owned(),
            0x03 => "UI".to_owned(),
            other => format!("U {other:#04x}"),
        }
    };
    format!("{}>{} {kind}{pf}", frame.source, frame.dest)
}

/// A running AGW port. Stops, and disconnects its clients, when dropped.
pub struct AgwServer {
    shared: Arc<Shared>,
    /// Where it listens.
    pub address: SocketAddr,
    accept: Option<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for AgwServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AgwServer")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl Drop for AgwServer {
    fn drop(&mut self) {
        // the links end at once: their stations hear a DISC, not a link that went silent
        let ids: Vec<u64> = self
            .shared
            .clients
            .lock()
            .map(|c| c.iter().map(|c| c.id).collect())
            .unwrap_or_default();
        for id in ids {
            self.shared
                .with_links(|links, now| links.client_gone(id, now));
        }
        self.shared.running.store(false, Ordering::SeqCst);
        let _ = self.disconnect(None);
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

impl AgwServer {
    /// Bind the port and start serving.
    ///
    /// # Errors
    /// The address will not parse or bind: most often because AGWPE, Dire Wolf or a sound-card
    /// modem already listens on 8000.
    pub fn start(config: &AgwConfig, handle: &ControlHandle) -> Result<Self, String> {
        let wanted: SocketAddr = config
            .bind
            .parse()
            .map_err(|e| format!("{} is not an address: {e}", config.bind))?;
        let listener = TcpListener::bind(wanted).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AddrInUse {
                format!(
                    "{wanted} is already in use: AGWPE, Dire Wolf, a sound-card modem (UZ7HO) or \
                     another aetherd is listening there. Stop it, or choose another port"
                )
            } else {
                format!("cannot listen on {wanted}: {e}")
            }
        })?;
        let address = listener.local_addr().map_err(|e| e.to_string())?;
        let (air, frames) = mpsc::channel();
        let shared = Arc::new(Shared {
            config: Mutex::new(config.clone()),
            running: AtomicBool::new(true),
            clients: Mutex::new(Vec::new()),
            links: Mutex::new(Links::new(LinkConfig::default())),
            started: Instant::now(),
            status: Mutex::new(AgwStatus {
                listening: true,
                address: Some(address.to_string()),
                ..AgwStatus::default()
            }),
            notes: Mutex::new(Vec::new()),
            quiet: Mutex::new(Vec::new()),
            next_id: AtomicU64::new(1),
            next_ref: AtomicU64::new(1),
            air: Mutex::new(air),
        });
        shared.note(false, format!("listening on {address}"));
        if !address.ip().is_loopback() {
            shared.note(
                true,
                format!(
                    "{address} can be reached from other machines: anyone who can connect to it \
                     can make this station transmit"
                ),
            );
        }
        spawn_sender(Arc::clone(&shared), handle.clone(), frames)?;
        spawn_hub(Arc::clone(&shared), handle)?;
        let accept = spawn_accept(listener, Arc::clone(&shared))?;
        Ok(Self {
            shared,
            address,
            accept: Some(accept),
        })
    }

    /// The port's state now.
    #[must_use]
    pub fn status(&self) -> AgwStatus {
        let mut status = self
            .shared
            .status
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default();
        let links = match self.shared.links.lock() {
            Ok(links) => links,
            Err(poisoned) => poisoned.into_inner(),
        };
        status.links = links.count();
        status.clients = self
            .shared
            .clients
            .lock()
            .map(|clients| {
                clients
                    .iter()
                    .map(|c| ClientInfo {
                        id: c.id,
                        peer: c.peer.clone(),
                        since_ms: c.since_ms,
                        callsigns: links.registrations(c.id),
                    })
                    .collect()
            })
            .unwrap_or_default();
        status
    }

    /// Lines for the daemon's log since the last call.
    #[must_use]
    pub fn take_notes(&self) -> Vec<Note> {
        self.shared
            .notes
            .lock()
            .map(|mut notes| std::mem::take(&mut *notes))
            .unwrap_or_default()
    }

    /// Close one client's connection, or every client's. Returns how many were closed.
    #[must_use]
    pub fn disconnect(&self, id: Option<u64>) -> usize {
        let Ok(clients) = self.shared.clients.lock() else {
            return 0;
        };
        let mut closed = 0;
        for client in clients.iter().filter(|c| id.is_none_or(|id| c.id == id)) {
            client.closer.close();
            closed += 1;
        }
        closed
    }

    /// The configuration it runs with.
    #[must_use]
    pub fn config(&self) -> AgwConfig {
        self.shared.config()
    }

    /// Take new settings in place when the port stays where it is (only `trace` can change
    /// so). False, changing nothing, when the address or `enabled` differ.
    #[must_use]
    pub fn retune(&self, wanted: &AgwConfig) -> bool {
        let Ok(mut config) = self.shared.config.lock() else {
            return false;
        };
        if wanted.enabled != config.enabled || wanted.bind != config.bind {
            return false;
        }
        config.clone_from(wanted);
        true
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn request(method: &str, params: serde_json::Value) -> Request {
    Request {
        id: None,
        method: method.to_owned(),
        params,
        connection: None,
    }
}

fn spawn_accept(
    listener: TcpListener,
    shared: Arc<Shared>,
) -> Result<std::thread::JoinHandle<()>, String> {
    std::thread::Builder::new()
        .name("aetherd-agw-accept".to_owned())
        .spawn(move || {
            for stream in listener.incoming() {
                if !shared.running.load(Ordering::SeqCst) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                admit(&stream, &shared);
            }
        })
        .map_err(|e| format!("cannot start the AGW accept thread: {e}"))
}

fn admit(stream: &TcpStream, shared: &Arc<Shared>) {
    let peer = stream
        .peer_addr()
        .map_or_else(|_| "unknown".to_owned(), |a| a.to_string());
    let full = shared
        .clients
        .lock()
        .map_or(true, |c| c.len() >= MAX_CLIENTS);
    if full {
        shared.note(
            true,
            format!("refused a client from {peer}: {MAX_CLIENTS} are connected already"),
        );
        let _ = stream.shutdown(Shutdown::Both);
        return;
    }
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    let Ok(reader) = PolledStream::new(stream, POLL, "aetherd-agw-read") else {
        return;
    };
    let closer = reader.closer();
    let _ = stream.set_nodelay(true);
    let id = shared.next_id.fetch_add(1, Ordering::SeqCst);
    if let Ok(mut clients) = shared.clients.lock() {
        clients.push(Client {
            id,
            peer: peer.clone(),
            since_ms: now_ms(),
            writer,
            closer,
            monitor: false,
            raw: false,
        });
    }
    shared.note(false, format!("client {id} connected from {peer}"));
    let for_thread = Arc::clone(shared);
    let spawned = std::thread::Builder::new()
        .name("aetherd-agw-client".to_owned())
        .spawn(move || {
            serve_client(reader, id, &for_thread);
            forget(&for_thread, id);
        });
    if spawned.is_err() {
        forget(shared, id);
    }
}

/// A client gone: its links ended, its callsigns free, off the list.
fn forget(shared: &Shared, id: u64) {
    shared.with_links(|links, now| links.client_gone(id, now));
    if let Ok(mut clients) = shared.clients.lock() {
        clients.retain(|c| c.id != id);
    }
    shared.note(false, format!("client {id} disconnected"));
}

fn serve_client(mut reader: PolledStream, id: u64, shared: &Shared) {
    let mut frames = Reader::new();
    let mut buffer = [0u8; 4096];
    while shared.running.load(Ordering::SeqCst) {
        let count = match reader.read(&mut buffer) {
            Ok(0) => return,
            Ok(count) => count,
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue;
            }
            Err(_) => return,
        };
        frames.push(&buffer[..count]);
        loop {
            match frames.next_frame() {
                Ok(Some(frame)) => handle(shared, id, &frame),
                Ok(None) => break,
                Err(why) => {
                    shared.note(true, format!("client {id}: {why}; disconnected"));
                    return;
                }
            }
        }
    }
}

/// The digipeaters a `v` or `V` frame names before its info: a count, then ten bytes each.
fn via_of(data: &[u8]) -> (Vec<String>, &[u8]) {
    let Some(&count) = data.first() else {
        return (Vec::new(), data);
    };
    let count = usize::from(count).min(8);
    let mut via = Vec::new();
    let mut at = 1;
    for _ in 0..count {
        let Some(field) = data.get(at..at + 10) else {
            break;
        };
        let end = field.iter().position(|&b| b == 0).unwrap_or(10);
        let call = String::from_utf8_lossy(&field[..end]).trim().to_owned();
        if !call.is_empty() {
            via.push(call);
        }
        at += 10;
    }
    (via, data.get(at..).unwrap_or(&[]))
}

/// One frame from a client.
fn handle(shared: &Shared, id: u64, frame: &Frame) {
    let kind = frame.kind;
    shared.trace(|| {
        format!(
            "client {id}: '{}' {} to {}, {} bytes",
            char::from(kind),
            frame.from,
            frame.to,
            frame.data.len()
        )
    });
    match kind {
        b'R' | b'G' | b'g' | b'Y' | b'y' | b'H' => answer_query(shared, id, frame),
        b'X' => {
            let taken = shared.with_links(|links, _| links.register(id, &frame.from));
            if taken {
                shared.note(
                    false,
                    format!("client {id} answers calls to {}", frame.from),
                );
            } else {
                shared.note_once(
                    &format!("register {}", frame.from),
                    true,
                    format!(
                        "client {id} asked for {}: not a callsign, or another client holds it",
                        frame.from
                    ),
                );
            }
            let reply = Frame::new(0, b'X')
                .calls(&frame.from, "")
                .data(&[u8::from(taken)]);
            shared.write_to(id, &Frame { pid: 0, ..reply });
        }
        b'x' => shared.with_links(|links, _| links.unregister(id, &frame.from)),
        b'm' | b'k' => {
            if let Ok(mut clients) = shared.clients.lock()
                && let Some(client) = clients.iter_mut().find(|c| c.id == id)
            {
                if kind == b'm' {
                    client.monitor = !client.monitor;
                } else {
                    client.raw = !client.raw;
                }
            }
        }
        b'K' => {
            // the first byte is the port's; the rest an AX.25 frame without FCS
            if frame.data.len() > 1 && ax25::decode(&frame.data[1..]).is_ok() {
                shared.to_air(format!("agw:raw:{id}"), vec![frame.data[1..].to_vec()]);
            } else {
                shared.note_once(
                    &format!("raw {id}"),
                    true,
                    format!("client {id} sent a raw frame that is not AX.25; it was dropped"),
                );
            }
        }
        b'M' | b'V' => {
            let (via, info) = if kind == b'V' {
                via_of(&frame.data)
            } else {
                (Vec::new(), &frame.data[..])
            };
            let via: Vec<&str> = via.iter().map(String::as_str).collect();
            match ax25::ui_frame(&frame.from, &frame.to, info, &via) {
                Ok(mut bytes) => {
                    // the PID the client named, where it is not AX.25's plain text
                    if frame.pid != 0 && frame.pid != 0xF0 {
                        let at = 14 + 7 * via.len() + 1;
                        if let Some(pid) = bytes.get_mut(at) {
                            *pid = frame.pid;
                        }
                    }
                    shared.to_air(format!("agw:ui:{id}"), vec![bytes]);
                }
                Err(e) => shared.note_once(
                    &format!("ui {id}"),
                    true,
                    format!(
                        "client {id}: a UI frame from {} to {}: {e}",
                        frame.from, frame.to
                    ),
                ),
            }
        }
        b'C' | b'c' | b'v' | b'D' | b'd' => handle_link(shared, id, frame),
        other => shared.note_once(
            &format!("kind {other}"),
            false,
            format!(
                "client {id} sent an AGWPE frame of kind '{}', which this port does not serve",
                char::from(other)
            ),
        ),
    }
}

/// A client's question about the port or a link: `R` version, `G` ports, `g` a port's
/// capabilities, `Y` and `y` frames waiting, `H` the heard list.
fn answer_query(shared: &Shared, id: u64, frame: &Frame) {
    match frame.kind {
        b'R' => {
            let mut data = vec![0u8; 8];
            data[0..4].copy_from_slice(&VERSION.0.to_le_bytes());
            data[4..8].copy_from_slice(&VERSION.1.to_le_bytes());
            shared.write_to(
                id,
                &Frame {
                    pid: 0,
                    ..Frame::new(0, b'R').data(&data)
                },
            );
        }
        b'G' => {
            let mut data = b"1;Port1 Aether FM 1200 baud packet;".to_vec();
            data.push(0);
            shared.write_to(
                id,
                &Frame {
                    pid: 0,
                    ..Frame::new(0, b'G').data(&data)
                },
            );
        }
        b'g' => {
            // baud code (0: 1200), traffic level unknown, TXDELAY, TXTAIL, persistence,
            // SLOTTIME, MAXFRAME, links up, bytes received in two minutes
            let links = shared.with_links(|links, _| links.count());
            let window = u8::try_from(LinkConfig::default().window).unwrap_or(4);
            let mut data = vec![
                0,
                0xFF,
                30,
                3,
                63,
                10,
                window,
                u8::try_from(links).unwrap_or(u8::MAX),
            ];
            data.extend_from_slice(&0u32.to_le_bytes());
            shared.write_to(
                id,
                &Frame {
                    pid: 0,
                    ..Frame::new(frame.port, b'g').data(&data)
                },
            );
        }
        b'Y' => {
            let waiting = shared.with_links(|links, _| links.outstanding(&frame.from, &frame.to));
            let reply = Frame::new(frame.port, b'Y')
                .calls(&frame.from, &frame.to)
                .data(&waiting.to_le_bytes());
            shared.write_to(id, &Frame { pid: 0, ..reply });
        }
        b'y' => {
            let waiting = shared.with_links(|links, _| links.outstanding_all());
            let reply = Frame::new(frame.port, b'y').data(&waiting.to_le_bytes());
            shared.write_to(id, &Frame { pid: 0, ..reply });
        }
        b'H' => {
            // the heard list: the stations heard list on the panel serves it; none here
            shared.write_to(id, &Frame::new(frame.port, b'H'));
        }
        _ => {}
    }
}

/// A frame from a client about a connected-mode link: `C`, `c` or `v` to call, `D` to send,
/// `d` to end.
fn handle_link(shared: &Shared, id: u64, frame: &Frame) {
    let kind = frame.kind;
    match kind {
        b'C' | b'c' | b'v' => {
            let via = if kind == b'v' {
                via_of(&frame.data).0
            } else {
                Vec::new()
            };
            let result = shared
                .with_links(|links, now| links.connect(id, now, &frame.from, &frame.to, &via));
            if let Err(why) = result {
                shared.note_once(
                    &format!("connect {id}"),
                    true,
                    format!("client {id}: {why}"),
                );
                let mut text = format!("*** DISCONNECTED From Station {}\r", frame.to).into_bytes();
                text.push(0);
                let reply = Frame::new(0, b'd')
                    .calls(&frame.to, &frame.from)
                    .data(&text);
                shared.write_to(id, &Frame { pid: 0, ..reply });
            }
        }
        b'D' => {
            let sent = shared
                .with_links(|links, now| links.send(now, &frame.from, &frame.to, &frame.data));
            if !sent {
                shared.note_once(
                    &format!("data {id}"),
                    true,
                    format!(
                        "client {id}: data for {} with no link up; dropped",
                        frame.to
                    ),
                );
            }
        }
        b'd' => {
            shared.with_links(|links, now| links.disconnect(now, &frame.from, &frame.to));
        }
        _ => {}
    }
}

/// Frames to the modem, one group at a time: the group is the link's (or the client's), so
/// the station sends a link's window in one keying. A full queue is waited out.
fn spawn_sender(
    shared: Arc<Shared>,
    handle: ControlHandle,
    frames: mpsc::Receiver<(String, Vec<Vec<u8>>)>,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name("aetherd-agw-send".to_owned())
        .spawn(move || {
            while shared.running.load(Ordering::SeqCst) {
                let Ok((group, frames)) = frames.recv_timeout(POLL) else {
                    continue;
                };
                for frame in frames {
                    send_one(&shared, &handle, &group, &frame);
                }
            }
        })
        .map(|_| ())
        .map_err(|e| format!("cannot start the AGW sending thread: {e}"))
}

/// A link's frame reported gone, sent or not, from its reference (`agw:link:<id>:<n>`) or
/// its group (`agw:link:<id>`): the link's timers run again once none wait (`Links::sent`).
fn frame_gone(shared: &Shared, reference: &str) {
    let mut parts = reference.split(':');
    if parts.next() != Some("agw") || parts.next() != Some("link") {
        return;
    }
    if let Some(link) = parts.next().and_then(|id| id.parse::<u64>().ok()) {
        shared.with_links(|links, now| links.sent(now, link));
    }
}

fn send_one(shared: &Shared, handle: &ControlHandle, group: &str, frame: &[u8]) {
    let reference = format!("{group}:{}", shared.next_ref.fetch_add(1, Ordering::SeqCst));
    let params = json!({
        "ref": reference,
        "data": to_base64(frame),
        "frame_type": 0,
        "wait_for_clear": true,
        "persistence": crate::kiss::server::DEFAULT_PERSISTENCE,
        "slot_s": crate::kiss::server::DEFAULT_SLOT_S,
        "group": group,
    });
    while shared.running.load(Ordering::SeqCst) {
        match handle.call(request("datagram.send", params.clone())) {
            Ok(response) if response.ok => {
                shared.with_status(|s| s.frames_out += 1);
                return;
            }
            Ok(response)
                if response
                    .error
                    .as_ref()
                    .is_some_and(|e| e.code == "queue_full") =>
            {
                std::thread::sleep(RETRY);
            }
            Ok(response) => {
                let why = response
                    .error
                    .map_or_else(|| "refused".to_owned(), |e| e.message);
                shared.note_once(
                    &format!("send {why}"),
                    true,
                    format!("a frame was not sent: {why}"),
                );
                frame_gone(shared, group);
                return;
            }
            Err(error) => {
                shared.note_once(
                    "modem",
                    true,
                    format!("the modem did not take a frame: {}", error.message),
                );
                std::thread::sleep(RETRY);
            }
        }
    }
}

/// What the radio hears, to the links and the monitoring clients; and the links' timers.
fn spawn_hub(shared: Arc<Shared>, handle: &ControlHandle) -> Result<(), String> {
    let events = handle.subscribe();
    std::thread::Builder::new()
        .name("aetherd-agw-hub".to_owned())
        .spawn(move || {
            while shared.running.load(Ordering::SeqCst) {
                match events.recv_timeout(POLL) {
                    Ok(event) if event.event == "packet" => {
                        if let Some(bytes) = event.data["data"].as_str().and_then(from_base64) {
                            shared.with_status(|s| s.frames_in += 1);
                            monitor(&shared, &bytes);
                            shared.trace(|| format!("heard {}", describe(&bytes)));
                            shared.with_links(|links, now| links.heard(now, &bytes));
                        }
                    }
                    Ok(event) if event.event == "datagram-sent" => {
                        if let Some(reference) = event.data["ref"].as_str() {
                            frame_gone(&shared, reference);
                        }
                    }
                    _ => {}
                }
                shared.with_links(|links, now| {
                    if links.deadline().is_some_and(|d| now >= d) {
                        links.tick(now);
                    }
                });
            }
        })
        .map(|_| ())
        .map_err(|e| format!("cannot start the AGW event thread: {e}"))
}

/// A frame heard, to the clients that monitor: raw to `k`, a UI frame as `U` text to `m`.
fn monitor(shared: &Shared, bytes: &[u8]) {
    let Ok(mut clients) = shared.clients.lock() else {
        return;
    };
    if !clients.iter().any(|c| c.raw || c.monitor) {
        return;
    }
    let decoded = ax25::decode(bytes).ok();
    let mut raw = vec![0u8];
    raw.extend_from_slice(bytes);
    let raw = Frame {
        pid: 0,
        ..Frame::new(0, b'K').data(&raw)
    }
    .encode();
    let ui = decoded
        .as_ref()
        .filter(|f| f.control & !0x10 == 0x03)
        .map(|f| {
            let mut text = format!(
                " 1:Fm {} To {} <UI pid={:02X} Len={} >[{}]\r",
                f.source,
                f.dest,
                f.pid.unwrap_or(0xF0),
                f.info.len(),
                clock()
            )
            .into_bytes();
            text.extend_from_slice(&f.info);
            text.extend_from_slice(b"\r\0");
            let from = f.source.to_string();
            let to = f.dest.to_string();
            Frame {
                pid: f.pid.unwrap_or(0xF0),
                ..Frame::new(0, b'U').calls(&from, &to).data(&text)
            }
            .encode()
        });
    for client in clients.iter_mut() {
        let mut ok = true;
        if client.raw {
            ok &= (&client.writer).write_all(&raw).is_ok();
        }
        if client.monitor
            && let Some(ui) = &ui
        {
            ok &= (&client.writer).write_all(ui).is_ok();
        }
        if !ok {
            client.closer.close();
        }
    }
}

/// The time of day, UTC, as AGWPE's monitor lines carry it.
fn clock() -> String {
    let s = now_ms() / 1000 % 86_400;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::{
        Event, channel,
        protocol::{ControlChannel, Response},
    };

    /// A perfect radio between two ports: each `datagram.send` one port's modem takes is
    /// heard by the other's as a `packet` event, and by nobody else.
    struct Air {
        stop: Arc<AtomicBool>,
        worker: Option<std::thread::JoinHandle<()>>,
        sent: Arc<AtomicU64>,
    }

    impl Drop for Air {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(worker) = self.worker.take() {
                let _ = worker.join();
            }
        }
    }

    fn air(a: ControlChannel, b: ControlChannel) -> Air {
        let stop = Arc::new(AtomicBool::new(false));
        let sent = Arc::new(AtomicU64::new(0));
        let (flag, count) = (Arc::clone(&stop), Arc::clone(&sent));
        let worker = std::thread::spawn(move || {
            while !flag.load(Ordering::SeqCst) {
                for (from, to) in [(&a, &b), (&b, &a)] {
                    for command in from.drain() {
                        if command.request.method == "datagram.send" {
                            count.fetch_add(1, Ordering::SeqCst);
                            to.publish(&Event {
                                event: "packet".to_owned(),
                                data: json!({"data": command.request.params["data"].clone()}),
                            });
                            from.publish(&Event {
                                event: "datagram-sent".to_owned(),
                                data: json!({
                                    "ref": command.request.params["ref"].clone(),
                                    "sent": true,
                                }),
                            });
                        }
                        let _ = command
                            .reply
                            .send(Response::ok(command.request.id.clone(), json!({})));
                    }
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        });
        Air {
            stop,
            worker: Some(worker),
            sent,
        }
    }

    fn loopback() -> AgwConfig {
        AgwConfig {
            enabled: true,
            bind: "127.0.0.1:0".to_owned(),
            trace: false,
        }
    }

    /// A program on an AGW port.
    struct Program {
        stream: TcpStream,
        reader: Reader,
    }

    impl Program {
        fn on(server: &AgwServer) -> Self {
            let stream = TcpStream::connect(server.address).expect("connect");
            stream
                .set_read_timeout(Some(Duration::from_millis(50)))
                .expect("timeout");
            Self {
                stream,
                reader: Reader::default(),
            }
        }

        fn say(&mut self, frame: &Frame) {
            self.stream.write_all(&frame.encode()).expect("write");
        }

        /// Frames until one `want` takes, within 20 s; the others are kept in `seen`.
        fn until(&mut self, seen: &mut Vec<Frame>, want: impl Fn(&Frame) -> bool) -> Frame {
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut buffer = [0u8; 4096];
            loop {
                while let Ok(Some(frame)) = self.reader.next_frame() {
                    if want(&frame) {
                        return frame;
                    }
                    seen.push(frame);
                }
                assert!(Instant::now() < deadline, "timed out; seen {seen:?}");
                if let Ok(n) = self.stream.read(&mut buffer) {
                    assert!(n > 0, "the port closed the connection");
                    self.reader.push(&buffer[..n]);
                }
            }
        }

        fn register(&mut self, call: &str) {
            self.say(&Frame::new(0, b'X').calls(call, ""));
            let reply = self.until(&mut Vec::new(), |f| f.kind == b'X');
            assert_eq!(reply.data, vec![1], "{call} registered");
        }
    }

    fn payload(n: usize, seed: u8) -> Vec<u8> {
        (0..n)
            .map(|i| u8::try_from((i * 31 + usize::from(seed)) % 251).unwrap_or(0))
            .collect()
    }

    #[test]
    fn two_programs_carry_data_both_ways_over_a_link_and_both_hear_the_end() {
        let (handle_a, control_a) = channel();
        let (handle_b, control_b) = channel();
        let radio = air(control_a, control_b);
        let a = AgwServer::start(&loopback(), &handle_a).expect("A");
        let b = AgwServer::start(&loopback(), &handle_b).expect("B");
        let mut caller = Program::on(&a);
        let mut called = Program::on(&b);
        caller.register("W4ODA");
        called.register("KK4XYZ");

        caller.say(&Frame::new(0, b'C').calls("W4ODA", "KK4XYZ"));
        let mut seen = Vec::new();
        let up = caller.until(&mut seen, |f| f.kind == b'C');
        assert!(
            String::from_utf8_lossy(&up.data).contains("CONNECTED With Station KK4XYZ"),
            "{up:?}"
        );
        let up = called.until(&mut seen, |f| f.kind == b'C');
        assert!(
            String::from_utf8_lossy(&up.data).contains("CONNECTED To Station W4ODA"),
            "{up:?}"
        );

        // more than one window each way, in client writes larger than PACLEN
        let there = payload(2_000, 1);
        let back = payload(1_500, 2);
        for piece in there.chunks(500) {
            caller.say(&Frame::new(0, b'D').calls("W4ODA", "KK4XYZ").data(piece));
        }
        for piece in back.chunks(700) {
            called.say(&Frame::new(0, b'D').calls("KK4XYZ", "W4ODA").data(piece));
        }
        let mut heard_there = Vec::new();
        while heard_there.len() < there.len() {
            let d = called.until(&mut seen, |f| f.kind == b'D');
            assert_eq!((d.from.as_str(), d.to.as_str()), ("W4ODA", "KK4XYZ"));
            heard_there.extend_from_slice(&d.data);
        }
        let mut heard_back = Vec::new();
        while heard_back.len() < back.len() {
            let d = caller.until(&mut seen, |f| f.kind == b'D');
            heard_back.extend_from_slice(&d.data);
        }
        assert_eq!(heard_there, there);
        assert_eq!(heard_back, back);

        // nothing outstanding once both windows are acknowledged
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            caller.say(&Frame::new(0, b'Y').calls("W4ODA", "KK4XYZ"));
            let y = caller.until(&mut seen, |f| f.kind == b'Y');
            if y.data == 0u32.to_le_bytes() {
                break;
            }
            assert!(Instant::now() < deadline, "frames still outstanding: {y:?}");
            std::thread::sleep(Duration::from_millis(100));
        }

        caller.say(&Frame::new(0, b'd').calls("W4ODA", "KK4XYZ"));
        let down = caller.until(&mut seen, |f| f.kind == b'd');
        assert!(
            String::from_utf8_lossy(&down.data).contains("DISCONNECTED From Station KK4XYZ"),
            "{down:?}"
        );
        let down = called.until(&mut seen, |f| f.kind == b'd');
        assert!(
            String::from_utf8_lossy(&down.data).contains("DISCONNECTED From Station W4ODA"),
            "{down:?}"
        );
        assert_eq!(a.status().links + b.status().links, 0);
        assert!(radio.sent.load(Ordering::SeqCst) > 0);
    }

    #[test]
    fn a_callsign_held_by_one_program_is_refused_to_another() {
        let (handle, control) = channel();
        let (_, other) = channel();
        let _radio = air(control, other);
        let port = AgwServer::start(&loopback(), &handle).expect("port");
        let mut first = Program::on(&port);
        let mut second = Program::on(&port);
        first.register("KK4ODA-10");
        second.say(&Frame::new(0, b'X').calls("KK4ODA-10", ""));
        let reply = second.until(&mut Vec::new(), |f| f.kind == b'X');
        assert_eq!(reply.data, vec![0]);
        second.say(&Frame::new(0, b'R'));
        let version = second.until(&mut Vec::new(), |f| f.kind == b'R');
        assert_eq!(&version.data[..4], &2005u32.to_le_bytes());
    }

    #[test]
    fn a_via_list_is_read_before_the_info() {
        let mut data = vec![2u8];
        let mut call = |c: &str| {
            let mut field = [0u8; 10];
            field[..c.len()].copy_from_slice(c.as_bytes());
            data.extend_from_slice(&field);
        };
        call("WIDE1-1");
        call("N0GW-4");
        data.extend_from_slice(b"hello");
        let (via, info) = via_of(&data);
        assert_eq!(via, vec!["WIDE1-1".to_owned(), "N0GW-4".to_owned()]);
        assert_eq!(info, b"hello");
    }
}
