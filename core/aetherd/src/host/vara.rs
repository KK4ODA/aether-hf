//! The VARA-compatible command protocol, as a state machine with no sockets in it.
//!
//! Winlink Express, Pat and `VarAC` all speak the same published TCP interface: a
//! line-oriented command port and a binary data port beside it. Speaking it is what lets an
//! Aether station be used by software people already run, which — per
//! `docs/COMMUNITY-CONCERNS.md` — matters more to adoption than the waveform does.
//!
//! Only the *published* command set is implemented, from its documented behaviour. Nothing
//! here is derived from VARA's internals, and the air interface is Aether's own: two Aether
//! stations talk to each other, not to VARA.
//!
//! # Honesty about what this is
//!
//! `VERSION` answers with Aether's name, not VARA's. A client that asks what it is connected
//! to gets a true answer, and a gateway operator who lists a station as VARA when it runs
//! Aether would strand every real-VARA client that called it. The compatibility is in the
//! host interface, and saying so is the point rather than a limitation.
//!
//! `BW500`, `BW2300` and `BW2750` set the station's bandwidth, as VARA's published commands set
//! its mode (ADR-0026): the station moves between sessions and says `OK`, or stays and says
//! `WRONG` when something is under way — a client told `OK` for 500 Hz that went on
//! transmitting 2300 would be outside what its operator chose. `LISTEN ON` / `OFF` decides
//! whether calls are answered, off until the program says otherwise, as VARA has it.
//!
//! On the FM air the port speaks VARA FM's published commands (ADR-0124 §2.2, ROADMAP P10-9):
//! `CONNECTED` and `CQFRAME` name the FM mode, `NARROW`, in place of a bandwidth (Aether FM runs
//! in the voice band, as VARA FM's narrow mode does); the `BW` commands, published for VARA HF
//! alone, are `WRONG`; a `CQFRAME` naming digipeaters is `WRONG`, since nothing relays here.

use std::fmt::Write as _;

/// Default command port. The data port is conventionally the next one up.
pub const DEFAULT_COMMAND_PORT: u16 = 8300;

/// What the adapter reports for `VERSION`.
///
/// Aether's own name on purpose: see the module documentation.
#[must_use]
pub fn version_string() -> String {
    // Three words, like the published reply's shape — <product> <band> <version> — so a
    // host that takes the version from the fourth token of the line finds one. VarAC does,
    // and "Aether-HF-0.2.0" put an exception in its log. The name is still this modem's.
    version_on(false)
}

/// What `VERSION` answers on the air the station runs: `Aether FM <version>` on the FM air.
#[must_use]
pub fn version_on(fm: bool) -> String {
    let band = if fm { "FM" } else { "HF" };
    format!(
        "Aether {band} {}",
        reported_version(env!("CARGO_PKG_VERSION"))
    )
}

/// The air the station runs, which decides which of VARA's published command sets the port
/// speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostAir {
    /// VARA HF's.
    Hf,
    /// VARA FM's (ADR-0124 §2.2).
    Fm,
}

/// What `CONNECTED` and `CQFRAME` say of the signal: its bandwidth in hertz on HF, VARA FM's
/// word for the mode on the FM air.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    /// HF: the bandwidth, in hertz.
    Hz(u32),
    /// The FM air: Aether FM runs in the voice band, which VARA FM calls `NARROW`.
    Narrow,
}

impl std::fmt::Display for Width {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Hz(hz) => write!(f, "{hz}"),
            Self::Narrow => f.write_str("NARROW"),
        }
    }
}

/// The version as `VERSION` says it: a stable release's plain number with `-stable` glued on.
///
/// `VarAC` 15.0.18 reads a plain number as a VARA version and refuses one under 4.8.8 ("Please
/// update VARA"): it refused `0.2.0` and `1.0.0` on the bench and accepted anything glued to the
/// number (`0.2.0-beta.161`, `0.2.0-stable`), which it cannot parse. A beta's `-beta.N` already
/// is such a suffix; a stable release gets `-stable` (the author's decision, 2026-11-25). The
/// release itself keeps its plain number.
#[must_use]
pub fn reported_version(package: &str) -> String {
    if package.contains('-') || package.contains('+') {
        package.to_string()
    } else {
        format!("{package}-stable")
    }
}

/// The bandwidth assumed, in hertz, until the modem's `capabilities` say which one the
/// station runs.
pub const BANDWIDTH_HZ: u32 = 2300;

/// What the host asked the modem to do, once a command has been understood.
#[derive(Debug, Clone, PartialEq)]
pub enum HostAction {
    /// Nothing beyond the reply.
    None,
    /// Start a session.
    Connect {
        /// The calling station.
        from: String,
        /// The station being called.
        to: String,
        /// The digipeater the call goes through, on the FM air (ADR-0152).
        via: Option<String>,
    },
    /// Close the session once the queue drains.
    Disconnect,
    /// Drop the session now.
    Abort,
    /// Start or stop answering calls.
    Listen(bool),
    /// Answer to these callsigns from now on, and call as the first of them.
    Callsigns(Vec<String>),
    /// Put a tone on the air for an antenna tuner (`true`), for as long as the modem plays
    /// one, or stop one playing (`false`).
    Tune(bool),
    /// Report the transmit level (`TUNE ?`), which the modem answers with `TUNE <dB>`.
    TuneLevel,
    /// Send an unproto identification frame, under the name the host gave it: `VarAC`'s CQs
    /// and beacons are `CQFRAME KK4ODA-9 500` and the like, and the suffix means something
    /// to the program at the other end (ADR-0024). The server says `OK` or `WRONG` as the
    /// modem answers.
    CqFrame(Option<String>),
    /// Run this bandwidth (`BW<n>`), in hertz; the server says `OK` or `WRONG` once the modem
    /// has moved or said why it cannot (ADR-0026).
    Bandwidth(u32),
}

