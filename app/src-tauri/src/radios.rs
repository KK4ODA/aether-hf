//! The radios beyond the first (ADR-0112 §2.5).
//!
//! One modem runs one radio. The first radio is the station this program always ran: its
//! settings in `station.toml`, its modem on 8515, its panel in the main window. Each radio
//! added in Setup gets a folder of its own (`radios/<id>/station.toml` beside the first's),
//! its own modem on its own ports (control 8525, 8535 …, host 8310, 8320 …, KISS 8110, 8120
//! …) and a window of its own, titled with its air and name. One start of the program starts
//! every radio; closing the main window closes them all, and closing a radio's own window
//! stops that radio's modem until the next start or until Setup opens it again.
//!
//! The list is `radios.json` beside the first radio's settings. The panel, which the modems
//! serve and which has no commands, asks through `panel-radios` events and hears `radios`.

use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter as _, Manager as _};

/// The first radio's control port unless its settings name another (`port.rs`).
pub const FIRST_PORT: u16 = 8515;
/// How far apart the radios' ports are.
const PORT_STEP: u16 = 10;
/// The most radios one program runs, the first included: ports 8515 to 8585, which the
/// panel's capability and the installer's stop list name (`capabilities/panel.json`,
/// `windows/hooks.nsh`).
pub const MOST: usize = 8;
/// What the panels hear: the list.
const EVENT: &str = "radios";
/// The label of an added radio's window, before its id.
pub const WINDOW_PREFIX: &str = "radio-";

/// A radio added in Setup, as `radios.json` keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Radio {
    /// Its folder's name and its window's: a number, never reused while the folder is there.
    pub id: String,
    /// What the operator calls it: the radio's model, usually.
    pub name: String,
    /// `hf` or `fm`.
    pub air: String,
    /// Its modem's control port.
    pub port: u16,
}

impl Radio {
    /// Its modem's control address.
    pub fn control(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }

    /// Its window's label.
    pub fn window(&self) -> String {
        format!("{WINDOW_PREFIX}{}", self.id)
    }

    /// Its window's title.
    pub fn title(&self) -> String {
        format!("Aether — {}, {}", air_word(&self.air), self.name)
    }
}

/// How a title names an air.
fn air_word(air: &str) -> &'static str {
    if air == "fm" { "FM" } else { "HF" }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct List {
    #[serde(default)]
    radios: Vec<Radio>,
}

/// The folder `radios.json` and `radios/` are in: the first radio's settings' folder.
pub fn home() -> Option<PathBuf> {
    crate::config_path().ok()?.parent().map(Path::to_path_buf)
}

/// The radios added, as `radios.json` lists them; none when it is missing or unreadable.
pub fn load(home: &Path) -> Vec<Radio> {
    std::fs::read_to_string(home.join("radios.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<List>(&text).ok())
        .map(|list| list.radios)
        .unwrap_or_default()
}

fn save(home: &Path, radios: &[Radio]) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&List {
        radios: radios.to_vec(),
    })
    .map_err(|e| e.to_string())?;
    let path = home.join("radios.json");
    let temporary = home.join("radios.json.new");
    std::fs::write(&temporary, text)
        .and_then(|()| std::fs::rename(&temporary, &path))
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// An added radio's settings.
pub fn config_of(home: &Path, id: &str) -> PathBuf {
    home.join("radios").join(id).join("station.toml")
}

/// The ports every radio's modem answers on, the first's included: what an update stops.
pub fn every_control() -> Vec<String> {
    let mut all = vec![crate::port::control()];
    if let Some(home) = home() {
        all.extend(load(&home).iter().map(Radio::control));
    }
    all
}

/// The lowest port of the step that no radio uses, past the first's, and the id the next
/// radio takes (one more than the highest id used, or found as a folder).
fn next_place(home: &Path, radios: &[Radio]) -> Option<(u16, String)> {
    let port = (1..MOST)
        .map(|n| FIRST_PORT + PORT_STEP * u16::try_from(n).unwrap_or(0))
        .find(|port| {
            radios.iter().all(|r| r.port != *port)
                && crate::port::port_of(&crate::port::control()) != Some(*port)
        })?;
    let mut id = 2;
    while radios.iter().any(|r| r.id == id.to_string())
        || home.join("radios").join(id.to_string()).exists()
    {
        id += 1;
    }
    Some((port, id.to_string()))
}

/// What the operator gave to add a radio.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Request {
    /// What to call it.
    #[serde(default)]
    pub name: String,
    /// `hf` or `fm`.
    #[serde(default)]
    pub air: String,
    /// The callsign it answers to.
    #[serde(default)]
    pub callsign: String,
    /// The sound card's input and output, by name; none leaves the default.
    #[serde(default)]
    pub input: Option<String>,
    #[serde(default)]
    pub output: Option<String>,
    /// `none` or `serial`.
    #[serde(default)]
    pub keying: String,
    /// The serial port, for serial keying.
    #[serde(default)]
    pub port: Option<String>,
    /// `rts` or `dtr`, for serial keying.
    #[serde(default)]
    pub line: Option<String>,
}

