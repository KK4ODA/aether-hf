//! What a station may do under a rules file, band by band, for Setup's box *What this station
//! may do* (ADR-0167 §2.8). Read from the file alone: the same ranges the policy judges by.

use serde_json::{Value, json};

use super::profile::{AutomaticAllowed, CheckStatus, Privilege, Profile, Range};

/// A range as the panel shows it: its edges in kHz and the rule.
fn range_json(range: &Range, rule: &str) -> Value {
    json!({
        "low_hz": range.low_hz,
        "high_hz": range.high_hz,
        "khz": range.khz(),
        "rule": rule,
    })
}

/// The parts of `range` that the class's privileges allowing `emission` cover.
fn covered(range: &Range, privileges: &[Privilege], emission: &str) -> Vec<Range> {
    let mut parts: Vec<Range> = privileges
        .iter()
        .filter(|p| p.allows(emission))
        .filter_map(|p| {
            let low = range.low_hz.max(p.range.low_hz);
            let high = range.high_hz.min(p.range.high_hz);
            (low < high).then_some(Range {
                low_hz: low,
                high_hz: high,
            })
        })
        .collect();
    parts.sort_by(|a, b| a.low_hz.total_cmp(&b.low_hz));
    parts
}

/// The view of `profile` for the licence class `class` (its most privileged when none or one it
/// does not know is given).
#[must_use]
#[allow(clippy::too_many_lines)] // one JSON document, built in reading order
pub fn view(profile: &Profile, class: Option<&str>) -> Value {
    let class = class
        .filter(|c| profile.privileges.of(c).is_some())
        .or_else(|| profile.classes.first().map(|c| c.id.as_str()))
        .unwrap_or_default();
    let privileges = profile.privileges.of(class).unwrap_or(&[]);
    let mut bands = Vec::new();
    for band in &profile.bands {
        let held: Vec<Value> = privileges
            .iter()
            .filter(|p| p.range.overlaps(band.range.low_hz, band.range.high_hz))
            .map(|p| {
                json!({
                    "khz": p.range.khz(),
                    "low_hz": p.range.low_hz,
                    "high_hz": p.range.high_hz,
                    "emissions": p.emissions,
                    "rule": p.rule.as_deref().unwrap_or(&profile.privileges.rule),
                })
            })
            .collect();
        if held.is_empty() {
            continue;
        }
        let mut data = Vec::new();
        let mut automatic = Vec::new();
        for segment in profile.data_segments.iter().filter(|s| s.band == band.name) {
            for part in covered(&segment.range, privileges, "data") {
                data.push(range_json(&part, &segment.rule));
                let excluded = profile
                    .automatic
                    .excluded_bands
                    .iter()
                    .any(|x| x.band == band.name);
                match profile.automatic.allowed {
                    AutomaticAllowed::None => {}
                    _ if excluded => {}
                    AutomaticAllowed::Data => {
                        automatic.push(range_json(&part, &profile.automatic.segments_rule));
                    }
                    AutomaticAllowed::Segments => {
                        for auto in &profile.automatic.segments {
                            let low = part.low_hz.max(auto.low_hz);
                            let high = part.high_hz.min(auto.high_hz);
                            if low < high {
                                let r = Range {
                                    low_hz: low,
                                    high_hz: high,
                                };
                                automatic.push(range_json(&r, &profile.automatic.segments_rule));
                            }
                        }
                    }
                }
            }
        }
        bands.push(json!({
            "band": band.name,
            "khz": band.range.khz(),
            "privileges": held,
            "data": data,
            "automatic": automatic,
        }));
    }
    let automatic_rule = &profile.automatic.segments_rule;
    let automatic = json!({
        "allowed": profile.automatic.allowed,
        "rule": automatic_rule,
        "conditions": profile.automatic.conditions,
        "elsewhere": profile.automatic.elsewhere.as_ref().map(|e| json!({
            "max_bandwidth_hz": e.max_bandwidth_hz,
            "requires_response": e.requires_response,
            "rule": e.rule,
        })),
        "sentence": match profile.automatic.allowed {
            AutomaticAllowed::None => format!(
                "No automatic control: someone stays at the radio or its control point ({automatic_rule})."
            ),
            AutomaticAllowed::Data => format!(
                "Automatic control wherever data is allowed ({automatic_rule})."
            ),
            AutomaticAllowed::Segments => format!(
                "Automatic control only inside the automatic segments ({automatic_rule})."
            ),
        },
    });
    let third_party = profile.third_party.as_ref().map(|t| {
        json!({
            "allowed": t.allowed,
            "rule": t.rule,
            "source": t.source,
            "as_of": t.as_of,
            "countries": t.arrangements.len(),
            "sentence": match t.allowed.as_str() {
                "any" => format!("Messages for anyone may be passed on ({}).", t.rule),
                "none" => format!("No messages for others may be passed on ({}).", t.rule),
                _ => format!(
                    "Messages for others may be passed on within the country and to {} countries \
                     with an arrangement ({}).",
                    t.arrangements.len(),
                    t.rule
                ),
            },
        })
    });
    json!({
        "id": profile.id,
        "name": profile.name,
        "country": profile.country,
        "authority": profile.authority,
        "authority_short": profile.authority_short,
        "source": profile.source,
        "rules_as_of": profile.rules_as_of,
        "itu_region": profile.itu_region,
        "check": profile.check,
        "checked": profile.check.status == CheckStatus::Checked,
        "check_sentence": profile.check.sentence(),
        "classes": profile.classes,
        "class": class,
        "bands": bands,
        "automatic": automatic,
        "third_party": third_party,
    })
}

/// Safe mode's view: no file, so no bands; the sentence says what Aether still does.
#[must_use]
pub fn safe_view() -> Value {
    json!({
        "id": super::SAFE_MODE,
        "name": "No rules file for my country (safe mode)",
        "checked": false,
        "check_sentence": super::SAFE_MODE_DETAIL,
        "bands": [],
        "automatic": {
            "allowed": "none",
            "sentence": "No automatic control: someone stays at the radio or its control point.",
        },
        "third_party": {
            "allowed": "none",
            "sentence": "RadioPost hands no mail between the radio and the Internet in safe mode.",
        },
    })
}