/// What the adapter should do with a command: what to say, and what to act on.
#[derive(Debug, Clone, PartialEq)]
pub struct HostOutcome {
    /// Lines to send back on the command port, in order.
    pub replies: Vec<String>,
    /// What the modem should do.
    pub action: HostAction,
}

impl HostOutcome {
    fn just(reply: &str) -> Self {
        Self {
            replies: vec![reply.to_owned()],
            action: HostAction::None,
        }
    }

    fn ok() -> Self {
        Self::just("OK")
    }

    fn wrong() -> Self {
        Self::just("WRONG")
    }

    fn acting(action: HostAction) -> Self {
        Self {
            replies: vec!["OK".to_owned()],
            action,
        }
    }
}

/// How the host wants payload compressed, as the published interface words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Compression {
    /// No compression.
    #[default]
    Off,
    /// Compress text.
    Text,
    /// Compress files.
    Files,
}

/// Which kind of session the host is running.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SessionKind {
    /// Peer to peer between two amateur stations.
    #[default]
    P2p,
    /// A Winlink radio-mail session.
    Winlink,
}

/// Everything one host connection has told the modem about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostState {
    /// Callsigns this station will answer to. The first is the station's own.
    pub callsigns: Vec<String>,
    /// Whether the host wants incoming calls answered: `LISTEN ON`, `LISTEN CQ` or `CHAT ON`,
    /// which the published command list says includes it. Off until it says so, VARA's
    /// default — and the station answers no call while a program attached has not said it.
    pub listening: bool,
    /// Whether the station may be listed publicly.
    pub public: bool,
    /// What the host asked for.
    pub compression: Compression,
    /// What kind of session is running.
    pub session: SessionKind,
    /// Whether to identify in Morse at the end of a transmission.
    pub cw_id: bool,
    /// Bytes the modem still has to send, as last reported.
    pub buffer: usize,
    /// The bandwidth the station runs, in hertz: the one `CONNECTED` reports. The server sets
    /// it from the modem's `capabilities`, and again whenever the station moves (ADR-0026).
    pub bandwidth_hz: u32,
    /// The bandwidth the program last asked for with `BW<n>`, in hertz as it said it: once it
    /// has said one, its calls go in the bandwidth the station runs, not the one the station
    /// remembers for the station called (ADR-0102).
    pub bandwidth_asked: Option<u32>,
    /// How many tries the program's calls make, from its `RETRIES <n>`: 1 to 15, a larger
    /// count taken as 15, Aether's most. Not in VARA's published command list; linbpq sends
    /// every line of a port's configuration it does not know to the modem, `RETRIES` among
    /// them, and its operators set a call's tries there. Unset, a call makes Setup's call
    /// tries (ADR-0126 §12).
    pub tries: Option<usize>,
    /// The air the station runs (its `capabilities`' `phy`): on the FM air the port speaks VARA
    /// FM's published commands (ADR-0124 §2.2).
    pub air: HostAir,
    /// Settings the host asked for that this modem hears and does not act on.
    pub recorded: Recorded,
}

/// What a host asked for that changes nothing here — heard, so the host is not told the
/// modem is broken, and kept, so the control API can say what was asked.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Recorded {
    /// `CHAT ON`: `VarAC` asks for it on every start. On VARA it lets the KISS port transmit
    /// while this host holds the command port ("Winlink priority" otherwise); here it does
    /// the same for Aether's KISS port (ADR-0019). It includes `LISTEN ON`.
    pub chat: bool,
    /// `IGNOREKISSDCD ON`: KISS frames go without waiting for a clear channel — `VarAC` says it
    /// for its broadcasts.
    pub ignore_kiss_dcd: bool,
    /// `LISTEN CQ`: hear only CQ frames. This station hears everything, and answers calls to
    /// its own callsigns as after `LISTEN ON` — what a host wanting CQs also wants.
    pub cq_only: bool,
    /// `DRIVELEVEL <n>`: the transmit level a host would set, on a scale VARA does not
    /// publish. Kept as the host said it; the drive stays the operator's `audio.tx_level`.
    pub drive_level: Option<String>,
    /// `TUNE <level>`: the level `VarAC`'s TUNE button sends with its tone, kept as the host
    /// said it, as `DRIVELEVEL`'s is; the tone plays at the operator's `audio.tx_level`.
    pub tune_level: Option<String>,
}

impl Default for HostState {
    fn default() -> Self {
        Self {
            callsigns: Vec::new(),
            listening: false,
            recorded: Recorded::default(),
            public: true,
            compression: Compression::default(),
            session: SessionKind::default(),
            cw_id: false,
            buffer: 0,
            bandwidth_hz: BANDWIDTH_HZ,
            bandwidth_asked: None,
            tries: None,
            air: HostAir::Hf,
        }
    }
}

/// Whether a callsign is one the link layer can carry.
fn plausible_callsign(call: &str) -> bool {
    !call.is_empty()
        && call.len() <= 9
        && call
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'/')
}

impl HostState {
    /// This station's own callsign, if one has been set.
    #[must_use]
    pub fn my_call(&self) -> Option<&str> {
        self.callsigns.first().map(String::as_str)
    }

    /// Whether a call is addressed to this station.
    #[must_use]
    pub fn answers_to(&self, call: &str) -> bool {
        self.callsigns.iter().any(|mine| mine == call)
    }