/// Why a request cannot be a radio, in the operator's words; none when it can.
pub fn refusal(request: &Request, radios: &[Radio]) -> Option<String> {
    let name = request.name.trim();
    if name.is_empty() {
        return Some("Give the radio a name: its model will do.".to_owned());
    }
    if name.chars().count() > 40 || name.chars().any(char::is_control) {
        return Some("A radio's name is one line of at most 40 characters.".to_owned());
    }
    if radios.iter().any(|r| r.name.eq_ignore_ascii_case(name)) {
        return Some(format!("A radio is already called {name}."));
    }
    if request.air != "hf" && request.air != "fm" {
        return Some("Choose HF or FM.".to_owned());
    }
    let call = request.callsign.trim();
    if !(3..=9).contains(&call.len())
        || !call
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '/')
        || !call.chars().any(|c| c.is_ascii_digit())
    {
        return Some(
            "The callsign is 3 to 9 letters, digits, - and /, such as KK4ODA or KK4ODA-2."
                .to_owned(),
        );
    }
    match request.keying.as_str() {
        "none" => {}
        "serial" => {
            if request.port.as_deref().is_none_or(|p| p.trim().is_empty()) {
                return Some("Name the serial port that keys the radio, such as COM5.".to_owned());
            }
            if !matches!(request.line.as_deref(), Some("rts" | "dtr")) {
                return Some("Choose RTS or DTR.".to_owned());
            }
        }
        _ => return Some("Choose how the radio is keyed.".to_owned()),
    }
    if radios.len() + 1 >= MOST {
        return Some(format!("Aether runs {MOST} radios at most."));
    }
    None
}

