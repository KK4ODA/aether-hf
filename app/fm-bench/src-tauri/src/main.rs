//! Aether FM Bench: the measurements Aether FM is designed from, made between two stations on
//! the air.
//!
//! It plays the test sequence of `tools/fm_bench.py` into a radio, keyed by the radio's
//! interface, between two Morse identifications, and records what the other radio hears. The
//! recordings go to the project with **Send to the project**, where `tools/fm_bench.py analyse`
//! reads them (ADR-0115, `docs/research/aether-fm/02-recording-plan.md`). It updates itself
//! from the bench's own release, so a test is changed by publishing a new version, not by
//! visiting the station.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod engine;
mod files;
mod level;
mod log;
mod plan;
mod settings;
mod update;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::{Value, json};
use tauri::{Manager as _, State, path::BaseDirectory};
use tauri_plugin_opener::OpenerExt as _;

use crate::{
    engine::{Engine, Job, Status},
    log::Log,
    settings::{Keying, Settings},
    update::{Updates, View},
};

/// The most a zip sent to the project holds; the upload script takes up to 400 MB.
const UPLOAD_LIMIT: u64 = 350 * 1024 * 1024;

/// What the app holds while it runs.
struct App {
    settings_path: PathBuf,
    settings: Mutex<Settings>,
    /// `Documents\Aether FM Bench`.
    base: PathBuf,
    engine: Engine,
    log: Log,
    upload: aetherd::upload::Upload,
    /// The files in the zip under way, marked sent when it arrives.
    uploading: Mutex<Option<Vec<String>>>,
}

impl App {
    fn recordings(&self) -> PathBuf {
        self.base.join("recordings")
    }

    fn settings(&self) -> Settings {
        self.settings.lock().map(|s| s.clone()).unwrap_or_default()
    }
}

/// The app's name and version, as every note file carries them.
fn app_name(handle: &tauri::AppHandle) -> String {
    format!("aether-fm-bench {}", handle.package_info().version)
}

fn header(handle: &tauri::AppHandle, s: &Settings, kind: &str) -> Value {
    let keying = match s.keying {
        Keying::Vox => "vox".to_owned(),
        Keying::Rts => format!("rts {}", s.com_port.trim()),
        Keying::Dtr => format!("dtr {}", s.com_port.trim()),
    };
    json!({
        "format": "aether-fm-bench-run/1",
        "kind": kind,
        "app": app_name(handle),
        "callsign": s.callsign.trim(),
        "station": s.station,
        "radio": s.radio,
        "port_note": s.port_note,
        "notes": s.notes,
        "keying": keying,
        "input": s.input,
        "output": s.output,
        "sample_rate": plan::FS,
    })
}

#[derive(Serialize)]
struct Startup {
    version: String,
    settings: Settings,
    folder: String,
    sequences: Vec<String>,
}

