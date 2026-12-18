//! Aether Chat's workspace, undocked (ADR-0157, the proposal's step 2).
//!
//! The Session tab's chat can open as a window of its own (`app/ui/chat.html`, served by the
//! daemon like the panel): the conversations, the stations heard, one conversation large, the
//! composer and a status bar with the suspend switch. As for the signal window, the panel asks
//! through events and the shell owns the window: one and only one, brought forward when asked
//! again, closed when the chat is docked, and the panel told whenever it opens or goes. The
//! conversation lives in the daemon's journal, so opening, closing or docking the window never
//! touches a session.

use tauri::{AppHandle, Emitter as _, Manager as _};

/// The first radio's window's label, which the panel's capability names; an added radio's is
/// `chat-<id>` (`radios::chat_of`).
pub const WINDOW: &str = "chat";

/// What the panel hears about the window: whether it is open.
const EVENT: &str = "chat-window";

/// Open the window of the panel in `owner` (`main` or a radio's), on `control`, or bring it to
/// the front if it is already open.
pub fn open(app: &AppHandle, owner: &str, control: &str) {
    let label = crate::radios::chat_of(owner);
    if let Some(window) = app.get_webview_window(&label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        tell_panel(app, owner, true);
        return;
    }
    let Ok(url) = format!("http://{control}/chat.html").parse::<tauri::Url>() else {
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
    .title(format!("{title} — chat"))
    .inner_size(1100.0, 720.0)
    .min_inner_size(420.0, 360.0)
    .resizable(true)
    .theme(Some(tauri::Theme::Dark))
    .build();
    // a window that could not be made leaves the chat docked, and the panel says so
    tell_panel(app, owner, built.is_ok());
}

/// Close the window: the chat is docked again. The window's own `Destroyed` tells
/// the panel; with no window there is nothing to wait for.
pub fn close(app: &AppHandle, owner: &str) {
    match app.get_webview_window(&crate::radios::chat_of(owner)) {
        Some(window) => {
            if window.close().is_err() {
                let _ = window.destroy();
            }
        }
        None => tell_panel(app, owner, false),
    }
}

/// Tell the panel where the chat is: in its own window, or docked in the Session tab.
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
    app.get_webview_window(&crate::radios::chat_of(owner))
        .is_some()
}

/// Whether a label is a chat window's.
pub fn is_chat(label: &str) -> bool {
    label == WINDOW || label.starts_with("chat-")
}
