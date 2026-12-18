// SPDX-License-Identifier: MIT OR Apache-2.0
//! The control API's `chat.*` methods (ADR-0157 §2.6): the conversations Aether Chat keeps,
//! a message written, taken back or marked read, and the suspend switch.

use serde_json::{Value, json};

use crate::{
    chat::{Dir, FileAct, Message, datagram, forms, journal, transfer},
    control::{
        methods::DaemonState,
        protocol::{ApiError, Request, Response},
    },
    ptt::Ptt,
    station::Station,
};

/// The most messages `chat.history` gives at once.
pub const HISTORY_MAX: usize = 500;

/// The longest message chat takes: a record's length is at most 16 383 bytes.
pub const TEXT_MAX: usize = 4000;

/// The longest form, as text: a form's record grows with its values, and a long one would hold
/// a slow link for minutes.
pub const FORM_MAX: usize = 8000;

/// The most text a datagram carries (ADR-0158): a datagram goes in one keying or a few, and
/// longer words belong in a session.
pub const DATAGRAM_TEXT_MAX: usize = 200;

/// The methods this module answers.
#[must_use]
pub fn handles(method: &str) -> bool {
    method.starts_with("chat.")
}

/// The methods that change something: what a read-only client is refused.
#[must_use]
pub fn is_mutating(method: &str) -> bool {
    matches!(
        method,
        "chat.send"
            | "chat.ack"
            | "chat.cancel"
            | "chat.suspend"
            | "chat.read"
            | "chat.incident"
            | "chat.export"
            | "chat.rollcall"
            | "chat.file.send"
            | "chat.file.accept"
            | "chat.file.refuse"
            | "chat.file.cancel"
            | "chat.files"
            | "chat.task"
    )
}

/// The answer to `request` when chat has one: a `chat.*` method, or a raw `send` refused
/// because chat's records carry the station's session.
pub fn route<P: Ptt>(
    station: &mut Station<P>,
    daemon: Option<&mut DaemonState>,
    request: &Request,
) -> Option<Response> {
    if handles(&request.method) {
        return Some(dispatch(
            station,
            daemon,
            &request.method,
            &request.params,
            request.id.clone(),
        ));
    }
    if request.method == "send"
        && let Some(daemon) = daemon
        && let Err(error) = raw_send(station, daemon)
    {
        return Some(Response::failed(request.id.clone(), error));
    }
    None
}

/// Answer one of this module's methods.
pub fn dispatch<P: Ptt>(
    station: &mut Station<P>,
    daemon: Option<&mut DaemonState>,
    method: &str,
    params: &Value,
    id: Option<String>,
) -> Response {
    let Some(daemon) = daemon else {
        return Response::failed(
            id,
            ApiError::new("unsupported", "This modem keeps no chat journal.", false),
        );
    };
    let now = now_ms();
    let result = match method {
        "chat.status" => Ok(status(station, daemon)),
        "chat.conversations" => Ok(conversations(daemon)),
        "chat.history" => history(daemon, params),
        "chat.send" => send(station, daemon, params, now),
        "chat.forms" => Ok(form_list()),
        "chat.form" => form(daemon, params),
        "chat.ack" => ack(station, daemon, params, now),
        "chat.cancel" => cancel(daemon, params, now),
        "chat.read" => read(daemon, params, now),
        "chat.suspend" => suspend(station, daemon, params, now),
        "chat.incident" => incident(daemon, params),
        "chat.export" => export(station, daemon, params, now),
        "chat.rollcall" => rollcall(station, daemon, params, now),
        "chat.file.send" => file_send(station, daemon, params, now),
        "chat.file.accept" => file_act(station, daemon, params, FileAct::Accept, now),
        "chat.file.refuse" => file_act(station, daemon, params, FileAct::Refuse, now),
        "chat.file.cancel" => file_act(station, daemon, params, FileAct::Cancel, now),
        "chat.file.get" => file_get(daemon, params),
        "chat.files" => files(daemon, params),
        "chat.net" => Ok(net(daemon)),
        "chat.task" => task(station, daemon, params, now),
        other => Err(ApiError::new(
            "unknown_method",
            format!("This version does not have a method called {other:?}."),
            false,
        )),
    };
    match result {
        Ok(value) => Response::ok(id, value),
        Err(error) => Response::failed(id, error),
    }
}

