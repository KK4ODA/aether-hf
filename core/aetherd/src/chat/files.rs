// SPDX-License-Identifier: MIT OR Apache-2.0
//! Where a chat file's bytes are kept (ADR-0159): `chat/files/` beside the configuration, or
//! memory for the tests and a daemon with no folder.
//!
//! Every name is the daemon's own making: the sender's copy is `out/<callsign>-<id>`, a file
//! coming in is `partial/<callsign>-<store>-<counter>`, and a file received whole is
//! `<callsign>/<safe name>`. A name the other station gave is never a path: [`safe_name`] keeps
//! letters, digits, `.`, `-` and `_`, and no name starts with a dot. Nothing here opens or runs
//! a file; the bytes are data.

use std::collections::BTreeMap;
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::PathBuf;

use sha2::{Digest as _, Sha256};

/// The folder under the journal's.
pub const DIR: &str = "files";

/// The longest name kept, in characters.
const NAME_MAX: usize = 80;

/// A chat file's bytes, on disk or in memory.
#[derive(Debug, Default)]
pub struct Files {
    dir: Option<PathBuf>,
    memory: BTreeMap<String, Vec<u8>>,
}

impl Files {
    /// Files kept in `dir`.
    #[must_use]
    pub const fn at(dir: PathBuf) -> Self {
        Self {
            dir: Some(dir),
            memory: BTreeMap::new(),
        }
    }

    /// Files kept in memory.
    #[must_use]
    pub const fn in_memory() -> Self {
        Self {
            dir: None,
            memory: BTreeMap::new(),
        }
    }

    /// Where `key` is kept on disk.
    #[must_use]
    pub fn path(&self, key: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|dir| dir.join(key))
    }

    /// `bytes` as `key`, replacing what was there.
    ///
    /// # Errors
    /// When the disk refuses it.
    pub fn write(&mut self, key: &str, bytes: &[u8]) -> std::io::Result<()> {
        if let Some(path) = self.path(key) {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(path, bytes)
        } else {
            self.memory.insert(key.to_owned(), bytes.to_vec());
            Ok(())
        }
    }

    /// `bytes` added to the end of `key`.
    ///
    /// # Errors
    /// When the disk refuses it.
    pub fn append(&mut self, key: &str, bytes: &[u8]) -> std::io::Result<()> {
        if let Some(path) = self.path(key) {
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)?
                .write_all(bytes)
        } else {
            self.memory
                .entry(key.to_owned())
                .or_default()
                .extend_from_slice(bytes);
            Ok(())
        }
    }

    /// How many bytes `key` holds: 0 when it is not there.
    #[must_use]
    pub fn len(&self, key: &str) -> u64 {
        match self.path(key) {
            Some(path) => std::fs::metadata(path).map_or(0, |m| m.len()),
            None => self
                .memory
                .get(key)
                .map_or(0, |b| u64::try_from(b.len()).unwrap_or(u64::MAX)),
        }
    }

    /// Whether `key` is there.
    #[must_use]
    pub fn exists(&self, key: &str) -> bool {
        match self.path(key) {
            Some(path) => path.exists(),
            None => self.memory.contains_key(key),
        }
    }

    /// Up to `most` bytes of `key` from `offset`.
    ///
    /// # Errors
    /// When it cannot be read.
    pub fn read_at(&self, key: &str, offset: u64, most: usize) -> std::io::Result<Vec<u8>> {
        if let Some(path) = self.path(key) {
            let mut file = std::fs::File::open(path)?;
            file.seek(SeekFrom::Start(offset))?;
            let mut out = Vec::with_capacity(most);
            file.take(u64::try_from(most).unwrap_or(u64::MAX))
                .read_to_end(&mut out)?;
            Ok(out)
        } else {
            let bytes = self.memory.get(key).ok_or_else(not_found)?;
            let start = usize::try_from(offset)
                .unwrap_or(usize::MAX)
                .min(bytes.len());
            let end = start.saturating_add(most).min(bytes.len());
            Ok(bytes[start..end].to_vec())
        }
    }

    /// All of `key`.
    ///
    /// # Errors
    /// When it cannot be read.
    pub fn read(&self, key: &str) -> std::io::Result<Vec<u8>> {
        match self.path(key) {
            Some(path) => std::fs::read(path),
            None => self.memory.get(key).cloned().ok_or_else(not_found),
        }
    }

    /// The SHA-256 of `key`, read a block at a time.
    ///
    /// # Errors
    /// When it cannot be read.
    pub fn sha256(&self, key: &str) -> std::io::Result<[u8; 32]> {
        let mut hasher = Sha256::new();
        match self.path(key) {
            Some(path) => {
                let mut file = std::fs::File::open(path)?;
                let mut block = vec![0u8; 64 * 1024];
                loop {
                    let n = file.read(&mut block)?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&block[..n]);
                }
            }
            None => hasher.update(self.memory.get(key).ok_or_else(not_found)?),
        }
        Ok(hasher.finalize().into())
    }

    /// `key` gone. Nothing happens when it was not there.
    pub fn remove(&mut self, key: &str) {
        if let Some(path) = self.path(key) {
            let _ = std::fs::remove_file(path);
        } else {
            self.memory.remove(key);
        }
    }

    /// `from` moved to a free name in folder `folder` made from `name`. The key it is kept
    /// under now.
    ///
    /// # Errors
    /// When the disk refuses it.
    pub fn settle(&mut self, from: &str, folder: &str, name: &str) -> std::io::Result<String> {
        let name = safe_name(name);
        let (stem, extension) = match name.rfind('.') {
            Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
            _ => (name.as_str(), ""),
        };
        let mut key = format!("{folder}/{name}");
        let mut n = 2;
        while self.exists(&key) {
            key = format!("{folder}/{stem}-{n}{extension}");
            n += 1;
        }
        if let (Some(source), Some(target)) = (self.path(from), self.path(&key)) {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::rename(source, target)?;
        } else {
            let bytes = self.memory.remove(from).ok_or_else(not_found)?;
            self.memory.insert(key.clone(), bytes);
        }
        Ok(key)
    }
}

