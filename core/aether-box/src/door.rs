//! The door: one listening port per panel, each request checked for the box's cookie and passed
//! to the panel on loopback, and the box's own pages under `/aether-box/`.
//!
//! The panels stay on loopback, where they trust whoever connects, so nothing reaches them
//! from the network except through here. Aether's panel is at the box's port 80 and the
//! RadioPost client's at 8080; a cookie is the host's whatever the port, so one sign-in opens
//! both.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::auth::{self, Lock, Passcode};
use crate::http::{self, Head, answer};
use crate::watch::{QUIET_AFTER_S, Watch};

/// Which panel a door leads to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    /// Aether's panel and control API.
    Aether,
    /// The RadioPost client's panel.
    Mail,
}

/// What every door shares.
pub struct Shared {
    passcode: Passcode,
    lock: Mutex<Lock>,
    /// The phone watch.
    pub watch: Mutex<Watch>,
    /// The ports the doors listen on, for the box's page to link: Aether's, then Mail's.
    pub ports: (u16, u16),
    clock: fn() -> u64,
}

fn system_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn locked<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    /// What the doors share, on the system clock.
    #[must_use]
    pub fn new(passcode: Passcode, ports: (u16, u16)) -> Self {
        Self::with_clock(passcode, ports, system_now)
    }

    /// The same on a clock of the caller's (tests).
    #[must_use]
    pub fn with_clock(passcode: Passcode, ports: (u16, u16), clock: fn() -> u64) -> Self {
        Self {
            passcode,
            lock: Mutex::default(),
            watch: Mutex::new(Watch::new(clock())),
            ports,
            clock,
        }
    }

    /// The clock's reading.
    #[must_use]
    pub fn now(&self) -> u64 {
        (self.clock)()
    }
}

/// A door to one panel.
pub struct Door {
    /// Which panel.
    pub panel: Panel,
    /// The panel's address on loopback.
    pub upstream: String,
    /// What the doors share.
    pub shared: Arc<Shared>,
}

/// Take connections on `listener` for ever, a thread each.
pub fn serve(listener: &TcpListener, door: &Arc<Door>) {
    for stream in listener.incoming().flatten() {
        let door = Arc::clone(door);
        thread::spawn(move || {
            let _ = handle(stream, &door);
        });
    }
}

const SIGN_IN: &str = "/aether-box/sign-in";
const HOME: &str = "/aether-box/";
const SIGN_OUT: &str = "/aether-box/sign-out";
const MAX_FORM: usize = 4096;
const MAX_LISTEN_BODY: usize = 16 * 1024;

fn handle(mut client: TcpStream, door: &Door) -> io::Result<()> {
    // a slow head is the one read with a limit: past it the connection is dropped
    client.set_read_timeout(Some(Duration::from_secs(30)))?;
    let (head, rest) = match http::read_head(&mut client) {
        Ok(h) => h,
        Err(e) if e.kind() == io::ErrorKind::InvalidData => {
            return client.write_all(&answer("400 Bad Request", &[], b"bad request"));
        }
        Err(e) => return Err(e),
    };
    let now = door.shared.now();
    let signed_in = head
        .cookie(auth::COOKIE)
        .is_some_and(|c| door.shared.passcode.cookie_good(c, now));
    if head.path().starts_with("/aether-box/") || head.path() == "/aether-box" {
        let reply = own_page(&head, rest, &mut client, door, signed_in, now)?;
        return client.write_all(&reply);
    }
    if !signed_in {
        let page = head.method == "GET"
            && head
                .header("accept")
                .is_some_and(|a| a.contains("text/html"));
        let reply = if page {
            let next = percent(&head.target);
            answer(
                "303 See Other",
                &[("Location", format!("{SIGN_IN}?next={next}"))],
                b"",
            )
        } else {
            answer(
                "401 Unauthorized",
                &[("Content-Type", "text/plain".into())],
                b"sign in to the box first",
            )
        };
        return client.write_all(&reply);
    }
    if head.cross_site() && (head.method != "GET" || head.is_upgrade()) {
        return client.write_all(&answer("403 Forbidden", &[], b"another site's page"));
    }
    locked(&door.shared.watch).seen(now);
    let mut rest = rest;
    if door.panel == Panel::Mail && head.method == "POST" && head.path() == "/api/listen" {
        let length = head.content_length().unwrap_or(0);
        rest = http::read_body(&mut client, rest, length, MAX_LISTEN_BODY)?;
        if let Ok(body) = serde_json::from_slice(&rest) {
            locked(&door.shared.watch).listen_asked(body);
        }
    }
    client.set_read_timeout(None)?;
    carry(client, &head, &rest, door)
}

