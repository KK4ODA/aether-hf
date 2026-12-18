//! Portable mode: Aether run from a USB stick.
//!
//! A file named `portable` beside the program makes this copy keep everything in a `data`
//! folder beside itself: the settings, the radios, the logs, the recordings and the panel's
//! own browser data. Nothing goes to `%APPDATA%` or `%LOCALAPPDATA%`, so a laptop the stick
//! is plugged into keeps nothing of Aether's when it is pulled out (the design of `RadioPost`'s
//! Flash, D3). The updater is off: a stick is refreshed from the computer it was made on
//! (D7), since an update installed from the stick would go into the laptop's own folders.
//!
//! The marker is read once, from the folder the running program is in. Its contents are
//! not read: an empty file is enough, and so is one a person wrote a note in.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The marker's name.
pub const MARKER: &str = "portable";

/// The folder beside the program that holds everything in portable mode.
pub const DATA: &str = "data";

/// The `data` folder when this copy runs portable; `None` when it is installed.
pub fn data_dir() -> Option<&'static Path> {
    static DATA_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DATA_DIR
        .get_or_init(|| {
            let exe = std::env::current_exe().ok()?;
            data_dir_beside(exe.parent()?)
        })
        .as_deref()
}

/// Whether this copy runs portable.
pub fn is_portable() -> bool {
    data_dir().is_some()
}

/// The `data` folder for a program in `program_dir`, when the marker is there.
fn data_dir_beside(program_dir: &Path) -> Option<PathBuf> {
    program_dir
        .join(MARKER)
        .is_file()
        .then(|| program_dir.join(DATA))
}

/// Where the panel's windows keep their browser data (the `WebView2` user data folder: local
/// storage, the window's cache) in portable mode. Every window shares it, so the undocked
/// card and the panel still see each other's settings. Tauri puts it under
/// `%LOCALAPPDATA%\<identifier>` unless a window names one.
pub fn webview_dir() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("webview"))
}

/// A window builder that keeps its browser data on the stick in portable mode, and is left
/// as it was otherwise.
pub fn place<R: tauri::Runtime, M: tauri::Manager<R>>(
    builder: tauri::WebviewWindowBuilder<'_, R, M>,
) -> tauri::WebviewWindowBuilder<'_, R, M> {
    match webview_dir() {
        Some(dir) => builder.data_directory(dir),
        None => builder,
    }
}

/// What the updates window and the About card say in portable mode.
pub const NO_UPDATES: &str = "This copy of Aether runs from a USB stick, and a stick is not \
     updated by itself: refresh it from the computer it was made on.";

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("aether-portable-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch folder");
        dir
    }

    #[test]
    fn a_marker_beside_the_program_puts_the_data_beside_it_too() {
        let dir = scratch("marker");
        assert_eq!(data_dir_beside(&dir), None, "no marker, no portable mode");
        std::fs::write(dir.join(MARKER), b"").expect("marker");
        assert_eq!(data_dir_beside(&dir), Some(dir.join(DATA)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_named_portable_is_no_marker() {
        let dir = scratch("folder");
        std::fs::create_dir_all(dir.join(MARKER)).expect("folder");
        assert_eq!(data_dir_beside(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
