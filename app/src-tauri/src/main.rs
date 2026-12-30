//! The Aether desktop shell.
//!
//! A window around the station panel, and a supervisor for the daemon underneath it. The
//! panel itself is in `app/ui` and is the same files `aetherd` serves to a browser
//! (ADR-0001 §3, ADR-0005); this shell exists so a desktop user has one thing to install and
//! one thing to double-click, rather than a daemon to start and a browser to point at it.
//!
//! # What it does with the daemon
//!
//! It starts `aetherd` as a child process, waits for the control port to answer, and then
//! loads the panel from it. On the way out it asks the daemon to stop and waits for it —
//! which is the whole reason the shell supervises rather than merely launches. `aetherd`
//! releases the transmitter when it is asked to stop, and a shell that closed its window
//! while leaving an orphan behind could leave a radio keyed with nothing on screen to say so.
//!
//! If a daemon is already listening, the shell attaches to that one instead of starting a
//! second. Two modems on one sound card is not a situation to invent behaviour for.
//!
//! While the window is open the shell watches the daemon it started. A daemon that exits
//! asking to be started again (status 75, which is how the panel applies a setting that
//! needs a restart) is started again on the file it just wrote; one that stops for any other
//! reason is explained on screen, because the panel would otherwise sit at "not connected"
//! with the reason written in a log nobody is looking at.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod aside;
mod chat;
mod close;
mod logs;
mod port;
mod portable;
mod radios;
mod signal;
mod stand_in;
mod update;