/// Pass the request to the panel and its answer back; a WebSocket both ways until either side
/// closes, each message from the phone counting as the phone being there.
fn carry(client: TcpStream, head: &Head, rest: &[u8], door: &Door) -> io::Result<()> {
    let Ok(mut upstream) = TcpStream::connect(&door.upstream) else {
        let mut client = client;
        let what = match door.panel {
            Panel::Aether => "Aether is not running on the box",
            Panel::Mail => "the RadioPost client is not running on the box",
        };
        return client.write_all(&answer(
            "502 Bad Gateway",
            &[("Content-Type", "text/plain".into())],
            what.as_bytes(),
        ));
    };
    upstream.write_all(&head.for_upstream(&door.upstream))?;
    upstream.write_all(rest)?;
    let (mut from_client, mut to_upstream) = (client.try_clone()?, upstream.try_clone()?);
    let socket = head.is_upgrade();
    let shared = Arc::clone(&door.shared);
    let up = thread::spawn(move || {
        let mut buf = [0u8; 8192];
        while let Ok(n) = from_client.read(&mut buf) {
            if n == 0 || to_upstream.write_all(&buf[..n]).is_err() {
                break;
            }
            if socket {
                locked(&shared.watch).seen(shared.now());
            }
        }
        let _ = to_upstream.shutdown(Shutdown::Write);
    });
    let mut client = client;
    let _ = io::copy(&mut upstream, &mut client);
    let _ = client.shutdown(Shutdown::Both);
    let _ = upstream.shutdown(Shutdown::Both);
    let _ = up.join();
    Ok(())
}

fn own_page(
    head: &Head,
    rest: Vec<u8>,
    client: &mut TcpStream,
    door: &Door,
    signed_in: bool,
    now: u64,
) -> io::Result<Vec<u8>> {
    let html = |status: &str, body: String| {
        answer(
            status,
            &[("Content-Type", "text/html; charset=utf-8".into())],
            body.as_bytes(),
        )
    };
    match (head.method.as_str(), head.path()) {
        ("GET", SIGN_IN) => {
            let next = safe_next(head.query("next").as_deref());
            let wait = locked(&door.shared.lock).wait(now);
            Ok(html("200 OK", sign_in_page(&next, None, wait)))
        }
        ("POST", SIGN_IN) => {
            if head.cross_site() {
                return Ok(answer("403 Forbidden", &[], b"another site's page"));
            }
            let length = head.content_length().unwrap_or(0);
            let body = http::read_body(client, rest, length, MAX_FORM)?;
            let form = String::from_utf8_lossy(&body);
            let next = safe_next(http::form_value(&form, "next").as_deref());
            let wait = locked(&door.shared.lock).wait(now);
            if wait > 0 {
                return Ok(html(
                    "429 Too Many Requests",
                    sign_in_page(&next, Some("Too many wrong passcodes."), wait),
                ));
            }
            let typed = http::form_value(&form, "passcode").unwrap_or_default();
            let right = door.shared.passcode.matches(&typed);
            locked(&door.shared.lock).tried(right, now);
            if !right {
                let wait = locked(&door.shared.lock).wait(now);
                return Ok(html(
                    "401 Unauthorized",
                    sign_in_page(&next, Some("That passcode is not right."), wait),
                ));
            }
            locked(&door.shared.watch).seen(now);
            let cookie = format!(
                "{}={}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax",
                auth::COOKIE,
                door.shared.passcode.cookie(now),
                auth::COOKIE_S
            );
            Ok(answer(
                "303 See Other",
                &[("Location", next), ("Set-Cookie", cookie)],
                b"",
            ))
        }
        ("POST", SIGN_OUT) if signed_in && !head.cross_site() => {
            let cookie = format!(
                "{}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax",
                auth::COOKIE
            );
            Ok(answer(
                "303 See Other",
                &[("Location", SIGN_IN.into()), ("Set-Cookie", cookie)],
                b"",
            ))
        }
        ("GET", HOME | "/aether-box") if signed_in => {
            locked(&door.shared.watch).seen(now);
            Ok(html("200 OK", home_page(head, door, now)))
        }
        ("GET", _) if !signed_in => Ok(answer(
            "303 See Other",
            &[("Location", format!("{SIGN_IN}?next={HOME}"))],
            b"",
        )),
        _ => Ok(answer("404 Not Found", &[], b"not found")),
    }
}

