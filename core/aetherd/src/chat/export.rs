// SPDX-License-Identifier: MIT OR Apache-2.0
//! The chat log as a file a served agency can open (ADR-0157, the proposal's step 3): every
//! message with its number, precedence, times and state, as CSV for a spreadsheet or as plain
//! text to read or print. Written beside the configuration, never sent anywhere.

use std::fmt::Write as _;

use super::journal::{Dir, Journal, Message, MessageKind, MessageState};

/// Which messages go into an export.
#[derive(Debug, Clone, Default)]
pub struct Filter {
    /// Only messages stamped with this incident.
    pub incident: Option<String>,
    /// Only messages written or received at this time or later, in ms since 1970.
    pub since_ms: u64,
}

impl Filter {
    fn takes(&self, message: &Message) -> bool {
        message.at_ms >= self.since_ms
            && self
                .incident
                .as_ref()
                .is_none_or(|name| message.incident.as_deref() == Some(name.as_str()))
    }
}

/// The messages an export holds, oldest first, with each one's station's tactical call.
fn chosen<'a>(journal: &'a Journal, filter: &Filter) -> Vec<(&'a Message, Option<&'a str>)> {
    let mut list: Vec<(&Message, Option<&str>)> = journal
        .conversations()
        .values()
        .flat_map(|c| {
            let tactical = c.peer.tactical.as_deref();
            c.messages
                .iter()
                .filter(|m| filter.takes(m))
                .map(move |m| (m, tactical))
        })
        .collect();
    list.sort_by_key(|(m, _)| (m.at_ms, m.callsign.clone(), m.dir == Dir::In, m.id));
    list
}

/// How many messages an export with `filter` holds.
#[must_use]
pub fn count(journal: &Journal, filter: &Filter) -> usize {
    chosen(journal, filter).len()
}

const PRECEDENCE: [&str; 4] = ["Routine", "Welfare", "Priority", "Emergency"];

fn precedence(message: &Message) -> &'static str {
    PRECEDENCE[usize::from(message.precedence.min(3))]
}

const fn kind(message: &Message) -> &'static str {
    match message.kind {
        MessageKind::Text => "message",
        MessageKind::Ack => "acknowledgement",
        MessageKind::Form => "form",
        MessageKind::RollCall => "roll call",
        MessageKind::CheckIn => "check-in",
        MessageKind::File => "file",
        MessageKind::Status => "status",
        MessageKind::Task => "task",
    }
}

const fn state(message: &Message) -> &'static str {
    match message.state {
        MessageState::Queued => "waiting",
        MessageState::Sending => "going out",
        MessageState::Delivered => "delivered",
        MessageState::Received => "received",
        MessageState::Acknowledged => "acknowledged",
        MessageState::Failed => "not sent",
        MessageState::Sent => "sent",
        MessageState::Unanswered => "no answer",
    }
}

/// A time in UTC as `YYYY-MM-DD HH:MM:SS`.
#[must_use]
pub fn utc(ms: u64) -> String {
    let secs = ms / 1000;
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rest = secs % 86_400;
    // Howard Hinnant's civil_from_days
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

fn cell(text: &str) -> String {
    // a cell a spreadsheet could take for a formula starts with a quote mark (OWASP's advice)
    let text = if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text
    }
}