    /// The `TUNE` family, as `VarAC` speaks it (16.1.8 on the air, 2026-11-19): `TUNE ?` after
    /// every connection, answered with the line `TUNE <dB>` rather than `OK`; its TUNE button
    /// sends that level back, `TUNE -16`, to start the tone, and `TUNE OFF` stops it. Any
    /// number is a level — `TUNE 0` too, which is what a station at full scale was told — and
    /// starts the tone, for as long as the modem plays one. The level is kept, not acted on:
    /// VARA's scale is not published, and the tone plays at the operator's transmit level.
    /// `TUNE` is not in the published list; the adapter's own guesses, `TUNE ON` and a number
    /// of seconds, are gone — no program sent either, and the seconds read `VarAC`'s level as
    /// a duration and refused it.
    fn tune(&mut self, what: &str) -> HostOutcome {
        match what {
            "OFF" => HostOutcome::acting(HostAction::Tune(false)),
            "?" => HostOutcome {
                replies: Vec::new(),
                action: HostAction::TuneLevel,
            },
            level => match level.parse::<f64>() {
                Ok(value) if value.is_finite() => {
                    self.recorded.tune_level = Some(level.to_owned());
                    HostOutcome::acting(HostAction::Tune(true))
                }
                _ => HostOutcome::wrong(),
            },
        }
    }

    /// `CONNECT <me> <them>`, or VARA FM's relayed call, `CONNECT <me> <them> via <digi1>
    /// <digi2>` in the published command list. The FM air goes through one digipeater
    /// (ADR-0152); two, or any on HF, are refused rather than half done: calling the last
    /// station direct is not what the program asked.
    fn connect(&self, args: &[&str]) -> HostOutcome {
        let (from, to, via) = match args {
            [from, to, via, digi] if *via == "VIA" && self.air == HostAir::Fm => {
                (*from, *to, Some(*digi))
            }
            [_, _, via, ..] if *via == "VIA" => return HostOutcome::wrong(),
            [from, to, ..] => (*from, *to, None),
            _ => return HostOutcome::wrong(),
        };
        if !plausible_callsign(from)
            || !plausible_callsign(to)
            || via.is_some_and(|digi| !plausible_callsign(digi))
        {
            return HostOutcome::wrong();
        }
        HostOutcome::acting(HostAction::Connect {
            from: from.to_owned(),
            to: to.to_owned(),
            via: via.map(str::to_owned),
        })
    }

    /// Handle one command line from the host.
    ///
    /// The published interface is case-insensitive in practice and clients differ in what
    /// they send, so commands are matched upper-cased; callsigns are upper-cased too, which
    /// is what goes on the air.
    pub fn command(&mut self, line: &str) -> HostOutcome {
        let line = line.trim();
        if line.is_empty() {
            return HostOutcome {
                replies: Vec::new(),
                action: HostAction::None,
            };
        }
        let upper = line.to_ascii_uppercase();
        let mut words = upper.split_whitespace();
        let verb = words.next().unwrap_or_default();
        let rest: Vec<&str> = words.collect();

        match (verb, rest.as_slice()) {
            ("MYCALL", calls) if !calls.is_empty() => self.set_callsigns(calls),
            ("CONNECT", args) => self.connect(args),
            ("DISCONNECT", []) => HostOutcome::acting(HostAction::Disconnect),
            ("ABORT", []) => HostOutcome::acting(HostAction::Abort),
            ("LISTEN", ["ON"]) => {
                self.listening = true;
                HostOutcome::acting(HostAction::Listen(true))
            }
            ("LISTEN", ["OFF"]) => {
                self.listening = false;
                HostOutcome::acting(HostAction::Listen(false))
            }
            // VarAC: hear only CQ frames. This station hears everything and answers calls
            // to its own callsigns regardless, which is what a host wanting CQs also wants.
            ("LISTEN", ["CQ"]) => {
                self.listening = true;
                self.recorded.cq_only = true;
                HostOutcome::acting(HostAction::Listen(true))
            }
            // "Includes the LISTEN ON command", in the published command list
            ("CHAT", ["ON"]) => {
                self.recorded.chat = true;
                self.listening = true;
                HostOutcome::acting(HostAction::Listen(true))
            }
            ("CHAT", ["OFF"]) => {
                self.recorded.chat = false;
                HostOutcome::ok()
            }

            ("PUBLIC", ["ON"]) => {
                self.public = true;
                HostOutcome::ok()
            }
            ("PUBLIC", ["OFF"]) => {
                self.public = false;
                HostOutcome::ok()
            }
            ("COMPRESSION", ["OFF"]) => {
                self.compression = Compression::Off;
                HostOutcome::ok()
            }
            // Winlink Express says `COMPRESSION ON`, which is not in the published set; it
            // means what TEXT means, and a WRONG here is the first thing in its log
            ("COMPRESSION", ["TEXT" | "ON"]) => {
                self.compression = Compression::Text;
                HostOutcome::ok()
            }
            ("COMPRESSION", ["FILES"]) => {
                self.compression = Compression::Files;
                HostOutcome::ok()
            }
            ("WINLINK", ["SESSION"]) => {
                self.session = SessionKind::Winlink;
                HostOutcome::ok()
            }
            ("P2P", ["SESSION"]) => {
                self.session = SessionKind::P2p;
                HostOutcome::ok()
            }
            ("CWID", ["ON"]) => {
                self.cw_id = true;
                HostOutcome::ok()
            }
            ("CWID", ["OFF"]) => {
                self.cw_id = false;
                HostOutcome::ok()
            }
            ("CQFRAME", args) => self.cq_frame(args),
            ("VERSION", []) => HostOutcome::just(&format!("VERSION {}", self.version())),
            ("BUFFER", []) => HostOutcome::just(&format!("BUFFER {}", self.buffer)),
            ("TUNE", [what]) => self.tune(what),
            // the level VarAC would set back; recorded, because the scale VARA uses for
            // it is not published and a wrong guess would change the operator's drive
            ("DRIVELEVEL", [level]) => {
                self.recorded.drive_level = Some((*level).to_owned());
                HostOutcome::ok()
            }
            ("BW2300" | "BW500" | "BW2750", []) => self.bandwidth(verb),
            ("RETRIES", [count]) => self.retries(count),
            // the KISS port's channel access, as VARA has it (ADR-0019)
            ("IGNOREKISSDCD", [on @ ("ON" | "OFF")]) => {
                self.recorded.ignore_kiss_dcd = *on == "ON";
                HostOutcome::ok()
            }
            _ => HostOutcome::wrong(),
        }
    }

