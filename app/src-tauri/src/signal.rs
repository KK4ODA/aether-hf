//! The signal-analysis card, undocked.
//!
//! The panel's constellation, spectrum and waterfall can leave the Diagnostics tab for a
//! window of their own (`app/ui/signal.html`, served by the daemon like the panel), so they
//! stay in view whatever tab the panel shows. The panel asks through events — it is served by
//! the daemon and has no commands (`capabilities/panel.json`) — and the shell owns the window:
//! it opens one and only one, brings it forward when asked again, closes it when the card is
//! docked, and tells the panel whenever it opens or goes, so the card is drawn in one place
//! at a time.

use tauri::{AppHandle, Emitter as _, Manager as _};

/// The first radio's window's label, which the panel's capability names; an added radio's is
/// `signal-<id>` (`radios::signal_of`).
pub const WINDOW: &str = "signal";

/// What the panel hears about the window: whether it is open.
const EVENT: &str = "signal-window";

/// Open the window of the panel in `owner` (`main` or a radio's), on `control`, or bring it to
/// the front if it is already open.
pub fn open(app: &AppHandle, owner: &str, control: &str) {
    let label = crate::radios::signal_of(owner);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        tell_panel(app, owner, true);
        return;
    }
    let Ok(url) = format!("http://{control}/signal.html").parse::<tauri::Url>() else {
        return;
    };
    let title = app
        .get_webview_window(owner)
        .and_then(|w| w.title().ok())
        .unwrap_or_else(|| "Aether".to_owned());
    let built = crate::portable::place(tauri::WebviewWindowBuilder::new(
        app,
        &label,
        tauri::WebviewUrl::External(url),
    ))
    .title(format!("{title} — signal analysis"))
    .inner_size(860.0, 640.0)
    .min_inner_size(420.0, 320.0)
    .resizable(true)
    .theme(Some(tauri::Theme::Dark))
    .build();
    // a window that could not be made leaves the card where it was, and the panel says so
    tell_panel(app, owner, built.is_ok());
}

/// Close the window: the card goes back to the panel. The window's own `Destroyed` tells
/// the panel; with no window there is nothing to wait for.
pub fn close(app: &AppHandle, owner: &str) {
    match app.get_webview_window(&crate::radios::signal_of(owner)) {
        Some(window) => {
            if window.close().is_err() {
                let _ = window.destroy();
            }
        }
        None => tell_panel(app, owner, false),
    }
}

/// Tell the panel where the card is: in its own window, or back on the Diagnostics tab.
pub fn tell_panel(app: &AppHandle, owner: &str, open: bool) {
    // a panel's global listener hears every window's events: `window` says whose this is
    let _ = app.emit_to(
        owner,
        EVENT,
        serde_json::json!({ "open": open, "window": owner }),
    );
}

/// Whether the window is open now: what the panel asks for when it (re)loads.
pub fn is_open(app: &AppHandle, owner: &str) -> bool {
    app.get_webview_window(&crate::radios::signal_of(owner))
        .is_some()
}

/// Whether a label is a signal window's.
pub fn is_signal(label: &str) -> bool {
    label == WINDOW || label.starts_with("signal-")
}