use std::{
    net::TcpStream,
    path::PathBuf,
    process::{Child, Command},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use tauri::{
    Emitter as _, Listener as _, Manager as _,
    menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder},
};
use tauri_plugin_dialog::{DialogExt as _, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_opener::OpenerExt as _;
use tauri_plugin_window_state::StateFlags;

/// Where the daemon listens unless its settings say otherwise: the first radio's address is
/// `port::control()`, which reads `[control] bind` (issue #82).
pub(crate) const CONTROL: &str = "127.0.0.1:8515";

/// How long to wait for a freshly started daemon to answer before giving up on it.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);

/// How long to let the daemon stop before killing it: time to end a session on the air
/// first — a DISC, the other station's answer and both closing identifiers, 22 seconds at most
/// (`WIND_DOWN` in `aetherd`) — and then release the radio.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(30);

/// The exit status with which the daemon asks to be started again (`RESTART_EXIT_CODE` in
/// `aetherd`; `EX_TEMPFAIL`). Any other exit is a stop, or a failure.
pub(crate) const RESTART_EXIT_CODE: i32 = 75;

/// How often the supervisor looks at the daemon it started.
const WATCH_INTERVAL: Duration = Duration::from_millis(250);

/// How often it looks at a daemon it adopted. That one is no child and cannot be waited on:
/// its control port is what there is to look at, and a busy machine may take a moment to
/// answer, so it is gone only when two looks this far apart both find the port shut.
const ADOPTED_INTERVAL: Duration = Duration::from_secs(1);

/// What the daemon writes on its way out when it asks to be started again (`run` in
/// `aetherd`'s `main.rs`, beside `RESTART_EXIT_CODE`): an adopted daemon's exit status is
/// nobody's to read, so its last words say which kind of exit it was.
const RESTART_SAID: &str = "stopping to be started again";

/// The daemon this shell is responsible for.
///
/// Usually one it started. Failing that, one it found listening that runs from this same
/// installation — left behind by a shell that was killed, or by an installer's relaunch —
/// which it *adopts*: stopped on close and before an installer, exactly as if it had been
/// started here. A daemon from anywhere else (a gateway service, a checkout) is attached
/// to and left alone.
pub struct Daemon {
    child: Mutex<Option<Child>>,
    adopted: AtomicBool,
    /// The operator has said to close although the modem was busy (or it was not): the
    /// next close request of the main window goes through.
    close_confirmed: AtomicBool,
}

impl Daemon {
    /// Whether closing the window stops this daemon: one started here, or adopted. One
    /// attached to — a gateway service, a checkout — runs on, and closing interrupts
    /// nothing of it.
    fn owned(&self) -> bool {
        self.adopted.load(Ordering::SeqCst) || self.child.lock().is_ok_and(|slot| slot.is_some())
    }
}

/// What the daemon needs to be started, kept so it can be started again.
pub(crate) struct Launch {
    pub(crate) resources: Option<PathBuf>,
}

/// Why the daemon could not be started, if it could not.
struct StartupError(Option<String>);

/// A second start — `VarAC` or Winlink Express launching the modem path while the station runs
/// — brings up the window already there, rather than a second one on the same modem.
fn bring_up_the_window(app: &tauri::AppHandle, _args: Vec<String>, _cwd: String) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// The daemon this window looks after: one it started, or why it could not, or — whether it
/// adopted — one already listening that runs from this installation. That one is ours to look
/// after too: the first two updates after a relaunch both failed on a daemon nobody owned.
fn start_or_adopt(resources: Option<&std::path::Path>) -> (Option<Child>, Option<String>, bool) {
    let (started, failure) = match ensure_daemon(resources) {
        Ok(child) => (child, None),
        Err(message) => {
            eprintln!("aether: {message}");
            (None, Some(message))
        }
    };
    let adopted = started.is_none()
        && failure.is_none()
        && daemon_binary_on_port()
            .is_some_and(|running| daemon_path().is_ok_and(|ours| same_file(&running, &ours)));
    (started, failure, adopted)
}

#[allow(clippy::too_many_lines)] // the builder chain reads in one place
fn main() {
    // started by a host program as its VARA program, this is the process it watches and kills,
    // and nothing of Aether's (`stand_in.rs`)
    if stand_in::stood_in(reachable, said_it_restarts) {
        return;
    }
    let mut context = tauri::generate_context!();
    aside::clear_beside_program();
    // run from a stick, the panel's window is made in `setup` with its browser data on the
    // stick (`portable.rs`): one made from the configuration would keep it in LocalAppData
    if portable::is_portable() {
        for window in &mut context.config_mut().app.windows {
            window.create = false;
        }
    }
    // the panel is loaded from the port the settings name (issue #82)
    port::point_main_window(&mut context.config_mut().app.windows, &port::control());
    let windows = context.config().app.windows.clone();
    // Where the bundler put the panel: beside the binary on Windows, under /usr/lib on a
    // Debian package, inside the mounted image for an AppImage. Tauri's own resolver knows
    // every layout it produces, which is the reason to ask it rather than guess.
    let resources =
        tauri::utils::platform::resource_dir(context.package_info(), &tauri::Env::default()).ok();
    let launch = Launch {
        resources: resources.clone(),
    };
    let (started, failure, adopted) = start_or_adopt(resources.as_deref());
    // a stick is refreshed from the computer it was made on, never updated by itself
    let check_on_start = !portable::is_portable()
        && config_path().is_ok_and(|path| update::preferences(&path).check);
    let updater = update::Updater::new(
        config_path().ok(),
        &context.package_info().version.to_string(),
    );

    let builder = tauri::Builder::default()
        // first, as the plugin requires
        .plugin(tauri_plugin_single_instance::init(bring_up_the_window))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    // Where the operator left the panel's window, and the undocked card's, comes back at the
    // next start, so Aether arranged once beside RadioPost's windows opens that way again
    // (KK4ODA, 2026-11-14); a place on a screen no longer there is left to the system. The
    // panel sizes its own window, one size a view (`app.js`), so the place and a maximized
    // window are all the shell keeps. The updates window opens centred. Run from a stick
    // there is none of it: the plugin keeps its file in the user's roaming AppData, which
    // nothing can move, and a stick leaves nothing on the laptop.
    let builder = if portable::is_portable() {
        builder
    } else {
        builder.plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::POSITION | StateFlags::MAXIMIZED)
                .with_denylist(&[update::WINDOW])
                .build(),
        )
    };
    builder
        .manage(Daemon {
            child: Mutex::new(started),
            adopted: AtomicBool::new(adopted),
            close_confirmed: AtomicBool::new(false),
        })
        .manage(StartupError(failure))
        .manage(radios::Radios::new())
        .manage(launch)
        .manage(updater)
        .invoke_handler(tauri::generate_handler![
            update::update_view,
            update::update_check,
            update::update_install,
            update::update_restart,
            update::update_close,
            update::update_open,
            update::update_restore,
        ])
        .setup(move |app| {
            if portable::is_portable() {
                for window in &windows {
                    portable::place(tauri::WebviewWindowBuilder::from_config(app, window)?)
                        .build()?;
                }
            }
            if let Some(port) = port::port_of(&port::control()) {
                port::allow_panel_at(app.handle(), port);
            }
            install_menu(app)?;
            listen_to_panel(app);
            watch_daemon(app.handle().clone());
            // the radios added in Setup, each with its modem and window (ADR-0112 §2.5)
            radios::watch(app.handle().clone());
            radios::start_all(app.handle());
            // A packaged build has no terminal, so a daemon that would not start has to be
            // explained on screen: the panel would otherwise sit at "not connected" for ever,
            // with the reason — a sound card at the wrong rate, a serial port that is held —
            // written somewhere nobody is looking.
            let failure = app.state::<StartupError>().0.clone();
            if failure
                .as_deref()
                .is_some_and(|m| port::offer(app.handle(), m))
            {
                // another program holds the port, and a free one is offered in its place
            } else if let Some(message) = &failure {
                // going back is the wrong advice when the settings are a newer version's:
                // that is what going back did (beta.56 to beta.52, 2026-09-25)
                let hint = if message.contains("in use by another program") {
                    "On Linux, `ss -ltnp` lists which program holds each port."
                } else if message.contains("written by a newer aetherd") {
                    "Your settings were written by a newer version of Aether than this one. \
                     Install that version again: Help > Releases on GitHub."
                } else {
                    "If this began after an update, Help > Restore the previous version goes \
                     back."
                };
                app.dialog()
                    .message(format!("{message}\n\n{hint}"))
                    .title("Aether could not start the modem")
                    .kind(MessageDialogKind::Error)
                    .show(|_| {});
            } else if update::after_start(app.handle()) {
                // the previous start installed something, and the window is saying how
                // that went; a second window offering the next one can wait for the menu
            } else if check_on_start {
                // quietly: a start with nothing newer should look like nothing happened
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(update::check(handle, true));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // the chat window going, however it went, docks the chat again
            if chat::is_chat(window.label()) {
                if matches!(event, tauri::WindowEvent::Destroyed) {
                    chat::tell_panel(
                        window.app_handle(),
                        &radios::owner_of(window.label()),
                        false,
                    );
                }
                return;
            }
            // the undocked card going, however it went, puts it back in the panel
            if signal::is_signal(window.label()) {
                if matches!(event, tauri::WindowEvent::Destroyed) {
                    signal::tell_panel(
                        window.app_handle(),
                        &radios::owner_of(window.label()),
                        false,
                    );
                }
                return;
            }
            // a radio added in Setup: its window closing stops its modem
            if window.label().starts_with(radios::WINDOW_PREFIX) {
                radio_window_event(window, event);
                return;
            }
            // the panel's window closing is the shell closing; the updater's is not
            if window.label() != "main" {
                return;
            }
            match event {
                // closing stops the modem: ask first when that interrupts something
                tauri::WindowEvent::CloseRequested { api, .. } => {
                    let daemon = window.state::<Daemon>();
                    if daemon.close_confirmed.load(Ordering::SeqCst) || !daemon.owned() {
                        return;
                    }
                    api.prevent_close();
                    let window = window.clone();
                    std::thread::spawn(move || confirm_close(&window));
                }
                tauri::WindowEvent::Destroyed => {
                    // the card's window goes with the panel's, or the shell would outlive it
                    signal::close(window.app_handle(), "main");
                    chat::close(window.app_handle(), "main");
                    // and every radio's with it: the main window is the program
                    let app = window.app_handle();
                    let radios = app.state::<radios::Radios>();
                    radios.set_ending();
                    for (label, other) in app.webview_windows() {
                        if label.starts_with(radios::WINDOW_PREFIX)
                            || signal::is_signal(&label)
                            || chat::is_chat(&label)
                        {
                            let _ = other.destroy();
                        }
                    }
                    let first = std::thread::spawn({
                        let app = app.clone();
                        move || stop_daemon(&app.state::<Daemon>())
                    });
                    radios.stop_all();
                    let _ = first.join();
                }
                _ => {}
            }
        })
        .build(context)
        .expect("the desktop shell could not start")
        .run(|app, event| stop_on_exit(app, &event));
}

