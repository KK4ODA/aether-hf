//! Forms in a chat (ADR-0157 D4; the chat protocol §4.4): `RadioPost`'s published templates,
//! read from its own crate, so that a form filled here is the form `RadioPost` shows, prints and
//! checks. A form record carries the template's fingerprint and, after it, a CBOR map: key 1 the
//! values by field number (RP-2 §8.2), key 2 the subject a bound field shows, key 3 when the form
//! was written (Unix seconds), which a bound date or time shows. The template itself never goes
//! on the air.
//!
//! Values come from the chat window as JSON, each of its field's type: text for a line or text,
//! `YYYY-MM-DD` for a date, `HH:MM` (UTC) for a time, both joined by `T` or a space for a date and
//! time, a decimal for a number, a choice's text or index, a list of them for several choices,
//! `true` or `false` for a check, a grid square or `lat, lon` in degrees for a position, and a
//! list of rows, each an object from a column's number to its value, for rows. An empty value
//! leaves the field out.

use radiopost::cbor::Value;
use radiopost::forms::{Field, Form, Kind, Template};
use serde_json::{Value as Json, json};

/// A fingerprint's bytes.
pub type Fingerprint = [u8; 8];

/// A form filled in: what its record carries after the fingerprint, and the text it shows as.
#[derive(Debug, Clone)]
pub struct Filled {
    /// The template's fingerprint.
    pub fingerprint: Fingerprint,
    /// The CBOR map after the fingerprint.
    pub body: Vec<u8>,
    /// The form as text (RP-2 §8.4).
    pub text: String,
}

/// The published templates, as the chat window lists them: fingerprint (hex), name, note,
/// fields, and whether a print layout is held.
#[must_use]
pub fn templates() -> Json {
    Json::Array(
        Template::published()
            .iter()
            .map(|t| {
                let fp = t.fingerprint();
                let mut j = t.to_json();
                if let Some(m) = j.as_object_mut() {
                    m.insert("fingerprint".into(), hex(&fp).into());
                    m.insert(
                        "print".into(),
                        radiopost::forms::layout(&fp).is_some().into(),
                    );
                }
                j
            })
            .collect(),
    )
}

/// The published template with this fingerprint.
#[must_use]
pub fn template(fingerprint: &Fingerprint) -> Option<Template> {
    Template::published()
        .into_iter()
        .find(|t| t.fingerprint() == *fingerprint)
}

/// The print layout of the template with this fingerprint, when one is held.
#[must_use]
pub fn layout(fingerprint: &Fingerprint) -> Option<&'static str> {
    radiopost::forms::layout(fingerprint)
}

/// A fingerprint written in hex.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    radiopost::cbor::hex(bytes)
}

/// Bytes from hex.
#[must_use]
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// A fingerprint read from hex.
#[must_use]
pub fn fingerprint_of(text: &str) -> Option<Fingerprint> {
    let text = text.trim();
    if text.len() != 16 || !text.is_ascii() {
        return None;
    }
    let mut fp = [0u8; 8];
    for (i, byte) in fp.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(fp)
}

/// The form a template takes with these values, written at `at_s`.
///
/// # Errors
/// An unknown template, a value that does not read as its field's type, or values that do not
/// fill the template (RP-2 §8.2): what is wrong, in words.
pub fn fill(fingerprint: &str, values: &Json, subject: &str, at_s: u64) -> Result<Filled, String> {
    let fp = fingerprint_of(fingerprint).ok_or("a fingerprint is 16 hex digits")?;
    let template = template(&fp).ok_or("no published template has that fingerprint")?;
    let given = values
        .as_object()
        .ok_or("the values are an object by field number")?;
    let mut read = Vec::new();
    for (key, value) in given {
        let n: u64 = key
            .parse()
            .map_err(|_| format!("{key:?} is not a field number"))?;
        let field = template
            .field(n)
            .ok_or_else(|| format!("the form has no field {n}"))?;
        if field.bound.is_some() || empty(value) {
            continue;
        }
        let v = value_of(field, value).map_err(|why| format!("{}: {why}", field.label))?;
        read.push((n, v));
    }
    read.sort_by_key(|(n, _)| *n);
    if let Some(why) = template.problem(&read) {
        return Err(match why {
            "a required field missing" => format!("{} is not filled in", missing(&template, &read)),
            other => other.to_owned(),
        });
    }
    let body = body(&read, subject, at_s)?;
    let text = text(&fp, &body).ok_or("the form does not read back")?.text;
    Ok(Filled {
        fingerprint: fp,
        body,
        text,
    })
}