/// The settings a new radio starts from: what the operator gave, its own ports, everything
/// else the defaults. An FM radio checks no rules (the US profile has no 2 m or 70 cm band
/// yet: the operator checks them, as the FM sessions did); an HF radio is left to Setup's
/// rules, so it transmits nothing until they are set, as the first radio's first run.
pub fn settings(request: &Request, port: u16) -> String {
    let n = (port - FIRST_PORT) / PORT_STEP;
    let mut table = toml::Table::new();
    table.insert("schema_version".into(), 25.into());
    table.insert(
        "callsign".into(),
        request.callsign.trim().to_ascii_uppercase().into(),
    );
    let mut operator = toml::Table::new();
    operator.insert("rig".into(), request.name.trim().into());
    table.insert("operator".into(), operator.into());
    let mut audio = toml::Table::new();
    for (key, value) in [("input", &request.input), ("output", &request.output)] {
        if let Some(device) = value.as_deref().map(str::trim).filter(|d| !d.is_empty()) {
            audio.insert(key.into(), device.into());
        }
    }
    table.insert("audio".into(), audio.into());
    let mut ptt = toml::Table::new();
    if request.keying == "serial" {
        ptt.insert("kind".into(), "serial".into());
        ptt.insert(
            "port".into(),
            request.port.as_deref().unwrap_or_default().trim().into(),
        );
        ptt.insert(
            "line".into(),
            request.line.as_deref().unwrap_or("rts").into(),
        );
    } else {
        ptt.insert("kind".into(), "none".into());
    }
    table.insert("ptt".into(), ptt.into());
    let mut radio = toml::Table::new();
    radio.insert("air".into(), request.air.as_str().into());
    radio.insert("max_key_s".into(), 30.0.into());
    radio.insert("wait_for_clear".into(), true.into());
    table.insert("radio".into(), radio.into());
    let bind = |base: u16| format!("127.0.0.1:{}", base + PORT_STEP * n);
    let mut control = toml::Table::new();
    control.insert("enabled".into(), true.into());
    control.insert("bind".into(), format!("127.0.0.1:{port}").into());
    table.insert("control".into(), control.into());
    let mut host = toml::Table::new();
    host.insert("enabled".into(), false.into());
    host.insert("bind".into(), bind(8300).into());
    table.insert("host".into(), host.into());
    let mut kiss = toml::Table::new();
    kiss.insert("enabled".into(), false.into());
    kiss.insert("bind".into(), bind(8100).into());
    table.insert("kiss".into(), kiss.into());
    // the AGW port, served on the FM air only (ADR-0125 §8): AGWPE's 8000 up by ten a radio
    let mut agw = toml::Table::new();
    agw.insert("enabled".into(), false.into());
    agw.insert("bind".into(), bind(8000).into());
    table.insert("agw".into(), agw.into());
    if request.air == "fm" {
        let mut rules = toml::Table::new();
        rules.insert("profile".into(), "none".into());
        rules.insert("control".into(), "local".into());
        table.insert("regulatory".into(), rules.into());
    }
    format!(
        "# Written by Aether when this radio was added in Setup. Change it in this radio's own\n\
         # Setup, in its own window.\n{}",
        toml::to_string(&table).unwrap_or_default()
    )
}

/// A radio this program runs, with its modem.
struct Running {
    radio: Radio,
    child: Option<Child>,
    /// One answering on its port from this installation when the program started: stopped
    /// on close as a child is.
    adopted: bool,
}

/// Every added radio's modem.
pub struct Radios {
    running: Mutex<Vec<Running>>,
    /// The operator said to close although a radio's modem was busy.
    close_confirmed: Mutex<Vec<String>>,
    /// The program is ending: radio windows go without asking.
    ending: AtomicBool,
}

impl Radios {
    pub fn new() -> Self {
        Self {
            running: Mutex::new(Vec::new()),
            close_confirmed: Mutex::new(Vec::new()),
            ending: AtomicBool::new(false),
        }
    }

    fn radio_of_window(&self, label: &str) -> Option<Radio> {
        let running = self.running.lock().ok()?;
        running
            .iter()
            .find(|r| r.radio.window() == label)
            .map(|r| r.radio.clone())
    }

    /// The control address of the radio a window belongs to: an added radio's window or its
    /// signal window, else the first radio's.
    pub fn control_of(&self, label: &str) -> String {
        let owner = owner_of(label);
        self.radio_of_window(&owner)
            .map_or_else(crate::port::control, |r| r.control())
    }

    /// The controls of the radios whose modems run here.
    pub fn controls(&self) -> Vec<String> {
        self.running
            .lock()
            .map(|running| running.iter().map(|r| r.radio.control()).collect())
            .unwrap_or_default()
    }

    /// Whether the operator has said to close this radio's window whatever it interrupts, or
    /// the program is ending, or the modem is not this program's to stop.
    pub fn may_close(&self, label: &str) -> bool {
        if self.ending.load(Ordering::SeqCst) {
            return true;
        }
        if self
            .close_confirmed
            .lock()
            .is_ok_and(|said| said.iter().any(|l| l == label))
        {
            return true;
        }
        !self.running.lock().is_ok_and(|running| {
            running
                .iter()
                .any(|r| r.radio.window() == label && (r.child.is_some() || r.adopted))
        })
    }

