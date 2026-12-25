//! The phone watch: when no signed-in phone has been heard from for ten minutes, the box stops
//! answering calls and beaconing, and puts both back when a phone comes back.
//!
//! A session under way is left to finish (Facundo's choice, 2026-12-25): RadioPost stops
//! listening once its session ends, and Aether's key watchdog bounds every transmission. What
//! counts as a phone is a signed-in request, or bytes from a signed-in WebSocket: an open panel
//! keeps it alive.
//!
//! The rule is [`Watch`], with no I/O, so its tests need no panels; [`Station`] does the work,
//! and [`Panels`] is the station on the box: Aether's control API and the RadioPost client's
//! panel, both on loopback.

use std::net::TcpStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};

use crate::http::call;

/// How long without a phone before the box goes quiet.
pub const QUIET_AFTER_S: u64 = 600;

/// What was running when the box went quiet, to be put back.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paused {
    /// The body of the RadioPost panel's last `/api/listen` (its adapter and dial), when it was
    /// listening.
    pub listening: Option<Value>,
    /// The RadioPost client was repeating beacons.
    pub repeating: bool,
    /// Aether's repeating beacon, in minutes.
    pub aether_beacon_min: Option<u64>,
}

/// The work of going quiet and coming back.
pub trait Station {
    /// Stop answering and beaconing; say what was running.
    fn pause(&mut self) -> Paused;
    /// Put back what [`Station::pause`] stopped.
    fn restore(&mut self, paused: &Paused);
}

/// The watch's state.
#[derive(Debug, Default)]
pub struct Watch {
    seen: u64,
    paused: Option<Paused>,
    paused_at: Option<u64>,
    listen_body: Option<Value>,
}

/// What the box's status page and log say of the watch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// Nothing changed.
    Nothing,
    /// The box went quiet.
    WentQuiet,
    /// A phone came back and what was running is back.
    CameBack,
}

impl Watch {
    /// A watch that counts from `now`.
    #[must_use]
    pub fn new(now: u64) -> Self {
        Self {
            seen: now,
            ..Self::default()
        }
    }

    /// A signed-in phone was heard from.
    pub fn seen(&mut self, now: u64) {
        self.seen = self.seen.max(now);
    }

    /// The RadioPost panel was asked to listen with this body (seen through the door).
    pub fn listen_asked(&mut self, body: Value) {
        self.listen_body = Some(body);
    }

    /// When the box went quiet, while it is.
    #[must_use]
    pub fn quiet_since(&self) -> Option<u64> {
        self.paused_at
    }

    /// Seconds since a phone was last heard from.
    #[must_use]
    pub fn idle_s(&self, now: u64) -> u64 {
        now.saturating_sub(self.seen)
    }

    /// Run the rule at `now`.
    pub fn tick(&mut self, now: u64, station: &mut dyn Station) -> Said {
        let away = self.idle_s(now) >= QUIET_AFTER_S;
        match (&self.paused, away) {
            (None, true) => {
                let mut paused = station.pause();
                if paused.listening.is_some() {
                    // the body the phone sent is the one to send back; the station's own
                    // reading only says that it listened
                    if let Some(body) = &self.listen_body {
                        paused.listening = Some(body.clone());
                    }
                }
                self.paused = Some(paused);
                self.paused_at = Some(now);
                Said::WentQuiet
            }
            (Some(paused), false) => {
                station.restore(paused);
                self.paused = None;
                self.paused_at = None;
                Said::CameBack
            }
            _ => Said::Nothing,
        }
    }
}

/// The station on the box: Aether's control API and the RadioPost client's panel.
pub struct Panels {
    /// Aether's control address, `127.0.0.1:8515`.
    pub aether: String,
    /// The RadioPost client's panel, `127.0.0.1:8620`.
    pub radiopost: String,
    /// The claim that keeps Aether from answering its own callsigns while the box is quiet.
    hold: Arc<Mutex<Option<tungstenite::WebSocket<TcpStream>>>>,
}

impl Panels {
    /// The panels at these addresses.
    #[must_use]
    pub fn new(aether: &str, radiopost: &str) -> Self {
        Self {
            aether: aether.to_owned(),
            radiopost: radiopost.to_owned(),
            hold: Arc::default(),
        }
    }

    fn aether(&self, method: &str, params: &Value) -> Option<Value> {
        let (status, body) = call(&self.aether, &format!("/v1/{method}"), Some(params), &[])?;
        (status < 300).then_some(body)
    }

    fn radiopost(&self, path: &str, body: Option<&Value>) -> Option<Value> {
        let (status, value) = call(&self.radiopost, path, body, &[("X-RadioPost", "1")])?;
        (status < 300).then_some(value)
    }

