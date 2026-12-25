//! Just enough HTTP/1.1 for a front door: a request's head read and rewritten for the panel
//! behind it, and a small client for the box's own requests to the panels on loopback.
//!
//! Each proxied request is one connection: the head going to the panel says `Connection:
//! close`, so the panel closes after its answer and every request comes back through the door
//! and its cookie check. A WebSocket upgrade keeps its `Connection: Upgrade` and then carries
//! both ways until either side closes.

use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::Duration;

/// The largest request head taken.
pub const MAX_HEAD: usize = 16 * 1024;

/// A request's head.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Head {
    /// `GET`, `POST`, …
    pub method: String,
    /// The path and query, as sent.
    pub target: String,
    /// `HTTP/1.1` or `HTTP/1.0`.
    pub version: String,
    /// Header names as sent, values trimmed.
    pub headers: Vec<(String, String)>,
}

impl Head {
    /// A header's value, by name in any case.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The path without its query.
    #[must_use]
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    /// A query parameter, percent-decoded.
    #[must_use]
    pub fn query(&self, name: &str) -> Option<String> {
        let query = self.target.split_once('?')?.1;
        form_value(query, name)
    }

    /// A cookie's value.
    #[must_use]
    pub fn cookie(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case("cookie"))
            .flat_map(|(_, v)| v.split(';'))
            .filter_map(|c| c.trim().split_once('='))
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v)
    }

    /// Whether this asks to become a WebSocket.
    #[must_use]
    pub fn is_upgrade(&self) -> bool {
        self.header("upgrade")
            .is_some_and(|v| v.eq_ignore_ascii_case("websocket"))
    }

    /// The body's length, when it says one.
    #[must_use]
    pub fn content_length(&self) -> Option<usize> {
        self.header("content-length").and_then(|v| v.parse().ok())
    }

    /// Whether a page of another site sent it: an `Origin` whose host is not the one asked.
    /// Browsers send `Origin` on every cross-site request that could change something.
    #[must_use]
    pub fn cross_site(&self) -> bool {
        let Some(origin) = self.header("origin") else {
            return false;
        };
        let host = self.header("host").unwrap_or("");
        let origin_host = origin.split_once("://").map_or(origin, |(_, rest)| rest);
        !origin_host.eq_ignore_ascii_case(host)
    }

    /// The head as the panel at `upstream` is to read it: its own host named (the RadioPost
    /// client's panel answers only requests that name it), the box's cookie taken out, and
    /// `Connection: close` unless it is a WebSocket upgrade.
    #[must_use]
    pub fn for_upstream(&self, upstream: &str) -> Vec<u8> {
        let mut out = format!(
            "{} {} {}\r\nHost: {upstream}\r\n",
            self.method, self.target, self.version
        );
        for (name, value) in &self.headers {
            let lower = name.to_ascii_lowercase();
            if matches!(
                lower.as_str(),
                "host" | "connection" | "keep-alive" | "proxy-connection"
            ) {
                continue;
            }
            if lower == "cookie" {
                let rest: Vec<&str> = value
                    .split(';')
                    .map(str::trim)
                    .filter(|c| !c.starts_with(&format!("{}=", crate::auth::COOKIE)))
                    .collect();
                if !rest.is_empty() && rest.iter().any(|c| !c.is_empty()) {
                    let _ = write!(out, "Cookie: {}\r\n", rest.join("; "));
                }
                continue;
            }
            let _ = write!(out, "{name}: {value}\r\n");
        }
        out.push_str(if self.is_upgrade() {
            "Connection: Upgrade\r\n"
        } else {
            "Connection: close\r\n"
        });
        out.push_str("\r\n");
        out.into_bytes()
    }
}