/// Stop the modem when the program ends without its window closing.
///
/// Windows ending the program arrives as an exit with no window closed: tao raises it on
/// `WM_ENDSESSION`, which the Restart Manager sends for an installer (`windows/hooks.nsh`)
/// and Windows at a shutdown or a sign-out. The modem stops first, as on any close; after the
/// window's own close it has stopped already and this does nothing.
fn stop_on_exit(app: &tauri::AppHandle, event: &tauri::RunEvent) {
    if matches!(event, tauri::RunEvent::Exit) {
        app.state::<radios::Radios>().stop_all();
        stop_daemon(&app.state::<Daemon>());
    }
}

/// An added radio's window: closing it asks first when it would interrupt something on the
/// air, and stops that radio's modem once it has gone.
fn radio_window_event(window: &tauri::Window, event: &tauri::WindowEvent) {
    let label = window.label().to_owned();
    match event {
        tauri::WindowEvent::CloseRequested { api, .. } => {
            let radios = window.state::<radios::Radios>();
            if radios.may_close(&label) {
                return;
            }
            api.prevent_close();
            let window = window.clone();
            std::thread::spawn(move || {
                let control = window.state::<radios::Radios>().control_of(window.label());
                let interrupted = daemon_status_at(&control)
                    .map(|status| close::interruptions(&status))
                    .unwrap_or_default();
                let close_now = |window: &tauri::Window| {
                    window
                        .state::<radios::Radios>()
                        .confirm_close(window.label());
                    let _ = window.close();
                };
                if interrupted.is_empty() {
                    close_now(&window);
                    return;
                }
                let target = window.clone();
                window
                    .dialog()
                    .message(close::message(&interrupted))
                    .title(format!(
                        "Close {}?",
                        window.title().unwrap_or_else(|_| "this radio".to_owned())
                    ))
                    .kind(MessageDialogKind::Warning)
                    .buttons(MessageDialogButtons::OkCancelCustom(
                        "Close anyway".to_owned(),
                        "Keep running".to_owned(),
                    ))
                    .parent(&window)
                    .show(move |close| {
                        if close {
                            close_now(&target);
                        }
                    });
            });
        }
        tauri::WindowEvent::Destroyed => {
            let app = window.app_handle().clone();
            signal::close(&app, &label);
            chat::close(&app, &label);
            std::thread::spawn(move || {
                app.state::<radios::Radios>().stop(&label);
                radios::tell_panels(&app);
            });
        }
        _ => {}
    }
}

/// What the panel asks of the shell. It is served by the daemon and has no commands, so it
/// asks through events (`capabilities/panel.json` grants it events and nothing else it could
/// act with): its About card wants the updater's view and a check — the Help menu's own —
/// and its signal-analysis card wants a window of its own, and back.
fn listen_to_panel(app: &tauri::App) {
    let handle = app.handle().clone();
    app.listen_any("panel-update", move |event| {
        match action_of(event.payload()).as_deref() {
            Some("check") => {
                tauri::async_runtime::spawn(update::check(handle.clone(), false));
            }
            Some("view") => update::tell_panel(&handle),
            _ => {}
        }
    });
    let handle = app.handle().clone();
    app.listen_any("panel-signal", move |event| {
        // the window that asked: a panel says its own label, and an older one is the first
        // radio's
        let owner = radios::owner_of(&window_of(event.payload()));
        match action_of(event.payload()).as_deref() {
            // built off the event's thread, as the updater's window is: a window made inside
            // a handler the main thread is waiting on can hang on Windows
            Some("undock") => {
                let handle = handle.clone();
                let control = handle.state::<radios::Radios>().control_of(&owner);
                tauri::async_runtime::spawn(async move { signal::open(&handle, &owner, &control) });
            }
            Some("dock") => signal::close(&handle, &owner),
            Some("state") => {
                signal::tell_panel(&handle, &owner, signal::is_open(&handle, &owner));
            }
            _ => {}
        }
    });
    let handle = app.handle().clone();
    app.listen_any("panel-chat", move |event| {
        // the chat's own window: the same asks as the signal card's
        let owner = radios::owner_of(&window_of(event.payload()));
        match action_of(event.payload()).as_deref() {
            Some("undock") => {
                let handle = handle.clone();
                let control = handle.state::<radios::Radios>().control_of(&owner);
                tauri::async_runtime::spawn(async move { chat::open(&handle, &owner, &control) });
            }
            Some("dock") => chat::close(&handle, &owner),
            Some("state") => chat::tell_panel(&handle, &owner, chat::is_open(&handle, &owner)),
            _ => {}
        }
    });
    let handle = app.handle().clone();
    app.listen_any("panel-radios", move |event| {
        radios::heard(&handle, event.payload());
    });
}