    /// Claim the station's own callsigns with answering off: while any program holds a claim it
    /// speaks for the station (Aether's ADR-0108), so with RadioPost gone Aether would otherwise
    /// answer calls to its own callsign itself. The claim ends with the connection.
    fn hold_own_callsigns(&self, own: &[Value]) {
        if own.is_empty() {
            return;
        }
        let Ok(stream) = TcpStream::connect(&self.aether) else {
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let url = format!("ws://{}/v1", self.aether);
        let Ok((mut ws, _)) = tungstenite::client(url.as_str(), stream) else {
            return;
        };
        let claim = json!({"id": "1", "method": "claim", "params": {"callsigns": own, "app": "Aether box (no phone)"}});
        if ws
            .send(tungstenite::Message::text(claim.to_string()))
            .is_ok()
        {
            // the claim is taken in order; its answer is not needed
            let _ = ws.flush();
            *self.hold.lock().unwrap_or_else(PoisonError::into_inner) = Some(ws);
        }
    }
}

impl Station for Panels {
    fn pause(&mut self) -> Paused {
        let mut paused = Paused::default();
        if let Some(state) = self.radiopost("/api/state", None) {
            if state["activity"]["listen"].as_bool() == Some(true) {
                paused.listening = Some(Value::Null);
                let _ = self.radiopost("/api/stop", Some(&json!({})));
            }
            if !state["beacon"]["repeating"].is_null() {
                paused.repeating = true;
                let _ = self.radiopost("/api/beacon", Some(&json!({"repeat": false})));
            }
        }
        if let Some(status) = self.aether("status", &json!({})) {
            if let Some(every_s) = status["beacon"]["every_s"].as_u64() {
                paused.aether_beacon_min = Some((every_s / 60).max(10));
                let _ = self.aether("beacon.every", &json!({"minutes": 0}));
            }
            let own = status["own_callsigns"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            self.hold_own_callsigns(&own);
        }
        paused
    }

    fn restore(&mut self, paused: &Paused) {
        if let Some(mut ws) = self
            .hold
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = ws.close(None);
            let _ = ws.flush();
        }
        if let Some(minutes) = paused.aether_beacon_min {
            let _ = self.aether("beacon.every", &json!({"minutes": minutes}));
        }
        if let Some(body) = paused.listening.as_ref().filter(|b| !b.is_null()) {
            let _ = self.radiopost("/api/listen", Some(body));
        }
        if paused.repeating {
            let _ = self.radiopost("/api/beacon", Some(&json!({"repeat": true})));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        running: Paused,
        log: Vec<String>,
    }

    impl Station for Fake {
        fn pause(&mut self) -> Paused {
            self.log.push("pause".into());
            std::mem::take(&mut self.running)
        }
        fn restore(&mut self, paused: &Paused) {
            self.log.push("restore".into());
            self.running = paused.clone();
        }
    }

    #[test]
    fn ten_minutes_without_a_phone_go_quiet_and_a_phone_brings_it_back() {
        let mut fake = Fake {
            running: Paused {
                listening: Some(Value::Null),
                repeating: true,
                aether_beacon_min: Some(30),
            },
            ..Fake::default()
        };
        let mut watch = Watch::new(0);
        watch.listen_asked(json!({"adapter": "ws://127.0.0.1:8515", "dial_hz": 145_530_000}));
        assert_eq!(watch.tick(QUIET_AFTER_S - 1, &mut fake), Said::Nothing);
        assert_eq!(watch.tick(QUIET_AFTER_S, &mut fake), Said::WentQuiet);
        assert_eq!(watch.quiet_since(), Some(QUIET_AFTER_S));
        assert_eq!(fake.running, Paused::default(), "nothing runs while quiet");
        assert_eq!(
            watch.tick(QUIET_AFTER_S + 300, &mut fake),
            Said::Nothing,
            "paused once"
        );
        watch.seen(QUIET_AFTER_S + 400);
        assert_eq!(watch.tick(QUIET_AFTER_S + 401, &mut fake), Said::CameBack);
        assert_eq!(
            fake.running.listening,
            Some(json!({"adapter": "ws://127.0.0.1:8515", "dial_hz": 145_530_000}))
        );
        assert!(fake.running.repeating);
        assert_eq!(fake.running.aether_beacon_min, Some(30));
        assert_eq!(fake.log, ["pause", "restore"]);
    }

    #[test]
    fn a_phone_that_keeps_coming_keeps_the_box_answering() {
        let mut fake = Fake::default();
        let mut watch = Watch::new(0);
        for t in (0..3 * QUIET_AFTER_S).step_by(300) {
            watch.seen(t);
            assert_eq!(watch.tick(t + 10, &mut fake), Said::Nothing);
        }
        assert_eq!(fake.log, Vec::<String>::new(), "nothing paused");
    }
}
