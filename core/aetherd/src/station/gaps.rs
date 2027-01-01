//! The answer gap each station has shown it needs, learned from the air (ADR-0054).
//!
//! `[radio] answer_gap_ms` (ADR-0036) holds this station off the other's frames for a gap —
//! under protocol 8, a caller's next key and a called station's slots (ADR-0069) — for a
//! station whose radio is keyed by VOX and did not declare it as its turnaround: its interface
//! holds the transmitter on for its DLY time after the audio stops, deaf, and an answer keyed
//! into that hold is never heard. One number for every station is either too short for the one with a long hold or a
//! cost on every exchange with all the others — KE4QCM's FT-100 lost KK4ODA-1's probe answers
//! with the gap at 500 ms (2026-10-09), and the other testers need none.
//!
//! So each station's gap is learned from the one sign that this station's answer to it was
//! lost: it asks again. A caller whose call was accepted calls again — the acceptance did
//! not reach it, and each try the station answers with its acceptance again and is not heard
//! says so again — or a station whose probe was answered probes again within a minute. Each
//! raises that station's gap a step, up to a ceiling; a session that went on after the
//! acceptance with no second call lowers it a little, so a gap learned on one bad evening does
//! not cost every exchange after it. The gap used is the larger of the operator's and the
//! learned one of the station answered; the learned ones are kept in the stations-heard list,
//! so a restarted daemon still knows them.
//!
//! A gap cannot help a station whose computer falls seconds behind its audio (KE4QCM's did,
//! the same morning): its stalls come at random, and no gap lines up with them. Nor is a
//! repeated call only ever a VOX hold — the acceptance may simply have faded — but a step
//! costs a quarter second on that station's exchanges and nothing on anyone else's, and the
//! clean sessions after take it back.
//!
//! A call or probe asks again only once the answer is on the air: one that began before the
//! answer was keyed cannot have missed it. A both-ways try (ADR-0126) is accepted at its OFDM
//! part and its acceptance keys once its tone part has ended, so the tone part is decoded after
//! the acceptance was decided and before it went out; read as a second call, it raised
//! `WD5EMA`'s gap a step at each such call, 75 → 575 ms over two sessions (report 19 §7). So
//! each answer is watched from the moment it is keyed, and a call or probe counts against it
//! only when it began after that.
//!
//! Nor is a call heard again always the gap's doing when the other station hears this one
//! weakly. KG9NI heard KK4ODA-1 at -16 to -21 dB on 80 m (2026-12-10 and 12-11), at the tone
//! floor's control threshold, and every acceptance it missed there raised its gap, to the 2 s
//! ceiling: each exchange with it then waited 1.3 s longer than its declared 700 ms turnaround
//! asked. So a raise from a lost acceptance is provisional until the session that follows says
//! how the caller hears this station (the other station's report, ADR-0021): a reading under
//! the threshold of the family the acceptance went in, plus [`WEAK_MARGIN_DB`], says the path
//! lost it, and the raise is taken back. A session that ends with no report keeps the raise,
//! as before: nothing tells the two apart then.

use std::collections::HashMap;

use super::bandwidth::base_callsign;