    pub fn confirm_close(&self, label: &str) {
        if let Ok(mut said) = self.close_confirmed.lock() {
            said.push(label.to_owned());
        }
    }

    pub fn set_ending(&self) {
        self.ending.store(true, Ordering::SeqCst);
    }

    /// Stop one radio's modem: asked, waited for, killed only if it will not go (as the
    /// first radio's, `stop_daemon`).
    pub fn stop(&self, label: &str) {
        let taken = {
            let Ok(mut running) = self.running.lock() else {
                return;
            };
            running
                .iter_mut()
                .find(|r| r.radio.window() == label)
                .map(|r| {
                    (
                        r.radio.control(),
                        r.child.take(),
                        std::mem::take(&mut r.adopted),
                    )
                })
        };
        if let Ok(mut said) = self.close_confirmed.lock() {
            said.retain(|l| l != label);
        }
        if let Some((control, child, adopted)) = taken {
            stop_modem(&control, child, adopted);
        }
    }

    /// Stop every radio's modem, at once: each is asked, then each waited for.
    pub fn stop_all(&self) {
        let taken: Vec<(String, Option<Child>, bool)> = {
            let Ok(mut running) = self.running.lock() else {
                return;
            };
            running
                .iter_mut()
                .map(|r| {
                    (
                        r.radio.control(),
                        r.child.take(),
                        std::mem::take(&mut r.adopted),
                    )
                })
                .collect()
        };
        let handles: Vec<_> = taken
            .into_iter()
            .map(|(control, child, adopted)| {
                std::thread::spawn(move || stop_modem(&control, child, adopted))
            })
            .collect();
        for handle in handles {
            let _ = handle.join();
        }
    }
}

impl Default for Radios {
    fn default() -> Self {
        Self::new()
    }
}

/// The window a label belongs to: an added radio's signal window (`signal-<id>`) belongs to
/// that radio's window, the first's (`signal`) to `main`.
pub fn owner_of(label: &str) -> String {
    if label == crate::signal::WINDOW || label == crate::chat::WINDOW {
        return "main".to_owned();
    }
    label
        .strip_prefix("signal-")
        .or_else(|| label.strip_prefix("chat-"))
        .map_or_else(|| label.to_owned(), |id| format!("{WINDOW_PREFIX}{id}"))
}

/// The chat window of the window `owner`: `chat` for the first radio's, `chat-<id>` for an
/// added radio's.
pub fn chat_of(owner: &str) -> String {
    owner
        .strip_prefix(WINDOW_PREFIX)
        .map_or_else(|| crate::chat::WINDOW.to_owned(), |id| format!("chat-{id}"))
}

/// The signal window of the window `owner`.
pub fn signal_of(owner: &str) -> String {
    owner.strip_prefix(WINDOW_PREFIX).map_or_else(
        || crate::signal::WINDOW.to_owned(),
        |id| format!("signal-{id}"),
    )
}

