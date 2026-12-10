//! Updates from the bench's own rolling release.
//!
//! `.github/workflows/fm-bench.yml` builds and signs an installer whenever the version in
//! `tauri.conf.json` is new, publishes it as the pre-release `fm-bench-v<version>`, and puts
//! its manifest on the rolling pre-release `fm-bench`. The app reads that manifest at every
//! start and when asked, and offers what is newer; installing runs the signed installer and
//! starts the new version. The signing key is Aether HF's, so the public half is the same.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Manager as _};
use tauri_plugin_updater::{Update, UpdaterExt as _};

/// The manifest the bench reads.
pub const ENDPOINT: &str =
    "https://github.com/KK4ODA/aether-hf/releases/download/fm-bench/latest.json";

/// What the window shows of the updates.
#[derive(Debug, Clone, Default, Serialize)]
pub struct View {
    /// This version.
    pub current: String,
    /// `idle`, `checking`, `available`, `newest`, `downloading`, `installing` or `failed`.
    pub state: String,
    /// The version on offer.
    pub version: Option<String>,
    /// What it changes, as its release says.
    pub notes: Option<String>,
    /// Bytes of it downloaded.
    pub downloaded: u64,
    /// Its size, when the server says.
    pub total: Option<u64>,
    /// Why a check or an install failed.
    pub error: Option<String>,
}

/// The updater's state, held by the app.
#[derive(Default)]
pub struct Updates {
    view: Mutex<View>,
    pending: Mutex<Option<Update>>,
}

impl Updates {
    /// What the window shows.
    #[must_use]
    pub fn view(&self) -> View {
        self.view.lock().map(|v| v.clone()).unwrap_or_default()
    }

    fn set(&self, change: impl FnOnce(&mut View)) {
        if let Ok(mut v) = self.view.lock() {
            change(&mut v);
        }
    }
}

/// Look for a newer version.
pub async fn check(app: AppHandle) {
    let updates = app.state::<Updates>();
    let current = app.package_info().version.to_string();
    updates.set(|v| {
        v.current.clone_from(&current);
        v.state = "checking".into();
        v.error = None;
    });
    let result = async {
        let url = ENDPOINT.parse::<tauri::Url>().map_err(|e| e.to_string())?;
        let checker = app
            .updater_builder()
            .endpoints(vec![url])
            .map_err(|e| e.to_string())?
            .build()
            .map_err(|e| e.to_string())?;
        match checker.check().await {
            Ok(found) => Ok(found),
            // nothing published yet, or nothing built for this system (the bench ships for
            // Windows), reads as "nothing newer"
            Err(
                tauri_plugin_updater::Error::ReleaseNotFound
                | tauri_plugin_updater::Error::TargetNotFound(_)
                | tauri_plugin_updater::Error::TargetsNotFound(_),
            ) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    .await;
    match result {
        Ok(Some(update)) => {
            let (version, notes) = (update.version.clone(), update.body.clone());
            if let Ok(mut p) = updates.pending.lock() {
                *p = Some(update);
            }
            updates.set(|v| {
                v.state = "available".into();
                v.version = Some(version);
                v.notes = notes;
            });
        }
        Ok(None) => updates.set(|v| v.state = "newest".into()),
        Err(e) => updates.set(|v| {
            v.state = "failed".into();
            v.error = Some(format!("Could not check for updates: {e}"));
        }),
    }
}

/// Download the version on offer, install it and start it.
pub async fn install(app: AppHandle) {
    let updates = app.state::<Updates>();
    let Some(update) = updates.pending.lock().ok().and_then(|mut p| p.take()) else {
        return;
    };
    updates.set(|v| {
        v.state = "downloading".into();
        v.downloaded = 0;
        v.total = None;
    });
    let progress = app.clone();
    let done = app.clone();
    let result = update
        .download_and_install(
            move |chunk, total| {
                progress.state::<Updates>().set(|v| {
                    v.downloaded += chunk as u64;
                    v.total = total;
                });
            },
            move || {
                done.state::<Updates>()
                    .set(|v| v.state = "installing".into());
            },
        )
        .await;
    match result {
        // on Windows the installer has taken over and this process is on its way out; on
        // the others the new files are in place and the app starts them
        Ok(()) => app.restart(),
        Err(e) => updates.set(|v| {
            v.state = "failed".into();
            v.error = Some(format!("The update did not install: {e}"));
        }),
    }
}
