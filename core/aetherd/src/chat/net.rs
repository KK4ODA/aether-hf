// SPDX-License-Identifier: MIT OR Apache-2.0
//! The net control table (ADR-0162): one row a station, built from what the journal already
//! holds (check-ins, statuses, tasks, acknowledgements of a bulletin, roll calls) and the
//! stations heard. The table puts nothing on the air.

use std::collections::BTreeSet;

use serde::Serialize;

use super::journal::{ALL, Dir, Journal, Message, MessageKind};

/// The latest a station was heard and at what SNR, from the stations heard list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// When, in milliseconds since 1970.
    pub last_ms: u64,
    /// The SNR of that frame, in decibels.
    pub snr_db: f64,
}

/// The net control table.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Net {
    /// The net or incident, as the operator named it.
    pub name: String,
    /// The latest bulletin this station broadcast: what the bulletin column answers.
    pub bulletin: Option<Bulletin>,
    /// The latest roll call this station made: what the roll column answers.
    pub roll: Option<RollCalled>,
    /// The rows: the net list in its order, then the other stations that reported.
    pub stations: Vec<Row>,
}

/// A bulletin: a message this station broadcast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Bulletin {
    /// Its number in [`ALL`].
    pub id: u32,
    /// When it was written.
    pub at_ms: u64,
}

/// A roll call this station made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RollCalled {
    /// Its number in [`ALL`].
    pub id: u32,
    /// When it was written.
    pub at_ms: u64,
    /// Every slot has passed.
    pub over: bool,
}

/// One station's row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// The station.
    pub callsign: String,
    /// It is on the net list.
    pub listed: bool,
    /// Its tactical call, from its greeting; empty when none came.
    pub tactical: String,
    /// When it was last heard: a frame of it, or a message from it.
    pub last_heard_ms: Option<u64>,
    /// The SNR it was last heard at, in decibels.
    pub snr_db: Option<f64>,
    /// Its latest status or check-in.
    pub status: Option<Reported>,
    /// The latest task this station assigned it, and where that task stands.
    pub task: Option<Task>,
    /// What it did with the bulletin: its acknowledgement's code (1 received, 2 understood,
    /// 3 will do, 4 unable), or none.
    pub bulletin: Option<u8>,
    /// Its answer to the roll call: `answered`, `missing` (every slot passed), `waiting`, or
    /// none when the roll call did not name it.
    pub roll: Option<&'static str>,
}

/// A status or a check-in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reported {
    /// `status` or `checkin`.
    pub kind: &'static str,
    /// A status's code (1 available … 6 closing); none for a check-in.
    pub code: Option<u8>,
    /// Its words.
    pub words: String,
    /// When it came.
    pub at_ms: u64,
}

/// A task this station assigned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Task {
    /// The task's number in the station's conversation (an outgoing message's).
    pub id: u32,
    /// What it is.
    pub words: String,
    /// Where it stands: 1 assigned, 2 accepted, 3 done, 4 cancelled, 5 unable.
    pub state: u8,
    /// When it last changed.
    pub at_ms: u64,
}

/// Whether `message` is a bulletin: words, a form or a file broadcast by this station.
fn is_bulletin(message: &Message) -> bool {
    message.dir == Dir::Out
        && matches!(
            message.kind,
            MessageKind::Text | MessageKind::Form | MessageKind::File | MessageKind::Status
        )
}