/// A form as it shows: its title, its rows for the window, and its text.
#[derive(Debug, Clone)]
pub struct Shown {
    /// The template's name, or `Form <fingerprint>` when it is not held.
    pub title: String,
    /// The rows: `n`, `label`, `value`, `heading`, `lines`, and `table` for rows.
    pub rows: Json,
    /// The values by field number as text, which a print layout places.
    pub fields: Json,
    /// The form as text.
    pub text: String,
}

/// A form record's body read with its template, when the template is held and the values fill
/// it, else by field number. `None` when the body is not such a map.
#[must_use]
pub fn text(fingerprint: &Fingerprint, body: &[u8]) -> Option<Shown> {
    let map = radiopost::cbor::decode(body).ok()?;
    let values = map.get(1)?.clone();
    values.as_map()?;
    let subject = map.get(2).and_then(Value::as_text).unwrap_or("").to_owned();
    let at_s = map.get(3).and_then(Value::as_u64).unwrap_or(0);
    let form_value = Value::int_map(vec![(1, Value::bytes(fingerprint)), (2, values)]);
    let message = radiopost::message::Message::from_map(&Value::int_map(vec![
        (1, Value::Uint(1)),
        (2, Value::text("")),
        (3, Value::Array(Vec::new())),
        (5, Value::Uint(at_s)),
        (6, Value::text(&subject)),
        (7, Value::text("")),
        (13, form_value),
    ]))
    .ok()?;
    let templates: Vec<Template> = template(fingerprint).into_iter().collect();
    let shown = radiopost::forms::shown_as(&message, &templates)?;
    let rows = shown
        .rows
        .iter()
        .map(|r| {
            let mut row = json!({
                "n": r.n,
                "label": r.label,
                "value": r.value,
                "heading": r.heading,
                "lines": r.lines,
            });
            if let Some(table) = &r.table {
                row["table"] = json!({"columns": table.columns, "rows": table.rows});
            }
            row
        })
        .collect();
    let fields = shown
        .rows
        .iter()
        .filter(|r| !r.heading)
        .map(|r| (r.n.to_string(), Json::from(r.value.clone())))
        .collect::<serde_json::Map<_, _>>();
    let _ = Form::of(&message)?;
    Some(Shown {
        title: shown.title.clone(),
        rows: Json::Array(rows),
        fields: Json::Object(fields),
        text: shown.text(&message),
    })
}

/// The CBOR map a form record carries after its fingerprint.
fn body(values: &[(u64, Value)], subject: &str, at_s: u64) -> Result<Vec<u8>, String> {
    let mut map = vec![(
        1,
        Value::Map(
            values
                .iter()
                .map(|(n, v)| (Value::Uint(*n), v.clone()))
                .collect(),
        ),
    )];
    if !subject.is_empty() {
        map.push((2, Value::text(subject)));
    }
    map.push((3, Value::Uint(at_s)));
    Value::int_map(map)
        .encode()
        .map_err(|_| "a field appears twice".to_owned())
}

/// The first required field the values leave out.
fn missing(template: &Template, values: &[(u64, Value)]) -> String {
    template
        .fields
        .iter()
        .find(|f| f.required && f.bound.is_none() && !values.iter().any(|(n, _)| *n == f.n))
        .map_or_else(|| "a required field".to_owned(), |f| f.label.clone())
}

/// A value the window left empty: the field is left out.
fn empty(value: &Json) -> bool {
    match value {
        Json::Null => true,
        Json::String(s) => s.trim().is_empty(),
        Json::Array(a) => a.is_empty(),
        _ => false,
    }
}

