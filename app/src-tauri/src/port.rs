// SPDX-License-Identifier: MIT OR Apache-2.0
//! The first radio's control port: where its modem listens and its window loads the panel from.
//!
//! It is 8515 unless `station.toml` says otherwise in `[control] bind`. Before issue #82 the
//! shell always used 8515, so a station whose settings named another port started its modem
//! there and waited for it on 8515. And a station where another program held 8515 (ARDOP's
//! ardopcf and ardop2 use it by default) could not start at all: the operator was told to move
//! the other program. Now the window follows the settings, and when another program holds the
//! port the shell offers a free one and writes it into the settings (`offer`).

use std::fmt::Write as _;
use std::net::TcpListener;
use std::path::Path;

use tauri::{Manager as _, WebviewUrl};
use tauri_plugin_dialog::{DialogExt as _, MessageDialogButtons, MessageDialogKind};

use crate::{CONTROL, Daemon, Launch};

/// The panel's capability, whose list of addresses names 8515 to 8585 only: a modem moved
/// elsewhere gets a copy of it naming its own port (`allow_panel_at`).
const PANEL_CAPABILITY: &str = include_str!("../capabilities/panel.json");

/// The ports offered in place of a held 8515: past the radios added in Setup (8525 to 8585),
/// on the same step of ten, each with its RPMI port 85 above (ADR-0153) clear of `RadioPost`'s
/// panels and local link (8620 to 8623). The installer's hooks ask each of them to stop
/// before an update (`windows/hooks.nsh`).
const OFFERED: [u16; 11] = [
    8595, 8605, 8615, 8625, 8635, 8645, 8655, 8665, 8675, 8685, 8695,
];

/// The RPMI port's distance above the control port (ADR-0153).
const RPMI_ABOVE: u16 = 85;

/// The first radio's control address: `127.0.0.1` and the port `[control] bind` names in its
/// settings, else `CONTROL`. The shell reaches a modem bound to every interface on loopback.
pub(crate) fn control() -> String {
    crate::config_path()
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|text| bound_port(&text))
        .map_or_else(|| CONTROL.to_owned(), |port| format!("127.0.0.1:{port}"))
}

/// The port of `[control] bind` in a settings file's text, if it names one.
pub(crate) fn bound_port(text: &str) -> Option<u16> {
    let table: toml::Table = toml::from_str(text).ok()?;
    let bind = table.get("control")?.get("bind")?.as_str()?;
    bind.rsplit(':').next()?.parse().ok()
}

/// The port of a control address such as `127.0.0.1:8515`.
pub(crate) fn port_of(control: &str) -> Option<u16> {
    control.rsplit(':').next()?.parse().ok()
}

/// The settings' text with `[control] bind` on `port`, everything else as it was (comments
/// included, which a TOML round trip would drop). The address part of a bind already there is
/// kept: a station served to its network stays so.
pub(crate) fn with_port(text: &str, port: u16) -> Result<String, String> {
    let mut out = String::with_capacity(text.len() + 40);
    let mut in_control = false;
    let mut placed = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            // leaving [control] without a bind: put one at its end
            if in_control && !placed {
                let _ = writeln!(out, "bind = \"127.0.0.1:{port}\"");
                placed = true;
            }
            in_control = trimmed.split('#').next().unwrap_or_default().trim() == "[control]";
        } else if in_control && !placed && is_bind(trimmed) {
            let indent = &line[..line.len() - line.trim_start().len()];
            let host = toml::from_str::<toml::Table>(trimmed)
                .ok()
                .and_then(|t| t.get("bind")?.as_str().map(str::to_owned))
                .and_then(|bind| bind.rsplit_once(':').map(|(host, _)| host.to_owned()))
                .unwrap_or_else(|| "127.0.0.1".to_owned());
            let end = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            let _ = write!(out, "{indent}bind = \"{host}:{port}\"{end}");
            placed = true;
            continue;
        }
        out.push_str(line);
    }
    if !placed {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        if in_control {
            let _ = writeln!(out, "bind = \"127.0.0.1:{port}\"");
        } else {
            let _ = write!(out, "\n[control]\nbind = \"127.0.0.1:{port}\"\n");
        }
    }
    if bound_port(&out) == Some(port) {
        Ok(out)
    } else {
        Err("the settings file could not be read as TOML, so its port was left alone".to_owned())
    }
}

