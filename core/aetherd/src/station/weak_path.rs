// SPDX-License-Identifier: MIT OR Apache-2.0
//! The other station hears this one too weakly for its data to cross: said once a session.
//!
//! KG9NI called KK4ODA-1 on 80 m at 05:03Z on 2026-12-11 and heard it at -16 to -21 dB, at the
//! tone floor's control threshold (-19.5 dB, its 10 % frame-error point). `RadioPost` Gateway's
//! 52-byte reply went at rung 0, the slowest there is, every 21 s; KG9NI decoded one data frame
//! in thirteen, and the reply was acknowledged 6 min 12 s after it was handed over. Nothing
//! said why. KG9NI's operator disconnected 11 s after it crossed, with nothing on either screen
//! to say that the path, not either program, was the trouble.
//!
//! So when the station's data has waited [`AFTER_S`] with nothing of it acknowledged and the
//! other station's last report says it hears this one under the floor's control threshold plus
//! [`MARGIN_DB`], the station says so once a session: a log line, and the control API's
//! `advice` event with `kind` `weak_path`, which a program can show. Nothing changes by itself:
//! the reply above did cross in the end, and ending the session would have lost it.

/// How long data must wait with nothing of it acknowledged before the path is said to be the
/// trouble, seconds: at rung 0 an exchange is about 21 s, so three of them.
pub const AFTER_S: f64 = 60.0;
/// How far over the floor's control threshold the other station must hear this one for its
/// data to be expected to cross, dB: the same margin the learned gaps use (ADR-0054 §6).
pub const MARGIN_DB: f64 = 3.0;

/// What is said: the other station's last reading of this one, the level it is under (the
/// floor's control threshold plus [`MARGIN_DB`], the level the watch judges by), and how long how
/// many bytes have waited.
#[derive(Debug, Clone, PartialEq)]
pub struct Weak {
    pub heard_db: f64,
    pub needs_db: f64,
    pub waiting_s: f64,
    pub bytes: usize,
}

/// The watch kept over a session.
#[derive(Debug, Default)]
pub struct WeakPath {
    /// Said in this session already.
    said: bool,
    /// Since when the data has waited with nothing of it acknowledged.
    waiting_since: Option<f64>,
    /// The acknowledged count when that wait began.
    acked: usize,
}

impl WeakPath {
    /// A session ended, or none is up: the next one is watched afresh.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// One look, while a session is up: `bytes` waiting for the other station's
    /// acknowledgement, `acked` the session's acknowledged count, `heard_db` the other
    /// station's last report of this one, and `floor_db` the floor's control threshold.
    /// Something to say once a session.
    pub fn look(
        &mut self,
        now: f64,
        bytes: usize,
        acked: usize,
        heard_db: Option<f64>,
        floor_db: f64,
    ) -> Option<Weak> {
        if bytes == 0 || acked != self.acked || self.waiting_since.is_none() {
            self.acked = acked;
            self.waiting_since = (bytes > 0).then_some(now);
            return None;
        }
        let since = self.waiting_since?;
        if self.said || now - since < AFTER_S {
            return None;
        }
        let heard_db = heard_db?;
        if heard_db >= floor_db + MARGIN_DB {
            return None;
        }
        self.said = true;
        Some(Weak {
            heard_db,
            needs_db: floor_db + MARGIN_DB,
            waiting_s: now - since,
            bytes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOOR: f64 = aether_link::rate::TONE_CONTROL_THRESHOLD_DB;

    #[test]
    fn data_that_waits_a_minute_on_a_path_under_the_floor_is_said_once() {
        // KG9NI, 2026-12-11 05:04Z: 52 bytes handed over at 05:04:33, KG9NI hearing KK4ODA-1
        // at -21 dB
        let mut watch = WeakPath::default();
        assert_eq!(watch.look(0.0, 52, 0, Some(-21.0), FLOOR), None);
        assert_eq!(watch.look(30.0, 52, 0, Some(-21.0), FLOOR), None);
        let weak = watch
            .look(AFTER_S, 52, 0, Some(-21.0), FLOOR)
            .expect("said");
        assert_eq!(weak.bytes, 52);
        assert!((weak.waiting_s - AFTER_S).abs() < 1e-9);
        // the level judged by, not the bare threshold (KG9NI at -18 dB on 2026-12-17 had been told
        // he was under -19.5)
        assert!((weak.needs_db - (FLOOR + MARGIN_DB)).abs() < 1e-9);
        // once a session
        assert_eq!(watch.look(200.0, 52, 0, Some(-21.0), FLOOR), None);
        // a reading over the threshold but inside the margin is said, and is under what is named
        let mut watch = WeakPath::default();
        watch.look(0.0, 52, 0, Some(FLOOR + 1.5), FLOOR);
        let weak = watch
            .look(AFTER_S, 52, 0, Some(FLOOR + 1.5), FLOOR)
            .expect("said");
        assert!(weak.heard_db < weak.needs_db);
        watch.reset();
        watch.look(300.0, 10, 0, Some(-21.0), FLOOR);
        assert!(
            watch
                .look(300.0 + AFTER_S, 10, 0, Some(-21.0), FLOOR)
                .is_some()
        );
    }

    #[test]
    fn a_path_that_carries_or_data_that_moves_says_nothing() {
        // heard well: whatever holds the data up is not the path
        let mut watch = WeakPath::default();
        watch.look(0.0, 52, 0, Some(FLOOR + MARGIN_DB), FLOOR);
        assert_eq!(
            watch.look(90.0, 52, 0, Some(FLOOR + MARGIN_DB), FLOOR),
            None
        );
        // no report yet
        let mut watch = WeakPath::default();
        watch.look(0.0, 52, 0, None, FLOOR);
        assert_eq!(watch.look(90.0, 52, 0, None, FLOOR), None);
        // something acknowledged starts the wait again, and nothing waiting is no wait
        let mut watch = WeakPath::default();
        watch.look(0.0, 52, 0, Some(-21.0), FLOOR);
        assert_eq!(watch.look(50.0, 30, 22, Some(-21.0), FLOOR), None);
        assert_eq!(watch.look(100.0, 30, 22, Some(-21.0), FLOOR), None);
        assert!(watch.look(110.0, 30, 22, Some(-21.0), FLOOR).is_some());
        let mut watch = WeakPath::default();
        watch.look(0.0, 0, 0, Some(-21.0), FLOOR);
        assert_eq!(watch.look(90.0, 0, 0, Some(-21.0), FLOOR), None);
    }
}