/// The window a panel's event says it came from, `main` when it does not say.
fn window_of(payload: &str) -> String {
    serde_json::from_str::<serde_json::Value>(payload)
        .ok()
        .and_then(|value| value.get("window")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| "main".to_owned())
}

/// The `action` a panel's event names, from its JSON payload.
fn action_of(payload: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(payload).ok()?;
    value.get("action")?.as_str().map(str::to_owned)
}

/// The Help menu: the manual, updates, going back, and where things are.
fn install_menu(app: &tauri::App) -> tauri::Result<()> {
    let manual = MenuItemBuilder::with_id("open-manual", "Operator's manual").build(app)?;
    let check = MenuItemBuilder::with_id("check-updates", "Check for updates…").build(app)?;
    let restore =
        MenuItemBuilder::with_id("restore-previous", "Restore the previous version…").build(app)?;
    let logs = MenuItemBuilder::with_id("open-logs", "Open the configuration folder").build(app)?;
    let releases = MenuItemBuilder::with_id("open-releases", "Releases on GitHub").build(app)?;
    let report = MenuItemBuilder::with_id("report-bug", "Report a problem…").build(app)?;
    let suggest = MenuItemBuilder::with_id("report-feature", "Suggest a feature…").build(app)?;
    let help = SubmenuBuilder::new(app, "Help")
        .item(&manual)
        .separator()
        .item(&report)
        .item(&suggest)
        .separator()
        .item(&check)
        .item(&restore)
        .separator()
        .item(&logs)
        .item(&releases)
        .build()?;
    let menu = MenuBuilder::new(app).item(&help).build()?;
    app.set_menu(menu)?;
    app.on_menu_event(move |app, event| match event.id().as_ref() {
        // the PDF installed with the panel, in the system's viewer: it opens with the modem
        // stopped and with no Internet; a build without one (a checkout) opens it online
        "open-manual" => {
            let resources = app.state::<Launch>().resources.clone();
            let _ = match installed_manual(resources.as_deref()) {
                Some(path) => app
                    .opener()
                    .open_path(path.display().to_string(), None::<&str>),
                None => app.opener().open_url(
                    format!("{}/blob/master/docs/manual/manual.md", update::REPOSITORY),
                    None::<&str>,
                ),
            };
        }
        "check-updates" => {
            tauri::async_runtime::spawn(update::check(app.clone(), false));
        }
        "restore-previous" => update::restore_previous(app),
        "open-logs" => {
            if let Ok(config) = config_path()
                && let Some(dir) = config.parent()
            {
                let _ = app
                    .opener()
                    .open_path(dir.display().to_string(), None::<&str>);
            }
        }
        // the panel in front shows what the report carries and opens it (its About card has
        // the same two buttons); with no panel loaded, GitHub's own form
        "report-bug" => ask_for_report(app, "bug"),
        "report-feature" => ask_for_report(app, "feature"),
        "open-releases" => {
            let _ = app
                .opener()
                .open_url(format!("{}/releases", update::REPOSITORY), None::<&str>);
        }
        _ => {}
    });
    Ok(())
}

/// Ask the radio window in front (else the first radio's) to open its report: the panel reads the
/// station's version and setup and shows them before the browser opens the issue. A shell with no
/// radio window opens GitHub's form as it stands.
fn ask_for_report(app: &tauri::AppHandle, kind: &str) {
    let windows = app.webview_windows();
    let label = windows
        .iter()
        .find(|(label, window)| update::is_panel(label) && window.is_focused().unwrap_or(false))
        .or_else(|| windows.iter().find(|(label, _)| update::is_panel(label)))
        .map(|(label, _)| label.clone());
    if let Some(label) = label {
        if let Some(window) = windows.get(&label) {
            let _ = window.set_focus();
        }
        let _ = app.emit_to(
            label.as_str(),
            "report",
            serde_json::json!({ "kind": kind }),
        );
    } else {
        let template = if kind == "bug" {
            "bug_report.yml"
        } else {
            "feature_request.yml"
        };
        let _ = app.opener().open_url(
            format!("{}/issues/new?template={template}", update::REPOSITORY),
            None::<&str>,
        );
    }
}

/// Start the daemon unless one is already listening.
fn ensure_daemon(resources: Option<&std::path::Path>) -> Result<Option<Child>, String> {
    ensure_daemon_at(resources, &port::control(), &config_path()?)
}