/// Whether a raw `send` may go on the station's own session: refused once chat's records
/// carry it (ADR-0157 §2.5).
///
/// # Errors
/// `chat_session` once records have gone.
pub fn raw_send<P: Ptt>(station: &Station<P>, daemon: &mut DaemonState) -> Result<(), ApiError> {
    if station.owner().is_some() {
        return Ok(());
    }
    daemon
        .chat
        .note_raw_send()
        .map_err(|why| ApiError::new("chat_session", why, false))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn bad(message: impl Into<String>) -> ApiError {
    ApiError::new("bad_params", message, false)
}

fn callsign_of(params: &Value, key: &str) -> Result<String, ApiError> {
    let call = params
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(format!("{key} is the other station's callsign")))?;
    journal::normalise(call).map_err(bad)
}

fn status<P: Ptt>(station: &Station<P>, daemon: &DaemonState) -> Value {
    let journal = daemon.chat.journal();
    json!({
        "offered": station.offers_chat(),
        "suspended": journal.suspended(),
        "store": journal.store(),
        "session": daemon.chat.session_remote(),
        "records": daemon.chat.session_records(),
        "path": journal.dir().map(|p| p.display().to_string()),
        "incident": journal.incident(),
        "fault": journal.fault(),
        "accept_files_from": journal.accept_files_from(),
        "file_max": transfer::FILE_MAX,
        "cast_piece": crate::chat::broadcast_piece(station),
        "cast_max": crate::chat::broadcast_piece(station).map(crate::chat::broadcast::file_most),
        "cast_piece_air_s": crate::chat::broadcast_piece(station)
            .and_then(|p| station.datagram_air_s(crate::chat::broadcast::piece_frame_len(p), None)),
        "casting": daemon.chat.casts_status(),
        "catching": daemon.chat.catches_status(),
    })
}

fn conversations(daemon: &DaemonState) -> Value {
    let mut list: Vec<Value> = daemon
        .chat
        .journal()
        .conversations()
        .iter()
        .map(|(callsign, conversation)| {
            let last = conversation.messages.last();
            json!({
                "callsign": callsign,
                "last_ms": last.map(|m| m.at_ms),
                "last_text": last.map(|m| m.text.clone()),
                "last_dir": last.map(|m| m.dir),
                "unread": conversation.unread(),
                "tactical": conversation.peer.tactical,
                "incident": conversation.peer.incident,
                "exercise": conversation.peer.exercise,
                "queued": conversation
                    .messages
                    .iter()
                    .filter(|m| m.dir == Dir::Out
                        && m.state == crate::chat::MessageState::Queued)
                    .count(),
            })
        })
        .collect();
    list.sort_by_key(|c| std::cmp::Reverse(c["last_ms"].as_u64().unwrap_or(0)));
    json!({ "conversations": list })
}

fn history(daemon: &DaemonState, params: &Value) -> Result<Value, ApiError> {
    let callsign = callsign_of(params, "callsign")?;
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(HISTORY_MAX, |n| usize::try_from(n).unwrap_or(HISTORY_MAX))
        .clamp(1, HISTORY_MAX);
    let messages: Vec<&Message> = daemon
        .chat
        .journal()
        .conversation(&callsign)
        .map(|c| c.messages.iter().collect())
        .unwrap_or_default();
    let start = messages.len().saturating_sub(limit);
    Ok(json!({
        "callsign": callsign,
        "messages": messages[start..],
        "more": start > 0,
    }))
}