/// How much one sign of a lost first answer raises a station's gap, seconds.
pub const STEP_S: f64 = 0.25;
/// The most a station's gap is raised to, seconds: the longest DLY a VOX interface is set to
/// in practice, and the answer gap's own ceiling is 2 s.
pub const MOST_S: f64 = 2.0;
/// How much a session that went on after its acceptance lowers the gap, seconds, once the gap
/// is within a step of the largest gap the station's answer was ever lost at: a tenth of a
/// step, so ten clean sessions undo one raise. At a third of a step the gap learned from a
/// 900 ms VOX hold fell under the hold within three sessions, and the fourth lost its message
/// (the scenario harness, `80m-vox-caller-learned-gap-500`, three seeds of four).
pub const EASE_S: f64 = 0.025;
/// How much a clean session lowers the gap while it stands more than a step above the largest
/// gap the station's answer was ever lost at, or when no loss is on record, seconds: a whole
/// step. KK4ODA-1 held 1950 ms for KG9NI from acceptances lost on a -18 dB path on 2026-12-10,
/// before a weak report took a raise back, and at [`EASE_S`] it needed 48 clean sessions to stop
/// costing 2 s an exchange (ADR-0054 §6). A gap that is a station's real need comes down fast only
/// to one step above where its answer was lost, and slowly from there.
pub const FAST_EASE_S: f64 = STEP_S;
/// How long after a probe was answered a second probe from the same station says the answer
/// was lost: a Test probes once, and an operator probing again is asking why there was none.
/// A Test started within it from this version takes the answered probe for its own and sends
/// none; one from an earlier version probes again, and is read as the answer lost (ND1J's
/// Tests of 2026-10-23 and 10-24, report 17 §7).
pub const PROBE_AGAIN_S: f64 = 60.0;
/// How long after an acceptance a second call from the same station says it was lost: a
/// caller tries again within a few of its frames, and later is a new call.
pub const CALL_AGAIN_S: f64 = 60.0;
/// How far over the control threshold of the family an acceptance went in the other
/// station must hear this one for a lost acceptance to count against the gap, dB: the
/// threshold is the family's 10 % frame-error point, and a reading under it plus this is a
/// path that loses such frames by itself.
pub const WEAK_MARGIN_DB: f64 = 3.0;

/// Which kind of answer went on the air.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// A call's acceptance.
    Call,
    /// A probe's answer.
    Probe,
}

/// What this station answered last, waiting to see whether it was heard.
#[derive(Debug, Clone, PartialEq)]
struct Answered {
    /// The other station's base callsign.
    callsign: String,
    /// When the answer was decided, in the station's seconds.
    at_s: f64,
    /// When the answer was keyed, in the station's seconds: until then nothing the other
    /// station sends can say it was missed.
    aired_s: Option<f64>,
    /// The control threshold of the family the answer went in, dB, once keyed.
    threshold_db: Option<f64>,
    /// Whether this answer's loss has been counted already: a caller that never hears the
    /// acceptance calls three or four times, and that is one lost answer, not four.
    counted: bool,
    /// Whether an answer before this one, in the same exchange, was lost: a session that came
    /// up on a second acceptance says nothing in the gap's favour.
    after_loss: bool,
}

/// A raise from a lost acceptance, waiting for the other station's report of how it hears
/// this one.
#[derive(Debug, Clone, PartialEq)]
struct Provisional {
    /// The other station's base callsign.
    callsign: String,
    /// Its gap before the raise, seconds; none when it had none.
    before_s: Option<f64>,
    /// The largest gap its answer had been lost at before the raise, seconds; none when none.
    lost_before_s: Option<f64>,
    /// The control threshold of the family the lost acceptance went in, dB: the lowest of the
    /// acceptances lost in this exchange, since one lost in a family the path carries is the
    /// gap's.
    threshold_db: f64,
}

/// The gaps learned, and what is being watched.
#[derive(Debug, Default)]
pub struct LearnedGaps {
    /// Each station's learned gap, seconds, by base callsign.
    gaps: HashMap<String, f64>,
    /// The largest gap each station's answer was lost at and not taken back, seconds, by base
    /// callsign: where the gap stops coming down fast.
    lost: HashMap<String, f64>,
    /// The last call this station accepted.
    accepted: Option<Answered>,
    /// The last probe this station answered.
    probed: Option<Answered>,
    /// The station whose call or probe to this one was heard last: whom an answer goes to
    /// when no session is up.
    last_asker: Option<String>,
    /// The raises from lost acceptances not yet judged by the other station's report.
    provisional: Option<Provisional>,
    /// The gaps that changed, for the stations-heard list to keep.
    changes: Vec<Learned>,
}

/// What a change to a station's gap was, for the log.
#[derive(Debug, Clone, PartialEq)]
pub struct Learned {
    /// The station.
    pub callsign: String,
    /// Its gap now, seconds.
    pub gap_s: f64,
    /// The largest gap its answer was lost at, seconds; none when no loss is on record.
    pub lost_s: Option<f64>,
    /// Why it changed; empty when only the loss mark moved, which the log does not say (a
    /// raise at the ceiling says nothing, §6).
    pub why: String,
}

impl LearnedGaps {
    /// The gap learned for a station, seconds; none when nothing has been learned.
    #[must_use]
    pub fn gap_s(&self, callsign: &str) -> Option<f64> {
        self.gaps
            .get(&base_callsign(callsign).to_ascii_uppercase())
            .copied()
    }