/// Start a daemon on `config`, whose control port is `control`, and wait for it to answer
/// there: the first radio's, or one added in Setup (`radios.rs`).
pub(crate) fn ensure_daemon_at(
    resources: Option<&std::path::Path>,
    control: &str,
    config: &std::path::Path,
) -> Result<Option<Child>, String> {
    if reachable_at(control) {
        // Somebody is already running one — a service, or a terminal. Attaching is right:
        // two modems on one sound card is not a situation to invent behaviour for. But only
        // to an Aether modem: ARDOP's command port is 8515 too, and a window loaded from it
        // said only "Could not parse HTTP response" (issue #82).
        if !answers_as_aether(control) {
            return Err(port_taken(control));
        }
        return Ok(None);
    }

    let binary = daemon_path()?;
    let mut command = Command::new(&binary);
    command.arg("--config").arg(config);
    // so the daemon can tell the panel a restart is something it can do for the operator
    command.env("AETHERD_SUPERVISED", "1");
    // so the daemon can tell VarAC where to start Aether (`varac.setup`), wherever it runs from
    if let Ok(app) = std::env::current_exe() {
        command.env("AETHER_APP", app);
    }
    // The daemon is a console program, and Windows gives a console program started from a
    // windowed one a console of its own: an empty black window beside the panel, since its
    // output goes to the log file below. CREATE_NO_WINDOW keeps it a background process.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    if let Some(ui) = ui_dir(resources) {
        command.env("AETHER_UI_DIR", ui);
    }
    // The daemon's output goes to a file, not a pipe: a pipe nobody drains would stall the
    // daemon once it filled, and a file is also the only record a packaged build keeps of
    // what the daemon said. Each run gets a clean file so it describes this run — but the
    // run before it is kept alongside, because "I restarted it and it came good" is the
    // commonest way a fault is reported and truncating on start threw away the only record
    // of exactly the run worth reading. The last ten runs are also kept under `logs/`, named
    // for when each began: a fault reported days later needs its night's log (`logs.rs`).
    let log = daemon_log_path(config);
    logs::set_aside(&log, std::time::SystemTime::now());
    if let Ok(file) = std::fs::File::create(&log) {
        if let Ok(errors) = file.try_clone() {
            command.stderr(errors);
        }
        command.stdout(file);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start {}: {e}", binary.display()))?;

    let deadline = Instant::now() + STARTUP_TIMEOUT;
    while Instant::now() < deadline {
        if reachable_at(control) {
            return Ok(Some(child));
        }
        if let Ok(Some(status)) = child.try_wait() {
            // it gave up before it listened; what it said on the way out is the reason
            let said = tail_of(&log, 12);
            return Err(if said.is_empty() {
                format!("the modem daemon stopped ({status}) without saying why")
            } else {
                format!(
                    "The modem daemon stopped:\n\n{said}\n\nFix the setting it names, then start Aether again. The configuration is {}.",
                    config.display()
                )
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!(
        "{} started but never answered on {control}",
        binary.display()
    ))
}

/// Keep an eye on the daemon this shell started, for as long as the window is open.
///
/// Started again when it asks to be; explained when it stops on its own. A daemon that
/// `stop_daemon` took out of the slot is not watched, so closing the window never starts
/// one. The child is polled rather than waited on: a thread blocked in `wait()` would hold
/// the slot's lock against `stop_daemon`.
fn watch_daemon(app: tauri::AppHandle) {
    std::thread::Builder::new()
        .name("aether-daemon-watch".to_owned())
        .spawn(move || {
            let mut adopted = AdoptedWatch::default();
            loop {
                std::thread::sleep(WATCH_INTERVAL);
                if adopted.look(&app) {
                    continue;
                }
                let exited = {
                    let daemon = app.state::<Daemon>();
                    let Ok(mut slot) = daemon.child.lock() else {
                        return;
                    };
                    let Some(child) = slot.as_mut() else { continue };
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            *slot = None;
                            status
                        }
                        Ok(None) => continue,
                        Err(_) => return,
                    }
                };
                if exited.code() == Some(RESTART_EXIT_CODE) {
                    let resources = app.state::<Launch>().resources.clone();
                    match ensure_daemon(resources.as_deref()) {
                        Ok(Some(child)) => {
                            if let Ok(mut slot) = app.state::<Daemon>().child.lock() {
                                *slot = Some(child);
                            }
                        }
                        // one answers that another start of this program began meanwhile (a
                        // host program launching it, KK4ODA-1 at 03:45:43): it is this
                        // window's to look after now, or nobody watches it at all
                        Ok(None) => app.state::<Daemon>().adopted.store(true, Ordering::SeqCst),
                        Err(message) => explain(&app, &message),
                    }
                } else {
                    let said = config_path()
                        .map(|config| tail_of(&daemon_log_path(&config), 12))
                        .unwrap_or_default();
                    explain(
                        &app,
                        &if said.is_empty() {
                            format!("The modem daemon stopped ({exited}) without saying why.")
                        } else {
                            format!("The modem daemon stopped ({exited}):\n\n{said}")
                        },
                    );
                }
            }
        })
        .ok();
}

/// Watching a daemon this shell adopted (`Daemon::adopted`): one a window that is gone
/// started — a window ended without stopping its daemon — and this one took over. It is
/// started again when it went asking to be, as a child would
/// be: a profile switch on such a window left the station with no modem for two and a half
/// minutes, until the operator started Aether HF again (KK4ODA and KK4ODA-1, 2026-10-25). Gone
/// for any other reason, it is explained, as a child's stop is.
#[derive(Default)]
struct AdoptedWatch {
    /// When to look next.
    next: Option<Instant>,
    /// The last look found the port shut.
    shut: bool,
}

impl AdoptedWatch {
    /// Whether the daemon is an adopted one, looked after here; a child is `watch_daemon`'s.
    fn look(&mut self, app: &tauri::AppHandle) -> bool {
        let daemon = app.state::<Daemon>();
        if !daemon.adopted.load(Ordering::SeqCst) {
            *self = Self::default();
            return false;
        }
        let now = Instant::now();
        if self.next.is_some_and(|next| now < next) {
            return true;
        }
        self.next = Some(now + ADOPTED_INTERVAL);
        if reachable() {
            self.shut = false;
            return true;
        }
        if !std::mem::replace(&mut self.shut, true) {
            return true;
        }
        // taken out of the shell's hands, as `stop_daemon` does: closing the window from here
        // on asks nothing of a daemon that is not there, and nothing else starts another
        if !daemon.adopted.swap(false, Ordering::SeqCst) {
            return true;
        }
        *self = Self::default();
        let said = config_path()
            .map(|config| tail_of(&daemon_log_path(&config), 12))
            .unwrap_or_default();
        if said.contains(RESTART_SAID) {
            // the port shuts before the process has let go of the sound card and the serial
            // port; a daemon started now would find them held
            wait_for_release(SHUTDOWN_TIMEOUT);
            let resources = app.state::<Launch>().resources.clone();
            match ensure_daemon(resources.as_deref()) {
                Ok(Some(child)) => {
                    if let Ok(mut slot) = daemon.child.lock() {
                        *slot = Some(child);
                    }
                }
                // one answers after all: it is still the one adopted
                Ok(None) => daemon.adopted.store(true, Ordering::SeqCst),
                Err(message) => explain(app, &message),
            }
        } else {
            explain(
                app,
                &if said.is_empty() {
                    "The modem daemon stopped without saying why.".to_owned()
                } else {
                    format!("The modem daemon stopped:\n\n{said}")
                },
            );
        }
        true
    }
}

/// Whether the daemon's log ends saying it is stopping to be started again: it is on its way
/// back. Each run writes a fresh log, so the words are the last run's last.
fn said_it_restarts() -> bool {
    config_path()
        .map(|config| tail_of(&daemon_log_path(&config), 12))
        .is_ok_and(|said| said.contains(RESTART_SAID))
}

/// Wait, at most `patience`, for the daemon's binary to be free: a process still running
/// from it holds it, so it is the sign the last one has gone (`release_daemon_binary`'s
/// test, without asking or forcing anything).
fn wait_for_release(patience: Duration) {
    let Ok(binary) = daemon_path() else { return };
    let deadline = Instant::now() + patience;
    while Instant::now() < deadline {
        if std::fs::OpenOptions::new()
            .write(true)
            .open(&binary)
            .is_ok()
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Close the main window, asking first when that would interrupt a session, a Test, a
/// call, a probe or a transmission — closing stops the modem (`close.rs`). Run off the
/// event loop: the daemon is asked over loopback, which takes a moment.
fn confirm_close(window: &tauri::Window) {
    let close_now = |window: &tauri::Window| {
        window
            .state::<Daemon>()
            .close_confirmed
            .store(true, Ordering::SeqCst);
        let _ = window.close();
    };
    // a daemon that does not answer has nothing on the air to protect; closing the main
    // window closes every radio, so each radio's modem is asked too
    let mut interrupted = daemon_status()
        .map(|status| close::interruptions(&status))
        .unwrap_or_default();
    for control in window.state::<radios::Radios>().controls() {
        if let Some(status) = daemon_status_at(&control) {
            for item in close::interruptions(&status) {
                if !interrupted.contains(&item) {
                    interrupted.push(item);
                }
            }
        }
    }
    if interrupted.is_empty() {
        close_now(window);
        return;
    }
    let target = window.clone();
    window
        .dialog()
        .message(close::message(&interrupted))
        .title("Close Aether?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Close anyway".to_owned(),
            "Keep running".to_owned(),
        ))
        .parent(window)
        .show(move |close| {
            if close {
                close_now(&target);
            }
        });
}

/// A daemon that stopped, or would not start again, explained on screen.
fn explain(app: &tauri::AppHandle, message: &str) {
    explain_titled(app, "Aether lost the modem", message);
}

/// The same, under a title of its own: an added radio's names the radio.
pub(crate) fn explain_titled(app: &tauri::AppHandle, title: &str, message: &str) {
    app.dialog()
        .message(format!(
            "{message}\n\nFix the setting it names if it names one, then start Aether \
             again. Help > Open the configuration folder has the log."
        ))
        .title(title)
        .kind(MessageDialogKind::Error)
        .show(|_| {});
}

/// Where the daemon's own output is kept: beside the configuration, which is the one place
/// an operator already knows to look.
pub(crate) fn daemon_log_path(config: &std::path::Path) -> PathBuf {
    config.parent().map_or_else(
        || PathBuf::from("aetherd.log"),
        |dir| dir.join("aetherd.log"),
    )
}

/// The last few lines of a file, for showing a person.
pub(crate) fn tail_of(path: &std::path::Path, lines: usize) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(lines);
    all[start..].join("\n").trim().to_owned()
}

fn reachable() -> bool {
    reachable_at(&port::control())
}

/// Whether what listens on `control` is an Aether modem: it answers the control API's
/// `status`. Asked three times over about three seconds, since a modem that has only just
/// started listening may be slow to answer its first request.
pub(crate) fn answers_as_aether(control: &str) -> bool {
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(Duration::from_secs(1));
        }
        if daemon_status_at(control).is_some_and(|status| status.is_object()) {
            return true;
        }
    }
    false
}