fn stop_modem(control: &str, child: Option<Child>, adopted: bool) {
    let patience = Duration::from_secs(30);
    match child {
        Some(mut child) => {
            crate::ask_to_stop_at(control);
            let deadline = Instant::now() + patience;
            while Instant::now() < deadline {
                match child.try_wait() {
                    Ok(Some(_)) | Err(_) => return,
                    Ok(None) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        None if adopted => {
            crate::ask_to_stop_at(control);
            let deadline = Instant::now() + patience;
            while crate::reachable_at(control) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        None => {}
    }
}

/// Start a radio's modem, or adopt one of this installation's already on its port, and
/// open its window. Run off the main thread: starting waits for the modem to answer.
pub fn start(app: &AppHandle, radio: &Radio) {
    let Some(home) = home() else { return };
    let config = config_of(&home, &radio.id);
    let resources = app.state::<crate::Launch>().resources.clone();
    let control = radio.control();
    let already = app.state::<Radios>().running.lock().is_ok_and(|running| {
        running
            .iter()
            .any(|r| r.radio.id == radio.id && (r.child.is_some() || r.adopted))
    });
    if !already {
        let ours = crate::reachable_at(&control)
            && crate::daemon_status_at(&control)
                .and_then(|status| status["binary"].as_str().map(PathBuf::from))
                .is_some_and(|running| {
                    crate::daemon_path().is_ok_and(|binary| crate::same_file(&running, &binary))
                });
        let started = if ours {
            Ok(None)
        } else {
            crate::ensure_daemon_at(resources.as_deref(), &control, &config)
        };
        match started {
            Ok(child) => {
                if let Ok(mut running) = app.state::<Radios>().running.lock() {
                    running.retain(|r| r.radio.id != radio.id);
                    running.push(Running {
                        radio: radio.clone(),
                        adopted: child.is_none() && ours,
                        child,
                    });
                }
            }
            Err(message) => {
                crate::explain_titled(
                    app,
                    &format!("Aether could not start the modem of {}", radio.name),
                    &message,
                );
                return;
            }
        }
    }
    open_window(app, radio);
    tell_panels(app);
}

/// Open a radio's window on its modem's panel, or bring it forward.
fn open_window(app: &AppHandle, radio: &Radio) {
    let label = radio.window();
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let Ok(url) = format!("http://{}/", radio.control()).parse::<tauri::Url>() else {
        return;
    };
    let _ = crate::portable::place(tauri::WebviewWindowBuilder::new(
        app,
        &label,
        tauri::WebviewUrl::External(url),
    ))
    .title(radio.title())
    .inner_size(1280.0, 860.0)
    .min_inner_size(420.0, 200.0)
    .resizable(true)
    .theme(Some(tauri::Theme::Dark))
    .build();
}

/// Start every radio `radios.json` lists, each on a thread of its own.
pub fn start_all(app: &AppHandle) {
    let Some(home) = home() else { return };
    for radio in load(&home) {
        let app = app.clone();
        std::thread::spawn(move || start(&app, &radio));
    }
}

/// Tell every panel the list, and which radios' windows are open.
pub fn tell_panels(app: &AppHandle) {
    let radios = home().map(|home| load(&home)).unwrap_or_default();
    let listed: Vec<serde_json::Value> = radios
        .iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id,
                "name": r.name,
                "air": r.air,
                "port": r.port,
                "open": app.get_webview_window(&r.window()).is_some(),
                "folder": home().map(|h| config_of(&h, &r.id).display().to_string()),
            })
        })
        .collect();
    let _ = app.emit(
        EVENT,
        serde_json::json!({ "radios": listed, "most": MOST, "first_port": FIRST_PORT }),
    );
}

/// A panel's `panel-radios` event: `list`, `add`, `open` or `remove`.
pub fn heard(app: &AppHandle, payload: &str) {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(payload) else {
        return;
    };
    match value["action"].as_str() {
        Some("list") => tell_panels(app),
        Some("add") => {
            let request: Request =
                serde_json::from_value(value["radio"].clone()).unwrap_or_default();
            // the panel that asked is told how it went; the others hear the new list
            let from = value["window"].as_str().unwrap_or("main");
            let answer = match add(app, &request) {
                Ok(id) => serde_json::json!({ "added": id, "window": from }),
                Err(said) => serde_json::json!({ "refused": said, "window": from }),
            };
            let _ = app.emit(EVENT, answer);
        }
        Some("open") => {
            let Some(home) = home() else { return };
            let wanted = value["id"].as_str().unwrap_or_default();
            if let Some(radio) = load(&home).into_iter().find(|r| r.id == wanted) {
                let app = app.clone();
                std::thread::spawn(move || start(&app, &radio));
            }
        }
        Some("remove") => {
            let Some(home) = home() else { return };
            let wanted = value["id"].as_str().unwrap_or_default().to_owned();
            let mut radios = load(&home);
            let Some(radio) = radios.iter().find(|r| r.id == wanted).cloned() else {
                return;
            };
            radios.retain(|r| r.id != wanted);
            if save(&home, &radios).is_err() {
                return;
            }
            let app = app.clone();
            std::thread::spawn(move || {
                let label = radio.window();
                app.state::<Radios>().stop(&label);
                if let Some(window) = app.get_webview_window(&crate::radios::signal_of(&label)) {
                    let _ = window.destroy();
                }
                if let Some(window) = app.get_webview_window(&crate::radios::chat_of(&label)) {
                    let _ = window.destroy();
                }
                if let Some(window) = app.get_webview_window(&label) {
                    let _ = window.destroy();
                }
                if let Ok(mut running) = app.state::<Radios>().running.lock() {
                    running.retain(|r| r.radio.id != radio.id);
                }
                tell_panels(&app);
            });
        }
        _ => {}
    }
}