    /// The station whose call or probe was heard last.
    #[must_use]
    pub fn last_asker(&self) -> Option<&str> {
        self.last_asker.as_deref()
    }

    /// A call or probe to this station from `callsign` was heard.
    pub fn asked_by(&mut self, callsign: String) {
        self.last_asker = Some(callsign);
    }

    /// A gap changed: kept for the stations-heard list.
    pub fn changed(&mut self, learned: Learned) {
        self.changes.push(learned);
    }

    /// The gaps that changed since the last call.
    pub fn take_changes(&mut self) -> Vec<Learned> {
        std::mem::take(&mut self.changes)
    }

    /// The largest gap a station's answer was lost at, seconds; none when none is on record.
    #[cfg(test)]
    fn lost_s(&self, callsign: &str) -> Option<f64> {
        self.lost
            .get(&base_callsign(callsign).to_ascii_uppercase())
            .copied()
    }

    /// A gap the stations-heard list kept from an earlier run, and the largest gap the
    /// station's answer was lost at, when one is on record (a list written before has none).
    pub fn remember(&mut self, callsign: &str, gap_s: f64, lost_s: Option<f64>) {
        let call = base_callsign(callsign).to_ascii_uppercase();
        if gap_s > 0.0 {
            self.gaps.insert(call.clone(), gap_s.min(MOST_S));
        }
        if let Some(lost) = lost_s.filter(|lost| *lost >= 0.0) {
            self.lost.insert(call, lost.min(MOST_S));
        }
    }

    /// This station accepted a call from `callsign` at `at_s`.
    pub fn accepted(&mut self, callsign: &str, at_s: f64) {
        let callsign = base_callsign(callsign).to_ascii_uppercase();
        let after_loss = self
            .accepted
            .as_ref()
            .is_some_and(|a| a.callsign == callsign && (a.counted || a.after_loss));
        self.accepted = Some(Answered {
            callsign,
            at_s,
            aired_s: None,
            threshold_db: None,
            counted: false,
            after_loss,
        });
    }

    /// The answer of `kind` this station decided last was keyed at `at_s`, in a family whose
    /// control threshold is `threshold_db`. The first keying after the decision is the one
    /// that carries it; a later one changes nothing.
    pub fn aired(&mut self, kind: Answer, at_s: f64, threshold_db: f64) {
        let answered = match kind {
            Answer::Call => self.accepted.as_mut(),
            Answer::Probe => self.probed.as_mut(),
        };
        if let Some(answered) = answered
            && answered.aired_s.is_none()
            && at_s >= answered.at_s
        {
            answered.aired_s = Some(at_s);
            answered.threshold_db = Some(threshold_db);
        }
    }

    /// This station answered a probe from `callsign` at `at_s`.
    pub fn probe_answered(&mut self, callsign: &str, at_s: f64) {
        self.probed = Some(Answered {
            callsign: base_callsign(callsign).to_ascii_uppercase(),
            at_s,
            aired_s: None,
            threshold_db: None,
            counted: false,
            after_loss: false,
        });
    }

    /// A call to this station from `callsign` that began on the air at `began_s`: when it
    /// follows the acceptance of the same station's call on the air, the acceptance was lost.
    pub fn called(&mut self, callsign: &str, began_s: f64) -> Option<Learned> {
        let call = base_callsign(callsign).to_ascii_uppercase();
        let lost = self
            .accepted
            .as_mut()
            .filter(|a| a.callsign == call && !a.counted && asks_again(a, began_s, CALL_AGAIN_S))?;
        lost.counted = true;
        let threshold_db = lost.threshold_db.unwrap_or(f64::NEG_INFINITY);
        let before_s = self.gaps.get(&call).copied();
        let lost_before_s = self.lost.get(&call).copied();
        match &mut self.provisional {
            Some(p) if p.callsign == call => p.threshold_db = p.threshold_db.min(threshold_db),
            _ => {
                self.provisional = Some(Provisional {
                    callsign: call.clone(),
                    before_s,
                    lost_before_s,
                    threshold_db,
                });
            }
        }
        self.raise(&call, "it called again after its call was accepted")
    }