fn send<P: Ptt>(
    station: &mut Station<P>,
    daemon: &mut DaemonState,
    params: &Value,
    now: u64,
) -> Result<Value, ApiError> {
    let to = callsign_of(params, "to")?;
    let precedence = precedence_of(params)?;
    // a person's acknowledgement is asked by default for priority and emergency (D5)
    let ack = params
        .get("ack")
        .and_then(Value::as_bool)
        .unwrap_or(precedence >= 2);
    if let Some(code) = params.get("status") {
        let code = code_named(&STATUS_NAMES, Some(code), "status")?;
        let words = coded_words(params, "text")?;
        let message = daemon
            .chat
            .write_kind(
                station,
                &to,
                &words,
                precedence,
                journal::Written::Status { code },
                by_datagram(params)?,
                now,
            )
            .map_err(bad)?;
        return Ok(json!({ "message": message }));
    }
    if let Some(form) = params.get("form") {
        let template = form
            .get("template")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("form.template is the template's fingerprint"))?;
        let values = form.get("values").unwrap_or(&Value::Null);
        let subject = form
            .get("subject")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let filled = forms::fill(template, values, subject, now / 1000)
            .map_err(|why| ApiError::new("bad_form", why, false))?;
        if filled.text.len() > FORM_MAX || filled.body.len() + 8 > TEXT_MAX * 4 {
            return Err(bad(format!(
                "a form is at most {FORM_MAX} bytes as text; this one is {}",
                filled.text.len()
            )));
        }
        let message = daemon
            .chat
            .write_form(station, &to, &filled, precedence, ack, now);
        return Ok(json!({ "message": message }));
    }
    let text = params
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("text is the message's words, or form a form"))?;
    let text = text.trim_end_matches(['\r', '\n']);
    if text.trim().is_empty() {
        return Err(bad("a message has words"));
    }
    if text.len() > TEXT_MAX {
        return Err(bad(format!(
            "a message is at most {TEXT_MAX} bytes; this one is {}",
            text.len()
        )));
    }
    match params.get("via").and_then(Value::as_str) {
        None | Some("session") => {}
        Some("datagram") => {
            if text.len() > DATAGRAM_TEXT_MAX {
                return Err(bad(format!(
                    "a datagram carries at most {DATAGRAM_TEXT_MAX} bytes of text; this one is {}",
                    text.len()
                )));
            }
            let answer_s = params
                .get("answer_s")
                .and_then(Value::as_u64)
                .map_or(datagram::ANSWER_S, |s| {
                    u32::try_from(s).unwrap_or(datagram::ANSWER_S_MAX)
                });
            let message = daemon
                .chat
                .write_datagram(station, &to, text, precedence, ack, answer_s, now)
                .map_err(bad)?;
            return Ok(json!({ "message": message }));
        }
        Some(other) => {
            return Err(bad(format!("via is session or datagram, not {other:?}")));
        }
    }
    if to == journal::ALL {
        return Err(bad("a message to ALL goes as a datagram (via datagram)"));
    }
    let message = daemon.chat.write(station, &to, text, precedence, ack, now);
    Ok(json!({ "message": message }))
}

/// Net control calls the roll (ADR-0158): one broadcast naming the stations, each answering
/// with a check-in in its own slot.
fn rollcall<P: Ptt>(
    station: &mut Station<P>,
    daemon: &mut DaemonState,
    params: &Value,
    now: u64,
) -> Result<Value, ApiError> {
    let stations: Vec<String> = params
        .get("stations")
        .and_then(Value::as_array)
        .ok_or_else(|| bad("stations is the list of callsigns to answer"))?
        .iter()
        .map(|v| {
            v.as_str()
                .ok_or_else(|| bad("each station is a callsign"))
                .and_then(|c| journal::normalise(c).map_err(bad))
        })
        .collect::<Result<_, _>>()?;
    let precedence = match params.get("precedence").and_then(Value::as_str) {
        None | Some("routine" | "R") => 0,
        Some("welfare" | "W") => 1,
        Some("priority" | "P") => 2,
        Some("emergency" | "E") => 3,
        Some(other) => {
            return Err(bad(format!(
                "precedence is routine, welfare, priority or emergency, not {other:?}"
            )));
        }
    };
    let message = daemon
        .chat
        .call_roll(station, &stations, precedence, now)
        .map_err(bad)?;
    Ok(json!({ "message": message }))
}