fn sequence_files(handle: &tauri::AppHandle, profile: &str) -> Option<(PathBuf, PathBuf)> {
    let wav = handle
        .path()
        .resolve(format!("sequences/{profile}.wav"), BaseDirectory::Resource)
        .ok()?;
    let manifest = wav.with_extension("json");
    (wav.is_file() && manifest.is_file()).then_some((wav, manifest))
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn startup(handle: tauri::AppHandle, app: State<'_, App>) -> Startup {
    Startup {
        version: handle.package_info().version.to_string(),
        settings: app.settings(),
        folder: app.base.display().to_string(),
        sequences: ["voice", "flat"]
            .into_iter()
            .filter(|p| sequence_files(&handle, p).is_some())
            .map(str::to_owned)
            .collect(),
    }
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn save_settings(app: State<'_, App>, settings: Settings) -> Result<(), String> {
    settings
        .save(&app.settings_path)
        .map_err(|e| format!("The settings would not save: {e}"))?;
    if let Ok(mut s) = app.settings.lock() {
        *s = settings;
    }
    Ok(())
}

#[derive(Serialize)]
struct Device {
    name: String,
    /// It runs at 48 kHz, or does not say.
    rate_ok: bool,
}

#[derive(Serialize)]
struct Devices {
    inputs: Vec<Device>,
    outputs: Vec<Device>,
    ports: Vec<aetherd::ptt::SerialPortInfo>,
    error: Option<String>,
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
async fn devices() -> Devices {
    let ports = aetherd::ptt::list_serial_ports();
    match aetherd::audio::list_devices() {
        Ok(list) => {
            let ok = |rates: &[u32]| rates.is_empty() || rates.contains(&plan::FS);
            Devices {
                inputs: list
                    .iter()
                    .filter(|d| d.input)
                    .map(|d| Device {
                        name: d.name.clone(),
                        rate_ok: ok(&d.input_rates),
                    })
                    .collect(),
                outputs: list
                    .iter()
                    .filter(|d| d.output)
                    .map(|d| Device {
                        name: d.name.clone(),
                        rate_ok: ok(&d.output_rates),
                    })
                    .collect(),
                ports,
                error: None,
            }
        }
        Err(e) => Devices {
            inputs: Vec::new(),
            outputs: Vec::new(),
            ports,
            error: Some(e.to_string()),
        },
    }
}

#[derive(Serialize)]
struct Snapshot {
    run: Status,
    upload: aetherd::upload::Progress,
    update: View,
    log: Vec<String>,
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn status(app: State<'_, App>, updates: State<'_, Updates>) -> Snapshot {
    let upload = app.upload.progress();
    if upload.state == "done"
        && let Ok(mut pending) = app.uploading.lock()
        && let Some(names) = pending.take()
    {
        match files::mark_sent(&app.recordings(), &names) {
            Ok(()) => app
                .log
                .say(format!("sent to the project: {} files", names.len())),
            Err(e) => app.log.say(format!("the sent list would not save: {e}")),
        }
    }
    if upload.state == "failed"
        && let Ok(mut pending) = app.uploading.lock()
        && pending.take().is_some()
    {
        app.log.say(format!(
            "the upload failed: {}",
            upload.error.clone().unwrap_or_default()
        ));
    }
    let lines = app.log.lines();
    let tail = lines.len().saturating_sub(60);
    Snapshot {
        run: app.engine.status(),
        upload,
        update: updates.view(),
        log: lines[tail..].to_vec(),
    }
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value, clippy::too_many_lines)]
fn start(handle: tauri::AppHandle, app: State<'_, App>, kind: String) -> Result<(), String> {
    let s = app.settings();
    let dir = app.recordings();
    std::fs::create_dir_all(&dir).map_err(|e| format!("The recordings folder: {e}"))?;
    let call = files::safe(&s.callsign);
    let stamp = files::stamp_now();
    let job = match kind.as_str() {
        "listen" => {
            if !(0.1..=60.0).contains(&s.listen_minutes) {
                return Err("Listen records 0.1 to 60 minutes.".into());
            }
            let mut note = header(&handle, &s, "listen");
            note["minutes"] = json!(s.listen_minutes);
            Job::Listen {
                seconds: s.listen_minutes * 60.0,
                name: format!("{stamp}Z_{call}_listen"),
                note,
            }
        }
        "send" => {
            s.ready_to_transmit()?;
            let (wav, manifest_path) = sequence_files(&handle, &s.profile)
                .ok_or_else(|| format!("This installation has no {} sequence.", s.profile))?;
            let manifest_text = std::fs::read_to_string(&manifest_path)
                .map_err(|e| format!("The sequence's manifest: {e}"))?;
            let manifest: plan::Manifest = serde_json::from_str(&manifest_text)
                .map_err(|e| format!("The sequence's manifest: {e}"))?;
            let audio = aetherd::record::read_wav(&wav)
                .map_err(|e| format!("The sequence's audio: {e}"))?;
            let id = s.identity();
            let p = plan::send(&id, &manifest, &audio.samples, s.level_db)?;
            let mut note = header(&handle, &s, "send");
            note["profile"] = json!(s.profile);
            note["level_db"] = json!(s.level_db);
            note["id"] = json!({
                "sent_as": aetherd::cwid::sent_as(&s.callsign),
                "wpm": s.id_wpm, "tone_hz": s.id_tone_hz, "dbfs": s.id_dbfs,
            });
            note["manifest"] = serde_json::from_str::<Value>(&manifest_text).unwrap_or(Value::Null);
            Job::Plan {
                kind: "send".into(),
                plan: p,
                note,
                name: Some(format!("{stamp}Z_{call}_send-{}", s.profile)),
            }
        }
        "key" => {
            s.ready_to_transmit()?;
            Job::Plan {
                kind: "key test".into(),
                plan: plan::key_test(&s.identity(), 2.0),
                note: Value::Null,
                name: None,
            }
        }
        "tone" => {
            s.ready_to_transmit()?;
            Job::Plan {
                kind: "tone test".into(),
                plan: plan::tone_test(&s.identity(), 1000.0, -20.0 + s.level_db, 5.0),
                note: Value::Null,
                name: None,
            }
        }
        "level" | "answer" => {
            s.ready_to_transmit()?;
            let common = level::session::Common {
                callsign: s.callsign.trim().to_owned(),
                id_audio: s.identity().audio(),
                frame_dbfs: s.reply_dbfs,
                last_id: None,
                owes_id: false,
            };
            let mut note = header(
                &handle,
                &s,
                if kind == "level" { "level" } else { "answer" },
            );
            let role = if kind == "level" {
                let config = level::session::CallerConfig {
                    profile: s.profile.clone(),
                    step_s: f64::from(s.level_step_ms) / 1000.0,
                    start_dbfs: s.level_start_dbfs + s.level_error_db,
                    ladders: s.level_ladders,
                    probes: s.level_probes,
                    seed: files::now_ms(),
                };
                note["level"] = json!({
                    "profile": config.profile,
                    "step_s": config.step_s,
                    "start_dbfs": s.level_start_dbfs,
                    "error_db": s.level_error_db,
                    "ladders": config.ladders,
                    "probes": config.probes,
                    "reply_dbfs": s.reply_dbfs,
                });
                engine::Role::Caller(level::session::Caller::new(common, config))
            } else {
                note["level"] = json!({"reply_dbfs": s.reply_dbfs});
                engine::Role::Answerer(level::session::Answerer::new(common))
            };
            Job::Level {
                role: Box::new(role),
                name: format!("{stamp}Z_{call}_{kind}"),
                note,
            }
        }
        other => return Err(format!("No such test: {other}")),
    };
    app.engine.start(job, s, dir, app.log.clone())
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn stop(app: State<'_, App>) {
    app.engine.stop();
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn list_files(app: State<'_, App>) -> Vec<files::Listed> {
    files::list(&app.recordings())
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn send_to_project(
    handle: tauri::AppHandle,
    app: State<'_, App>,
    note: String,
) -> Result<String, String> {
    if app.engine.running() {
        return Err("Wait for the run to end.".into());
    }
    let s = app.settings();
    let dir = app.recordings();
    let chosen = files::unsent(&dir, UPLOAD_LIMIT);
    if chosen.is_empty() {
        return Err("Nothing new to send.".into());
    }
    let names: Vec<String> = chosen
        .iter()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    let mut entries: Vec<(String, aetherd::share::Entry)> = chosen
        .iter()
        .zip(&names)
        .map(|(p, n)| {
            (
                format!("recordings/{n}"),
                aetherd::share::Entry::File(p.clone()),
            )
        })
        .collect();
    if let Some(log) = app.log.path().filter(|p| p.is_file()) {
        entries.push(("log.txt".into(), aetherd::share::Entry::File(log)));
    }
    entries.push((
        "settings.json".into(),
        aetherd::share::Entry::Bytes(serde_json::to_vec_pretty(&s).unwrap_or_default()),
    ));
    let call = files::safe(&s.callsign);
    let name = format!("fmbench-{call}-{}.zip", files::stamp_now());
    let shared = app.base.join("shared");
    std::fs::create_dir_all(&shared).map_err(|e| format!("The shared folder: {e}"))?;
    let job = aetherd::upload::Job {
        file: shared.join(&name),
        name: name.clone(),
        endpoint: aetherd::upload::PROJECT_ENDPOINT.to_owned(),
        code: String::new(),
        note: format!(
            "{}: {} at {}, {} files. {}",
            app_name(&handle),
            s.callsign.trim(),
            s.station,
            names.len(),
            note.trim()
        ),
        callsign: s.callsign.trim().to_owned(),
        zip: Some((entries, files::now_ms())),
    };
    app.upload
        .start(job, Box::new(aetherd::upload::Web::default()))?;
    if let Ok(mut pending) = app.uploading.lock() {
        *pending = Some(names);
    }
    app.log.say(format!("sending {name} to the project"));
    Ok(name)
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn open_folder(handle: tauri::AppHandle, app: State<'_, App>) -> Result<(), String> {
    let dir = app.recordings();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    handle
        .opener()
        .open_path(dir.display().to_string(), None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn check_update(handle: tauri::AppHandle) {
    tauri::async_runtime::spawn(update::check(handle));
}

#[tauri::command]
#[allow(clippy::needless_pass_by_value)]
fn install_update(handle: tauri::AppHandle, app: State<'_, App>) -> Result<(), String> {
    if app.engine.running() {
        return Err("Wait for the run to end.".into());
    }
    tauri::async_runtime::spawn(update::install(handle));
    Ok(())
}

fn base_folder(handle: &tauri::AppHandle) -> PathBuf {
    handle
        .path()
        .document_dir()
        .or_else(|_| handle.path().app_data_dir())
        .unwrap_or_else(|_| Path::new(".").to_path_buf())
        .join("Aether FM Bench")
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|handle, _args, _cwd| {
            if let Some(window) = handle.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .manage(Updates::default())
        .setup(|setup| {
            // what an update's installer set aside because this program still held it
            // (windows/hooks.nsh)
            if let Ok(own) = std::env::current_exe() {
                let _ = std::fs::remove_file(own.with_extension("exe.old"));
            }
            let handle = setup.handle().clone();
            let settings_path = handle
                .path()
                .app_config_dir()
                .map_err(|e| e.to_string())?
                .join("settings.json");
            let base = base_folder(&handle);
            std::fs::create_dir_all(base.join("recordings")).map_err(|e| e.to_string())?;
            let log = Log::to_file(base.join("log.txt"));
            log.say(format!("{} started", app_name(&handle)));
            let settings = Settings::load(&settings_path);
            handle.manage(App {
                settings_path,
                settings: Mutex::new(settings),
                base,
                engine: Engine::default(),
                log,
                upload: aetherd::upload::Upload::default(),
                uploading: Mutex::new(None),
            });
            tauri::async_runtime::spawn(update::check(handle));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            startup,
            save_settings,
            devices,
            status,
            start,
            stop,
            list_files,
            send_to_project,
            open_folder,
            check_update,
            install_update,
        ])
        .on_window_event(|window, event| {
            // closing the window stops a run: the key goes down before the app goes
            if let tauri::WindowEvent::CloseRequested { .. } = event
                && let Some(app) = window.try_state::<App>()
            {
                app.engine.stop();
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        })
        .run(tauri::generate_context!())
        .expect("the window would not open");
}