/// A value read as its field's type.
fn value_of(field: &Field, value: &Json) -> Result<Value, String> {
    let text = || value.as_str().map(str::trim).ok_or("not text");
    Ok(match field.kind {
        Kind::Line | Kind::Text => {
            let t = value.as_str().ok_or("not text")?;
            if field.kind == Kind::Line && t.contains('\n') {
                return Err("one line only".into());
            }
            Value::text(&t.replace("\r\n", "\n"))
        }
        Kind::Date => Value::Uint(date_of(text()?).ok_or("not a date YYYY-MM-DD")?),
        Kind::Time => Value::Uint(time_of(text()?).ok_or("not a time HH:MM")?),
        Kind::Datetime => {
            let t = text()?;
            let (d, h) = t
                .split_once(['T', ' '])
                .ok_or("not a date and time YYYY-MM-DD HH:MM")?;
            let days = date_of(d).ok_or("not a date YYYY-MM-DD")?;
            let minutes = time_of(h.trim().trim_end_matches("UTC").trim()).ok_or("not a time")?;
            Value::Uint(days * 1440 + minutes)
        }
        Kind::Number => {
            let written = match value {
                Json::Number(n) => n.to_string(),
                _ => text()?.to_owned(),
            };
            let digits = field
                .unit
                .as_deref()
                .and_then(|u| written.strip_suffix(u))
                .unwrap_or(&written)
                .trim()
                .to_owned();
            let places = u32::try_from(field.scale.unwrap_or(0)).unwrap_or(0);
            Value::int(scaled(&digits, places).ok_or(match places {
                0 => "not a whole number".to_owned(),
                p => format!("not a number with {p} decimal places at most"),
            })?)
        }
        Kind::Choice => Value::Uint(choice(field, value).ok_or("not one of the choices")?),
        Kind::Multi => {
            let items = match value {
                Json::Array(a) => a.clone(),
                other => vec![other.clone()],
            };
            let mut bits = 0u64;
            for item in &items {
                bits |= 1 << choice(field, item).ok_or("not one of the choices")?;
            }
            Value::Uint(bits)
        }
        Kind::Check => match value {
            Json::Bool(b) => Value::Bool(*b),
            _ => match text()?.to_lowercase().as_str() {
                "yes" | "true" => Value::Bool(true),
                "no" | "false" => Value::Bool(false),
                _ => return Err("not yes or no".into()),
            },
        },
        Kind::Position => position(text()?).ok_or("not a grid square or lat, lon in degrees")?,
        Kind::Rows => {
            let rows = value.as_array().ok_or("not a list of rows")?;
            let mut out = Vec::new();
            for row in rows {
                let cells = row
                    .as_object()
                    .ok_or("a row is an object by column number")?;
                let mut read = Vec::new();
                for (key, cell) in cells {
                    let n: u64 = key.parse().map_err(|_| "a column number")?;
                    let column = field
                        .columns
                        .iter()
                        .find(|c| c.n == n)
                        .ok_or("a column the field does not have")?;
                    if empty(cell) {
                        continue;
                    }
                    let v =
                        value_of(column, cell).map_err(|why| format!("{}: {why}", column.label))?;
                    read.push((n, v));
                }
                if read.is_empty() {
                    continue;
                }
                read.sort_by_key(|(n, _)| *n);
                out.push(Value::Map(
                    read.into_iter().map(|(n, v)| (Value::Uint(n), v)).collect(),
                ));
            }
            Value::Array(out)
        }
        Kind::Heading => return Err("a heading takes no value".into()),
    })
}

/// A choice by its text (whatever its case) or its index.
fn choice(field: &Field, value: &Json) -> Option<u64> {
    let count = field.choices.len() as u64;
    match value {
        Json::Number(n) => n.as_u64().filter(|i| *i < count),
        Json::String(s) => {
            let s = s.trim();
            field
                .choices
                .iter()
                .position(|c| c.eq_ignore_ascii_case(s))
                .map(|i| i as u64)
                .or_else(|| s.parse().ok().filter(|i| *i < count))
        }
        _ => None,
    }
}

/// A date `YYYY-MM-DD` as days since 1970-01-01.
fn date_of(text: &str) -> Option<u64> {
    let mut parts = text.trim().split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Howard Hinnant's days_from_civil
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let back = civil(days);
    (back == (year, month, day)).then(|| u64::try_from(days).ok())?
}