    /// `RETRIES <n>`: the program's calls make `n` tries, a count over 15 taken as 15
    /// (ADR-0126 §12). linbpq sends it from a port's configuration; a count of none, or no
    /// count, is refused.
    fn retries(&mut self, count: &str) -> HostOutcome {
        if count.is_empty() || !count.bytes().all(|b| b.is_ascii_digit()) {
            return HostOutcome::wrong();
        }
        // digits only: a number too long to read is still a count over 15
        let most = aether_link::MAX_CALL_TRIES;
        let n = count
            .parse::<u64>()
            .map_or(most, |n| usize::try_from(n).map_or(most, |n| n.min(most)));
        if n == 0 {
            return HostOutcome::wrong();
        }
        self.tries = Some(n);
        HostOutcome::ok()
    }

    /// `CQFRAME <source> <bandwidth>`: a beacon under the name the host gave it (ADR-0024). The
    /// server says `OK` once the modem has taken it, or `WRONG` when it refused: a program told
    /// `OK` for a CQ that never went shows it as sent.
    ///
    /// VARA FM's form is `CQFRAME <source> <digi1> <digi2>`: on the FM air a word after the
    /// source that is not a number names a digipeater, and nothing relays here, so it is
    /// `WRONG`.
    fn cq_frame(&self, args: &[&str]) -> HostOutcome {
        if self.air == HostAir::Fm
            && args
                .iter()
                .skip(1)
                .any(|word| !word.bytes().all(|b| b.is_ascii_digit()))
        {
            return HostOutcome::wrong();
        }
        HostOutcome {
            replies: Vec::new(),
            action: HostAction::CqFrame(args.first().map(|source| (*source).to_owned())),
        }
    }

    /// `BW500`, `BW2300`, `BW2750`: the published commands set the modem's mode. The station
    /// moves to the bandwidth asked for between sessions, and the server says `OK` once it
    /// runs it — or `WRONG`, because accepting and transmitting the other anyway would put the
    /// station outside what its operator chose, `VarAC` at 500 Hz on a calling frequency most
    /// of all (ADR-0026). Winlink Express sends its widest setting, 2750 Hz unless changed, and
    /// a 2300 Hz station is inside what that asks for.
    ///
    /// The list publishes them for VARA HF alone: on the FM air they are `WRONG`, an FM
    /// station's mode being its own setting (ADR-0124 §2.2).
    fn bandwidth(&self, verb: &str) -> HostOutcome {
        if self.air == HostAir::Fm {
            return HostOutcome::wrong();
        }
        match Self::bandwidth_of(verb) {
            Some(hz) => HostOutcome {
                replies: Vec::new(),
                action: HostAction::Bandwidth(hz),
            },
            None => HostOutcome::wrong(),
        }
    }

    /// The bandwidth a `BW<n>` command names.
    fn bandwidth_of(command: &str) -> Option<u32> {
        command.strip_prefix("BW")?.parse().ok()
    }

    /// What `VERSION` answers: the modem's name with the air it runs.
    fn version(&self) -> String {
        version_on(self.air == HostAir::Fm)
    }

    /// What `CONNECTED` says of the signal: the bandwidth the station runs, or on the FM air
    /// VARA FM's `NARROW`.
    #[must_use]
    pub const fn width(&self) -> Width {
        if matches!(self.air, HostAir::Fm) {
            Width::Narrow
        } else {
            Width::Hz(self.bandwidth_hz)
        }
    }

    fn set_callsigns(&mut self, calls: &[&str]) -> HostOutcome {
        // clients send them space-separated, and some comma-separated
        let parsed: Vec<String> = calls
            .iter()
            .flat_map(|entry| entry.split(','))
            .map(str::trim)
            .filter(|call| !call.is_empty())
            .map(str::to_owned)
            .collect();
        if parsed.is_empty() || !parsed.iter().all(|call| plausible_callsign(call)) {
            return HostOutcome::wrong();
        }
        self.callsigns.clone_from(&parsed);
        HostOutcome::acting(HostAction::Callsigns(parsed))
    }
}