/// The table, from `journal` and the stations heard (`heard` answers for one callsign).
#[must_use]
pub fn table(journal: &Journal, heard: &dyn Fn(&str) -> Option<Heard>) -> Net {
    let incident = journal.incident();
    let all = journal.conversation(ALL);
    let all_messages: &[Message] = all.map_or(&[], |c| c.messages.as_slice());
    let bulletin = all_messages
        .iter()
        .rev()
        .find(|m| is_bulletin(m) && m.kind != MessageKind::Status)
        .map(|m| Bulletin {
            id: m.id,
            at_ms: m.at_ms,
        });
    let bulletin_counter = bulletin
        .as_ref()
        .and_then(|b| {
            all_messages
                .iter()
                .find(|m| m.dir == Dir::Out && m.id == b.id)
        })
        .map(|m| m.counter);
    let roll_message = all_messages
        .iter()
        .rev()
        .find(|m| m.dir == Dir::Out && m.kind == MessageKind::RollCall && m.roll.is_some());
    let roll = roll_message.map(|m| RollCalled {
        id: m.id,
        at_ms: m.at_ms,
        over: m.roll.as_ref().is_some_and(|r| r.over),
    });

    // the rows: the list, then every station that reported to this one
    let mut order: Vec<String> = Vec::new();
    for call in &incident.net {
        if !order.contains(call) {
            order.push(call.clone());
        }
    }
    let mut others = BTreeSet::new();
    for (call, conversation) in journal.conversations() {
        if call == ALL || order.contains(call) {
            continue;
        }
        if conversation.messages.iter().any(|m| {
            (m.dir == Dir::In
                && (matches!(
                    m.kind,
                    MessageKind::Status | MessageKind::CheckIn | MessageKind::Task
                ) || (m.kind == MessageKind::Ack && m.of_broadcast)))
                || (m.dir == Dir::Out && m.kind == MessageKind::Task)
        }) {
            others.insert(call.clone());
        }
    }
    for m in all_messages {
        if m.dir == Dir::In
            && m.kind == MessageKind::Status
            && let Some(from) = &m.from
            && !order.contains(from)
        {
            others.insert(from.clone());
        }
    }
    if let Some(roll) = roll_message.and_then(|m| m.roll.as_ref()) {
        for entry in &roll.stations {
            if entry.answered_ms.is_some() && !order.contains(&entry.callsign) {
                others.insert(entry.callsign.clone());
            }
        }
    }
    let listed = order.len();
    order.extend(others);

    let stations = order
        .iter()
        .enumerate()
        .map(|(i, call)| {
            row(
                journal,
                call,
                i < listed,
                all_messages,
                bulletin_counter,
                roll_message,
                heard(call),
            )
        })
        .collect();
    Net {
        name: incident.name.clone(),
        bulletin,
        roll,
        stations,
    }
}

/// The latest task this station gave `mine`'s station, with the state its latest change says:
/// a change by the assigner going out, or by the station it was given to coming in.
fn task_of(mine: &[Message]) -> Option<Task> {
    mine.iter()
        .rev()
        .find(|m| m.dir == Dir::Out && m.kind == MessageKind::Task && m.refers.is_none())
        .map(|assigned| {
            let mut state = assigned.code.unwrap_or(1);
            let mut at_ms = assigned.at_ms;
            for m in mine {
                let changes = m.kind == MessageKind::Task
                    && m.refers == Some(assigned.counter)
                    && ((m.dir == Dir::Out && m.assigner) || (m.dir == Dir::In && !m.assigner));
                if changes && m.at_ms >= at_ms {
                    state = m.code.unwrap_or(state);
                    at_ms = m.at_ms;
                }
            }
            Task {
                id: assigned.id,
                words: assigned.text.clone(),
                state,
                at_ms,
            }
        })
}