/// What the operator is told when another program holds a modem's control port.
pub(crate) fn port_taken(control: &str) -> String {
    let port = control.rsplit(':').next().unwrap_or(control);
    format!(
        "Port {port} on this computer is in use by another program, so Aether's modem cannot \
         start there. ARDOP (ardopcf and ardop2) uses port 8515 by default. Stop that program \
         or move it, or give Aether another port: [control] bind in its settings."
    )
}

/// Whether anything listens on the control port `control`.
pub(crate) fn reachable_at(control: &str) -> bool {
    control.parse().is_ok_and(|address| {
        TcpStream::connect_timeout(&address, Duration::from_millis(300)).is_ok()
    })
}

/// Where the daemon binary is: beside this one, which is where the bundler's sidecar lands
/// on every platform, and failing that in the workspace's build output, which is where it
/// is during development.
pub(crate) fn daemon_path() -> Result<PathBuf, String> {
    let name = if cfg!(windows) {
        "aetherd.exe"
    } else {
        "aetherd"
    };
    let mut tried = Vec::new();
    if let Ok(own) = std::env::current_exe()
        && let Some(dir) = own.parent()
    {
        let beside = dir.join(name);
        if beside.is_file() {
            return Ok(beside);
        }
        tried.push(beside);
        // the workspace's own build output, from app/src-tauri/target/<profile>/
        let checkout = dir.join("../../../../core/target/release").join(name);
        if checkout.is_file() {
            return Ok(checkout);
        }
        tried.push(checkout);
    }
    Err(format!(
        "cannot find the modem daemon. Looked in: {}",
        tried
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    ))
}

