// SPDX-License-Identifier: MIT OR Apache-2.0
//! The control API's `chat.*` methods (ADR-0157 §2.6): the conversations Aether Chat keeps,
//! a message written, taken back or marked read, and the suspend switch.

use serde_json::{Value, json};

use crate::{
    chat::{Dir, Message, journal},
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
        "chat.send" | "chat.ack" | "chat.cancel" | "chat.suspend" | "chat.read"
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
        "chat.ack" => ack(station, daemon, params, now),
        "chat.cancel" => cancel(daemon, params, now),
        "chat.read" => read(daemon, params, now),
        "chat.suspend" => suspend(station, daemon, params, now),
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
        "fault": journal.fault(),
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
    let text = params
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| bad("text is the message's words"))?;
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
    // a person's acknowledgement is asked by default for priority and emergency (D5)
    let ack = params
        .get("ack")
        .and_then(Value::as_bool)
        .unwrap_or(precedence >= 2);
    let message = daemon.chat.write(station, &to, text, precedence, ack, now);
    Ok(json!({ "message": message }))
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