/// The published forms (`RadioPost`'s templates).
fn form_list() -> Value {
    json!({ "forms": forms::templates() })
}

/// One form message as it shows: its rows, the values a print layout places, and the layout.
fn form(daemon: &DaemonState, params: &Value) -> Result<Value, ApiError> {
    let callsign = callsign_of(params, "callsign")?;
    let dir = match params.get("dir").and_then(Value::as_str) {
        Some("out") => Dir::Out,
        None | Some("in") => Dir::In,
        Some(other) => return Err(bad(format!("dir is in or out, not {other:?}"))),
    };
    let id = params
        .get("id")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| bad("id is the message's number"))?;
    let message = daemon
        .chat
        .journal()
        .conversation(&callsign)
        .and_then(|c| c.message(dir, id))
        .ok_or_else(|| ApiError::new("no_message", "there is no such message", false))?;
    let payload = message
        .form
        .as_deref()
        .and_then(forms::unhex)
        .filter(|p| p.len() >= 8)
        .ok_or_else(|| ApiError::new("not_a_form", "that message is not a form", false))?;
    let mut fingerprint = [0u8; 8];
    fingerprint.copy_from_slice(&payload[..8]);
    let shown = forms::text(&fingerprint, &payload[8..]);
    Ok(json!({
        "fingerprint": forms::hex(&fingerprint),
        "title": shown.as_ref().map_or_else(|| format!("Form {}", forms::hex(&fingerprint)), |s| s.title.clone()),
        "rows": shown.as_ref().map_or(Value::Array(Vec::new()), |s| s.rows.clone()),
        "fields": shown.as_ref().map_or(Value::Null, |s| s.fields.clone()),
        "layout": forms::layout(&fingerprint),
    }))
}

fn ack<P: Ptt>(
    station: &mut Station<P>,
    daemon: &mut DaemonState,
    params: &Value,
    now: u64,
) -> Result<Value, ApiError> {
    let callsign = callsign_of(params, "callsign")?;
    let id = params
        .get("id")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| bad("id is the number of the message received"))?;
    let code = match params.get("code").and_then(Value::as_str) {
        None | Some("received") => 1,
        Some("understood") => 2,
        Some("will_do") => 3,
        Some("unable") => 4,
        Some(other) => {
            return Err(bad(format!(
                "code is received, understood, will_do or unable, not {other:?}"
            )));
        }
    };
    let comment = params.get("comment").and_then(Value::as_str).unwrap_or("");
    let comment = comment.trim();
    if comment.len() > TEXT_MAX {
        return Err(bad(format!("a comment is at most {TEXT_MAX} bytes")));
    }
    let message = daemon
        .chat
        .answer(station, &callsign, id, code, comment, now)
        .map_err(|why| ApiError::new("not_acknowledgeable", why, false))?;
    Ok(json!({ "message": message }))
}

fn cancel(daemon: &mut DaemonState, params: &Value, now: u64) -> Result<Value, ApiError> {
    let callsign = callsign_of(params, "callsign")?;
    let id = params
        .get("id")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| bad("id is the message's number"))?;
    let message = daemon
        .chat
        .cancel(&callsign, id, now)
        .map_err(|why| ApiError::new("not_cancellable", why, false))?;
    Ok(json!({ "message": message }))
}

fn read(daemon: &mut DaemonState, params: &Value, now: u64) -> Result<Value, ApiError> {
    let callsign = callsign_of(params, "callsign")?;
    daemon.chat.journal_mut().mark_read(&callsign, now);
    Ok(json!({ "callsign": callsign, "read_ms": now }))
}

fn suspend<P: Ptt>(
    station: &mut Station<P>,
    daemon: &mut DaemonState,
    params: &Value,
    now: u64,
) -> Result<Value, ApiError> {
    let on = params
        .get("on")
        .and_then(Value::as_bool)
        .ok_or_else(|| bad("on is true to suspend, false to let chat transmit again"))?;
    daemon.chat.suspend_now(station, on, now);
    Ok(json!({ "suspended": on }))
}

/// The longest incident name or tactical call: a greeting item is at most 255 bytes, and a
/// person reads these at a glance.
const INCIDENT_MAX: usize = 60;