fn not_found() -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::NotFound, "no such file")
}

/// A name the other station gave, made safe to keep: letters, digits, `.`, `-` and `_`, every
/// other character a `_`, no dot first, at most [`NAME_MAX`] characters, never empty.
#[must_use]
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut safe: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    while safe.starts_with('.') {
        safe.remove(0);
    }
    if safe.chars().count() > NAME_MAX {
        // keep the extension: it says what the file is
        let extension: String = safe
            .rfind('.')
            .map(|dot| safe[dot..].chars().take(12).collect())
            .unwrap_or_default();
        let keep = NAME_MAX - extension.chars().count();
        safe = safe.chars().take(keep).collect::<String>() + &extension;
    }
    if safe.is_empty() || safe.chars().all(|c| c == '_') {
        "file".to_owned()
    } else {
        safe
    }
}

/// A callsign as a part of a file's name: `/` cannot be in one.
#[must_use]
pub fn callsign_part(callsign: &str) -> String {
    callsign.replace('/', "_")
}

/// The SHA-256 of `bytes`.
#[must_use]
pub fn sha256_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_the_air_never_leaves_the_folder_nor_hides() {
        assert_eq!(safe_name("map.png"), "map.png");
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("..\\..\\Windows\\evil.exe"), "evil.exe");
        assert_eq!(safe_name(".bashrc"), "bashrc");
        assert_eq!(safe_name("..."), "file");
        assert_eq!(safe_name("a b;c.txt"), "a_b_c.txt");
        assert_eq!(safe_name("ñ.txt"), "_.txt");
        assert_eq!(safe_name(""), "file");
        let long = format!("{}.jpeg", "x".repeat(200));
        let kept = safe_name(&long);
        assert_eq!(kept.chars().count(), NAME_MAX);
        assert!(
            std::path::Path::new(&kept)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("jpeg"))
        );
    }

    #[test]
    fn a_file_settles_under_a_free_name() {
        let dir = std::env::temp_dir().join(format!("aether-chat-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for mut files in [Files::at(dir.clone()), Files::in_memory()] {
            files.append("partial/A-1-1", b"abc").expect("writes");
            files.append("partial/A-1-1", b"def").expect("writes");
            assert_eq!(files.len("partial/A-1-1"), 6);
            assert_eq!(files.read_at("partial/A-1-1", 2, 3).expect("reads"), b"cde");
            assert_eq!(files.read_at("partial/A-1-1", 5, 9).expect("reads"), b"f");
            assert_eq!(
                files.sha256("partial/A-1-1").expect("reads"),
                sha256_of(b"abcdef")
            );
            let first = files
                .settle("partial/A-1-1", "A", "map.png")
                .expect("moves");
            assert_eq!(first, "A/map.png");
            files.write("partial/A-1-2", b"x").expect("writes");
            let second = files
                .settle("partial/A-1-2", "A", "map.png")
                .expect("moves");
            assert_eq!(second, "A/map-2.png");
            assert!(!files.exists("partial/A-1-2"));
            assert_eq!(files.read(&second).expect("reads"), b"x");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