/// A `next` that stays on this box: a path, never another site (`//evil` or a scheme).
fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(n)
            if n.starts_with('/')
                && !n.starts_with("//")
                && !n.contains('\\')
                && !n.contains('\r')
                && !n.contains('\n') =>
        {
            n.to_owned()
        }
        _ => "/".into(),
    }
}

fn percent(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const STYLE: &str = "body{font-family:system-ui,sans-serif;max-width:28rem;margin:3rem auto;padding:0 1rem;\
background:#16181b;color:#dde0e3}input,button{font-size:1.1rem;padding:.6rem;width:100%;box-sizing:border-box;\
margin:.4rem 0}button{background:#dde0e3;color:#16181b;border:0}a{color:#dde0e3}.warn{color:#e0a040}";

fn sign_in_page(next: &str, said: Option<&str>, wait: u64) -> String {
    let said = said
        .map(|s| format!("<p class=warn>{}</p>", escape(s)))
        .unwrap_or_default();
    let wait = if wait > 0 {
        format!("<p class=warn>Wait {wait} s before the next try.</p>")
    } else {
        String::new()
    };
    format!(
        "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'><title>Aether box</title>\
         <style>{STYLE}</style><h1>Aether box</h1>{said}{wait}<form method=post action='{SIGN_IN}'>\
         <input type=hidden name=next value=\"{}\"><input type=password name=passcode autocomplete=current-password \
         placeholder=Passcode autofocus><button>Sign in</button></form>",
        escape(next)
    )
}

fn home_page(head: &Head, door: &Door, now: u64) -> String {
    let host = head.header("host").unwrap_or("aether-box.local");
    let host = host
        .rsplit_once(':')
        .filter(|(_, p)| p.parse::<u16>().is_ok())
        .map_or(host, |(h, _)| h);
    let (aether, mail) = door.shared.ports;
    let link = |port: u16| {
        if port == 80 {
            format!("http://{host}/")
        } else {
            format!("http://{host}:{port}/")
        }
    };
    let watch = locked(&door.shared.watch);
    let state = match watch.quiet_since() {
        Some(since) => format!(
            "<p class=warn>Paused: no phone for {} minutes, {} minutes ago. Calls are not answered and nothing \
             beacons. Opening a panel puts it back.</p>",
            QUIET_AFTER_S / 60,
            now.saturating_sub(since) / 60
        ),
        None => "<p>Answering. With no phone for 10 minutes the box stops answering calls and beaconing \
                 until one comes back.</p>"
            .into(),
    };
    format!(
        "<!doctype html><meta name=viewport content='width=device-width,initial-scale=1'><title>Aether box</title>\
         <style>{STYLE}</style><h1>Aether box</h1>{state}<p><a href=\"{}\">Aether</a></p><p><a href=\"{}\">Mail \
         (RadioPost)</a></p><form method=post action='{SIGN_OUT}'><button>Sign out</button></form>",
        escape(&link(aether)),
        escape(&link(mail))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;
    use std::sync::atomic::{AtomicU64, Ordering};

    static CLOCK: AtomicU64 = AtomicU64::new(1_000);
    fn clock() -> u64 {
        CLOCK.load(Ordering::SeqCst)
    }

    /// A stand-in panel: answers each request with its own head, and echoes a WebSocket's bytes.
    fn panel() -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let at = listener.local_addr().expect("addr");
        thread::spawn(move || {
            for mut s in listener.incoming().flatten() {
                thread::spawn(move || {
                    let Ok((head, rest)) = http::read_head(&mut s) else {
                        return;
                    };
                    if head.is_upgrade() {
                        let _ = s.write_all(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n");
                        let _ = s.write_all(&rest);
                        let mut buf = [0u8; 256];
                        while let Ok(n) = s.read(&mut buf) {
                            if n == 0 || s.write_all(&buf[..n]).is_err() {
                                break;
                            }
                        }
                        return;
                    }
                    let length = head.content_length().unwrap_or(0);
                    let body = http::read_body(&mut s, rest, length, 1 << 20).unwrap_or_default();
                    let text = format!(
                        "{}\nhost={}\ncookie={}\nbody={}",
                        head.target,
                        head.header("host").unwrap_or(""),
                        head.header("cookie").unwrap_or(""),
                        String::from_utf8_lossy(&body)
                    );
                    let _ = s.write_all(&answer("200 OK", &[], text.as_bytes()));
                });
            }
        });
        at
    }

    fn door(panel_kind: Panel, upstream: SocketAddr, shared: &Arc<Shared>) -> SocketAddr {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let at = listener.local_addr().expect("addr");
        let door = Arc::new(Door {
            panel: panel_kind,
            upstream: upstream.to_string(),
            shared: Arc::clone(shared),
        });
        thread::spawn(move || serve(&listener, &door));
        at
    }

    fn ask(at: SocketAddr, request: &str) -> String {
        let mut s = TcpStream::connect(at).expect("connect");
        s.write_all(request.as_bytes()).expect("write");
        let mut out = String::new();
        let _ = s.read_to_string(&mut out);
        out
    }

    fn shared() -> Arc<Shared> {
        Arc::new(Shared::with_clock(
            Passcode::new("correct horse", 1000).expect("long enough"),
            (80, 8080),
            clock,
        ))
    }

    fn sign_in(at: SocketAddr, passcode: &str) -> String {
        let body = format!(
            "passcode={}&next=%2Fapi%2Fstate",
            passcode.replace(' ', "+")
        );
        ask(
            at,
            &format!(
                "POST {SIGN_IN} HTTP/1.1\r\nHost: box\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            ),
        )
    }

    fn cookie_of(reply: &str) -> String {
        let line = reply
            .lines()
            .find(|l| l.starts_with("Set-Cookie: "))
            .expect("a cookie");
        line["Set-Cookie: ".len()..]
            .split(';')
            .next()
            .expect("value")
            .to_owned()
    }

    #[test]
    fn nothing_reaches_a_panel_without_the_passcode() {
        let shared = shared();
        let at = door(Panel::Aether, panel(), &shared);
        let page = ask(
            at,
            "GET /index.html HTTP/1.1\r\nHost: box\r\nAccept: text/html\r\n\r\n",
        );
        assert!(
            page.starts_with("HTTP/1.1 303")
                && page.contains("Location: /aether-box/sign-in?next=/index.html"),
            "{page}"
        );
        let api = ask(
            at,
            "POST /v1/connect HTTP/1.1\r\nHost: box\r\nContent-Length: 2\r\n\r\n{}",
        );
        assert!(api.starts_with("HTTP/1.1 401"), "{api}");
        let forged = ask(
            at,
            "GET /v1/status HTTP/1.1\r\nHost: box\r\nCookie: aether_box=99999999999.00\r\n\r\n",
        );
        assert!(forged.starts_with("HTTP/1.1 401"), "{forged}");
        let wrong = sign_in(at, "wrong horse");
        assert!(
            wrong.starts_with("HTTP/1.1 401") && !wrong.contains("Set-Cookie"),
            "{wrong}"
        );
    }

    #[test]
    fn the_passcode_opens_both_panels_and_the_cookie_stays_at_the_door() {
        let shared = shared();
        let aether = door(Panel::Aether, panel(), &shared);
        let mail = door(Panel::Mail, panel(), &shared);
        let reply = sign_in(aether, "correct horse");
        assert!(
            reply.starts_with("HTTP/1.1 303") && reply.contains("Location: /api/state"),
            "{reply}"
        );
        let cookie = cookie_of(&reply);
        let up = ask(
            aether,
            &format!(
                "GET /v1/status HTTP/1.1\r\nHost: box\r\nCookie: theme=dark; {cookie}\r\n\r\n"
            ),
        );
        assert!(
            up.starts_with("HTTP/1.1 200") && up.contains("/v1/status"),
            "{up}"
        );
        assert!(
            up.contains("cookie=theme=dark\n") && !up.contains("aether_box"),
            "{up}"
        );
        let listen = r#"{"adapter":"ws://127.0.0.1:8515","dial_hz":145530000}"#;
        let up = ask(
            mail,
            &format!(
                "POST /api/listen HTTP/1.1\r\nHost: box:8080\r\nCookie: {cookie}\r\nX-RadioPost: 1\r\nContent-Length: {}\r\n\r\n{listen}",
                listen.len()
            ),
        );
        assert!(
            up.contains("body=") && up.contains("145530000") && up.contains("host=127.0.0.1:"),
            "{up}"
        );
        let watch = locked(&shared.watch);
        assert_eq!(watch.idle_s(clock()), 0);
    }

    #[test]
    fn another_sites_page_cannot_act_with_the_cookie() {
        let shared = shared();
        let at = door(Panel::Aether, panel(), &shared);
        let cookie = cookie_of(&sign_in(at, "correct horse"));
        let reply = ask(
            at,
            &format!(
                "POST /v1/connect HTTP/1.1\r\nHost: box\r\nOrigin: https://evil.example\r\nCookie: {cookie}\r\nContent-Length: 2\r\n\r\n{{}}"
            ),
        );
        assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
        let reply = sign_in(at, "correct horse");
        assert!(reply.starts_with("HTTP/1.1 303"));
        assert_eq!(safe_next(Some("//evil.example/")), "/");
        assert_eq!(safe_next(Some("https://evil.example/")), "/");
        assert_eq!(safe_next(Some("/v1/status?x=1")), "/v1/status?x=1");
    }

    #[test]
    fn five_wrong_passcodes_lock_the_door() {
        let shared = shared();
        let at = door(Panel::Aether, panel(), &shared);
        for _ in 0..auth::TRIES {
            assert!(sign_in(at, "wrong horse").starts_with("HTTP/1.1 401"));
        }
        let locked_out = sign_in(at, "correct horse");
        assert!(
            locked_out.starts_with("HTTP/1.1 429") && locked_out.contains("Wait 30 s"),
            "{locked_out}"
        );
    }

    #[test]
    fn a_websocket_carries_both_ways_and_counts_as_the_phone() {
        let shared = shared();
        let at = door(Panel::Aether, panel(), &shared);
        let cookie = cookie_of(&sign_in(at, "correct horse"));
        let mut s = TcpStream::connect(at).expect("connect");
        s.write_all(format!(
            "GET /v1 HTTP/1.1\r\nHost: box\r\nOrigin: http://box\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nCookie: {cookie}\r\n\r\n"
        ).as_bytes()).expect("write");
        let mut buf = [0u8; 512];
        let n = s.read(&mut buf).expect("read");
        assert!(String::from_utf8_lossy(&buf[..n]).starts_with("HTTP/1.1 101"));
        *locked(&shared.watch) = Watch::new(0);
        s.write_all(b"ping").expect("write");
        let mut got = [0u8; 4];
        s.read_exact(&mut got).expect("echo");
        assert_eq!(&got, b"ping");
        thread::sleep(Duration::from_millis(50));
        assert_eq!(
            locked(&shared.watch).idle_s(clock()),
            0,
            "a message from the phone is the phone"
        );
    }
}