fn incident(daemon: &mut DaemonState, params: &Value) -> Result<Value, ApiError> {
    let mut incident = daemon.chat.journal().incident().clone();
    for (key, place) in [
        ("name", &mut incident.name),
        ("tactical", &mut incident.tactical),
    ] {
        match params.get(key) {
            None => {}
            Some(Value::Null) => place.clear(),
            Some(Value::String(text)) => {
                let text = text.trim();
                if text.len() > INCIDENT_MAX || text.chars().any(char::is_control) {
                    return Err(bad(format!(
                        "{key} is one line of at most {INCIDENT_MAX} bytes"
                    )));
                }
                *place = if key == "tactical" {
                    text.to_uppercase()
                } else {
                    text.to_owned()
                };
            }
            Some(_) => return Err(bad(format!("{key} is text, or null to clear it"))),
        }
    }
    if let Some(on) = params.get("exercise") {
        incident.exercise = on
            .as_bool()
            .ok_or_else(|| bad("exercise is true or false"))?;
    }
    if let Some(list) = params.get("net") {
        let list = match list {
            Value::Null => Vec::new(),
            Value::Array(items) => items
                .iter()
                .map(|v| {
                    v.as_str()
                        .ok_or_else(|| bad("net is a list of callsigns"))
                        .and_then(|c| journal::normalise(c).map_err(bad))
                })
                .collect::<Result<Vec<_>, _>>()?,
            _ => return Err(bad("net is a list of callsigns, or null to clear it")),
        };
        if list.len() > NET_MAX {
            return Err(bad(format!("a net list names at most {NET_MAX} stations")));
        }
        if list.iter().any(|c| c == journal::ALL) {
            return Err(bad("a net list names stations, not ALL"));
        }
        let mut seen = Vec::new();
        for call in list {
            if !seen.contains(&call) {
                seen.push(call);
            }
        }
        incident.net = seen;
    }
    daemon.chat.journal_mut().set_incident(incident.clone());
    Ok(json!({ "incident": incident }))
}

/// The most stations a net list names: as many as one roll call can.
pub const NET_MAX: usize = aether_chat::records::MAX_ROLL;

/// The net control table (ADR-0161): built from the journal and the stations heard, with
/// nothing on the air.
fn net(daemon: &DaemonState) -> Value {
    let heard = |call: &str| {
        daemon
            .heard
            .stations()
            .iter()
            .find(|s| s.callsign.eq_ignore_ascii_case(call))
            .map(|s| crate::chat::net::Heard {
                last_ms: s.last_heard_ms,
                snr_db: s.snr_db,
            })
    };
    let table = crate::chat::net::table(daemon.chat.journal(), &heard);
    json!({ "net": table })
}

/// The status codes by name (chat-protocol.md §4.3).
const STATUS_NAMES: [&str; 6] = [
    "available",
    "busy",
    "on_assignment",
    "away",
    "needs_assistance",
    "closing",
];

/// The task states by name (chat-protocol.md §4.3).
const TASK_NAMES: [&str; 5] = ["assigned", "accepted", "done", "cancelled", "unable"];

fn code_named(names: &[&str], value: Option<&Value>, what: &str) -> Result<u8, ApiError> {
    let name = value
        .and_then(Value::as_str)
        .ok_or_else(|| bad(format!("{what} is one of {}", names.join(", "))))?;
    names
        .iter()
        .position(|n| *n == name)
        .and_then(|i| u8::try_from(i + 1).ok())
        .ok_or_else(|| {
            bad(format!(
                "{what} is one of {}, not {name:?}",
                names.join(", ")
            ))
        })
}

/// The words of a status or a task: one line, short enough for a datagram.
fn coded_words(params: &Value, key: &str) -> Result<String, ApiError> {
    let words = params.get(key).and_then(Value::as_str).unwrap_or("").trim();
    if words.len() > DATAGRAM_TEXT_MAX || words.chars().any(char::is_control) {
        return Err(bad(format!(
            "{key} is one line of at most {DATAGRAM_TEXT_MAX} bytes"
        )));
    }
    Ok(words.to_owned())
}