/// Where the station panel is: in the package's resources, beside this binary, or `app/ui`
/// in a checkout, in that order.
fn ui_dir(resources: Option<&std::path::Path>) -> Option<PathBuf> {
    let own = std::env::current_exe().ok()?;
    let dir = own.parent()?;
    let mut candidates = Vec::new();
    if let Some(resources) = resources {
        candidates.push(resources.join("ui"));
    }
    candidates.push(dir.join("ui"));
    candidates.push(dir.join("../../../ui"));
    candidates
        .into_iter()
        .find(|candidate| candidate.join("index.html").is_file())
        .and_then(|found| found.canonicalize().ok())
}

/// The operator's manual installed beside the panel (`tools/stage_docs.py`), if this build
/// carries one: a checkout's `app/ui` has none until it is staged.
fn installed_manual(resources: Option<&std::path::Path>) -> Option<PathBuf> {
    let manual = ui_dir(resources)?.join("docs").join("manual.pdf");
    manual.is_file().then(|| plain_path(manual))
}

/// A canonical Windows path without the `\\?\` that `canonicalize` puts in front, which the
/// program a file opens in may not take. Network paths (`\\?\UNC\…`) are left as they are.
fn plain_path(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with(r"UNC\") => PathBuf::from(rest),
        _ => path,
    }
}