/// The log as CSV, one message a row, with a header row. Line ends are CRLF (RFC 4180).
#[must_use]
pub fn csv(journal: &Journal, filter: &Filter, own: &str) -> String {
    let mut out = String::from(
        "Number,Written (UTC),Direction,From,To,Tactical,Precedence,Kind,Message,\
         State,State since (UTC),Note,Incident,Exercise\r\n",
    );
    for (m, tactical) in chosen(journal, filter) {
        let (from, to) = match m.dir {
            Dir::Out => (own, m.callsign.as_str()),
            Dir::In => (m.callsign.as_str(), own),
        };
        let row = [
            m.id.to_string(),
            utc(m.at_ms),
            match m.dir {
                Dir::Out => "sent".to_owned(),
                Dir::In => "received".to_owned(),
            },
            from.to_owned(),
            to.to_owned(),
            tactical.unwrap_or("").to_owned(),
            precedence(m).to_owned(),
            kind(m).to_owned(),
            m.text.clone(),
            state(m).to_owned(),
            utc(m.state_ms.max(m.at_ms)),
            m.reason.clone().unwrap_or_default(),
            m.incident.clone().unwrap_or_default(),
            if m.exercise { "EXERCISE" } else { "" }.to_owned(),
        ];
        let line: Vec<String> = row.iter().map(|c| cell(c)).collect();
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out
}

/// The log as text to read or print: a heading, then each message with its number, time,
/// stations, precedence and state, its words indented under it.
#[must_use]
pub fn text(journal: &Journal, filter: &Filter, own: &str, now_ms: u64) -> String {
    let chosen = chosen(journal, filter);
    let mut out = format!(
        "Aether Chat log of {own}\nIncident: {}\nWritten {} UTC, {} message{}\n",
        filter.incident.as_deref().unwrap_or("all"),
        utc(now_ms),
        chosen.len(),
        if chosen.len() == 1 { "" } else { "s" },
    );
    if chosen.iter().any(|(m, _)| m.exercise) {
        out.push_str("Messages marked EXERCISE were written in an exercise.\n");
    }
    for (m, tactical) in chosen {
        let (from, to) = match m.dir {
            Dir::Out => (own.to_owned(), m.callsign.clone()),
            Dir::In => (
                tactical.map_or_else(|| m.callsign.clone(), |t| format!("{} ({t})", m.callsign)),
                own.to_owned(),
            ),
        };
        out.push('\n');
        if m.exercise {
            out.push_str("EXERCISE  ");
        }
        let _ = write!(
            out,
            "#{} {} UTC  {from} to {to}  {}  {}, {}",
            m.id,
            utc(m.at_ms),
            precedence(m),
            kind(m),
            state(m),
        );
        if let Some(reason) = &m.reason {
            let _ = write!(out, " ({reason})");
        }
        out.push('\n');
        for line in m.text.lines() {
            out.push_str("    ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// A file name for an export: the incident's letters and digits (or `all`) and the time.
#[must_use]
pub fn file_name(filter: &Filter, now_ms: u64, extension: &str) -> String {
    let what: String = filter
        .incident
        .as_deref()
        .unwrap_or("all")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let when: String = utc(now_ms).chars().filter(char::is_ascii_digit).collect();
    format!(
        "aether-chat-{what}-{}T{}Z.{extension}",
        &when[..8],
        &when[8..12]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::journal::{Heard, Incident};

    fn journal() -> Journal {
        let mut j = Journal::in_memory(7);
        j.set_incident(Incident {
            net: Vec::new(),
            name: "Ice storm".into(),
            tactical: "EOC".into(),
            exercise: true,
        });
        j.add_out("W4ARES", "Shelter 2 status?", 2, true, 1_766_059_200_000);
        j.add_in(
            "W4ARES",
            "Need 40 cots, \"today\"\nand blankets",
            Heard::text(),
            1_766_059_260_000,
        );
        j.set_incident(Incident::default());
        j.add_out("N4XYZ", "=SUM(A1)", 0, false, 1_766_059_320_000);
        j
    }

    #[test]
    fn utc_reads_as_a_calendar() {
        assert_eq!(utc(1_766_059_200_000), "2025-12-18 12:00:00");
        assert_eq!(utc(0), "1970-01-01 00:00:00");
    }

    #[test]
    fn the_csv_holds_every_message_with_its_state_and_quotes_what_needs_it() {
        let out = csv(&journal(), &Filter::default(), "KK4ODA");
        let lines: Vec<&str> = out.split("\r\n").collect();
        assert!(lines[0].starts_with("Number,Written (UTC),Direction"));
        assert!(
            lines[1].starts_with("1,2025-12-18 12:00:00,sent,KK4ODA,W4ARES,,Priority,message,Shelter 2 status?,waiting,"),
            "{}",
            lines[1]
        );
        assert!(lines[1].ends_with(",Ice storm,EXERCISE"), "{}", lines[1]);
        assert!(out.contains("\"Need 40 cots, \"\"today\"\"\nand blankets\""));
        assert!(out.contains(",'=SUM(A1),"), "a formula is quoted: {out}");
    }

    #[test]
    fn an_export_of_one_incident_leaves_the_rest_out() {
        let filter = Filter {
            incident: Some("Ice storm".into()),
            since_ms: 0,
        };
        let out = text(&journal(), &filter, "KK4ODA", 1_766_060_000_000);
        assert!(out.contains("Incident: Ice storm"));
        assert!(out.contains("2 messages"));
        assert!(out.contains("EXERCISE  #1 2025-12-18 12:00:00 UTC  KK4ODA to W4ARES  Priority"));
        assert!(out.contains("    and blankets"));
        assert!(
            !out.contains("SUM"),
            "the message outside the incident is left out"
        );
        assert_eq!(
            file_name(&filter, 1_766_060_000_000, "csv"),
            "aether-chat-Ice-storm-20251218T1213Z.csv"
        );
    }
}
