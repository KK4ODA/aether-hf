//! The bench's log: one line a thing that happened, in a file beside the recordings (it goes
//! to the project with them) and the newest lines in the window.

use std::{
    collections::VecDeque,
    io::Write as _,
    path::PathBuf,
    sync::{Arc, Mutex},
};

/// How many lines the window keeps.
const KEEP: usize = 300;

/// A log shared by the window's commands and the run thread. Clones share it.
#[derive(Clone, Default)]
pub struct Log {
    lines: Arc<Mutex<VecDeque<String>>>,
    file: Arc<Mutex<Option<PathBuf>>>,
}

impl Log {
    /// A log that also writes to `file`.
    #[must_use]
    pub fn to_file(file: PathBuf) -> Self {
        let log = Self::default();
        if let Ok(mut f) = log.file.lock() {
            *f = Some(file);
        }
        log
    }

    /// Say something.
    pub fn say(&self, text: impl AsRef<str>) {
        let line = format!("{} {}", crate::files::rfc3339_now(), text.as_ref());
        if let Ok(f) = self.file.lock()
            && let Some(path) = f.as_ref()
            && let Ok(mut out) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
        {
            let _ = writeln!(out, "{line}");
        }
        if let Ok(mut lines) = self.lines.lock() {
            lines.push_back(line);
            while lines.len() > KEEP {
                lines.pop_front();
            }
        }
    }

    /// The newest lines, oldest first.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        self.lines
            .lock()
            .map(|l| l.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Where it is written.
    #[must_use]
    pub fn path(&self) -> Option<PathBuf> {
        self.file.lock().ok().and_then(|f| f.clone())
    }
}