/// Where the operator's configuration lives.
pub(crate) fn config_path() -> Result<PathBuf, String> {
    if let Ok(from_environment) = std::env::var("AETHER_CONFIG") {
        return Ok(PathBuf::from(from_environment));
    }
    let dir = match portable::data_dir() {
        // run from a stick: everything beside the program (`portable.rs`)
        Some(data) => data.to_path_buf(),
        None => dirs_config()
            .ok_or("cannot find a configuration directory for this user")?
            .join("aether-hf"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = dir.join("station.toml");
    if !path.exists() {
        // A first run has nothing to start from, and a daemon that refuses to start because
        // its configuration is missing is a poor welcome. This one starts receive-only with
        // no keying, which is exactly the right thing to hand somebody who has not set up yet.
        std::fs::write(&path, FIRST_RUN)
            .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(path)
}

/// What a first run gets: a station that listens and keys nothing.
const FIRST_RUN: &str = "\
# Written on first run. Nothing here transmits: the callsign is a placeholder and there is no
# keying, so this station listens and does nothing else until you change it in Setup.
callsign = \"N0CALL\"

[ptt]
kind = \"none\"

[radio]
max_key_s = 30.0
wait_for_clear = true
";

fn dirs_config() -> Option<PathBuf> {
    // Two environment variables rather than a dependency: this is the whole of what a
    // directories crate would be used for here.
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    }
}

/// Ask the daemon to stop, and wait for it.
///
/// It releases the transmitter when it is asked to stop. A shell that closed its window and
/// left an orphan behind could leave a radio keyed with nothing on screen to say so, which is
/// the worst failure this software has.
pub fn stop_daemon(state: &tauri::State<'_, Daemon>) {
    let Ok(mut slot) = state.child.lock() else {
        return;
    };
    let Some(mut child) = slot.take() else {
        // not started here, but ours: ask it to stop and wait for the port to go quiet
        if state.adopted.swap(false, Ordering::SeqCst) {
            ask_to_stop();
            let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
            while reachable() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        return;
    };

    // Ask over the control API rather than killing: a killed process never runs its
    // shutdown path, and with `rigctld` keying that is a rig left in transmit with nothing
    // on screen to say so. A serial line would drop when the port closed; a network one
    // would not. The request goes over loopback, which needs no token.
    ask_to_stop();
    let deadline = Instant::now() + SHUTDOWN_TIMEOUT;
    while Instant::now() < deadline {
        match child.try_wait() {
            // exited, or the handle is gone: either way there is nothing left to wait for
            Ok(Some(_)) | Err(_) => return,
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    // It did not stop when asked. Killing it now is the lesser evil: leaving an orphan
    // behind would keep the sound card and the ports, and the next start would fail.
    let _ = child.kill();
    let _ = child.wait();
}

/// Make sure no daemon is left holding its binary before an installer replaces it.
///
/// `stop_daemon` handles the one this shell started. This handles the rest: a daemon the
/// shell attached to rather than started, one whose process is still winding down after it
/// answered the stop, and a copy left behind by something else — any of them keeps
/// `aetherd.exe` open, and an installer that meets an open file stops with a dialog nobody
/// wants to see ("Error opening file for writing", seen on two updates in a row). The test
/// is the one the installer applies: can the file be opened for writing.
///
/// # Errors
/// If, after asking, waiting and finally stopping a stray daemon by force, the file is
/// still held — with what to do about it.
pub fn release_daemon_binary(patience: Duration) -> Result<(), String> {
    let binary = daemon_path()?;
    let writable =
        |path: &std::path::Path| std::fs::OpenOptions::new().write(true).open(path).is_ok();
    let deadline = Instant::now() + patience;
    let mut asked = false;
    let mut forced = false;
    let controls = radios::every_control();
    while Instant::now() < deadline {
        if !controls.iter().any(|c| reachable_at(c)) && writable(&binary) {
            return Ok(());
        }
        if !asked {
            // a daemon this shell does not own is still asked politely, so it releases the
            // transmitter on its way out: every radio's
            for control in &controls {
                ask_to_stop_at(control);
            }
            asked = true;
        } else if !forced && Instant::now() + Duration::from_secs(3) > deadline {
            forced = true;
            stop_stray_daemons(&binary);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(format!(
        "{} is still in use, so the installer cannot replace it. Close every copy of Aether \
         HF (the Task Manager lists aetherd.exe), then run the update again.",
        binary.display()
    ))
}

/// Stop any `aetherd` process running from this installation, by force: the last resort
/// before an installer that would fail anyway. Matched by path, so a daemon installed
/// elsewhere — a gateway's — is left alone.
#[cfg(windows)]
fn stop_stray_daemons(binary: &std::path::Path) {
    use std::os::windows::process::CommandExt as _;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = format!(
        "Get-Process aetherd -ErrorAction SilentlyContinue | Where-Object {{ $_.Path -eq '{}' }} \
         | Stop-Process -Force",
        binary.display().to_string().replace('\'', "''")
    );
    let _ = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status();
}

#[cfg(not(windows))]
fn stop_stray_daemons(binary: &std::path::Path) {
    let _ = Command::new("pkill")
        .args(["-f", &binary.display().to_string()])
        .status();
}

/// The executable the daemon on the control port runs from, if one answers and says.
fn daemon_binary_on_port() -> Option<PathBuf> {
    daemon_status()?["binary"].as_str().map(PathBuf::from)
}

/// The daemon's `status`, if one answers on the control port: `POST /v1/status` over
/// loopback, which needs no token, hand-written like `ask_to_stop`.
fn daemon_status() -> Option<serde_json::Value> {
    daemon_status_at(&port::control())
}

/// The `status` of the daemon on the control port `control`, if one answers.
pub(crate) fn daemon_status_at(control: &str) -> Option<serde_json::Value> {
    use std::io::{Read as _, Write as _};
    let address = control.parse().ok()?;
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream
        .set_write_timeout(Some(Duration::from_millis(500)))
        .ok()?;
    stream
        .write_all(
            b"POST /v1/status HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n\
              Content-Length: 2\r\nConnection: close\r\n\r\n{}",
        )
        .ok()?;
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    let (_, body) = response.split_once("\r\n\r\n")?;
    let mut reply: serde_json::Value = serde_json::from_str(body).ok()?;
    Some(reply["result"].take())
}

/// Whether two paths name one file, allowing for case and the `\\?\` prefix on Windows.
pub(crate) fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a
            .to_string_lossy()
            .eq_ignore_ascii_case(&b.to_string_lossy()),
    }
}

/// `POST /v1/shutdown`, hand-written so the shell carries no HTTP client of its own.
fn ask_to_stop() {
    ask_to_stop_at(&port::control());
}

/// `POST /v1/shutdown` to the daemon on the control port `control`.
pub(crate) fn ask_to_stop_at(control: &str) {
    use std::io::Write as _;
    let Ok(address) = control.parse() else { return };
    let Ok(mut stream) = TcpStream::connect_timeout(&address, Duration::from_millis(500)) else {
        return;
    };
    let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
    let request = concat!(
        "POST /v1/shutdown HTTP/1.1
",
        "Host: 127.0.0.1
",
        "Content-Length: 2
",
        "Connection: close
",
        "
",
        "{}",
    );
    let _ = stream.write_all(request.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::{RESTART_SAID, answers_as_aether, plain_path, port_taken};
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::path::PathBuf;

    /// A listener on a free port that answers every connection with `reply`.
    fn listener_saying(reply: &'static [u8]) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let address = listener.local_addr().expect("its address").to_string();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut stream = stream;
                let mut request = [0_u8; 512];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(reply);
            }
        });
        address
    }

    #[test]
    fn a_program_that_is_not_aether_on_the_port_is_not_attached_to() {
        // ardopcf answers a stray line on its command port with a FAULT, never HTTP (#82)
        let ardop = listener_saying(b"FAULT Command not recognized\r");
        assert!(!answers_as_aether(&ardop));
        let other_web_server = listener_saying(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
        assert!(!answers_as_aether(&other_web_server));
        let aether = listener_saying(
            b"HTTP/1.1 200 OK\r\nContent-Length: 27\r\n\r\n{\"result\":{\"state\":\"idle\"}}",
        );
        assert!(answers_as_aether(&aether));
        let said = port_taken("127.0.0.1:8515");
        assert!(said.starts_with("Port 8515 on this computer is in use by another program"));
    }

    #[test]
    fn a_canonical_windows_path_opens_without_its_prefix() {
        let installed =
            PathBuf::from(r"\\?\C:\Users\n1call\AppData\Local\Aether HF\ui\docs\manual.pdf");
        assert_eq!(
            plain_path(installed),
            PathBuf::from(r"C:\Users\n1call\AppData\Local\Aether HF\ui\docs\manual.pdf")
        );
        let shared = PathBuf::from(r"\\?\UNC\server\share\manual.pdf");
        assert_eq!(plain_path(shared.clone()), shared);
        let linux = PathBuf::from("/usr/lib/Aether/ui/docs/manual.pdf");
        assert_eq!(plain_path(linux.clone()), linux);
    }

    #[test]
    fn the_restart_an_adopted_daemon_asks_for_is_read_in_the_daemons_own_words() {
        let daemon = include_str!("../../../core/aetherd/src/daemon.rs");
        assert!(
            daemon.contains(&format!("\"{RESTART_SAID}\"")),
            "aetherd no longer says {RESTART_SAID:?} when it stops to be started again"
        );
    }
}