/// An unsolicited line the modem sends the host.
#[derive(Debug, Clone, PartialEq)]
pub enum Notification {
    /// Transmit started or stopped.
    Ptt(bool),
    /// The channel became busy or free.
    Busy(bool),
    /// A session is up.
    Connected {
        /// The station that called.
        caller: String,
        /// The station that was called. A host takes a `CONNECTED` whose second callsign is
        /// not its own as somebody else's business, so the order is not decoration.
        called: String,
        /// The bandwidth in use, or the FM mode.
        width: Width,
        /// The digipeater the session goes through, when this station's call named one
        /// (ADR-0152).
        via: Option<String>,
    },
    /// An incoming call is being answered: sent to the called side as soon as the station
    /// takes the call, before it keys its acceptance and before `CONNECTED`. A scanning RMS
    /// Trimode stops scanning when it hears it ("Connect pending received -- Holding scanner
    /// for 120 seconds"), which is what lets the `CONNECTED` behind it land (ADR-0096).
    Pending,
    /// A call `PENDING` announced came to nothing before `CONNECTED` was said: the host can
    /// go back to what it was doing (VARA's word for it).
    CancelPending,
    /// The link carries no encryption — a statement VARA makes after `CONNECTED` and at
    /// the end of a transmission, and one that is simply true of this modem.
    EncryptionDisabled,
    /// The session ended.
    Disconnected,
    /// How many payload bytes the modem still has to send.
    Buffer(usize),
    /// A keep-alive, so a host that has heard nothing knows the modem is there.
    IAmAlive,
    /// The station's callsign is usable; sent so a client does not warn about a speed limit
    /// it does not have. Aether is free software and has no registration.
    Registered(String),
    /// The SNR a decoded frame arrived at, in dB (3 kHz reference) — any frame, in a session
    /// or not. `VarAC` builds its signal reports from these — the report it sends on
    /// connecting, the one a ping exists to fetch — and without them a ping never ends.
    SignalToNoise(f64),
    /// The link speed, as the published interface states it: the mode in use and its
    /// net bit rate. Sent when the mode changes during a session.
    BitRate {
        /// The mode index, which VARA calls the speed level.
        mode: usize,
        /// Net payload bits per second at that mode.
        bps: u64,
    },
    /// The station at the other end of the session is not speed-limited either: sent after
    /// `CONNECTED`, as VARA says it of a registered peer. Aether has no registration.
    LinkRegistered,
    /// The sound card would not open, and the modem runs on silence: VARA's word for a
    /// sound card that has gone, so a host (a gateway above all) knows to act.
    MissingSoundcard,
    /// A beacon was heard: to a VARA host a CQ frame, `CQFRAME <call> <bandwidth>`, which is
    /// how a chat program lists who is on (`VarAC`'s beacons and CQs).
    CqFrame {
        /// The station that sent it.
        source: String,
        /// The bandwidth, in hertz (the beacon's sender's, or this station's for a beacon
        /// that does not say), or on the FM air nothing: VARA FM's frame names digipeaters
        /// there, and nothing relays here.
        width: Option<Width>,
    },
}