/// Read a request head; what came after it is returned too.
///
/// # Errors
/// The connection's own, or `InvalidData` for a head too long or not HTTP.
pub fn read_head(stream: &mut impl Read) -> io::Result<(Head, Vec<u8>)> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    let end = loop {
        if let Some(i) = find(&buf, b"\r\n\r\n") {
            if i > MAX_HEAD {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "request head too long",
                ));
            }
            break i;
        }
        if buf.len() > MAX_HEAD {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request head too long",
            ));
        }
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "closed before a request",
            ));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let text = std::str::from_utf8(&buf[..end])
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "request head not text"))?;
    let mut lines = text.split("\r\n");
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "not an HTTP request");
    let mut first = lines.next().ok_or_else(bad)?.split(' ');
    let (method, target, version) = (
        first.next().ok_or_else(bad)?.to_owned(),
        first.next().ok_or_else(bad)?.to_owned(),
        first.next().ok_or_else(bad)?.to_owned(),
    );
    if !version.starts_with("HTTP/1.") || !target.starts_with('/') {
        return Err(bad());
    }
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect();
    let rest = buf[end + 4..].to_vec();
    Ok((
        Head {
            method,
            target,
            version,
            headers,
        },
        rest,
    ))
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// A value from `a=1&b=2`, `+` and `%xx` decoded.
#[must_use]
pub fn form_value(form: &str, name: &str) -> Option<String> {
    form.split('&')
        .filter_map(|p| p.split_once('='))
        .find(|(n, _)| *n == name)
        .map(|(_, v)| {
            let bytes = v.as_bytes();
            let mut out = Vec::with_capacity(bytes.len());
            let mut i = 0;
            while i < bytes.len() {
                match bytes[i] {
                    b'+' => out.push(b' '),
                    b'%' if i + 2 < bytes.len() => {
                        match std::str::from_utf8(&bytes[i + 1..i + 3])
                            .ok()
                            .and_then(|h| u8::from_str_radix(h, 16).ok())
                        {
                            Some(b) => {
                                out.push(b);
                                i += 2;
                            }
                            None => out.push(b'%'),
                        }
                    }
                    b => out.push(b),
                }
                i += 1;
            }
            String::from_utf8_lossy(&out).into_owned()
        })
}

/// Read the rest of a body whose length the head gave, `already` holding what came with it.
///
/// # Errors
/// The connection's own, or `InvalidData` for a body over `limit`.
pub fn read_body(
    stream: &mut impl Read,
    mut already: Vec<u8>,
    length: usize,
    limit: usize,
) -> io::Result<Vec<u8>> {
    if length > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "body too large"));
    }
    while already.len() < length {
        let mut chunk = vec![0u8; length - already.len()];
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "body cut short",
            ));
        }
        already.extend_from_slice(&chunk[..n]);
    }
    already.truncate(length);
    Ok(already)
}

/// A complete answer of the box's own.
#[must_use]
pub fn answer(status: &str, headers: &[(&str, String)], body: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    out.push_str("Cache-Control: no-store\r\nX-Frame-Options: DENY\r\n");
    for (name, value) in headers {
        let _ = write!(out, "{name}: {value}\r\n");
    }
    out.push_str("\r\n");
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(body);
    bytes
}

/// A request of the box's own to a panel on loopback: `POST` with a JSON body when one is
/// given, `GET` otherwise. Returns the status and the body; `None` when the panel is not there
/// or did not answer within five seconds.
#[must_use]
pub fn call(
    address: &str,
    path: &str,
    body: Option<&serde_json::Value>,
    extra: &[(&str, &str)],
) -> Option<(u16, serde_json::Value)> {
    let mut stream = TcpStream::connect(address).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .ok()?;
    let payload = body.map(serde_json::Value::to_string);
    let mut head = format!(
        "{} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nAccept: application/json\r\n",
        if payload.is_some() { "POST" } else { "GET" }
    );
    for (name, value) in extra {
        let _ = write!(head, "{name}: {value}\r\n");
    }
    if let Some(p) = &payload {
        let _ = write!(
            head,
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            p.len()
        );
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).ok()?;
    if let Some(p) = &payload {
        stream.write_all(p.as_bytes()).ok()?;
    }
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).ok()?;
    let end = find(&raw, b"\r\n\r\n")?;
    let head = std::str::from_utf8(&raw[..end]).ok()?;
    let status = head.split(' ').nth(1)?.parse().ok()?;
    let chunked = head.lines().any(|l| {
        l.split_once(':').is_some_and(|(n, v)| {
            n.trim().eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    });
    let body = &raw[end + 4..];
    let body = if chunked {
        dechunk(body)?
    } else {
        body.to_vec()
    };
    let value = if body.is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_slice(&body).ok()?
    };
    Some((status, value))
}