/// Add a radio: its settings written, the list saved, its modem started and its window
/// opened.
fn add(app: &AppHandle, request: &Request) -> Result<String, String> {
    let home = home().ok_or("Aether cannot find its settings folder.")?;
    let mut radios = load(&home);
    if let Some(said) = refusal(request, &radios) {
        return Err(said);
    }
    let (port, id) =
        next_place(&home, &radios).ok_or(format!("Aether runs {MOST} radios at most."))?;
    let config = config_of(&home, &id);
    if let Some(dir) = config.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    std::fs::write(&config, settings(request, port))
        .map_err(|e| format!("cannot write {}: {e}", config.display()))?;
    let radio = Radio {
        id,
        name: request.name.trim().to_owned(),
        air: request.air.clone(),
        port,
    };
    radios.push(radio.clone());
    save(&home, &radios)?;
    let app = app.clone();
    let id = radio.id.clone();
    std::thread::spawn(move || start(&app, &radio));
    Ok(id)
}

/// Keep an eye on the added radios' modems: started again when one asks to be, explained
/// when one stops on its own.
pub fn watch(app: AppHandle) {
    std::thread::Builder::new()
        .name("aether-radios-watch".to_owned())
        .spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let exited: Vec<(Radio, std::process::ExitStatus)> = {
                    let state = app.state::<Radios>();
                    let Ok(mut running) = state.running.lock() else {
                        return;
                    };
                    running
                        .iter_mut()
                        .filter_map(|r| {
                            let child = r.child.as_mut()?;
                            match child.try_wait() {
                                Ok(Some(status)) => {
                                    r.child = None;
                                    Some((r.radio.clone(), status))
                                }
                                _ => None,
                            }
                        })
                        .collect()
                };
                for (radio, status) in exited {
                    if status.code() == Some(crate::RESTART_EXIT_CODE) {
                        let app = app.clone();
                        std::thread::spawn(move || start(&app, &radio));
                    } else {
                        let said = home()
                            .map(|h| {
                                crate::tail_of(
                                    &crate::daemon_log_path(&config_of(&h, &radio.id)),
                                    12,
                                )
                            })
                            .unwrap_or_default();
                        crate::explain_titled(
                            &app,
                            &format!("Aether lost the modem of {}", radio.name),
                            &if said.is_empty() {
                                format!("The modem daemon stopped ({status}) without saying why.")
                            } else {
                                format!("The modem daemon stopped ({status}):\n\n{said}")
                            },
                        );
                    }
                }
            }
        })
        .ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(air: &str) -> Request {
        Request {
            name: "IC-9700".into(),
            air: air.into(),
            callsign: "kk4oda-2".into(),
            input: Some("USB Audio CODEC".into()),
            output: None,
            keying: "serial".into(),
            port: Some("COM13".into()),
            line: Some("rts".into()),
        }
    }

    #[test]
    fn a_new_radio_takes_the_next_ports_and_its_own_folder() {
        let dir = std::env::temp_dir().join(format!("aether-radios-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        assert_eq!(next_place(&dir, &[]), Some((8525, "2".to_owned())));
        let one = Radio {
            id: "2".into(),
            name: "IC-9700".into(),
            air: "fm".into(),
            port: 8525,
        };
        assert_eq!(
            next_place(&dir, std::slice::from_ref(&one)),
            Some((8535, "3".to_owned()))
        );
        // a folder left by a removed radio is not reused
        std::fs::create_dir_all(dir.join("radios").join("3")).expect("dir");
        assert_eq!(next_place(&dir, &[one]), Some((8535, "4".to_owned())));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_new_radios_settings_are_its_own_and_load_in_the_daemon() {
        let text = settings(&asked("fm"), 8535);
        let table: toml::Table = toml::from_str(&text).expect("toml");
        assert_eq!(table["callsign"].as_str(), Some("KK4ODA-2"));
        assert_eq!(table["radio"]["air"].as_str(), Some("fm"));
        assert_eq!(table["control"]["bind"].as_str(), Some("127.0.0.1:8535"));
        assert_eq!(table["host"]["bind"].as_str(), Some("127.0.0.1:8320"));
        assert_eq!(table["kiss"]["bind"].as_str(), Some("127.0.0.1:8120"));
        assert_eq!(table["agw"]["bind"].as_str(), Some("127.0.0.1:8020"));
        assert_eq!(table["ptt"]["kind"].as_str(), Some("serial"));
        assert_eq!(table["regulatory"]["profile"].as_str(), Some("none"));
        assert!(table["audio"].get("output").is_none());
        let hf: toml::Table = toml::from_str(&settings(&asked("hf"), 8525)).expect("toml");
        assert!(hf.get("regulatory").is_none());
        // the schema the daemon of this build writes
        let daemon = include_str!("../../../core/aetherd/src/config.rs");
        assert!(daemon.contains(&format!(
            "pub const SCHEMA_VERSION: u32 = {};",
            table["schema_version"].as_integer().expect("schema")
        )));
    }

    #[test]
    fn a_request_is_refused_in_the_operators_words() {
        assert_eq!(refusal(&asked("fm"), &[]), None);
        let nameless = Request {
            name: " ".into(),
            ..asked("fm")
        };
        assert!(refusal(&nameless, &[]).is_some_and(|s| s.contains("name")));
        let airless = Request {
            air: "vhf".into(),
            ..asked("fm")
        };
        assert!(refusal(&airless, &[]).is_some());
        let portless = Request {
            port: None,
            ..asked("fm")
        };
        assert!(refusal(&portless, &[]).is_some_and(|s| s.contains("serial port")));
        let full: Vec<Radio> = (2..9)
            .map(|n| Radio {
                id: n.to_string(),
                name: format!("r{n}"),
                air: "hf".into(),
                port: 8515 + 10 * (n - 1),
            })
            .collect();
        assert!(refusal(&asked("fm"), &full).is_some_and(|s| s.contains("at most")));
    }

    #[test]
    fn a_signal_window_belongs_to_its_radios_window() {
        assert_eq!(owner_of("signal"), "main");
        assert_eq!(owner_of("signal-3"), "radio-3");
        assert_eq!(owner_of("radio-3"), "radio-3");
        assert_eq!(owner_of("main"), "main");
        assert_eq!(signal_of("main"), "signal");
        assert_eq!(signal_of("radio-3"), "signal-3");
        assert_eq!(owner_of("chat"), "main");
        assert_eq!(owner_of("chat-3"), "radio-3");
        assert_eq!(chat_of("main"), "chat");
        assert_eq!(chat_of("radio-3"), "chat-3");
    }

    #[test]
    fn the_ports_fit_what_the_panel_and_the_installer_allow() {
        let last = FIRST_PORT + PORT_STEP * u16::try_from(MOST - 1).expect("small");
        let capability = include_str!("../capabilities/panel.json");
        assert!(capability.contains(&format!("http://127.0.0.1:{last}/*")));
        let hooks = include_str!("../windows/hooks.nsh");
        // the range goes on past the radios to the ports a moved first radio takes (`port.rs`)
        assert!(hooks.contains("[8525-8695:10]") && last < 8695);
    }
}