/// Days since 1970-01-01 as a date, to check a day that does not exist (February 30).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// A time `HH:MM` as minutes after midnight.
fn time_of(text: &str) -> Option<u64> {
    let (h, m) = text.trim().split_once(':')?;
    let (h, m): (u64, u64) = (h.parse().ok()?, m.get(..2)?.parse().ok()?);
    (h <= 23 && m <= 59).then_some(h * 60 + m)
}

/// A decimal as an integer with `places` decimal places, exactly.
fn scaled(text: &str, places: u32) -> Option<i64> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, part) = digits.split_once('.').unwrap_or((digits, ""));
    let width = usize::try_from(places).ok()?;
    if (whole.is_empty() && part.is_empty())
        || !whole
            .chars()
            .chain(part.chars())
            .all(|c| c.is_ascii_digit())
        || part.len() > width
    {
        return None;
    }
    let magnitude: i64 = format!("{whole}{part:0<width$}").parse().ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

/// A position: a four- or six-character grid square (its centre, with half its diagonal as how
/// far off it may be), or `lat, lon` in decimal degrees.
fn position(text: &str) -> Option<Value> {
    let e7 = |degrees: f64| {
        // within ±180°, so well inside an i64
        #[allow(clippy::cast_possible_truncation)]
        let whole = (degrees * 1e7).round() as i64;
        whole
    };
    if let Some((lat, lon)) = crate::grid::square_centre(text) {
        let (half_lat, half_lon) = if text.trim().len() == 4 {
            (0.5, 1.0)
        } else {
            (1.25 / 60.0, 2.5 / 60.0)
        };
        let within = metres_between(lat, lon, lat + half_lat, lon + half_lon);
        return Some(radiopost::forms::position_value(
            e7(lat),
            e7(lon),
            Some(within),
        ));
    }
    let (a, b) = text.split_once(',')?;
    let (lat, lon): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return None;
    }
    Some(radiopost::forms::position_value(e7(lat), e7(lon), None))
}

/// The great-circle distance in whole metres.
fn metres_between(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> u64 {
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dp = p2 - p1;
    let dl = (lon2 - lon1).to_radians();
    let h = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    let metres = 2.0 * 6_371_008.8 * h.sqrt().asin();
    // a few hundred kilometres at most
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = metres.round() as u64;
    whole
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICS_213: &str = "25393c52580e7a3c";

    #[test]
    fn the_ics_213_is_listed_with_its_print_layout() {
        let list = templates();
        let ics = list
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["fingerprint"] == ICS_213)
            .expect("the ICS-213 is published");
        assert_eq!(ics["print"], true);
        assert!(layout(&fingerprint_of(ICS_213).unwrap()).is_some());
    }

    #[test]
    fn an_ics_213_filled_here_reads_as_radiopost_shows_it() {
        let filled = fill(
            ICS_213,
            &json!({"1": "Ice storm", "2": "EOC logistics", "3": "Shelter manager", "7": "Need 20 cots at Lithonia shelter"}),
            "Cots",
            1_766_059_200,
        )
        .expect("it fills");
        let shown = text(&filled.fingerprint, &filled.body).unwrap();
        assert!(shown.title.contains("213"), "{}", shown.title);
        assert!(shown.text.contains("Subject: Cots"), "{}", shown.text);
        assert!(shown.text.contains("Date: 2025-12-18"), "{}", shown.text);
        assert_eq!(shown.text, filled.text);
    }

    #[test]
    fn a_form_short_of_a_required_field_says_which() {
        let why = fill(ICS_213, &json!({"2": "EOC", "3": "Shelter"}), "", 0).unwrap_err();
        assert_eq!(why, "Message is not filled in");
    }

    #[test]
    fn values_read_as_their_types() {
        assert_eq!(date_of("1970-01-02"), Some(1));
        assert_eq!(date_of("2026-02-30"), None);
        assert_eq!(time_of("23:59"), Some(1439));
        assert_eq!(scaled("-1.25", 2), Some(-125));
        assert_eq!(scaled("1.255", 2), None);
        let Some(Value::Array(parts)) = position("EM73") else {
            panic!("a grid square reads");
        };
        assert_eq!(parts.len(), 3);
        assert!(position("33.78, -84.38").is_some());
        assert!(position("nowhere").is_none());
    }
}