impl Notification {
    /// The line to write on the command port, without its terminator.
    #[must_use]
    pub fn line(&self) -> String {
        let mut out = String::new();
        match self {
            Self::Ptt(true) => out.push_str("PTT ON"),
            Self::Ptt(false) => out.push_str("PTT OFF"),
            Self::Busy(true) => out.push_str("BUSY ON"),
            Self::Busy(false) => out.push_str("BUSY OFF"),
            Self::Connected {
                caller,
                called,
                width,
                via,
            } => {
                let _ = write!(out, "CONNECTED {caller} {called} ");
                if let Some(via) = via {
                    let _ = write!(out, "VIA {via} ");
                }
                let _ = write!(out, "{width}");
            }
            Self::Pending => out.push_str("PENDING"),
            Self::CancelPending => out.push_str("CANCELPENDING"),
            Self::EncryptionDisabled => out.push_str("ENCRYPTION DISABLED"),
            Self::Disconnected => out.push_str("DISCONNECTED"),
            Self::Buffer(bytes) => {
                let _ = write!(out, "BUFFER {bytes}");
            }
            Self::IAmAlive => out.push_str("IAMALIVE"),
            Self::Registered(call) => {
                let _ = write!(out, "REGISTERED {call}");
            }
            // a whole number: every client parses this line, and an integer is what all of
            // them accept
            Self::SignalToNoise(db) => {
                let _ = write!(out, "SN {}", db.round() as i64);
            }
            Self::BitRate { mode, bps } => {
                let _ = write!(out, "BITRATE ({mode}) {bps} BPS");
            }
            Self::LinkRegistered => out.push_str("LINK REGISTERED"),
            Self::MissingSoundcard => out.push_str("MISSING SOUNDCARD"),
            Self::CqFrame { source, width } => {
                let _ = write!(out, "CQFRAME {source}");
                if let Some(width) = width {
                    let _ = write!(out, " {width}");
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> HostState {
        HostState::default()
    }

    #[test]
    fn a_callsign_is_accepted_and_remembered() {
        let mut host = state();
        let outcome = host.command("MYCALL W4ODA");
        assert_eq!(outcome.replies, vec!["OK"]);
        assert_eq!(host.my_call(), Some("W4ODA"));
        assert!(host.answers_to("W4ODA"));
        assert!(!host.answers_to("KK4XYZ"));
        // the modem answers to it too: the host owns the operator's callsign
        assert_eq!(
            outcome.action,
            HostAction::Callsigns(vec!["W4ODA".to_owned()])
        );
    }

    #[test]
    fn several_callsigns_are_accepted_however_the_client_separates_them() {
        // clients differ; a station that answers to its club call as well should not depend
        // on which of them it happens to be talking to
        for line in ["MYCALL W4ODA KK4XYZ", "MYCALL W4ODA,KK4XYZ"] {
            let mut host = state();
            assert_eq!(host.command(line).replies, vec!["OK"], "{line}");
            assert!(
                host.answers_to("W4ODA") && host.answers_to("KK4XYZ"),
                "{line}"
            );
        }
    }

    #[test]
    fn a_callsign_the_air_interface_cannot_carry_is_refused() {
        // the link layer packs callsigns six bits per character into seven bytes; accepting
        // one it cannot carry would fail later, on the air, for no visible reason
        let mut host = state();
        for line in ["MYCALL", "MYCALL TOOLONGCALL", "MYCALL W4ODA!"] {
            assert_eq!(host.command(line).replies, vec!["WRONG"], "{line}");
        }
        assert_eq!(host.my_call(), None);
    }

    #[test]
    fn connect_carries_both_callsigns_through() {
        let mut host = state();
        let outcome = host.command("CONNECT W4ODA KK4XYZ");
        assert_eq!(outcome.replies, vec!["OK"]);
        assert_eq!(
            outcome.action,
            HostAction::Connect {
                from: "W4ODA".into(),
                to: "KK4XYZ".into(),
                via: None,
            }
        );
    }

    #[test]
    fn a_relayed_call_goes_through_one_digipeater_on_fm_only() {
        // VARA FM's published `CONNECT Source Destination via Digi1 Digi2`; Pat and Winlink
        // Express send it when a path names digipeaters. The FM air goes through one
        // (ADR-0152); HF relays nothing, and two digipeaters are not built
        let mut host = state();
        for line in [
            "CONNECT N0CALL N0CALL-10 VIA N0CALL-1",
            "connect n0call n0call-10 via n0call-1 n0call-2",
        ] {
            let outcome = host.command(line);
            assert_eq!(outcome.replies, vec!["WRONG"], "{line}");
            assert_eq!(outcome.action, HostAction::None, "{line}");
        }
        host.air = HostAir::Fm;
        let outcome = host.command("connect n0call n0call-10 via n0call-4");
        assert_eq!(outcome.replies, vec!["OK"]);
        assert_eq!(
            outcome.action,
            HostAction::Connect {
                from: "N0CALL".into(),
                to: "N0CALL-10".into(),
                via: Some("N0CALL-4".into()),
            }
        );
        let outcome = host.command("CONNECT N0CALL N0CALL-10 VIA N0CALL-1 N0CALL-2");
        assert_eq!(outcome.replies, vec!["WRONG"]);
        host.air = HostAir::Hf;
        // a plain call still goes
        let outcome = host.command("CONNECT N0CALL N0CALL-10");
        assert_eq!(outcome.replies, vec!["OK"]);
    }

    #[test]
    fn commands_are_case_insensitive_and_callsigns_come_back_upper_case() {
        // what goes on the air is upper case, and clients are inconsistent about what they
        // send, so a lower-case command must not silently produce a different callsign
        let mut host = state();
        let outcome = host.command("connect w4oda kk4xyz");
        assert_eq!(
            outcome.action,
            HostAction::Connect {
                from: "W4ODA".into(),
                to: "KK4XYZ".into(),
                via: None,
            }
        );
    }

    #[test]
    fn disconnect_and_abort_are_different_actions() {
        let mut host = state();
        assert_eq!(host.command("DISCONNECT").action, HostAction::Disconnect);
        assert_eq!(host.command("ABORT").action, HostAction::Abort);
    }

    #[test]
    fn listening_can_be_turned_on_and_off() {
        let mut host = state();
        assert!(
            !host.listening,
            "a station must not answer calls until told to"
        );
        assert_eq!(host.command("LISTEN ON").action, HostAction::Listen(true));
        assert!(host.listening);
        assert_eq!(host.command("LISTEN OFF").action, HostAction::Listen(false));
        assert!(!host.listening);
    }

    #[test]
    fn what_varac_says_on_every_start_is_heard_rather_than_refused() {
        // verbatim from VarAC 15.0.18's first conversation with this modem: three of these
        // came back WRONG, which is what a modem says to a command it has never heard of
        let mut host = HostState::default();
        // CHAT ON "includes the LISTEN ON command", in the published list
        let chat = host.command("CHAT ON");
        assert_eq!(chat.replies, vec!["OK"]);
        assert_eq!(chat.action, HostAction::Listen(true));
        assert!(host.recorded.chat && host.listening);
        assert_eq!(host.command("CHAT OFF").replies, vec!["OK"]);
        assert_eq!(host.command("IGNOREKISSDCD ON").replies, vec!["OK"]);
        let listen = host.command("LISTEN CQ");
        assert_eq!(listen.replies, vec!["OK"]);
        assert_eq!(listen.action, HostAction::Listen(true));
        assert!(host.listening && host.recorded.cq_only);
        // BW500 goes to the modem, which moves and is answered OK, or cannot and is answered
        // WRONG, by the server once it knows (ADR-0026)
        let bandwidth = host.command("BW500");
        assert!(bandwidth.replies.is_empty(), "{:?}", bandwidth.replies);
        assert_eq!(bandwidth.action, HostAction::Bandwidth(500));
        // Winlink Express 1.8.5's own opening line, verbatim: PUBLIC ON, CWID ON,
        // COMPRESSION ON, BW<max>, MYCALL, LISTEN ON
        assert_eq!(host.command("COMPRESSION ON").replies, vec!["OK"]);
        assert_eq!(host.compression, Compression::Text);
        assert_eq!(
            host.command("MYCALL KK4ODA-1 KK4ODA-T").replies,
            vec!["OK"],
            "a tactical suffix is a callsign like any other"
        );
    }

    #[test]
    fn retries_sets_the_programs_call_tries_up_to_fifteen() {
        // KG9NI's linbpq (2026-12-03): a VARA port's `RETRIES 20` reaches the modem as a
        // command, and its operator sets a call's tries there (ADR-0126 §12)
        let mut host = state();
        assert_eq!(host.tries, None);
        assert_eq!(host.command("RETRIES 4").replies, vec!["OK"]);
        assert_eq!(host.tries, Some(4));
        assert_eq!(host.command("retries 1").replies, vec!["OK"]);
        assert_eq!(host.tries, Some(1));
        for line in ["RETRIES 20", "RETRIES 99999999999999999999999"] {
            assert_eq!(host.command(line).replies, vec!["OK"], "{line}");
            assert_eq!(host.tries, Some(15), "{line}");
        }
        for line in [
            "RETRIES 0",
            "RETRIES",
            "RETRIES -3",
            "RETRIES 2.5",
            "RETRIES 4 5",
        ] {
            assert_eq!(host.command(line).replies, vec!["WRONG"], "{line}");
            assert_eq!(host.tries, Some(15), "{line} changed nothing");
        }
    }

    #[test]
    fn a_bandwidth_command_goes_to_the_modem_and_anything_else_is_refused() {
        // VARA's BW commands set the modem's mode: each goes to the modem, and the server says
        // OK once the station runs what was asked, WRONG when it could not move — whatever the
        // station ran before (ADR-0026). A bandwidth nobody publishes is no command at all.
        for (line, hz) in [("BW2300", 2300), ("BW500", 500), ("BW2750", 2750)] {
            for running in [2300, 500] {
                let mut host = HostState {
                    bandwidth_hz: running,
                    ..HostState::default()
                };
                let outcome = host.command(line);
                assert!(outcome.replies.is_empty(), "{line}");
                assert_eq!(outcome.action, HostAction::Bandwidth(hz));
            }
        }
        let mut host = state();
        assert_eq!(host.command("BW1800").replies, vec!["WRONG"]);
        assert_eq!(host.command("BW500 NOW").replies, vec!["WRONG"]);
    }

    #[test]
    fn cqframe_keeps_the_name_the_host_gave_it() {
        // VarAC's CQs and beacons are `CQFRAME KK4ODA-9 500`, the suffix its own (ADR-0024)
        let mut host = state();
        let outcome = host.command("CQFRAME KK4ODA-9 500");
        // the server answers once the modem has: OK only for a beacon it took
        assert!(outcome.replies.is_empty(), "{:?}", outcome.replies);
        assert_eq!(
            outcome.action,
            HostAction::CqFrame(Some("KK4ODA-9".to_owned()))
        );
        assert_eq!(host.command("CQFRAME").action, HostAction::CqFrame(None));
    }

    #[test]
    fn version_says_what_this_actually_is() {
        // a gateway listed as VARA that runs Aether would strand every real VARA client that
        // called it, so the modem never claims to be one
        let mut host = state();
        let reply = host.command("VERSION").replies.join("");
        assert!(reply.starts_with("VERSION "), "{reply}");
        assert!(reply.contains("Aether"), "{reply}");
        assert!(
            !reply.to_ascii_uppercase().contains("VARA"),
            "the modem claimed to be VARA: {reply}"
        );
    }

    #[test]
    fn a_stable_release_says_its_number_with_a_suffix_varac_cannot_parse() {
        // VarAC refuses a plain number it reads as a VARA older than 4.8.8
        assert_eq!(reported_version("0.2.0"), "0.2.0-stable");
        assert_eq!(reported_version("1.0.0"), "1.0.0-stable");
        assert_eq!(reported_version("0.2.0-beta.176"), "0.2.0-beta.176");
        assert_eq!(reported_version("0.2.0+f1ee736"), "0.2.0+f1ee736");
        let said = version_string();
        let number = said.rsplit(' ').next().unwrap_or_default();
        assert!(
            number.contains('-') || number.contains('+'),
            "VERSION would say a plain number VarAC refuses: {said}"
        );
    }

    #[test]
    fn session_kind_and_compression_are_remembered() {
        let mut host = state();
        assert_eq!(host.command("WINLINK SESSION").replies, vec!["OK"]);
        assert_eq!(host.session, SessionKind::Winlink);
        assert_eq!(host.command("P2P SESSION").replies, vec!["OK"]);
        assert_eq!(host.session, SessionKind::P2p);

        for (line, want) in [
            ("COMPRESSION TEXT", Compression::Text),
            ("COMPRESSION FILES", Compression::Files),
            ("COMPRESSION OFF", Compression::Off),
        ] {
            assert_eq!(host.command(line).replies, vec!["OK"], "{line}");
            assert_eq!(host.compression, want, "{line}");
        }
    }

    #[test]
    fn buffer_reports_what_is_left_to_send() {
        let mut host = state();
        host.buffer = 1234;
        assert_eq!(host.command("BUFFER").replies, vec!["BUFFER 1234"]);
    }

    #[test]
    fn tune_is_varacs_button_and_its_level_is_kept() {
        // VarAC 16.1.8 on the air (2026-11-19): it asks the level after every connection and
        // sets its drive, then its TUNE button sends the level back and TUNE OFF stops the
        // tone. The level had been read as a number of seconds, refused, and the button did
        // nothing.
        let mut host = state();
        let asked = host.command("TUNE ?");
        assert_eq!(asked.action, HostAction::TuneLevel);
        assert!(asked.replies.is_empty(), "{:?}", asked.replies);
        assert_eq!(host.command("DRIVELEVEL -6").replies, vec!["OK"]);
        assert_eq!(host.recorded.drive_level.as_deref(), Some("-6"));

        let pressed = host.command("TUNE -16");
        assert_eq!(pressed.replies, vec!["OK"]);
        assert_eq!(pressed.action, HostAction::Tune(true));
        assert_eq!(host.recorded.tune_level.as_deref(), Some("-16"));
        let released = host.command("TUNE OFF");
        assert_eq!(released.replies, vec!["OK"]);
        assert_eq!(released.action, HostAction::Tune(false));

        // a station at full scale is told `TUNE 0`, and its button sends it back: a level,
        // not "no seconds", so the tone starts
        assert_eq!(host.command("TUNE 0").action, HostAction::Tune(true));
        assert_eq!(host.recorded.tune_level.as_deref(), Some("0"));
        assert_eq!(host.command("TUNE -12.5").action, HostAction::Tune(true));
    }

    #[test]
    fn tune_refuses_what_no_program_sends() {
        // the adapter's guesses at a TUNE button went with the trace that showed VarAC's
        let mut host = state();
        for line in ["TUNE ON", "TUNE forever", "TUNE NAN", "TUNE INF", "TUNE"] {
            let outcome = host.command(line);
            assert_eq!(outcome.replies, vec!["WRONG"], "{line}");
            assert_eq!(outcome.action, HostAction::None, "{line}");
        }
        assert_eq!(host.recorded.tune_level, None);
    }

    #[test]
    fn an_unknown_command_is_refused_rather_than_ignored() {
        // a client that gets silence cannot tell a missing feature from a hung modem
        let mut host = state();
        for line in ["TELEPORT", "CONNECT", "LISTEN MAYBE", "MYCALL "] {
            assert_eq!(host.command(line).replies, vec!["WRONG"], "{line}");
        }
    }

    #[test]
    fn an_empty_line_is_not_an_error() {
        let mut host = state();
        let unexpected = host.command("").replies;
        assert!(unexpected.is_empty(), "{unexpected:?}");
        let unexpected = host.command("   ").replies;
        assert!(unexpected.is_empty(), "{unexpected:?}");
    }

    #[test]
    fn notifications_are_the_lines_the_published_interface_uses() {
        assert_eq!(Notification::Ptt(true).line(), "PTT ON");
        assert_eq!(Notification::Ptt(false).line(), "PTT OFF");
        assert_eq!(Notification::Busy(true).line(), "BUSY ON");
        assert_eq!(Notification::Disconnected.line(), "DISCONNECTED");
        assert_eq!(Notification::Pending.line(), "PENDING");
        assert_eq!(Notification::CancelPending.line(), "CANCELPENDING");
        assert_eq!(
            Notification::EncryptionDisabled.line(),
            "ENCRYPTION DISABLED"
        );
        assert_eq!(Notification::Buffer(42).line(), "BUFFER 42");
        assert_eq!(Notification::SignalToNoise(12.4).line(), "SN 12");
        assert_eq!(Notification::SignalToNoise(-2.6).line(), "SN -3");
        assert_eq!(
            Notification::BitRate { mode: 6, bps: 1234 }.line(),
            "BITRATE (6) 1234 BPS"
        );
        assert_eq!(Notification::IAmAlive.line(), "IAMALIVE");
        assert_eq!(
            Notification::Connected {
                caller: "W4ODA".into(),
                called: "KK4XYZ".into(),
                width: Width::Hz(BANDWIDTH_HZ),
                via: None,
            }
            .line(),
            "CONNECTED W4ODA KK4XYZ 2300"
        );
        assert_eq!(
            Notification::Connected {
                caller: "W4ODA".into(),
                called: "KK4XYZ".into(),
                width: Width::Narrow,
                via: None,
            }
            .line(),
            "CONNECTED W4ODA KK4XYZ NARROW"
        );
        assert_eq!(
            Notification::Connected {
                caller: "W4ODA".into(),
                called: "KK4XYZ".into(),
                width: Width::Narrow,
                via: Some("WD5EMA-5".into()),
            }
            .line(),
            "CONNECTED W4ODA KK4XYZ VIA WD5EMA-5 NARROW"
        );
        assert_eq!(
            Notification::CqFrame {
                source: "W4ODA-9".into(),
                width: Some(Width::Hz(500)),
            }
            .line(),
            "CQFRAME W4ODA-9 500"
        );
        assert_eq!(
            Notification::CqFrame {
                source: "W4ODA".into(),
                width: None,
            }
            .line(),
            "CQFRAME W4ODA"
        );
        assert_eq!(
            Notification::Registered("W4ODA".into()).line(),
            "REGISTERED W4ODA"
        );
    }

    #[test]
    fn on_the_fm_air_the_port_speaks_vara_fms_commands() {
        let mut host = state();
        host.air = HostAir::Fm;
        assert_eq!(host.width(), Width::Narrow);
        // the BW commands are published for VARA HF alone
        for line in ["BW500", "BW2300", "BW2750"] {
            let outcome = host.command(line);
            assert_eq!(outcome.replies, vec!["WRONG"], "{line}");
            assert_eq!(outcome.action, HostAction::None, "{line}");
        }
        assert_eq!(host.bandwidth_asked, None);
        // a CQ frame with no digipeater is a beacon; one naming a digipeater is refused
        assert_eq!(
            host.command("CQFRAME W4ODA").action,
            HostAction::CqFrame(Some("W4ODA".to_owned()))
        );
        assert_eq!(host.command("CQFRAME W4ODA WIDE1-1").replies, vec!["WRONG"]);
        assert!(host.command("VERSION").replies[0].starts_with("VERSION Aether FM "));
        // HF is as before
        let mut hf = state();
        assert_eq!(hf.width(), Width::Hz(BANDWIDTH_HZ));
        assert!(hf.command("VERSION").replies[0].starts_with("VERSION Aether HF "));
        assert_eq!(
            hf.command("CQFRAME KK4ODA-9 500").action,
            HostAction::CqFrame(Some("KK4ODA-9".to_owned()))
        );
    }
}
