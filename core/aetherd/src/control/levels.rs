//! The `levels.*` methods: a sound card's own volume put back to the last good session's, or
//! the one now taken as right ([`crate::levels`], the roadmap's P10-7).

use serde_json::{Value, json};

use crate::{
    control::{
        methods::DaemonState,
        protocol::{ApiError, Response},
    },
    levels::Changed,
    log::Level,
};

/// The methods this module answers.
#[must_use]
pub fn handles(method: &str) -> bool {
    method.starts_with("levels.")
}

/// The methods that change something: both do.
#[must_use]
pub fn is_mutating(method: &str) -> bool {
    matches!(method, "levels.restore" | "levels.keep" | "levels.set")
}

/// `levels.restore {side, device}` puts a sound card's volume back to the one of the last good
/// session; `levels.keep {side?, device?}` takes the volume now as right (P10-7). The daemon never
/// changes a volume by itself.
pub fn dispatch(
    daemon: Option<&mut DaemonState>,
    method: &str,
    params: &Value,
    id: Option<String>,
) -> Response {
    let Some(daemon) = daemon else {
        return Response::failed(
            id,
            ApiError::new(
                "unsupported",
                "This modem keeps no sound-card volumes.",
                false,
            ),
        );
    };
    let side = match params.get("side").and_then(Value::as_str) {
        None => None,
        Some("playback") => Some(crate::levels::Side::Playback),
        Some("recording") => Some(crate::levels::Side::Recording),
        Some(other) => {
            return Response::failed(
                id,
                ApiError::new(
                    "bad_params",
                    format!("side is playback or recording, not {other:?}"),
                    false,
                ),
            );
        }
    };
    let device = params.get("device").and_then(Value::as_str);
    if method == "levels.set" {
        return match set(daemon, side, device, params) {
            Ok(value) => Response::ok(id, value),
            Err(error) => Response::failed(id, error),
        };
    }
    let changed: Vec<_> = daemon
        .levels
        .changed()
        .into_iter()
        .filter(|c| side.is_none_or(|s| s == c.side) && device.is_none_or(|d| d == c.device))
        .collect();
    if changed.is_empty() {
        return Response::failed(
            id,
            ApiError::new(
                "nothing_changed",
                "No sound-card volume differs from the last good session's.",
                false,
            ),
        );
    }
    let now = crate::control::methods::unix_ms(std::time::SystemTime::now());
    let mut done = Vec::new();
    for change in changed {
        if method == "levels.restore" {
            if let Err(error) = restore(daemon, &change) {
                return Response::failed(id, error);
            }
        } else {
            keep(daemon, &change, now);
        }
        done.push(json!({ "side": change.side, "device": change.device }));
    }
    daemon.level_reads.soon();
    Response::ok(
        id,
        json!({ "done": done, "levels": daemon.levels.status() }),
    )
}

/// Put one volume back, as asked.
fn restore(daemon: &mut DaemonState, change: &Changed) -> Result<(), ApiError> {
    aether_volume::set_db(&change.device, change.side.direction(), change.was.db).map_err(
        |error| {
            ApiError::new(
                "volume",
                format!(
                    "Windows' {} volume for {} was not put back: {error}",
                    change.side.word(),
                    change.device
                ),
                true,
            )
        },
    )?;
    daemon.levels.read(change.side, &change.device, change.was);
    daemon.log.record(
        Level::Info,
        "levels",
        &format!(
            "Windows' {} volume for {} put back to {}, as asked",
            change.side.word(),
            change.device,
            change.was.shown()
        ),
        "Idle",
    );
    Ok(())
}

/// Take one volume as right, as asked.
fn keep(daemon: &mut DaemonState, change: &Changed, now: u64) {
    if let Err(error) = daemon
        .levels
        .remember(Some(change.side), now, "kept by the operator")
    {
        daemon.log.record(
            Level::Warn,
            "levels",
            &format!("the volumes were not saved: {error}"),
            "Idle",
        );
    }
    daemon.log.record(
        Level::Info,
        "levels",
        &format!(
            "Windows' {} volume for {} kept at {}, as asked",
            change.side.word(),
            change.device,
            change.now.shown()
        ),
        "Idle",
    );
}

/// `levels.set {side, device, percent, why}`: set Windows' volume for a device, as a radio
/// preset does (P10-8), and take it as the one compared from now on, `why` saying where it came
/// from ("set by the TM-D710 preset").
fn set(
    daemon: &mut DaemonState,
    side: Option<crate::levels::Side>,
    device: Option<&str>,
    params: &Value,
) -> Result<Value, ApiError> {
    let (Some(side), Some(device), Some(percent)) =
        (side, device, params.get("percent").and_then(Value::as_f64))
    else {
        return Err(ApiError::new(
            "bad_params",
            "levels.set needs side (playback or recording), device and percent (0 to 100)",
            false,
        ));
    };
    if !(0.0..=100.0).contains(&percent) {
        return Err(ApiError::new(
            "bad_params",
            format!("percent is 0 to 100, not {percent}"),
            false,
        ));
    }
    let why = params
        .get("why")
        .and_then(Value::as_str)
        .unwrap_or("set from the panel");
    #[allow(clippy::cast_possible_truncation)]
    let volume = aether_volume::set_scalar(device, side.direction(), (percent / 100.0) as f32)
        .map_err(|error| {
            ApiError::new(
                "volume",
                format!(
                    "Windows' {} volume for {device} was not set: {error}",
                    side.word()
                ),
                matches!(error, aether_volume::Error::System(_)),
            )
        })?;
    let level = crate::levels::Level::from(volume);
    daemon.levels.read(side, device, level);
    let now = crate::control::methods::unix_ms(std::time::SystemTime::now());
    if let Err(error) = daemon.levels.remember(Some(side), now, why) {
        daemon.log.record(
            Level::Warn,
            "levels",
            &format!("the volumes were not saved: {error}"),
            "Idle",
        );
    }
    daemon.log.record(
        Level::Info,
        "levels",
        &format!(
            "Windows' {} volume for {device} set to {}, {why}",
            side.word(),
            level.shown()
        ),
        "Idle",
    );
    daemon.level_reads.soon();
    Ok(json!({ "level": level, "levels": daemon.levels.status() }))
}