/// Whether a trimmed line sets `bind`.
fn is_bind(trimmed: &str) -> bool {
    trimmed
        .strip_prefix("bind")
        .is_some_and(|rest| rest.trim_start().starts_with('='))
}

/// The first offered port that is free on loopback, its RPMI port too.
pub(crate) fn free_port() -> Option<u16> {
    OFFERED.into_iter().find(|&port| {
        let free = |p: u16| TcpListener::bind(("127.0.0.1", p)).is_ok();
        free(port) && free(port + RPMI_ABOVE)
    })
}

/// Let the panel served at `port` reach the shell as the panel's capability lets 8515's: a
/// copy of it naming that port. Nothing to do for a port the capability already names.
pub(crate) fn allow_panel_at(app: &tauri::AppHandle, port: u16) {
    if (crate::radios::FIRST_PORT..=8585).contains(&port) && port % 10 == 5 {
        return;
    }
    let Ok(mut capability) = serde_json::from_str::<serde_json::Value>(PANEL_CAPABILITY) else {
        return;
    };
    capability["identifier"] = format!("panel-{port}").into();
    capability["remote"]["urls"] = serde_json::json!([
        format!("http://127.0.0.1:{port}/*"),
        format!("http://localhost:{port}/*"),
    ]);
    capability["windows"] = serde_json::json!(["main", "signal", "chat"]);
    if let Err(error) = app.add_capability(capability.to_string()) {
        eprintln!("aether: the panel on port {port} cannot reach the shell: {error}");
    }
}

/// The panel's address for a control address.
pub(crate) fn panel_url(control: &str) -> Option<tauri::Url> {
    format!("http://{control}/").parse().ok()
}

/// What the dialog says when another program holds the first radio's port and `free` is free.
pub(crate) fn offer_text(held: u16, free: u16) -> String {
    format!(
        "Port {held} on this computer is in use by another program, so Aether's modem cannot \
         start there. ARDOP (ardopcf and ardop2) uses port 8515 by default.\n\n\
         Aether can use port {free} instead. It will write that into its settings and use it \
         from now on. A program that reaches Aether by its port needs the new one too: in \
         RadioPost, set Setup's Modem to ws://127.0.0.1:{free}/v1. Its RPMI port moves to {rpmi}.",
        rpmi = free + RPMI_ABOVE,
    )
}

/// At start, when another program holds the first radio's port: offer a free one, and on a
/// yes write it into the settings, start the modem there and load the panel from it. Answers
/// whether it offered (when it did not, the caller shows its error as before).
pub(crate) fn offer(app: &tauri::AppHandle, message: &str) -> bool {
    let control = control();
    if *message != crate::port_taken(&control) {
        return false;
    }
    let (Some(held), Some(free)) = (port_of(&control), free_port()) else {
        return false;
    };
    let handle = app.clone();
    app.dialog()
        .message(offer_text(held, free))
        .title("Another program holds Aether's port")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            format!("Use port {free}"),
            "Not now".to_owned(),
        ))
        .show(move |yes| {
            if yes {
                std::thread::spawn(move || move_to(&handle, free));
            }
        });
    true
}

/// Write `port` into the settings, start the modem there and show its panel.
fn move_to(app: &tauri::AppHandle, port: u16) {
    let written = crate::config_path().and_then(|config| write_port(&config, port));
    if let Err(message) = written {
        crate::explain_titled(app, "Aether could not change its port", &message);
        return;
    }
    let control = format!("127.0.0.1:{port}");
    let resources = app.state::<Launch>().resources.clone();
    let config = match crate::config_path() {
        Ok(config) => config,
        Err(message) => {
            crate::explain_titled(app, "Aether could not start the modem", &message);
            return;
        }
    };
    match crate::ensure_daemon_at(resources.as_deref(), &control, &config) {
        Ok(child) => {
            let daemon = app.state::<Daemon>();
            match child {
                Some(child) => {
                    if let Ok(mut slot) = daemon.child.lock() {
                        *slot = Some(child);
                    }
                }
                None => daemon
                    .adopted
                    .store(true, std::sync::atomic::Ordering::SeqCst),
            }
            allow_panel_at(app, port);
            if let (Some(window), Some(url)) = (app.get_webview_window("main"), panel_url(&control))
            {
                let _ = window.navigate(url);
            }
        }
        Err(message) => crate::explain_titled(app, "Aether could not start the modem", &message),
    }
}

