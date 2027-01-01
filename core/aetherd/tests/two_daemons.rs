//! Two real `aetherd` processes, a simulated channel between them, a session over the
//! control API — the daemon as it ships, end to end, with no sound card and no radio.
//!
//! This is the test the unit tests cannot be: the binary's argument parsing, its
//! configuration file, the control server, the run loop's pacing against a real clock, and
//! the `[sim]` backend, all at once. It takes as long as a session takes. It found two
//! engine bugs on its first run that the deterministic simulator never could: a reply that
//! arrived during a re-poll was accepted and then never acted on, and the engine waited
//! for replies from when it *handed over* a burst rather than from when the burst left the
//! sound card.

use std::{
    io::{Read as _, Write as _},
    net::TcpStream,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

/// `POST /v1/<method>` over loopback, hand-rolled: the test carries no HTTP client.
fn call(port: u16, method: &str, params: &Value) -> Value {
    let body = params.to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("control port");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("timeout");
    let request = format!(
        "POST /v1/{method} HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).expect("write");
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    let (_, payload) = response
        .split_once("\r\n\r\n")
        .unwrap_or_else(|| panic!("no body in {response:?}"));
    serde_json::from_str(payload).unwrap_or_else(|e| panic!("{e}: {payload:?}"))
}

struct Daemon {
    child: Child,
    control: u16,
    log: PathBuf,
}

impl Daemon {
    fn start(dir: &Path, name: &str, callsign: &str, sim: &str) -> Self {
        Self::start_with(dir, name, callsign, sim, "")
    }

    /// Start with extra `[radio]` lines — the bandwidth, say.
    ///
    /// Every port is the system's choice (port 0), learned from the daemon's log. The tests
    /// used to pick ports themselves — bind one, let it go, write it into the file — and on a
    /// loaded CI runner another test's simulated channel was given the same port in between:
    /// the daemon under test could not listen, and the test spoke HTTP to a socket that never
    /// answers ("no body in \"\"").
    fn start_with(dir: &Path, name: &str, callsign: &str, sim: &str, radio: &str) -> Self {
        let config = dir.join(format!("{name}.toml"));
        std::fs::write(
            &config,
            format!(
                "schema_version = {schema}\ncallsign = \"{callsign}\"\n\
                 [radio]\nwait_for_clear = false\n{radio}\n\
                 [control]\nbind = \"127.0.0.1:0\"\n\
                 [record]\nauto = true\nsend_to_project = false\n\
                 [sim]\n{sim}\nsnr_db = 25.0\n",
                // the current schema, so the settings a test names mean what they say today
                schema = aetherd::config::SCHEMA_VERSION,
            ),
        )
        .expect("config");
        let log: PathBuf = dir.join(format!("{name}.log"));
        let child = Command::new(env!("CARGO_BIN_EXE_aetherd"))
            .arg("--config")
            .arg(&config)
            .stdout(Stdio::from(std::fs::File::create(&log).expect("log")))
            .stderr(Stdio::inherit())
            .spawn()
            .expect("start aetherd");
        let mut daemon = Self {
            child,
            control: 0,
            log,
        };
        let address = daemon.logged("its control interface", "listening on ws://", "/v1");
        daemon.control = address
            .rsplit_once(':')
            .and_then(|(_, port)| port.parse().ok())
            .unwrap_or_else(|| panic!("not an address: {address:?}"));
        daemon
    }

    /// What the daemon's log says between `before` and `after`, once it says it — an
    /// address it has bound, which the log gives as the system assigned it.
    fn logged(&mut self, what: &str, before: &str, after: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let text = std::fs::read_to_string(&self.log).unwrap_or_default();
            if let Some((found, _)) = text
                .split_once(before)
                .and_then(|(_, rest)| rest.split_once(after))
            {
                return found.to_owned();
            }
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!("the daemon exited ({status}) before logging {what}:\n{text}");
            }
            assert!(
                Instant::now() < deadline,
                "the daemon never logged {what}:\n{text}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Where a daemon started with `listen = "127.0.0.1:0"` listens for its simulated
    /// channel's other end.
    fn sim_address(&mut self) -> String {
        self.logged(
            "its simulated channel",
            "simulated channel (listening on ",
            ")",
        )
    }

    fn call(&self, method: &str, params: &Value) -> Value {
        call(self.control, method, params)
    }

    fn status(&self) -> Value {
        self.call("status", &json!({}))["result"].clone()
    }

    /// Wait for both stations' recordings to have closed: a session's runs on past its end
    /// until the closing identifiers have gone (ADR-0076), at most 30 s, and its sidecar is
    /// complete only once closed.
    fn wait_for_recordings_closed(&self, other: &Self) {
        let deadline = Instant::now() + Duration::from_secs(45);
        // closed, and its files written (ADR-0168: the writer's thread finishes them)
        let open = |s: &Self| {
            let status = s.status();
            !status["recording"].is_null() || status["recordings_writing"].as_u64() != Some(0)
        };
        while open(self) || open(other) {
            assert!(
                Instant::now() < deadline,
                "a recording stayed open: a={} b={}",
                self.status()["recording"],
                other.status()["recording"]
            );
            std::thread::sleep(Duration::from_millis(250));
        }
    }

    fn wait_for_state(&self, other: &Self, state: &str, what: &str) {
        let deadline = Instant::now() + Duration::from_secs(60);
        while self.status()["state"] != state || other.status()["state"] != state {
            assert!(
                Instant::now() < deadline,
                "{what}: a={} b={}",
                self.status()["state"],
                other.status()["state"]
            );
            std::thread::sleep(Duration::from_millis(250));
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        // one that has already exited — asked to restart, say — has nothing left to stop
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = call(self.control, "shutdown", &json!({}));
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.child.try_wait().ok().flatten().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Everything `data` events deliver on a daemon's WebSocket until `expected` bytes are in.
fn receive(port: u16, expected: usize, counters: impl Fn() -> Value) -> Vec<u8> {
    let (mut listener, _) =
        tungstenite::connect(format!("ws://127.0.0.1:{port}/v1")).expect("websocket");
    if let tungstenite::stream::MaybeTlsStream::Plain(stream) = listener.get_mut() {
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .expect("timeout");
    }
    let mut received = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(90);
    while received.len() < expected {
        assert!(
            Instant::now() < deadline,
            "delivered {} of {expected} bytes; counters: {}",
            received.len(),
            counters()
        );
        match listener.read() {
            Ok(tungstenite::Message::Text(text)) => {
                let frame: Value = serde_json::from_str(&text).expect("event json");
                if frame["event"] == "data"
                    && let Some(payload) = frame["data"]["data"].as_str()
                {
                    received
                        .extend(aetherd::control::methods::from_base64(payload).expect("base64"));
                }
            }
            // anything else, including a read timeout, is "nothing yet"
            Ok(_) | Err(tungstenite::Error::Io(_)) => {}
            Err(error) => panic!("websocket: {error}"),
        }
    }
    received
}

/// A closed recording of the session, with at least one decoded frame in it.
fn assert_recorded(dir: &Path, stations: &str) {
    let sidecar = std::fs::read_dir(dir.join("recordings"))
        .unwrap_or_else(|e| panic!("no recordings directory: {e}"))
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| {
            p.extension().is_some_and(|e| e == "json") && p.to_string_lossy().contains(stations)
        })
        .unwrap_or_else(|| panic!("{stations} did not record its session"));
    let text = std::fs::read_to_string(&sidecar).expect("sidecar");
    let document: Value = serde_json::from_str(&text).expect("json");
    assert!(
        document["ended"].is_string(),
        "{stations}: the recording was not closed"
    );
    assert!(
        document["frames"]
            .as_array()
            .is_some_and(|f| f.iter().any(|x| x["decoded"] == true)),
        "{stations}: the recording has no decoded frame"
    );
}

#[test]
fn a_daemon_asked_to_restart_exits_asking_for_it() {
    // the desktop shell and systemd start the daemon again on this status and on no other:
    // a setting that needs a restart is applied that way, without the operator knowing
    // there was a restart to do
    let dir = std::env::temp_dir().join(format!("aether-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let mut daemon = Daemon::start(&dir, "r", "W4ODA", "listen = \"127.0.0.1:0\"");
    assert_eq!(
        daemon.status()["supervised"],
        false,
        "nothing set AETHERD_SUPERVISED"
    );
    let answer = daemon.call("shutdown", &json!({ "restart": true }));
    assert_eq!(answer["result"]["restart"], true, "{answer}");
    let status = daemon.child.wait().expect("exit status");
    assert_eq!(status.code(), Some(75), "{status}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_daemons_complete_a_session_over_the_simulated_channel() {
    let dir = std::env::temp_dir().join(format!("aether-two-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut a = Daemon::start(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"");
    let channel = a.sim_address();
    let b = Daemon::start(&dir, "b", "KK4XYZ", &format!("connect = \"{channel}\""));
    assert_eq!(a.status()["state"], "idle");
    assert_eq!(b.status()["callsign"], "KK4XYZ");

    // a calls b, sends a message the moment it is connected — as a host would — and b
    // receives it: over the socket, paced by the clock
    let message = "Two daemons, one machine, no radio: the whole thing end to end.";
    let connected = a.call("connect", &json!({"remote": "KK4XYZ"}));
    assert_eq!(connected["ok"], true, "{connected}");
    a.wait_for_state(&b, "connected", "the session never came up");
    let encoded = aetherd::control::methods::to_base64(message.as_bytes());
    let sent = a.call("send", &json!({"data": encoded}));
    assert_eq!(sent["ok"], true, "{sent}");
    let received = receive(b.control, message.len(), || b.status()["counters"].clone());
    assert_eq!(String::from_utf8_lossy(&received), message);

    let closed = a.call("disconnect", &json!({}));
    assert_eq!(closed["ok"], true, "{closed}");
    a.wait_for_state(&b, "idle", "the session never closed");
    a.wait_for_recordings_closed(&b);

    // and, with [record] auto on, both sides recorded the session
    assert_recorded(&dir, "W4ODA_KK4XYZ");
    assert_recorded(&dir, "KK4XYZ_W4ODA");
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_kiss_frame_crosses_from_one_daemons_kiss_port_to_the_others() {
    use aetherd::kiss::framing::{Decoded, Decoder, encode};
    // ADR-0019 end to end: an APRS program on one station's KISS port, and VarAC's type-1
    // frames beside it, heard by a program on the other station's — over the simulated
    // channel, as datagrams on the tone floor, with the frame types and lengths kept
    let dir = std::env::temp_dir().join(format!("aether-kiss-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let kiss = "\n[kiss]\nenabled = true\nbind = \"127.0.0.1:0\"";
    let mut a = Daemon::start_with(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"", kiss);
    let channel = a.sim_address();
    let b = Daemon::start_with(
        &dir,
        "b",
        "KK4XYZ",
        &format!("connect = \"{channel}\""),
        kiss,
    );
    let port_of = |daemon: &Daemon| -> u16 {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            if let Some(port) = daemon.status()["kiss"]["address"]
                .as_str()
                .and_then(|a| a.rsplit_once(':'))
                .and_then(|(_, p)| p.parse().ok())
            {
                return port;
            }
            assert!(Instant::now() < deadline, "the KISS port never opened");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let mut listener = TcpStream::connect(("127.0.0.1", port_of(&b))).expect("B's KISS port");
    listener
        .set_read_timeout(Some(Duration::from_millis(250)))
        .expect("timeout");
    let mut sender = TcpStream::connect(("127.0.0.1", port_of(&a))).expect("A's KISS port");

    // an AX.25 UI frame, as an APRS program hands it over: no flags, no FCS
    let mut aprs: Vec<u8> = b"APRS  ".iter().map(|c| c << 1).collect();
    aprs.push(0xE0);
    aprs.extend(b"W4ODA ".iter().map(|c| c << 1));
    aprs.push(0x61);
    aprs.extend([0x03, 0xF0]);
    aprs.extend(b"!3346.00N/08418.00W-Aether KISS over the air ".iter());
    aprs.extend([0xC0, 0xDB]); // FEND and FESC inside the frame
    let varac = b"VarAC-style type-1 broadcast".to_vec();
    let mut wire = encode(0, 0, &aprs);
    wire.extend(encode(0, 1, &varac));
    sender.write_all(&wire).expect("send");

    let mut decoder = Decoder::new(4096);
    let mut got = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(150);
    let mut buffer = [0u8; 4096];
    while got.len() < 2 && Instant::now() < deadline {
        if let Ok(n) = listener.read(&mut buffer) {
            assert!(n > 0, "B's KISS port closed the connection");
            for decoded in decoder.push(&buffer[..n]) {
                if let Decoded::Frame(frame) = decoded {
                    got.push((frame.command, frame.data));
                }
            }
        }
    }
    assert_eq!(
        got,
        [(0, aprs), (1, varac)],
        "both frames, in order, as sent"
    );
    // A counts a datagram sent when its transmission has played out of the card, which can be
    // after B has decoded it: B's copy arrives the card's latency early (macOS CI, 2026-10-08)
    let counted = |daemon: &Daemon, key: &str| {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let n = daemon.status()["datagrams"][key].clone();
            if n == 2 || Instant::now() > deadline {
                return n;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    assert_eq!(counted(&a, "sent"), 2);
    assert_eq!(counted(&b, "heard"), 2);
    // and B heard W4ODA as a station sending datagrams
    let heard = b.call("heard.list", &json!({}));
    assert!(
        heard["result"]["stations"]
            .as_array()
            .is_some_and(|s| s.iter().any(|st| st["callsign"] == "W4ODA")),
        "{heard}"
    );
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A host program on a daemon's VARA-compatible port: lines out, lines in.
/// One socket, read through the buffer and written through `get_ref`: never a `try_clone`.
/// On Windows a cloned socket is inheritable (Rust's `try_clone` duplicates it with
/// `WSADuplicateSocketW`, and the copy comes back with `HANDLE_FLAG_INHERIT` set), so every
/// daemon another test spawned while it was open kept the connection alive after this test
/// closed it, and the host port never heard the program leave (CI, 2027-01-01).
struct Host {
    reader: std::io::BufReader<TcpStream>,
}

impl Host {
    fn attach(daemon: &Daemon) -> Self {
        let address = daemon.status()["host"]["command_address"]
            .as_str()
            .expect("the host port's address")
            .to_owned();
        let stream = TcpStream::connect(address).expect("command port");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("timeout");
        Self {
            reader: std::io::BufReader::new(stream),
        }
    }

    fn send(&mut self, line: &str) {
        let mut stream: &TcpStream = self.reader.get_ref();
        stream
            .write_all(format!("{line}\r").as_bytes())
            .expect("write");
    }

    /// The next line `want` accepts, past the ones it does not — `PTT`, `BUFFER`, `IAMALIVE`.
    fn next(&mut self, want: impl Fn(&str) -> bool) -> String {
        use std::io::BufRead as _;
        let mut passed = Vec::new();
        loop {
            let mut raw = Vec::new();
            self.reader
                .read_until(b'\r', &mut raw)
                .unwrap_or_else(|e| panic!("{e}; heard only {passed:?}"));
            let line = String::from_utf8_lossy(&raw).trim().to_owned();
            if want(&line) {
                return line;
            }
            passed.push(line);
        }
    }

    /// Whether `DISCONNECTED` comes before the answer to a `VERSION` asked now.
    fn told_disconnected(&mut self) -> bool {
        std::thread::sleep(Duration::from_millis(300));
        self.send("VERSION");
        self.next(|l| l == "DISCONNECTED" || l.starts_with("VERSION")) == "DISCONNECTED"
    }
}

#[test]
fn a_host_hears_how_each_of_its_calls_ended() {
    // Winlink Express, Pat and VarAC wait for CONNECTED or DISCONNECTED after a CONNECT. A
    // call that ended without a session — aborted, or given up on — said neither, and a
    // DISCONNECT during a call went on calling. One daemon and nobody to answer it.
    let dir = std::env::temp_dir().join(format!("aether-host-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let host = "\n[host]\nenabled = true\nbind = \"127.0.0.1:0\"";
    let daemon = Daemon::start_with(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"", host);
    let mut client = Host::attach(&daemon);
    let answer = |client: &mut Host| client.next(|l| l == "OK" || l == "WRONG");
    // the adapter says OK as it hands a command on, so the modem may not have it yet
    let calling = || {
        let deadline = Instant::now() + Duration::from_secs(10);
        while daemon.status()["state"] != "connecting" {
            assert!(Instant::now() < deadline, "{}", daemon.status());
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    client.send("MYCALL W4ODA");
    assert_eq!(answer(&mut client), "OK");

    // ABORT during a call
    client.send("CONNECT W4ODA KK4XYZ");
    assert_eq!(answer(&mut client), "OK");
    calling();
    client.send("ABORT");
    assert_eq!(answer(&mut client), "OK");
    assert_eq!(client.next(|l| l == "DISCONNECTED"), "DISCONNECTED");
    assert_eq!(daemon.status()["state"], "idle");

    // DISCONNECT during a call stops it
    client.send("CONNECT W4ODA KK4XYZ");
    assert_eq!(answer(&mut client), "OK");
    calling();
    client.send("DISCONNECT");
    assert_eq!(answer(&mut client), "OK");
    assert_eq!(client.next(|l| l == "DISCONNECTED"), "DISCONNECTED");
    assert_eq!(daemon.status()["state"], "idle", "it went on calling");

    // a call aborted and another placed at once, without waiting: one DISCONNECTED each
    client.send("CONNECT W4ODA KK4XYZ\rABORT\rCONNECT W4ODA KK4XYZ");
    assert_eq!(client.next(|l| l == "DISCONNECTED"), "DISCONNECTED");
    assert!(
        !client.told_disconnected(),
        "the first call's end was reported twice"
    );
    calling();
    client.send("ABORT");
    assert_eq!(
        client.next(|l| l == "DISCONNECTED"),
        "DISCONNECTED",
        "the second call's end was taken for the first's"
    );
    assert!(!client.told_disconnected());
    drop(client);
    drop(daemon);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_daemons_complete_a_session_at_500_hz() {
    // the narrow waveform end to end through the daemon: its own mode table, the
    // capabilities a host reads `BW500` from, and a recording that says which waveform
    let dir = std::env::temp_dir().join(format!("aether-narrow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let radio = "bandwidth = 500\nmax_mode = 16\n";
    let mut a = Daemon::start_with(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"", radio);
    let channel = a.sim_address();
    let b = Daemon::start_with(
        &dir,
        "b",
        "KK4XYZ",
        &format!("connect = \"{channel}\""),
        radio,
    );
    let caps = a.call("capabilities", &json!({}))["result"].clone();
    assert_eq!(caps["bandwidth_hz"], 500, "{caps}");
    // fifteen rungs and the grid's two at the top (ADR-0170)
    assert_eq!(caps["modes"].as_array().map(Vec::len), Some(17));
    // the tone floor (ADR-0013) and its four-tone middle kinds (ADR-0015, ADR-0081) lead the
    // ladder; the control mode, QPSK 1/2, is rung 5
    assert_eq!(caps["modes"][0]["name"], "tone-24");
    assert_eq!(caps["modes"][0]["floor"], true);
    assert_eq!(caps["modes"][2]["name"], "tone4x100-51");
    assert_eq!(caps["modes"][3]["floor"], true);
    assert_eq!(caps["modes"][4]["name"], "tone4x100-93");
    assert_eq!(caps["modes"][4]["floor"], true);
    assert_eq!(caps["modes"][5]["name"], "QPSK-1/2");
    assert_eq!(caps["modes"][5]["floor"], false);

    let message = "At 500 Hz: the bandwidth peer-to-peer contacts are made in, end to end.";
    let connected = a.call("connect", &json!({"remote": "KK4XYZ"}));
    assert_eq!(connected["ok"], true, "{connected}");
    a.wait_for_state(&b, "connected", "the narrow session never came up");
    let encoded = aetherd::control::methods::to_base64(message.as_bytes());
    let sent = a.call("send", &json!({"data": encoded}));
    assert_eq!(sent["ok"], true, "{sent}");
    let received = receive(b.control, message.len(), || b.status()["counters"].clone());
    assert_eq!(String::from_utf8_lossy(&received), message);
    // a rung of the narrow ladder — fifteen since ADR-0015, where the bound of 12 was written
    // for the ten-mode table and held only while the link had not yet climbed past it
    let mode = b.status()["metrics"]["mode"].as_u64().unwrap_or(99);
    let rungs = caps["modes"].as_array().map_or(0, Vec::len) as u64;
    assert!(mode < rungs, "a narrow mode index: {mode} of {rungs}");

    let closed = a.call("disconnect", &json!({}));
    assert_eq!(closed["ok"], true, "{closed}");
    a.wait_for_state(&b, "idle", "the narrow session never closed");
    a.wait_for_recordings_closed(&b);
    assert_recorded(&dir, "W4ODA_KK4XYZ");
    // the sidecar says which waveform, so a replay runs the right receiver
    let sidecar = std::fs::read_dir(dir.join("recordings"))
        .expect("recordings")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "json"))
        .expect("a sidecar");
    let document: Value =
        serde_json::from_str(&std::fs::read_to_string(&sidecar).expect("sidecar")).expect("json");
    assert_eq!(document["session"]["bandwidth_hz"], 500);
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_host_moves_its_station_to_500_hz_and_a_wide_station_answers_the_call() {
    // ADR-0026, end to end: VarAC's BW500 moves a 2 300 Hz station to 500 Hz; its call is
    // answered by another 2 300 Hz station, which moves for the session; the host hears the
    // bandwidth in CONNECTED; when the host goes, its station goes back to its own
    let dir = std::env::temp_dir().join(format!("aether-follow-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let host = "\n[host]\nenabled = true\nbind = \"127.0.0.1:0\"";
    let mut a = Daemon::start_with(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"", host);
    let channel = a.sim_address();
    let b = Daemon::start(&dir, "b", "KK4XYZ", &format!("connect = \"{channel}\""));
    let mut client = Host::attach(&a);
    let answer = |client: &mut Host| client.next(|l| l == "OK" || l == "WRONG");
    client.send("MYCALL W4ODA");
    assert_eq!(answer(&mut client), "OK");
    client.send("BW500");
    assert_eq!(answer(&mut client), "OK");
    let bandwidth = a.status()["bandwidth"].clone();
    assert_eq!(bandwidth["bandwidth_hz"], 500, "{bandwidth}");
    assert_eq!(bandwidth["why"], "host");
    assert_eq!(
        a.call("capabilities", &json!({}))["result"]["bandwidth_hz"],
        500
    );

    client.send("LISTEN ON");
    assert_eq!(answer(&mut client), "OK");
    client.send("CONNECT W4ODA KK4XYZ");
    assert_eq!(answer(&mut client), "OK");
    a.wait_for_state(&b, "connected", "the 500 Hz call was not answered");
    assert_eq!(
        client.next(|l| l.starts_with("CONNECTED")),
        "CONNECTED W4ODA KK4XYZ 500"
    );
    let theirs = b.status()["bandwidth"].clone();
    assert_eq!(theirs["bandwidth_hz"], 500, "{theirs}");
    assert_eq!(theirs["why"], "call");
    assert_eq!(theirs["caller"], "W4ODA");

    let message = "Answered at 500 Hz by a station set to 2300.";
    let encoded = aetherd::control::methods::to_base64(message.as_bytes());
    assert_eq!(a.call("send", &json!({"data": encoded}))["ok"], true);
    let received = receive(b.control, message.len(), || b.status()["counters"].clone());
    assert_eq!(String::from_utf8_lossy(&received), message);

    client.send("DISCONNECT");
    assert_eq!(answer(&mut client), "OK");
    assert_eq!(client.next(|l| l == "DISCONNECTED"), "DISCONNECTED");
    a.wait_for_state(&b, "idle", "the session never closed");
    // the host goes: its station goes back to its own at once, the station that was called
    // after a quiet spell
    drop(client);
    let deadline = Instant::now() + Duration::from_secs(60);
    while a.status()["bandwidth"]["bandwidth_hz"] != 2300
        || b.status()["bandwidth"]["bandwidth_hz"] != 2300
    {
        assert!(
            Instant::now() < deadline,
            "a={} b={}",
            a.status()["bandwidth"],
            b.status()["bandwidth"]
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(a.status()["bandwidth"]["why"], "configured");
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program on a daemon's control API over WebSocket: requests answered, events read past.
struct Program {
    socket: tungstenite::WebSocket<tungstenite::stream::MaybeTlsStream<TcpStream>>,
    asked: u64,
}

impl Program {
    fn connect(daemon: &Daemon) -> Self {
        let (mut socket, _) = tungstenite::connect(format!("ws://127.0.0.1:{}/v1", daemon.control))
            .expect("websocket");
        if let tungstenite::stream::MaybeTlsStream::Plain(stream) = socket.get_mut() {
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .expect("timeout");
        }
        Self { socket, asked: 0 }
    }

    /// The next message `want` accepts, within a minute.
    fn next(&mut self, what: &str, want: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            assert!(Instant::now() < deadline, "never heard {what}");
            match self.socket.read() {
                Ok(tungstenite::Message::Text(text)) => {
                    let message: Value = serde_json::from_str(&text).expect("json");
                    if want(&message) {
                        return message;
                    }
                }
                Ok(_) | Err(tungstenite::Error::Io(_)) => {}
                Err(error) => panic!("websocket: {error}"),
            }
        }
    }

    fn call(&mut self, method: &str, params: &Value) -> Value {
        self.asked += 1;
        let id = self.asked.to_string();
        let request = json!({"id": id, "method": method, "params": params});
        self.socket
            .send(tungstenite::Message::Text(request.to_string().into()))
            .expect("send");
        self.next(method, |message| message["id"] == id)
    }
}

#[test]
fn a_host_program_and_a_control_api_program_share_one_station() {
    // ADR-0106 end to end: daemon B carries an RMS Trimode-like program on its host port
    // (MYCALL KK4XYZ-1) and a RadioPost-like program on its control API (claims KK4XYZ-10).
    // A call to each is answered for its holder alone: the other program is told nothing of
    // it, and the host program sees a busy channel.
    let dir = std::env::temp_dir().join(format!("aether-claims-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut a = Daemon::start(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"");
    let channel = a.sim_address();
    let host = "\n[host]\nenabled = true\nbind = \"127.0.0.1:0\"";
    let b = Daemon::start_with(
        &dir,
        "b",
        "KK4XYZ",
        &format!("connect = \"{channel}\""),
        host,
    );
    let mut trimode = Host::attach(&b);
    let answer = |client: &mut Host| client.next(|l| l == "OK" || l == "WRONG");
    trimode.send("MYCALL KK4XYZ-1");
    assert_eq!(answer(&mut trimode), "OK");
    trimode.send("LISTEN ON");
    assert_eq!(answer(&mut trimode), "OK");

    let mut gateway = Program::connect(&b);
    let claimed = gateway.call(
        "claim",
        &json!({"callsigns": ["KK4XYZ-10", "KK4XYZ-1"], "app": "RadioPost gateway"}),
    );
    assert_eq!(claimed["ok"], true, "{claimed}");
    let claim = claimed["result"]["id"].as_u64().expect("the claim's id");
    assert_eq!(claimed["result"]["callsigns"], json!(["KK4XYZ-10"]));
    assert_eq!(claimed["result"]["refused"][0]["callsign"], "KK4XYZ-1");
    assert_eq!(
        gateway.call("listen", &json!({"enabled": true}))["ok"],
        true
    );
    let claims = b.status()["claims"].clone();
    assert_eq!(claims.as_array().map(Vec::len), Some(2), "{claims}");

    // the gateway's callsign: its session, and nothing of it to the host program
    assert_eq!(
        a.call("connect", &json!({"remote": "KK4XYZ-10"}))["ok"],
        true
    );
    let up = gateway.next("its session", |m| {
        m["event"] == "state" && m["data"]["name"] == "connected"
    });
    assert_eq!(up["data"]["owner"], claim, "{up}");
    assert_eq!(up["data"]["callsign"], "KK4XYZ-10");
    a.wait_for_state(&b, "connected", "the call to KK4XYZ-10 was not answered");
    assert_eq!(b.status()["owner"], claim);
    assert_eq!(trimode.next(|l| l.starts_with("BUSY")), "BUSY ON");
    trimode.send("VERSION");
    let next =
        trimode.next(|l| l == "PENDING" || l.starts_with("CONNECTED") || l.starts_with("VERSION"));
    assert!(
        next.starts_with("VERSION"),
        "the host program was told: {next}"
    );
    // the host program cannot end it; the program that owns it can
    trimode.send("DISCONNECT");
    assert_eq!(answer(&mut trimode), "OK");
    assert_eq!(b.status()["state"], "connected");
    assert_eq!(gateway.call("disconnect", &json!({}))["ok"], true);
    a.wait_for_state(&b, "idle", "the gateway's session never closed");

    // the host program's callsign: its session, and the gateway's events say whose
    assert_eq!(
        a.call("connect", &json!({"remote": "KK4XYZ-1"}))["ok"],
        true
    );
    assert_eq!(trimode.next(|l| l == "PENDING"), "PENDING");
    assert_eq!(
        trimode.next(|l| l.starts_with("CONNECTED")),
        "CONNECTED W4ODA KK4XYZ-1 2300"
    );
    let up = gateway.next("the host program's session", |m| {
        m["event"] == "state" && m["data"]["name"] == "connected"
    });
    assert_ne!(up["data"]["owner"], claim, "{up}");
    let refused = gateway.call("abort", &json!({}));
    assert_eq!(refused["error"]["code"], "not_owner", "{refused}");
    trimode.send("DISCONNECT");
    assert_eq!(answer(&mut trimode), "OK");
    assert_eq!(trimode.next(|l| l == "DISCONNECTED"), "DISCONNECTED");
    a.wait_for_state(&b, "idle", "the host program's session never closed");

    // the gateway goes: its claim goes with its connection
    drop(gateway);
    let deadline = Instant::now() + Duration::from_secs(10);
    while b.status()["claims"].as_array().map_or(0, Vec::len) != 1 {
        assert!(Instant::now() < deadline, "{}", b.status()["claims"]);
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(b.status()["callsigns"], json!(["KK4XYZ", "KK4XYZ-1"]));
    drop(trimode);
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_programs_beacon_reaches_the_other_daemons_list_with_its_word_and_place() {
    // ADR-0139, ADR-0140 and ADR-0142 end to end: a RadioPost-like program on daemon B beacons
    // as the callsign it holds, with a reference, a window and its exact position; it is told
    // the beacon went, and daemon A lists the station as answering calls, where it said it was
    let dir = std::env::temp_dir().join(format!("aether-beacons-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut a = Daemon::start(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"");
    let channel = a.sim_address();
    let b = Daemon::start(&dir, "b", "KK4XYZ", &format!("connect = \"{channel}\""));
    let mut program = Program::connect(&b);
    let claimed = program.call(
        "claim",
        &json!({"callsigns": ["WD5EMA"], "app": "RadioPost client"}),
    );
    assert_eq!(claimed["ok"], true, "{claimed}");
    assert_eq!(
        program.call("listen", &json!({"enabled": true}))["ok"],
        true
    );
    assert_eq!(
        b.call("capabilities", &json!({}))["result"]["beacon"]["program"],
        true
    );
    let asked = program.call(
        "beacon",
        &json!({
            "ref": "b1",
            "within_s": 120,
            "position": {"lat": 34.4621, "lon": -83.7514, "precision": "exact"},
        }),
    );
    assert_eq!(asked["ok"], true, "{asked}");
    let sent = program.next("the beacon's end", |m| m["event"] == "beacon-sent");
    assert_eq!(sent["data"]["ref"], "b1", "{sent}");
    assert_eq!(sent["data"]["callsign"], "WD5EMA");
    assert_eq!(sent["data"]["sent"], true, "{sent}");

    let deadline = Instant::now() + Duration::from_secs(30);
    let heard = loop {
        let list = a.call("heard.list", &json!({}))["result"]["stations"].clone();
        if let Some(entry) = list
            .as_array()
            .and_then(|l| l.iter().find(|e| e["callsign"] == "WD5EMA"))
        {
            break entry.clone();
        }
        assert!(
            Instant::now() < deadline,
            "daemon A never listed WD5EMA: {list}"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(heard["activity"], "beacon", "{heard}");
    assert_eq!(heard["answering"], true, "{heard}");
    assert_eq!(heard["position"]["precision"], "exact", "{heard}");
    let lat = heard["position"]["lat"].as_f64().expect("a latitude");
    assert!((lat - 34.4621).abs() < 2e-5, "{heard}");
    // a callsign it does not hold is not its to beacon as
    let refused = program.call("beacon", &json!({"callsign": "KK4XYZ"}));
    assert_eq!(refused["ok"], false, "{refused}");
    drop(program);
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The bandwidth `daemon`'s stations-heard list gives `callsign`, once it gives one.
fn heard_bandwidth(daemon: &Daemon, callsign: &str) -> Option<u64> {
    let list = daemon.call("heard.list", &json!({}))["result"]["stations"].clone();
    list.as_array()?
        .iter()
        .find(|s| s["callsign"] == callsign)?["bandwidth_hz"]
        .as_u64()
}

/// Probe until `remote` answers, then what the stations-heard list says it runs: a probe is
/// one frame with no retry, and on a loaded runner the first can go unanswered.
fn probe_until_heard(from: &Daemon, remote: &str) -> Option<u64> {
    let replies = || {
        from.status()["counters"]["probe_replies"]
            .as_u64()
            .unwrap_or(0)
    };
    let before = replies();
    for _ in 0..4 {
        let probed = from.call("probe", &json!({"remote": remote}));
        assert_eq!(probed["ok"], true, "{probed}");
        let deadline = Instant::now() + Duration::from_secs(25);
        while Instant::now() < deadline {
            if replies() > before {
                return heard_bandwidth(from, remote);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    panic!("{remote} never answered a probe: {}", from.status());
}

#[test]
fn a_narrow_and_a_wide_daemon_probe_each_other_and_connect() {
    // ADR-0035, end to end, from the air: KK4ODA-1 ran 500 Hz and WC4Y 2 300 Hz, and each
    // ignored the other's probes and calls "in another bandwidth" for five hours. A probe is
    // answered across bandwidths now, both stations learn what the other runs, the narrow
    // station warns that a wide call would not be answered, and the wide station, knowing,
    // calls at 500 Hz
    let dir = std::env::temp_dir().join(format!("aether-trap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let narrow = "bandwidth = 500\nmax_mode = 16\n";
    let mut a = Daemon::start_with(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"", narrow);
    let channel = a.sim_address();
    let b = Daemon::start(&dir, "b", "KK4XYZ", &format!("connect = \"{channel}\""));
    std::thread::sleep(Duration::from_secs(3));

    // the narrow station probes the wide one: answered, and it learns the other runs 2 300 Hz
    assert_eq!(probe_until_heard(&a, "KK4XYZ"), Some(2300));
    // the wide station probes the narrow one: answered, and the narrow one warns
    assert_eq!(probe_until_heard(&b, "W4ODA"), Some(500));
    let mismatch = a.status()["bandwidth"]["mismatch"].clone();
    assert_eq!(mismatch["callsign"], "KK4XYZ", "{mismatch}");
    assert_eq!(mismatch["what"], "probe");
    assert_eq!(mismatch["theirs_hz"], 2300);
    assert_eq!(mismatch["ours_hz"], 500);
    assert!(
        mismatch["sentence"]
            .as_str()
            .is_some_and(|s| s.contains("Setup step 4")),
        "{mismatch}"
    );
    // a wide station has nothing to warn of: it answers a narrow call by moving
    assert_eq!(b.status()["bandwidth"]["mismatch"], Value::Null);

    // the wide station calls the one it knows runs 500 Hz at 500 Hz, and is answered
    let connected = b.call("connect", &json!({"remote": "W4ODA"}));
    assert_eq!(connected["ok"], true, "{connected}");
    let moved = b.status()["bandwidth"].clone();
    assert_eq!(moved["bandwidth_hz"], 500, "{moved}");
    assert_eq!(moved["why"], "calling");
    assert_eq!(moved["callee"], "W4ODA");
    b.wait_for_state(&a, "connected", "the call at 500 Hz was not answered");
    let message = "Called at 500 Hz by a station set to 2300, which had heard it probe.";
    let encoded = aetherd::control::methods::to_base64(message.as_bytes());
    assert_eq!(b.call("send", &json!({"data": encoded}))["ok"], true);
    let received = receive(a.control, message.len(), || a.status()["counters"].clone());
    assert_eq!(String::from_utf8_lossy(&received), message);
    assert_eq!(b.call("disconnect", &json!({}))["ok"], true);
    b.wait_for_state(&a, "idle", "the session never closed");
    // and the wide station goes back to its own after a quiet spell
    let deadline = Instant::now() + Duration::from_secs(60);
    while b.status()["bandwidth"]["bandwidth_hz"] != 2300 {
        assert!(Instant::now() < deadline, "{}", b.status()["bandwidth"]);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(b.status()["bandwidth"]["why"], "configured");
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_daemons_run_a_test_session_over_the_simulated_channel() {
    let dir = std::env::temp_dir().join(format!("aether-two-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    // the ladder stops at the operator's fastest mode: at most six rungs, every one a tone kind
    // — the floor's two and the fast four (ADR-0014) — at a frame a rung and small transfers, so
    // the five-second frames keep the test inside its deadline
    let mut a = Daemon::start_with(
        &dir,
        "a",
        "W4ODA",
        "listen = \"127.0.0.1:0\"",
        "max_mode = 5",
    );
    let channel = a.sim_address();
    let b = Daemon::start(&dir, "b", "KK4XYZ", &format!("connect = \"{channel}\""));
    // the simulated link has just met: a moment for both ends' clocks to be running
    // before the probe, which is one frame with no retry
    std::thread::sleep(Duration::from_secs(3));

    let started = a.call(
        "test.start",
        &json!({ "remote": "KK4XYZ", "message_bytes": 256, "file_bytes": 512, "rung_frames": 1 }),
    );
    assert_eq!(started["ok"], true, "{started}");
    let deadline = Instant::now() + Duration::from_secs(300);
    loop {
        let status = a.call("test.status", &json!({}))["result"].clone();
        if status["running"] == false {
            let results = &status["results"];
            assert_eq!(results["outcome"], "complete", "{results}");
            // The probe is one frame with no retry, sent the moment the run starts; on a
            // loaded runner it has gone unanswered while everything after it completed.
            // The probe has its own tests; here it is reported, not required.
            if results["probe"].is_null() {
                eprintln!("the probe went unanswered on this runner: {results}");
            } else {
                assert!(results["probe"]["heard_here_db"].is_number(), "{results}");
            }
            assert!(
                results["message"]["bps"].as_f64().is_some_and(|b| b > 0.0),
                "{results}"
            );
            assert!(
                results["file"]["bps"].as_f64().is_some_and(|b| b > 0.0),
                "{results}"
            );
            // the ladder, after the transfers (ADR-0074), starts at the rung they ran at and
            // climbs, without a gap, to the operator's fastest mode
            let ladder = results["ladder"].as_array().expect("rungs");
            let modes: Vec<u64> = ladder.iter().filter_map(|r| r["mode"].as_u64()).collect();
            assert!(!modes.is_empty() && modes.last() == Some(&5), "{results}");
            assert!(modes.windows(2).all(|w| w[1] == w[0] + 1), "{results}");
            assert!(
                ladder.iter().all(|r| r["decoded"] == r["frames"]),
                "{results}"
            );
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the test session did not finish: {status}"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
    a.wait_for_state(&b, "idle", "the session never closed");
    a.wait_for_recordings_closed(&b);
    // the run recorded itself, under a name that says so
    let sidecars: Vec<PathBuf> = std::fs::read_dir(dir.join("recordings"))
        .expect("dir")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.to_string_lossy().contains("W4ODA_KK4XYZ_test")
                && p.extension().is_some_and(|x| x == "json")
        })
        .collect();
    assert_eq!(sidecars.len(), 1, "{sidecars:?}");
    let document: Value =
        serde_json::from_str(&std::fs::read_to_string(&sidecars[0]).expect("read")).expect("json");
    assert_eq!(document["session"]["test"]["outcome"], "complete");
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `RadioPost` program on a daemon's own RPMI port (ADR-0153): JSON lines over TCP, as RP-4
/// §2 has them.
struct RpmiHost {
    stream: TcpStream,
    held: Vec<u8>,
}

impl RpmiHost {
    fn open(address: &str) -> Self {
        let stream = TcpStream::connect(address).expect("the RPMI port");
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .expect("timeout");
        Self {
            stream,
            held: Vec::new(),
        }
    }

    fn say(&mut self, line: &Value) {
        let mut text = line.to_string();
        text.push('\n');
        self.stream
            .write_all(text.as_bytes())
            .expect("a line written");
    }

    /// Lines until one whose `op` is `op` (and, given, whose `id` is `id`): that one.
    fn wait_for(&mut self, op: &str, id: Option<i64>, within: Duration) -> Value {
        let deadline = Instant::now() + within;
        loop {
            while let Some(end) = self.held.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.held.drain(..=end).collect();
                let message: Value = serde_json::from_slice(&line).expect("a JSON line");
                if message["op"] == op && id.is_none_or(|id| message["id"] == id) {
                    return message;
                }
            }
            assert!(Instant::now() < deadline, "no {op} within {within:?}");
            let mut buffer = [0u8; 4096];
            match self.stream.read(&mut buffer) {
                Ok(0) => panic!("the RPMI port closed the connection"),
                Ok(n) => self.held.extend_from_slice(&buffer[..n]),
                Err(_) => {}
            }
        }
    }

    /// `hello` and `callsigns`, as every `RadioPost` program opens: the `hello` answer.
    fn opened(&mut self, app: &str, callsign: &str) -> Value {
        self.say(&json!({"op": "hello", "id": 1, "version": [1, 1], "app": app}));
        let hello = self.wait_for("hello", Some(1), Duration::from_secs(5));
        self.say(&json!({"op": "callsigns", "id": 2, "callsigns": [callsign]}));
        let ok = self.wait_for("ok", Some(2), Duration::from_secs(5));
        assert_eq!(ok["op"], "ok");
        hello
    }
}

#[test]
fn a_radiopost_program_carries_a_session_over_the_modems_own_rpmi_port() {
    let dir = std::env::temp_dir().join(format!("aether-rpmi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let mut a = Daemon::start(&dir, "a", "W4ODA", "listen = \"127.0.0.1:0\"");
    let channel = a.sim_address();
    let mut b = Daemon::start(&dir, "b", "KK4XYZ", &format!("connect = \"{channel}\""));
    // a control port of 0 gives an RPMI port of the system's choice, which the log names
    let at_a = a.logged("its RPMI port", "rpmi: listening on ", " (");
    let at_b = b.logged("its RPMI port", "rpmi: listening on ", " (");
    assert_eq!(a.status()["rpmi"]["address"], at_a.as_str());

    // the gateway's program answers as N1CALL-10; the client's calls it as KK4XYZ-7
    let mut gateway = RpmiHost::open(&at_a);
    let hello = gateway.opened("RadioPost gateway test", "N1CALL-10");
    assert!(
        hello["modem"]
            .as_str()
            .is_some_and(|m| m.starts_with("Aether HF")),
        "{hello}"
    );
    assert_eq!(hello["caps"]["shared"], true, "{hello}");
    gateway.say(&json!({"op": "listen", "id": 3, "on": true}));
    gateway.wait_for("ok", Some(3), Duration::from_secs(5));
    let mut client = RpmiHost::open(&at_b);
    client.opened("RadioPost client test", "KK4XYZ-7");
    assert_eq!(a.status()["rpmi"]["hosts"], 1);
    let claims = a.status()["claims"].clone();
    assert!(
        claims.to_string().contains("\"rpmi\""),
        "the program's claim is an RPMI connection's: {claims}"
    );

    client.say(&json!({"op": "connect", "id": 4, "remote": "N1CALL-10"}));
    let up = client.wait_for("connected", Some(4), Duration::from_secs(90));
    let link = up["link"].as_str().expect("a link").to_owned();
    let incoming = gateway.wait_for("connected", None, Duration::from_secs(30));
    assert_eq!(incoming["remote"], "KK4XYZ-7", "{incoming}");

    let message = b"HELLO over RPMI, spoken by the modem itself";
    let data = aetherd::control::methods::to_base64(message);
    client.say(&json!({"op": "send", "id": 5, "link": link, "data": data, "ref": 9}));
    client.wait_for("ok", Some(5), Duration::from_secs(5));
    let mut got = Vec::new();
    while got.len() < message.len() {
        let received = gateway.wait_for("received", None, Duration::from_secs(60));
        got.extend(
            aetherd::control::methods::from_base64(received["data"].as_str().expect("data"))
                .expect("base64"),
        );
    }
    assert_eq!(got, message);
    let delivered = client.wait_for("delivered", None, Duration::from_secs(60));
    assert_eq!(delivered["ref"], 9, "{delivered}");

    client.say(&json!({"op": "disconnect", "id": 6, "link": link}));
    client.wait_for("disconnected", None, Duration::from_secs(90));
    gateway.wait_for("disconnected", None, Duration::from_secs(90));
    drop(client);
    drop(gateway);
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The messages of one conversation in a daemon's chat journal.
fn chat_history(daemon: &Daemon, callsign: &str) -> Vec<Value> {
    let answer = daemon.call("chat.history", &json!({ "callsign": callsign }));
    assert_eq!(answer["ok"], true, "{answer}");
    answer["result"]["messages"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// Wait until `check` holds for a daemon's conversation with `callsign`.
fn wait_for_chat(daemon: &Daemon, callsign: &str, what: &str, check: impl Fn(&[Value]) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        let messages = chat_history(daemon, callsign);
        if check(&messages) {
            return;
        }
        assert!(Instant::now() < deadline, "{what}: {messages:#?}");
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[test]
fn suspended_chat_sends_nothing_by_itself_until_lifted_and_stays_suspended_over_a_restart() {
    // ADR-0157 §2.7: the suspend switch holds every transmission chat makes by itself (the
    // queue at session up, receipts), is kept across a restart, and lifted lets what waited go
    let dir = std::env::temp_dir().join(format!("aether-chat-suspend-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for name in ["a", "b"] {
        std::fs::create_dir_all(dir.join(name)).expect("temp dir");
    }
    let a = Daemon::start(&dir.join("a"), "a", "W4ODA", "listen = \"127.0.0.1:0\"");
    let suspended = a.call("chat.suspend", &json!({"on": true}));
    assert_eq!(suspended["result"]["suspended"], true, "{suspended}");
    let queued = a.call(
        "chat.send",
        &json!({"to": "KK4XYZ", "text": "Written while suspended."}),
    );
    assert_eq!(queued["result"]["message"]["state"], "queued", "{queued}");
    drop(a);
    let mut a = Daemon::start(&dir.join("a"), "a", "W4ODA", "listen = \"127.0.0.1:0\"");
    let status = a.call("chat.status", &json!({}));
    assert_eq!(
        status["result"]["suspended"], true,
        "kept over a restart: {status}"
    );

    let channel = a.sim_address();
    let b = Daemon::start(
        &dir.join("b"),
        "b",
        "KK4XYZ",
        &format!("connect = \"{channel}\""),
    );
    let connected = a.call("connect", &json!({"remote": "KK4XYZ"}));
    assert_eq!(connected["ok"], true, "{connected}");
    a.wait_for_state(&b, "connected", "the session never came up");

    // b writes; a receives it, but a's queue and a's receipt stay home
    let hello = b.call(
        "chat.send",
        &json!({"to": "W4ODA", "text": "Anyone there?"}),
    );
    assert_eq!(hello["ok"], true, "{hello}");
    wait_for_chat(&a, "KK4XYZ", "a never received b's message", |messages| {
        messages
            .iter()
            .any(|m| m["dir"] == "in" && m["text"] == "Anyone there?")
    });
    std::thread::sleep(Duration::from_secs(8));
    let held = chat_history(&a, "KK4XYZ");
    assert!(
        held.iter()
            .any(|m| m["dir"] == "out" && m["state"] == "queued"),
        "the queue went while suspended: {held:?}"
    );
    let theirs = chat_history(&b, "W4ODA");
    assert!(
        theirs
            .iter()
            .all(|m| m["dir"] == "out" && m["state"] != "received"),
        "a receipt went while suspended, or the queue crossed: {theirs:?}"
    );

    // lifted: the queue goes and the receipt with it
    let lifted = a.call("chat.suspend", &json!({"on": false}));
    assert_eq!(lifted["result"]["suspended"], false, "{lifted}");
    wait_for_chat(
        &b,
        "W4ODA",
        "the queue never crossed once lifted",
        |messages| {
            messages
                .iter()
                .any(|m| m["dir"] == "in" && m["text"] == "Written while suspended.")
                && messages
                    .iter()
                    .any(|m| m["dir"] == "out" && m["state"] == "received")
        },
    );
    let closed = a.call("disconnect", &json!({}));
    assert_eq!(closed["ok"], true, "{closed}");
    a.wait_for_state(&b, "idle", "the session never closed");
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_chat_message_written_before_the_call_crosses_and_is_confirmed() {
    let dir = std::env::temp_dir().join(format!("aether-chat-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    // each its own folder: the chat journal lives beside the configuration
    for name in ["a", "b"] {
        std::fs::create_dir_all(dir.join(name)).expect("temp dir");
    }
    let mut a = Daemon::start(&dir.join("a"), "a", "W4ODA", "listen = \"127.0.0.1:0\"");
    let channel = a.sim_address();
    let b = Daemon::start(
        &dir.join("b"),
        "b",
        "KK4XYZ",
        &format!("connect = \"{channel}\""),
    );

    // both offer chat while no program holds a callsign (ADR-0155)
    let status = a.call("chat.status", &json!({}));
    assert_eq!(status["result"]["offered"], true, "{status}");

    // written with no session: it waits, and no call is placed for it (D6)
    let first = a.call(
        "chat.send",
        &json!({"to": "KK4XYZ", "text": "Written before the call."}),
    );
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["result"]["message"]["state"], "queued", "{first}");
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(a.status()["state"], "idle");

    let connected = a.call("connect", &json!({"remote": "KK4XYZ"}));
    assert_eq!(connected["ok"], true, "{connected}");
    a.wait_for_state(&b, "connected", "the session never came up");

    // a priority message asks for a receipt, which covers the first one too
    let second = a.call(
        "chat.send",
        &json!({"to": "KK4XYZ", "text": "And one in the session.", "precedence": "priority"}),
    );
    assert_eq!(second["ok"], true, "{second}");
    wait_for_chat(&b, "W4ODA", "b never received both messages", |messages| {
        let texts: Vec<&str> = messages
            .iter()
            .filter(|m| m["dir"] == "in")
            .filter_map(|m| m["text"].as_str())
            .collect();
        texts == ["Written before the call.", "And one in the session."]
    });
    wait_for_chat(
        &a,
        "KK4XYZ",
        "a never heard both were received",
        |messages| {
            messages
                .iter()
                .filter(|m| m["dir"] == "out")
                .all(|m| m["state"] == "received" && m["via"] == "records")
        },
    );

    // the answer crosses the other way in the same session
    let reply = b.call("chat.send", &json!({"to": "W4ODA", "text": "Both here."}));
    assert_eq!(reply["ok"], true, "{reply}");
    wait_for_chat(&a, "KK4XYZ", "a never received the answer", |messages| {
        messages
            .iter()
            .any(|m| m["dir"] == "in" && m["text"] == "Both here.")
    });

    // once records carry the session, a raw send on it is refused
    let raw = a.call(
        "send",
        &json!({"data": aetherd::control::methods::to_base64(b"raw")}),
    );
    assert_eq!(raw["ok"], false, "{raw}");
    assert_eq!(raw["error"]["code"], "chat_session", "{raw}");

    let closed = a.call("disconnect", &json!({}));
    assert_eq!(closed["ok"], true, "{closed}");
    a.wait_for_state(&b, "idle", "the session never closed");
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_emergency_overtakes_a_routine_backlog_and_its_acknowledgement_comes_back() {
    // chat-protocol §7 rules 5 and 9: chat keeps one transmission's worth waiting in the link,
    // so an emergency written behind 27 kB of routine messages goes before what is not yet
    // handed over; the receiver keeps the counters' gap; the operator's acknowledgement goes
    // back and marks the message
    // more than one transmission carries at the fastest rung: twelve frames, 15.7 kB (ADR-0165)
    const ROUTINE: usize = 60;
    let dir = std::env::temp_dir().join(format!("aether-chat-emergency-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for name in ["a", "b"] {
        std::fs::create_dir_all(dir.join(name)).expect("temp dir");
    }
    let mut a = Daemon::start(&dir.join("a"), "a", "W4ODA", "listen = \"127.0.0.1:0\"");
    let routine = "r".repeat(450);
    for n in 0..ROUTINE {
        let queued = a.call(
            "chat.send",
            &json!({"to": "KK4XYZ", "text": format!("{n:02} {routine}")}),
        );
        assert_eq!(queued["result"]["message"]["state"], "queued", "{queued}");
    }
    let channel = a.sim_address();
    let b = Daemon::start(
        &dir.join("b"),
        "b",
        "KK4XYZ",
        &format!("connect = \"{channel}\""),
    );
    let connected = a.call("connect", &json!({"remote": "KK4XYZ"}));
    assert_eq!(connected["ok"], true, "{connected}");
    a.wait_for_state(&b, "connected", "the session never came up");
    let emergency = a.call(
        "chat.send",
        &json!({"to": "KK4XYZ", "text": "MAYDAY relay", "precedence": "emergency"}),
    );
    assert_eq!(emergency["ok"], true, "{emergency}");
    assert_eq!(
        emergency["result"]["message"]["ack"], true,
        "asked by default"
    );

    wait_for_chat(&b, "W4ODA", "the emergency never arrived", |messages| {
        messages
            .iter()
            .any(|m| m["dir"] == "in" && m["text"] == "MAYDAY relay")
    });
    let held = chat_history(&b, "W4ODA");
    let routine_before = held
        .iter()
        .take_while(|m| m["text"] != "MAYDAY relay")
        .filter(|m| m["dir"] == "in")
        .count();
    assert!(
        routine_before < ROUTINE,
        "the emergency came after every routine message: {routine_before} before it"
    );
    let mayday = held
        .iter()
        .find(|m| m["text"] == "MAYDAY relay")
        .expect("held")
        .clone();
    assert_eq!(mayday["precedence"], 3);
    let ack = b.call(
        "chat.ack",
        &json!({"callsign": "W4ODA", "id": mayday["id"], "code": "will_do", "comment": "relaying"}),
    );
    assert_eq!(ack["ok"], true, "{ack}");
    wait_for_chat(
        &a,
        "KK4XYZ",
        "the acknowledgement never came back",
        |messages| {
            messages.iter().any(|m| {
                m["dir"] == "out"
                    && m["text"] == "MAYDAY relay"
                    && m["state"] == "acknowledged"
                    && m["reason"] == "Will do: relaying"
            })
        },
    );
    // every routine message arrives in the end, none twice
    wait_for_chat(&b, "W4ODA", "the backlog never finished", |messages| {
        messages.iter().filter(|m| m["dir"] == "in").count() == ROUTINE + 1
    });
    let closed = a.call("disconnect", &json!({}));
    assert_eq!(closed["ok"], true, "{closed}");
    a.wait_for_state(&b, "idle", "the session never closed");
    drop(b);
    drop(a);
    let _ = std::fs::remove_dir_all(&dir);
}