    /// The other station of the session up, `callsign`, reports hearing this one at
    /// `heard_db`: the raises its lost acceptances made are kept when the path carried them,
    /// and taken back when it did not. Once a session; nothing when there was no raise.
    pub fn heard_there(&mut self, callsign: &str, heard_db: f64) -> Option<Learned> {
        let call = base_callsign(callsign).to_ascii_uppercase();
        let raised = self.provisional.take_if(|p| p.callsign == call)?;
        if heard_db >= raised.threshold_db + WEAK_MARGIN_DB {
            return None;
        }
        match raised.before_s {
            Some(before) => self.gaps.insert(call.clone(), before),
            None => self.gaps.remove(&call),
        };
        match raised.lost_before_s {
            Some(lost) => self.lost.insert(call.clone(), lost),
            None => self.lost.remove(&call),
        };
        Some(Learned {
            lost_s: raised.lost_before_s,
            callsign: call,
            gap_s: raised.before_s.unwrap_or(0.0),
            why: format!(
                "raise taken back: it hears this station at {heard_db:.0} dB, so its acceptance was lost to the \
                 path, not to a gap"
            ),
        })
    }

    /// The session with `callsign` ended: a raise still provisional stands.
    pub fn session_ended(&mut self, callsign: &str) {
        let call = base_callsign(callsign).to_ascii_uppercase();
        self.provisional.take_if(|p| p.callsign == call);
    }

    /// A probe to this station from `callsign` that began on the air at `began_s`: when it
    /// follows the answer to the same station's probe on the air, the answer was lost.
    pub fn probed(&mut self, callsign: &str, began_s: f64) -> Option<Learned> {
        let call = base_callsign(callsign).to_ascii_uppercase();
        let lost = self.probed.as_mut().filter(|a| {
            a.callsign == call && !a.counted && asks_again(a, began_s, PROBE_AGAIN_S)
        })?;
        lost.counted = true;
        self.raise(&call, "it probed again after its probe was answered")
    }

    /// A frame of the session with `callsign` that is not a call: the session went on after
    /// the acceptance. Once a session, and only when the acceptance was heard the first time.
    pub fn session_went_on(&mut self, callsign: &str) -> Option<Learned> {
        let call = base_callsign(callsign).to_ascii_uppercase();
        let answered = self.accepted.take_if(|a| a.callsign == call)?;
        if answered.counted || answered.after_loss {
            return None;
        }
        let lost_s = self.lost.get(&call).copied();
        let gap = self.gaps.get_mut(&call)?;
        // fast down to a step above where its answer was lost, slowly below (ADR-0054 §6)
        let slow_from = lost_s.map_or(0.0, |lost| lost + STEP_S);
        let eased = if *gap > slow_from + 0.001 {
            (*gap - FAST_EASE_S).max(slow_from)
        } else {
            *gap - EASE_S
        };
        // under a millisecond is none: the eases do not sum to a raise exactly in floating point
        *gap = if eased < 0.001 { 0.0 } else { eased };
        let gap_s = *gap;
        if gap_s <= 0.0 {
            self.gaps.remove(&call);
        }
        Some(Learned {
            callsign: call,
            gap_s,
            lost_s,
            why: "its call was accepted the first time".to_owned(),
        })
    }

    #[cfg(test)]
    fn aired_s(&self, kind: Answer) -> Option<f64> {
        match kind {
            Answer::Call => self.accepted.as_ref(),
            Answer::Probe => self.probed.as_ref(),
        }
        .and_then(|a| a.aired_s)
    }

    /// Raise a station's gap a step, and note the gap its answer was lost at; nothing said
    /// when it is at the ceiling already (it was said "now 2000 ms" again at each lost
    /// acceptance) and the loss mark did not move.
    fn raise(&mut self, call: &str, why: &str) -> Option<Learned> {
        let gap = self.gaps.entry(call.to_owned()).or_insert(0.0);
        let before = *gap;
        *gap = (*gap + STEP_S).min(MOST_S);
        let gap_s = *gap;
        let lost = self.lost.entry(call.to_owned()).or_insert(before);
        let lost_moved = before > *lost;
        *lost = lost.max(before);
        let lost_s = Some(*lost);
        let rose = gap_s > before;
        (rose || lost_moved).then(|| Learned {
            callsign: call.to_owned(),
            gap_s,
            lost_s,
            why: if rose { why.to_owned() } else { String::new() },
        })
    }
}