#[allow(clippy::too_many_arguments)]
fn row(
    journal: &Journal,
    call: &str,
    listed: bool,
    all_messages: &[Message],
    bulletin_counter: Option<u32>,
    roll_message: Option<&Message>,
    heard: Option<Heard>,
) -> Row {
    let conversation = journal.conversation(call);
    let mine: &[Message] = conversation.map_or(&[], |c| c.messages.as_slice());
    let theirs_in_all = all_messages
        .iter()
        .filter(|m| m.dir == Dir::In && m.from.as_deref() == Some(call));
    let received = mine
        .iter()
        .filter(|m| m.dir == Dir::In)
        .chain(theirs_in_all);

    let mut last_heard_ms = heard.map(|h| h.last_ms);
    let mut status: Option<Reported> = None;
    for m in received {
        last_heard_ms = Some(last_heard_ms.map_or(m.at_ms, |t| t.max(m.at_ms)));
        let reported = match m.kind {
            MessageKind::Status => Reported {
                kind: "status",
                code: m.code,
                words: m.text.clone(),
                at_ms: m.at_ms,
            },
            MessageKind::CheckIn => Reported {
                kind: "checkin",
                code: None,
                words: m.text.clone(),
                at_ms: m.at_ms,
            },
            _ => continue,
        };
        if status.as_ref().is_none_or(|s| reported.at_ms >= s.at_ms) {
            status = Some(reported);
        }
    }

    let roll_entry = roll_message.and_then(|m| m.roll.as_ref()).and_then(|r| {
        r.stations
            .iter()
            .find(|e| e.callsign == call)
            .map(|e| (r, e))
    });
    let roll = roll_entry.map(|(r, e)| {
        if e.answered_ms.is_some() {
            "answered"
        } else if r.over {
            "missing"
        } else {
            "waiting"
        }
    });
    let mut snr_db = heard.map(|h| h.snr_db);
    if let Some((_, entry)) = roll_entry
        && let (Some(at), Some(snr)) = (entry.answered_ms, entry.snr_db)
        && heard.is_none_or(|h| at > h.last_ms)
    {
        snr_db = Some(f64::from(snr));
        last_heard_ms = Some(last_heard_ms.map_or(at, |t| t.max(at)));
    }

    let task = task_of(mine);

    let bulletin = bulletin_counter.and_then(|counter| {
        mine.iter()
            .rev()
            .find(|m| {
                m.dir == Dir::In
                    && m.kind == MessageKind::Ack
                    && m.of_broadcast
                    && m.refers == Some(counter)
            })
            .and_then(|m| m.code)
    });

    Row {
        callsign: call.to_owned(),
        listed,
        tactical: conversation
            .and_then(|c| c.peer.tactical.clone())
            .unwrap_or_default(),
        last_heard_ms,
        snr_db,
        status,
        task,
        bulletin,
        roll,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::journal::{Heard as HeardMessage, Incident, Via, Written};

    fn heard_in(kind: MessageKind, counter: u32, code: Option<u8>) -> HeardMessage {
        HeardMessage {
            counter,
            precedence: 0,
            ack: false,
            via: Via::Datagram,
            kind,
            refers: None,
            code,
            form: None,
            from: None,
            roll: None,
            file: None,
            flagged: false,
        }
    }

    fn nobody(_: &str) -> Option<Heard> {
        None
    }

    #[test]
    fn the_list_comes_first_then_stations_that_reported() {
        let mut journal = Journal::in_memory(1);
        journal.set_incident(Incident {
            name: "Ice storm".into(),
            net: vec!["W4EOC".into(), "ND1J".into()],
            ..Incident::default()
        });
        journal.add_in(
            "KE4QCM",
            "Checked in",
            heard_in(MessageKind::CheckIn, 1, None),
            10,
        );
        let net = table(&journal, &nobody);
        let calls: Vec<_> = net.stations.iter().map(|r| r.callsign.as_str()).collect();
        assert_eq!(calls, ["W4EOC", "ND1J", "KE4QCM"]);
        assert!(net.stations[0].listed && !net.stations[2].listed);
        assert_eq!(
            net.stations[2].status.as_ref().map(|s| s.kind),
            Some("checkin")
        );
        assert_eq!(net.stations[2].last_heard_ms, Some(10));
        assert_eq!(net.name, "Ice storm");
    }

    #[test]
    fn the_latest_status_or_check_in_is_the_stations_status() {
        let mut journal = Journal::in_memory(1);
        journal.add_in(
            "ND1J",
            "Checked in",
            heard_in(MessageKind::CheckIn, 1, None),
            10,
        );
        journal.add_in(
            "ND1J",
            "at Shelter 3",
            heard_in(MessageKind::Status, 2, Some(3)),
            20,
        );
        let net = table(&journal, &nobody);
        let status = net.stations[0].status.clone().expect("a status");
        assert_eq!(
            (status.kind, status.code, status.at_ms),
            ("status", Some(3), 20)
        );
        journal.add_in(
            "ND1J",
            "Checked in",
            heard_in(MessageKind::CheckIn, 3, None),
            30,
        );
        let net = table(&journal, &nobody);
        assert_eq!(
            net.stations[0].status.as_ref().map(|s| s.kind),
            Some("checkin")
        );
    }

    #[test]
    fn a_task_stands_where_its_last_change_left_it() {
        let mut journal = Journal::in_memory(1);
        let task = journal.add_out_kind(
            "ND1J",
            "Relay counts to EOC",
            0,
            false,
            Written::Task {
                state: 1,
                refers: None,
                assigner: true,
            },
            10,
        );
        let mut accepted = heard_in(MessageKind::Task, 1, Some(2));
        accepted.refers = Some(task.counter);
        journal.add_in("ND1J", "on it", accepted, 20);
        let mut done = heard_in(MessageKind::Task, 2, Some(3));
        done.refers = Some(task.counter);
        journal.add_in("ND1J", "passed", done, 30);
        // the station's own task of the same number is another task
        let mut theirs = heard_in(MessageKind::Task, 3, Some(5));
        theirs.refers = Some(task.counter);
        theirs.flagged = true;
        journal.add_in("ND1J", "", theirs, 40);
        let net = table(&journal, &nobody);
        let row = net.stations[0].task.clone().expect("a task");
        assert_eq!((row.id, row.state, row.at_ms), (task.id, 3, 30));
        assert_eq!(row.words, "Relay counts to EOC");
    }

    #[test]
    fn the_bulletin_column_is_the_acknowledgement_of_the_latest_bulletin() {
        let mut journal = Journal::in_memory(1);
        journal.set_incident(Incident {
            net: vec!["ND1J".into(), "WC4Y".into()],
            ..Incident::default()
        });
        let first = journal.add_out(ALL, "Bulletin 1", 0, false, 10);
        let second = journal.add_out(ALL, "Bulletin 2", 0, false, 20);
        let mut old = heard_in(MessageKind::Ack, 1, Some(2));
        old.refers = Some(first.counter);
        old.flagged = true;
        journal.add_in("WC4Y", "", old, 30);
        let mut new = heard_in(MessageKind::Ack, 1, Some(3));
        new.refers = Some(second.counter);
        new.flagged = true;
        journal.add_in("ND1J", "", new, 40);
        // an acknowledgement of a message to the station is not of the bulletin
        let mut plain = heard_in(MessageKind::Ack, 2, Some(1));
        plain.refers = Some(second.counter);
        journal.add_in("WC4Y", "", plain, 50);
        let net = table(&journal, &nobody);
        assert_eq!(net.bulletin.as_ref().map(|b| b.id), Some(second.id));
        assert_eq!(net.stations[0].bulletin, Some(3));
        assert_eq!(net.stations[1].bulletin, None);
    }

    #[test]
    fn last_heard_is_the_later_of_a_frame_and_a_message() {
        let mut journal = Journal::in_memory(1);
        journal.set_incident(Incident {
            net: vec!["ND1J".into()],
            ..Incident::default()
        });
        let heard = |_: &str| {
            Some(Heard {
                last_ms: 50,
                snr_db: 4.5,
            })
        };
        let net = table(&journal, &heard);
        assert_eq!(net.stations[0].last_heard_ms, Some(50));
        assert_eq!(net.stations[0].snr_db, Some(4.5));
        journal.add_in(
            "ND1J",
            "Checked in",
            heard_in(MessageKind::CheckIn, 1, None),
            70,
        );
        let net = table(&journal, &heard);
        assert_eq!(net.stations[0].last_heard_ms, Some(70));
    }
}