/// Whether a status or task goes as a datagram: `via` says, a session by default.
fn by_datagram(params: &Value) -> Result<bool, ApiError> {
    match params.get("via").and_then(Value::as_str) {
        None | Some("session") => Ok(false),
        Some("datagram") => Ok(true),
        Some(other) => Err(bad(format!("via is session or datagram, not {other:?}"))),
    }
}

/// A task (ADR-0161): a new one assigned to a station (`words`), or a change to one named by
/// its message (`dir`, `id`) in the station's conversation.
fn task<P: Ptt>(
    station: &mut Station<P>,
    daemon: &mut DaemonState,
    params: &Value,
    now: u64,
) -> Result<Value, ApiError> {
    let to = callsign_of(params, "to")?;
    if to == journal::ALL {
        return Err(bad(
            "a task is one station's: it does not go to every station",
        ));
    }
    let state = code_named(
        &TASK_NAMES,
        params.get("state").or(Some(&json!("assigned"))),
        "state",
    )?;
    let words = coded_words(params, "words")?;
    let datagram = by_datagram(params)?;
    let precedence = precedence_of(params)?;
    let (refers, assigner) = match params.get("id").and_then(Value::as_u64) {
        None => {
            if state != 1 {
                return Err(bad("a new task is assigned; a change names the task by id"));
            }
            if words.is_empty() {
                return Err(bad("a task has words"));
            }
            (None, true)
        }
        Some(id) => {
            let id = u32::try_from(id).map_err(|_| bad("id is the task's number"))?;
            let dir = match params.get("dir").and_then(Value::as_str) {
                None | Some("in") => Dir::In,
                Some("out") => Dir::Out,
                Some(other) => return Err(bad(format!("dir is in or out, not {other:?}"))),
            };
            let of = daemon
                .chat
                .journal()
                .conversation(&to)
                .and_then(|c| c.message(dir, id))
                .filter(|m| m.kind == crate::chat::MessageKind::Task && m.refers.is_none())
                .ok_or_else(|| ApiError::new("no_message", "there is no such task", false))?;
            if state == 1 {
                return Err(bad("a task already assigned changes to another state"));
            }
            (Some(of.counter), dir == Dir::Out)
        }
    };
    let message = daemon
        .chat
        .write_kind(
            station,
            &to,
            &words,
            precedence,
            journal::Written::Task {
                state,
                refers,
                assigner,
            },
            datagram,
            now,
        )
        .map_err(bad)?;
    Ok(json!({ "message": message }))
}

fn export<P: Ptt>(
    station: &Station<P>,
    daemon: &DaemonState,
    params: &Value,
    now: u64,
) -> Result<Value, ApiError> {
    use crate::chat::export::{self, Filter};
    let format = params
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("csv");
    let filter = Filter {
        incident: match params.get("incident") {
            None | Some(Value::Null) => None,
            Some(Value::String(name)) => Some(name.clone()),
            Some(_) => return Err(bad("incident is a name, or null for every message")),
        },
        since_ms: params.get("since_ms").and_then(Value::as_u64).unwrap_or(0),
    };
    let journal = daemon.chat.journal();
    let own = station.station_callsign();
    let (body, extension) = match format {
        "csv" => (export::csv(journal, &filter, &own), "csv"),
        "text" => (export::text(journal, &filter, &own, now), "txt"),
        _ => return Err(bad("format is csv or text")),
    };
    let Some(folder) = journal.dir().and_then(std::path::Path::parent) else {
        return Err(ApiError::new(
            "no_folder",
            "This modem keeps no files, so it has nowhere to write the log.",
            false,
        ));
    };
    let folder = folder.join("exports");
    let path = folder.join(export::file_name(&filter, now, extension));
    std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::write(&path, body.as_bytes()))
        .map_err(|e| {
            ApiError::new(
                "write_failed",
                format!("The log could not be written to {}: {e}", path.display()),
                true,
            )
        })?;
    Ok(json!({
        "path": path.display().to_string(),
        "folder": folder.display().to_string(),
        "bytes": body.len(),
        "messages": export::count(daemon.chat.journal(), &filter),
    }))
}