/// Put `port` into the settings at `config`.
fn write_port(config: &Path, port: u16) -> Result<(), String> {
    let text = std::fs::read_to_string(config).unwrap_or_default();
    let changed = with_port(&text, port)?;
    std::fs::write(config, changed).map_err(|e| format!("cannot write {}: {e}", config.display()))
}

/// The main window's address in the configuration, moved to the settings' port.
pub(crate) fn point_main_window(windows: &mut [tauri::utils::config::WindowConfig], control: &str) {
    let Some(url) = panel_url(control) else {
        return;
    };
    for window in windows.iter_mut().filter(|w| w.label == "main") {
        window.url = WebviewUrl::External(url.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bind_already_there_takes_the_new_port_and_keeps_its_address_and_comments() {
        let text = "# my station\n[control]\n# where the panel is\nbind = \"0.0.0.0:8515\"\ntoken = \"x\"\n\n[radio]\nbandwidth = 2300\n";
        let moved = with_port(text, 8595).expect("moved");
        assert_eq!(
            moved,
            "# my station\n[control]\n# where the panel is\nbind = \"0.0.0.0:8595\"\ntoken = \"x\"\n\n[radio]\nbandwidth = 2300\n"
        );
    }

    #[test]
    fn a_control_section_without_a_bind_gets_one_before_the_next_section() {
        let text = "[control]\ntoken = \"x\"\n[radio]\nbandwidth = 500\n";
        let moved = with_port(text, 8605).expect("moved");
        assert_eq!(bound_port(&moved), Some(8605));
        assert!(moved.contains("[radio]\nbandwidth = 500\n"));
        let table: toml::Table = toml::from_str(&moved).expect("toml");
        assert_eq!(table["control"]["token"].as_str(), Some("x"));
    }

    #[test]
    fn settings_without_a_control_section_gain_one_and_crlf_lines_stay() {
        let text = "[radio]\r\nbandwidth = 500\r\n";
        let moved = with_port(text, 8595).expect("moved");
        assert!(moved.starts_with("[radio]\r\nbandwidth = 500\r\n"));
        assert_eq!(bound_port(&moved), Some(8595));
        assert_eq!(bound_port(&with_port("", 8595).expect("moved")), Some(8595));
    }

    #[test]
    fn settings_that_are_not_toml_are_left_alone() {
        assert!(with_port("[control\nbind = 8515", 8595).is_err());
    }

    #[test]
    fn a_bind_names_the_port_and_its_absence_names_none() {
        assert_eq!(
            bound_port("[control]\nbind = \"127.0.0.1:8595\"\n"),
            Some(8595)
        );
        assert_eq!(bound_port("[radio]\nbandwidth = 500\n"), None);
        assert_eq!(port_of("127.0.0.1:8515"), Some(8515));
    }

    #[test]
    fn the_ports_offered_keep_clear_of_the_radios_and_radiopost() {
        for port in OFFERED {
            assert!(port > 8585, "{port} is a radio's");
            assert_eq!(port % 10, 5);
            for p in [port, port + RPMI_ABOVE] {
                assert!(!(8620..=8623).contains(&p), "{p} is RadioPost's");
            }
        }
        // the installer asks these to stop before an update (hooks.nsh)
        let hooks = include_str!("../windows/hooks.nsh");
        assert!(hooks.contains("[8525-8695:10]"));
    }

    #[test]
    fn the_offer_names_the_new_port_for_radiopost() {
        let said = offer_text(8515, 8595);
        assert!(said.starts_with("Port 8515 on this computer is in use by another program"));
        assert!(said.contains("ws://127.0.0.1:8595/v1"));
        assert!(said.contains("RPMI port moves to 8680"));
    }

    #[test]
    fn the_panel_capability_copy_parses() {
        let capability: serde_json::Value =
            serde_json::from_str(PANEL_CAPABILITY).expect("panel.json");
        assert!(capability["remote"]["urls"].is_array());
        assert!(capability["permissions"].is_array());
    }
}