/// Whether a call or probe that began at `began_s` asks again after `answered`: it began once
/// the answer was on the air, and within `window` of it.
fn asks_again(answered: &Answered, began_s: f64, window: f64) -> bool {
    answered
        .aired_s
        .is_some_and(|aired| began_s > aired && began_s - aired <= window)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tone floor's control threshold, dB.
    const FLOOR: f64 = aether_link::rate::TONE_CONTROL_THRESHOLD_DB;

    #[test]
    fn each_lost_acceptance_raises_that_stations_gap_once() {
        let mut gaps = LearnedGaps::default();
        gaps.accepted("KE4QCM", 10.0);
        gaps.aired(Answer::Call, 11.0, FLOOR);
        // the caller never heard it, and tries again: one lost answer, however many tries
        let learned = gaps.called("KE4QCM", 17.0).expect("a lost acceptance");
        assert!((learned.gap_s - STEP_S).abs() < 1e-9, "{}", learned.gap_s);
        assert!(gaps.called("KE4QCM", 24.0).is_none(), "one lost answer");
        // the station answers the try with its acceptance again, and that one is lost too
        gaps.accepted("KE4QCM", 24.0);
        gaps.aired(Answer::Call, 25.0, FLOOR);
        let learned = gaps
            .called("KE4QCM", 31.0)
            .expect("a second lost acceptance");
        assert!((learned.gap_s - 2.0 * STEP_S).abs() < 1e-9);
        // the third acceptance is heard and the session goes on: a session that needed three
        // does not ease the gap
        gaps.accepted("KE4QCM", 31.0);
        assert!(gaps.session_went_on("KE4QCM").is_none());
        assert!((gaps.gap_s("KE4QCM").unwrap_or(0.0) - 2.0 * STEP_S).abs() < 1e-9);
        // nobody else's
        assert_eq!(gaps.gap_s("ND1J"), None);
    }

    #[test]
    fn a_call_from_another_station_or_much_later_says_nothing() {
        let mut gaps = LearnedGaps::default();
        gaps.accepted("KE4QCM", 10.0);
        gaps.aired(Answer::Call, 10.5, FLOOR);
        assert!(gaps.called("ND1J", 15.0).is_none());
        assert!(gaps.called("KE4QCM", 10.5 + CALL_AGAIN_S + 1.0).is_none());
        // and a call before the acceptance is the one it accepted
        gaps.accepted("KE4QCM", 100.0);
        gaps.aired(Answer::Call, 100.5, FLOOR);
        assert!(gaps.called("KE4QCM", 99.0).is_none());
    }

    #[test]
    fn a_call_begun_before_the_acceptance_went_out_did_not_miss_it() {
        // 2026-11-18, session 1 at the house (report 19 §7): WD5EMA's both-ways try, its OFDM
        // part decoded and accepted at 32.8 s; its tone part, begun at 31.6 s, decoded at 38.0 s;
        // the acceptance keyed at 38.4 s, once the tone part had ended. The tone part is the
        // same try, not a second call: it had raised the gap 75 → 325 ms
        let mut gaps = LearnedGaps::default();
        gaps.accepted("WD5EMA", 32.8);
        assert!(
            gaps.called("WD5EMA", 31.6).is_none(),
            "before the acceptance was keyed"
        );
        gaps.accepted("WD5EMA", 38.0); // the station watches the try heard again
        gaps.aired(Answer::Call, 38.4, FLOOR);
        assert!(
            gaps.called("WD5EMA", 31.6).is_none(),
            "decoded after the keying, begun before it"
        );
        assert_eq!(gaps.gap_s("WD5EMA"), None);
        // a try begun after the acceptance went out says it was missed
        let learned = gaps.called("WD5EMA", 50.0).expect("a lost acceptance");
        assert!((learned.gap_s - STEP_S).abs() < 1e-9);
    }

    #[test]
    fn an_answer_never_keyed_was_never_missed() {
        // decided and dropped before it went (the rules refused it, its slot passed): the
        // caller trying again says nothing of a gap
        let mut gaps = LearnedGaps::default();
        gaps.accepted("KE4QCM", 10.0);
        assert!(gaps.called("KE4QCM", 17.0).is_none());
        gaps.probe_answered("KE4QCM", 30.0);
        assert!(gaps.probed("KE4QCM", 40.0).is_none());
        assert_eq!(gaps.gap_s("KE4QCM"), None);
        // the first keying after the decision is the answer's; one before it, or a later one,
        // is not
        gaps.accepted("KE4QCM", 100.0);
        gaps.aired(Answer::Call, 99.0, FLOOR);
        assert_eq!(gaps.aired_s(Answer::Call), None);
        gaps.aired(Answer::Call, 101.0, FLOOR);
        gaps.aired(Answer::Call, 105.0, FLOOR);
        assert_eq!(gaps.aired_s(Answer::Call), Some(101.0));
        assert!(gaps.called("KE4QCM", 103.0).is_some());
    }

    #[test]
    fn a_second_probe_after_an_answer_raises_it_too() {
        let mut gaps = LearnedGaps::default();
        gaps.probe_answered("KE4QCM", 0.0);
        gaps.aired(Answer::Probe, 0.5, FLOOR);
        let learned = gaps.probed("KE4QCM", 20.0).expect("a lost answer");
        assert!((learned.gap_s - STEP_S).abs() < 1e-9, "{}", learned.gap_s);
        assert!(gaps.probed("KE4QCM", 30.0).is_none());
        // a probe a long while later is a new question
        gaps.probe_answered("KE4QCM", 100.0);
        gaps.aired(Answer::Probe, 100.5, FLOOR);
        assert!(gaps.probed("KE4QCM", 100.5 + PROBE_AGAIN_S + 1.0).is_none());
    }

    #[test]
    fn the_gap_rises_to_its_ceiling_and_eases_back_with_clean_sessions() {
        let mut gaps = LearnedGaps::default();
        for i in 0..20 {
            let t = f64::from(i) * 100.0;
            gaps.accepted("KE4QCM", t);
            gaps.aired(Answer::Call, t + 1.0, FLOOR);
            gaps.called("KE4QCM", t + 5.0);
        }
        assert_eq!(gaps.gap_s("KE4QCM"), Some(MOST_S));
        // a session whose acceptance was lost does not ease it
        gaps.accepted("KE4QCM", 5000.0);
        gaps.aired(Answer::Call, 5001.0, FLOOR);
        gaps.called("KE4QCM", 5005.0);
        assert!(gaps.session_went_on("KE4QCM").is_none());
        // one heard the first time does, a step smaller than a raise
        gaps.accepted("KE4QCM", 6000.0);
        let eased = gaps.session_went_on("KE4QCM").expect("eased");
        assert!((eased.gap_s - (MOST_S - EASE_S)).abs() < 1e-9);
        // and only once a session
        assert!(gaps.session_went_on("KE4QCM").is_none());
    }

    #[test]
    fn an_eased_gap_is_forgotten_at_zero_and_ssids_are_one_station() {
        let mut gaps = LearnedGaps::default();
        gaps.accepted("KE4QCM-1", 0.0);
        gaps.aired(Answer::Call, 1.0, FLOOR);
        gaps.called("KE4QCM", 5.0);
        assert_eq!(gaps.gap_s("ke4qcm-7"), Some(STEP_S));
        // ten clean sessions undo one raise (the first, after the raise, eases nothing)
        for i in 0..9 {
            gaps.accepted("KE4QCM", 100.0 * f64::from(i + 1));
            gaps.session_went_on("KE4QCM");
        }
        assert!(gaps.gap_s("KE4QCM").is_some_and(|gap| gap > 0.0));
        for i in 9..11 {
            gaps.accepted("KE4QCM", 100.0 * f64::from(i + 1));
            gaps.session_went_on("KE4QCM");
        }
        assert_eq!(gaps.gap_s("KE4QCM"), None);
        assert!(gaps.gaps.is_empty());
    }

    #[test]
    fn a_remembered_gap_is_kept_under_the_ceiling() {
        let mut gaps = LearnedGaps::default();
        gaps.remember("KE4QCM", 9.0, Some(9.0));
        gaps.remember("ND1J", 0.0, None);
        assert_eq!(gaps.gap_s("KE4QCM"), Some(MOST_S));
        assert_eq!(gaps.gap_s("ND1J"), None);
        assert_eq!(gaps.lost_s("KE4QCM"), Some(MOST_S));
        assert_eq!(gaps.lost_s("ND1J"), None);
    }

    #[test]
    fn a_raise_is_taken_back_when_the_caller_hears_this_station_under_the_floor() {
        // KG9NI on 80 m, 2026-12-11 05:04Z: its gap at 1925 ms, two acceptances on the floor
        // lost, and its headers then said it heard KK4ODA-1 at -21 dB
        let mut gaps = LearnedGaps::default();
        gaps.remember("KG9NI", 1.925, None);
        gaps.accepted("KG9NI", 10.0);
        gaps.aired(Answer::Call, 10.5, FLOOR);
        let raised = gaps.called("KG9NI", 20.0).expect("raised to the ceiling");
        assert!((raised.gap_s - MOST_S).abs() < 1e-9);
        gaps.accepted("KG9NI", 20.0);
        gaps.aired(Answer::Call, 20.5, FLOOR);
        // at the ceiling already: the gap stays, and only the loss mark moves
        let again = gaps.called("KG9NI", 33.0).expect("the loss mark moved");
        assert!((again.gap_s - MOST_S).abs() < 1e-9);
        assert_eq!(again.lost_s, Some(MOST_S));
        assert!(
            again.why.is_empty(),
            "a raise at the ceiling says nothing: {again:?}"
        );
        gaps.accepted("KG9NI", 33.0);
        assert!(gaps.session_went_on("KG9NI").is_none());
        let back = gaps.heard_there("KG9NI", -21.0).expect("taken back");
        assert!((back.gap_s - 1.925).abs() < 1e-9, "{back:?}");
        assert_eq!(gaps.gap_s("KG9NI"), Some(1.925));
        assert_eq!(back.lost_s, None, "the loss mark goes back too");
        assert_eq!(gaps.lost_s("KG9NI"), None);
        // once a session
        assert!(gaps.heard_there("KG9NI", -21.0).is_none());
    }

    #[test]
    fn a_raise_stands_when_the_path_carried_the_acceptance_or_nothing_says() {
        // heard well: the acceptance was lost to the caller's hold, not to the path
        let mut gaps = LearnedGaps::default();
        gaps.accepted("KE4QCM", 10.0);
        gaps.aired(Answer::Call, 10.5, FLOOR);
        gaps.called("KE4QCM", 17.0).expect("raised");
        assert!(gaps.heard_there("KE4QCM", FLOOR + WEAK_MARGIN_DB).is_none());
        assert_eq!(gaps.gap_s("KE4QCM"), Some(STEP_S));
        // a session that ends with no report keeps it
        gaps.accepted("KE4QCM", 100.0);
        gaps.aired(Answer::Call, 100.5, FLOOR);
        gaps.called("KE4QCM", 107.0).expect("raised");
        gaps.session_ended("KE4QCM");
        assert!(gaps.heard_there("KE4QCM", -30.0).is_none());
        assert_eq!(gaps.gap_s("KE4QCM"), Some(2.0 * STEP_S));
    }

    #[test]
    fn an_ordinary_acceptance_is_judged_against_its_own_threshold() {
        // an OFDM acceptance lost while the caller hears this station at -3 dB: 2 dB over the
        // ordinary control frame's 10 % point, a path that loses it; a gap first learned is
        // forgotten again
        let ordinary = aether_link::rate::CONTROL_THRESHOLD_DB[0];
        let mut gaps = LearnedGaps::default();
        gaps.accepted("ND1J", 10.0);
        gaps.aired(Answer::Call, 10.5, ordinary);
        gaps.called("ND1J", 17.0).expect("raised");
        let back = gaps.heard_there("ND1J", -3.0).expect("taken back");
        assert!(back.gap_s.abs() < 1e-9);
        assert_eq!(gaps.gap_s("ND1J"), None);
    }

    /// One clean session: the station's call accepted and heard the first time.
    fn clean_session(gaps: &mut LearnedGaps, callsign: &str, at_s: f64) -> Option<Learned> {
        gaps.accepted(callsign, at_s);
        gaps.aired(Answer::Call, at_s + 0.5, FLOOR);
        gaps.session_went_on(callsign)
    }

    #[test]
    fn a_gap_with_no_loss_on_record_comes_down_a_step_a_clean_session() {
        // KK4ODA-1's 1950 ms for KG9NI, kept from 2026-12-10 in a list with no loss mark: five
        // clean sessions bring it to 750 ms or less, where it asks no extra wait of a station
        // that declares 700 ms (ADR-0054 §6)
        let mut gaps = LearnedGaps::default();
        gaps.remember("KG9NI", 1.95, None);
        let mut said = Vec::new();
        for i in 0..5 {
            let learned = clean_session(&mut gaps, "KG9NI", 100.0 * f64::from(i)).expect("eased");
            assert_eq!(learned.lost_s, None);
            said.push(learned.gap_s);
        }
        let expected = [1.7, 1.45, 1.2, 0.95, 0.7];
        for (got, want) in said.iter().zip(expected) {
            assert!((got - want).abs() < 1e-9, "{said:?}");
        }
        assert!(gaps.gap_s("KG9NI").is_some_and(|gap| gap <= 0.75));
        // and on to none
        for i in 5..8 {
            clean_session(&mut gaps, "KG9NI", 100.0 * f64::from(i));
        }
        assert_eq!(gaps.gap_s("KG9NI"), None);
    }

    #[test]
    fn a_gap_a_step_above_its_loss_eases_slowly() {
        // K4NWX, 2026-12-15: acceptances lost at 750 ms, heard at 1000 ms. A gap of 1000 ms is a
        // step above the loss and eases 25 ms a clean session, as before
        let mut gaps = LearnedGaps::default();
        gaps.remember("K4NWX", 1.0, Some(0.75));
        let eased = clean_session(&mut gaps, "K4NWX", 0.0).expect("eased");
        assert!((eased.gap_s - (1.0 - EASE_S)).abs() < 1e-9, "{eased:?}");
        assert_eq!(eased.lost_s, Some(0.75));
        // a gap higher than that comes down fast, and stops a step above the loss
        let mut gaps = LearnedGaps::default();
        gaps.remember("K4NWX", 1.9, Some(0.75));
        let said: Vec<f64> = (0..4)
            .filter_map(|i| clean_session(&mut gaps, "K4NWX", 100.0 * f64::from(i)))
            .map(|learned| learned.gap_s)
            .collect();
        let expected = [1.65, 1.4, 1.15, 1.0];
        for (got, want) in said.iter().zip(expected) {
            assert!((got - want).abs() < 1e-9, "{said:?}");
        }
    }

    #[test]
    fn a_lost_answer_marks_the_gap_it_was_lost_at() {
        // a radio with an unrecorded 1000 ms need, its gap learned before the mark was kept:
        // it eases fast, loses one acceptance at 750 ms, and from then eases slowly from 1000
        let mut gaps = LearnedGaps::default();
        gaps.remember("W4VOX", 1.0, None);
        clean_session(&mut gaps, "W4VOX", 0.0);
        assert!(
            gaps.gap_s("W4VOX")
                .is_some_and(|gap| (gap - 0.75).abs() < 1e-9)
        );
        gaps.accepted("W4VOX", 100.0);
        gaps.aired(Answer::Call, 100.5, FLOOR);
        let raised = gaps.called("W4VOX", 107.0).expect("raised");
        assert!((raised.gap_s - 1.0).abs() < 1e-9);
        assert_eq!(raised.lost_s, Some(0.75));
        gaps.accepted("W4VOX", 107.0);
        assert!(
            gaps.session_went_on("W4VOX").is_none(),
            "came up after a loss"
        );
        gaps.heard_there("W4VOX", FLOOR + WEAK_MARGIN_DB + 5.0);
        gaps.session_ended("W4VOX");
        let eased = clean_session(&mut gaps, "W4VOX", 200.0).expect("eased");
        assert!((eased.gap_s - (1.0 - EASE_S)).abs() < 1e-9, "{eased:?}");
        // a loss at a lower gap does not lower the mark
        gaps.remember("W4VOX", 0.25, None);
        gaps.accepted("W4VOX", 300.0);
        gaps.aired(Answer::Call, 300.5, FLOOR);
        gaps.called("W4VOX", 307.0);
        assert_eq!(gaps.lost_s("W4VOX"), Some(0.75));
    }
}