fn precedence_of(params: &Value) -> Result<u8, ApiError> {
    match params.get("precedence").and_then(Value::as_str) {
        None | Some("routine" | "R") => Ok(0),
        Some("welfare" | "W") => Ok(1),
        Some("priority" | "P") => Ok(2),
        Some("emergency" | "E") => Ok(3),
        Some(other) => Err(bad(format!(
            "precedence is routine, welfare, priority or emergency, not {other:?}"
        ))),
    }
}

fn id_of(params: &Value) -> Result<u32, ApiError> {
    params
        .get("id")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| bad("id is the file's message number"))
}

/// The operator offers a station a file (ADR-0159). Neither its name nor its bytes reach the
/// log.
fn file_send<P: Ptt>(
    station: &mut Station<P>,
    daemon: &mut DaemonState,
    params: &Value,
    now: u64,
) -> Result<Value, ApiError> {
    let to = callsign_of(params, "to")?;
    let precedence = precedence_of(params)?;
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("name is the file's name"))?;
    let media = params.get("media").and_then(Value::as_str).unwrap_or("");
    let data = params
        .get("data")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("data is the file's bytes in base64"))?;
    let bytes =
        crate::control::methods::from_base64(data).ok_or_else(|| bad("data is not base64"))?;
    let message = daemon
        .chat
        .offer_file(station, &to, name, media, &bytes, precedence, now)
        .map_err(bad)?;
    Ok(json!({ "message": message }))
}

fn file_act<P: Ptt>(
    station: &mut Station<P>,
    daemon: &mut DaemonState,
    params: &Value,
    act: FileAct,
    now: u64,
) -> Result<Value, ApiError> {
    let callsign = callsign_of(params, "callsign")?;
    let id = id_of(params)?;
    let message = daemon
        .chat
        .file_act(station, act, &callsign, id, now)
        .map_err(|why| ApiError::new("not_now", why, false))?;
    Ok(json!({ "message": message }))
}

/// A file's bytes, for the operator to save. They are never opened or run here.
fn file_get(daemon: &DaemonState, params: &Value) -> Result<Value, ApiError> {
    let callsign = callsign_of(params, "callsign")?;
    let id = id_of(params)?;
    let dir = match params.get("dir").and_then(Value::as_str) {
        None | Some("in") => Dir::In,
        Some("out") => Dir::Out,
        Some(other) => return Err(bad(format!("dir is in or out, not {other:?}"))),
    };
    let (file, bytes) = daemon
        .chat
        .file_bytes(&callsign, dir, id)
        .map_err(|why| ApiError::new("not_here", why, false))?;
    let path = file
        .path
        .as_deref()
        .and_then(|key| daemon.chat.file_path(key))
        .map(|p| p.display().to_string());
    Ok(json!({
        "name": file.name,
        "media": file.media,
        "size": file.size,
        "sha256": file.sha256,
        "path": path,
        "data": crate::control::methods::to_base64(&bytes),
    }))
}

/// The stations whose files are taken without asking: read, or set with `accept_from`.
fn files(daemon: &mut DaemonState, params: &Value) -> Result<Value, ApiError> {
    if let Some(list) = params.get("accept_from") {
        let list = list
            .as_array()
            .ok_or_else(|| bad("accept_from is a list of callsigns"))?;
        let mut calls = Vec::new();
        for call in list {
            let call = call
                .as_str()
                .ok_or_else(|| bad("accept_from is a list of callsigns"))?;
            let call = journal::normalise(call).map_err(bad)?;
            if call == journal::ALL {
                return Err(bad(
                    "files are taken without asking only from named stations",
                ));
            }
            if !calls.contains(&call) {
                calls.push(call);
            }
        }
        if calls.len() > 50 {
            return Err(bad("at most 50 stations"));
        }
        daemon.chat.set_accept_files_from(calls);
    }
    Ok(json!({ "accept_from": daemon.chat.journal().accept_files_from() }))
}