fn dechunk(mut raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let line_end = find(raw, b"\r\n")?;
        let size_text = std::str::from_utf8(&raw[..line_end]).ok()?;
        let size = usize::from_str_radix(size_text.split(';').next()?.trim(), 16).ok()?;
        raw = &raw[line_end + 2..];
        if size == 0 {
            return Some(out);
        }
        out.extend_from_slice(raw.get(..size)?);
        raw = raw.get(size + 2..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(text: &str) -> Head {
        read_head(&mut text.as_bytes()).expect("a head").0
    }

    #[test]
    fn a_head_is_read_and_rewritten_for_the_panel() {
        let h = head(
            "GET /api/state?x=1 HTTP/1.1\r\nHost: aether-box.local:8080\r\nCookie: a=1; aether_box=9.ab; b=2\r\n\
             Connection: keep-alive\r\nAccept: */*\r\n\r\n",
        );
        assert_eq!(h.path(), "/api/state");
        assert_eq!(h.query("x").as_deref(), Some("1"));
        assert_eq!(h.cookie("aether_box"), Some("9.ab"));
        let up = String::from_utf8(h.for_upstream("127.0.0.1:8620")).expect("text");
        assert!(
            up.starts_with("GET /api/state?x=1 HTTP/1.1\r\nHost: 127.0.0.1:8620\r\n"),
            "{up}"
        );
        assert!(up.contains("Cookie: a=1; b=2\r\n"), "{up}");
        assert!(!up.contains("aether_box"), "{up}");
        assert!(
            up.contains("Connection: close\r\n") && !up.contains("keep-alive"),
            "{up}"
        );
        assert!(up.contains("Accept: */*\r\n") && up.ends_with("\r\n\r\n"));
    }

    #[test]
    fn a_websocket_upgrade_keeps_its_connection_header() {
        let h =
            head("GET / HTTP/1.1\r\nHost: b\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n");
        assert!(h.is_upgrade());
        let up = String::from_utf8(h.for_upstream("127.0.0.1:8515")).expect("text");
        assert!(
            up.contains("Connection: Upgrade\r\n") && up.contains("Upgrade: websocket\r\n"),
            "{up}"
        );
        assert!(!up.contains("Connection: close"));
    }

    #[test]
    fn another_sites_page_is_told_apart_by_its_origin() {
        let same = head(
            "POST /v1/connect HTTP/1.1\r\nHost: aether-box.local\r\nOrigin: http://aether-box.local\r\n\r\n",
        );
        assert!(!same.cross_site());
        let other = head(
            "POST /v1/connect HTTP/1.1\r\nHost: aether-box.local\r\nOrigin: https://evil.example\r\n\r\n",
        );
        assert!(other.cross_site());
        assert!(!head("GET / HTTP/1.1\r\nHost: x\r\n\r\n").cross_site());
    }

    #[test]
    fn what_is_not_http_is_refused() {
        assert!(read_head(&mut &b"hello\r\n\r\n"[..]).is_err());
        assert!(read_head(&mut &b"GET http://x/ HTTP/1.1\r\n\r\n"[..]).is_err());
        let long = format!("GET / HTTP/1.1\r\nX: {}\r\n\r\n", "a".repeat(MAX_HEAD + 10));
        assert!(read_head(&mut long.as_bytes()).is_err());
    }

    #[test]
    fn a_form_value_is_decoded() {
        assert_eq!(
            form_value("passcode=a+b%21&next=%2F", "passcode").as_deref(),
            Some("a b!")
        );
        assert_eq!(
            form_value("passcode=a+b%21&next=%2F", "next").as_deref(),
            Some("/")
        );
        assert_eq!(form_value("x=%zz", "x").as_deref(), Some("%zz"));
        assert_eq!(form_value("x=1", "y"), None);
    }

    #[test]
    fn a_chunked_body_is_joined() {
        assert_eq!(
            dechunk(b"3\r\nabc\r\n2\r\nde\r\n0\r\n\r\n").as_deref(),
            Some(&b"abcde"[..])
        );
    }
}
