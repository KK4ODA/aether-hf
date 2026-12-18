// SPDX-License-Identifier: MIT OR Apache-2.0
//! Files over a session, with resume (ADR-0159, `docs/spec/chat-protocol.md` §4.2 and §7.1).
//!
//! The sender's offer is a message: numbered, queued, receipted and sent again as any other. The
//! receiver answers it with a *want*, file data with no bytes, naming the byte it wants from:
//! that is its acceptance, and the same word after a session dropped asks for the rest. The
//! sender hands the link the file in pieces of at most [`PIECE_MAX`] bytes, paced as messages
//! are, so a message written meanwhile goes between two pieces; then the file's end. The
//! receiver keeps the pieces in order on disk, checks the SHA-256 once it holds the size, keeps
//! the file under a name of its own making, and says so with a want at the size. Nothing is
//! opened or run.

use aether_chat::Record;
use aether_chat::records::{self, FileEnd};

use super::files::{callsign_part, sha256_of};
use super::forms::hex;
use super::journal::{Dir, FileInfo, FileState, Message, MessageKind, MessageState, Written};
use super::service::{Chat, Out};

/// The most bytes a piece carries.
pub const PIECE_MAX: usize = 512;

/// The largest file sent: a megabyte is an hour at 2300 Hz and most of a day at 500 Hz.
pub const FILE_MAX: usize = 1 << 20;

/// What a piece's record adds to its bytes: header, counter, length and offset at their
/// longest.
const PIECE_OVERHEAD: usize = 1 + 3 + 2 + 5;

/// A piece smaller than this waits for the link to take what it holds, rather than go as a
/// sliver beside it.
const PIECE_MIN: usize = 64;

/// Where a file coming in is kept until it is whole.
fn partial_key(remote: &str, store: Option<u32>, counter: u32) -> String {
    format!(
        "partial/{}-{}-{counter}",
        callsign_part(remote),
        store.unwrap_or(0)
    )
}

/// Where the sender's copy is kept.
pub(super) fn out_key(remote: &str, id: u32) -> String {
    format!("out/{}-{id}", callsign_part(remote))
}

/// What a file offer heard says, under the store the other station now uses.
pub(super) fn file_offered(record: &Record, store: Option<u32>) -> Option<FileInfo> {
    let offer = records::FileOffer::read(record).ok()?;
    Some(FileInfo {
        name: offer.name,
        size: offer.size,
        sha256: hex(&offer.sha256),
        media: offer.media_type,
        state: FileState::Offered,
        done: 0,
        path: None,
        store,
        want_due: false,
        end_due: None,
        mismatches: 0,
    })
}

/// A file's name and media type as kept: trimmed, the media type defaulted.
///
/// # Errors
/// When the file is empty, or its name or media type does not fit.
pub(super) fn checked_file(
    name: &str,
    media: &str,
    bytes: &[u8],
) -> Result<(String, String), &'static str> {
    if bytes.is_empty() {
        return Err("the file is empty");
    }
    let name = name.trim();
    if name.is_empty() || name.len() > 200 {
        return Err("a file's name is 1 to 200 bytes");
    }
    let media = media.trim();
    let media = if media.is_empty() {
        "application/octet-stream"
    } else {
        media
    };
    if !media.is_ascii() || media.len() > 100 {
        return Err("a media type is ASCII, at most 100 characters");
    }
    Ok((name.to_owned(), media.to_owned()))
}

fn encoded(record: Result<Record, records::Error>) -> Option<Vec<u8>> {
    record.and_then(|r| r.encode()).ok()
}

impl Chat {
    /// The operator offers `to` a file. Queued as a message; its bytes go once `to` wants them.
    ///
    /// # Errors
    /// When the file is empty or too large, its name empty, or it is for every station (that
    /// goes as coded pieces: [`Chat::send_broadcast_file`]).
    pub fn send_file(
        &mut self,
        to: &str,
        name: &str,
        media: &str,
        bytes: &[u8],
        precedence: u8,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        if to == super::journal::ALL {
            return Err("a file goes to one station, in a session");
        }
        if bytes.len() > FILE_MAX {
            return Err("a file is at most 1 MiB: at 500 Hz that is most of a day on the air");
        }
        let (name, media) = checked_file(name, media, bytes)?;
        let file = FileInfo {
            name: name.clone(),
            size: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            sha256: hex(&sha256_of(bytes)),
            media,
            state: FileState::Offered,
            done: 0,
            path: None,
            store: None,
            want_due: false,
            end_due: None,
            mismatches: 0,
        };
        let message = self.journal_mut().add_out_kind(
            to,
            &name,
            precedence,
            false,
            Written::File(file.clone()),
            now_ms,
        );
        let key = out_key(to, message.id);
        if self.files.write(&key, bytes).is_err() {
            self.set(
                to,
                message.id,
                MessageState::Failed,
                None,
                Some("the file could not be kept on this computer"),
                now_ms,
            );
            return Err("the file could not be kept on this computer");
        }
        let message = self
            .journal_mut()
            .set_file(
                to,
                Dir::Out,
                message.id,
                FileInfo {
                    path: Some(key),
                    ..file
                },
                true,
            )
            .unwrap_or(message);
        let outs = self.queued_file(&message, now_ms);
        Ok((message, outs))
    }

    /// A message queued by the operator: handed over if its station's session is up.
    fn queued_file(&mut self, message: &Message, now_ms: u64) -> Vec<Out> {
        self.changed.push(message.clone());
        if self.session_remote() != Some(message.callsign.as_str()) {
            return Vec::new();
        }
        if let Some(session) = self.session.as_mut() {
            session.asked.push(message.id);
        }
        self.flush_now(now_ms)
    }

    /// The operator wants `callsign`'s file `id`: the want goes now, or in the next session.
    ///
    /// # Errors
    /// When there is no such file, or it is complete or cancelled.
    pub fn accept_file(
        &mut self,
        callsign: &str,
        id: u32,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        let (_, file) = self.file_of(callsign, Dir::In, id)?;
        if !matches!(file.state, FileState::Offered | FileState::Refused) {
            return Err("only a file offered can be accepted");
        }
        let message = self
            .change_file(
                callsign,
                Dir::In,
                id,
                FileInfo {
                    state: FileState::Accepted,
                    end_due: None,
                    ..file
                },
                true,
            )
            .ok_or("there is no such file")?;
        let mut outs = Vec::new();
        if self.session_remote() == Some(callsign) {
            if let Some(session) = self.session.as_mut() {
                session.accepted.push(id);
            }
            outs = self.flush_now(now_ms);
        }
        Ok((message, outs))
    }

    /// The operator does not want `callsign`'s file `id`: its end goes back, code 2.
    ///
    /// # Errors
    /// When there is no such file, or it is complete.
    pub fn refuse_file(
        &mut self,
        callsign: &str,
        id: u32,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        let (message, file) = self.file_of(callsign, Dir::In, id)?;
        if !matches!(file.state, FileState::Offered | FileState::Accepted) {
            return Err("only a file offered or coming can be refused");
        }
        self.files
            .remove(&partial_key(callsign, file.store, message.counter));
        let message = self
            .change_file(
                callsign,
                Dir::In,
                id,
                FileInfo {
                    state: FileState::Refused,
                    end_due: Some(FileEnd::Refused as u8),
                    want_due: false,
                    done: 0,
                    ..file
                },
                true,
            )
            .ok_or("there is no such file")?;
        let outs = if self.session_remote() == Some(callsign) {
            if let Some(session) = self.session.as_mut() {
                session.accepted.push(id);
            }
            self.flush_now(now_ms)
        } else {
            Vec::new()
        };
        Ok((message, outs))
    }

    /// The operator takes back file `id` offered to `callsign`: its end goes, code 1.
    ///
    /// # Errors
    /// When there is no such file, or it is complete or refused already.
    pub fn cancel_file(
        &mut self,
        callsign: &str,
        id: u32,
        now_ms: u64,
    ) -> Result<(Message, Vec<Out>), &'static str> {
        let (message, file) = self.file_of(callsign, Dir::Out, id)?;
        if !matches!(file.state, FileState::Offered | FileState::Accepted) {
            return Err("only a file offered or going can be cancelled");
        }
        // an offer that never went needs no end on the air
        let went = message.via.is_some();
        if let Some(session) = self.session.as_mut() {
            session.sending.remove(&id);
            if went {
                session.asked.push(id);
            }
        }
        self.change_file(
            callsign,
            Dir::Out,
            id,
            FileInfo {
                state: FileState::Cancelled,
                end_due: went.then_some(FileEnd::Cancelled as u8),
                ..file
            },
            true,
        );
        let message = self
            .set(
                callsign,
                id,
                MessageState::Failed,
                None,
                Some("cancelled"),
                now_ms,
            )
            .unwrap_or(message);
        let outs = if went && self.session_remote() == Some(callsign) {
            self.flush_now(now_ms)
        } else {
            Vec::new()
        };
        Ok((message, outs))
    }

    /// A file's bytes, for the operator to save: one received whole, or one this station
    /// offered.
    ///
    /// # Errors
    /// When there is no such file, or its bytes are not here.
    pub fn file_bytes(
        &self,
        callsign: &str,
        dir: Dir,
        id: u32,
    ) -> Result<(FileInfo, Vec<u8>), &'static str> {
        let (_, file) = self.file_of(callsign, dir, id)?;
        if dir == Dir::In && file.state != FileState::Complete {
            return Err("the file has not come whole");
        }
        let key = file.path.clone().ok_or("the file's bytes are not kept")?;
        let bytes = self
            .files
            .read(&key)
            .map_err(|_| "the file's bytes could not be read")?;
        Ok((file, bytes))
    }

    /// Where a file's bytes are kept on this computer, if on disk.
    #[must_use]
    pub fn file_path(&self, key: &str) -> Option<std::path::PathBuf> {
        self.files.path(key)
    }

    /// The message and its file.
    fn file_of(
        &self,
        callsign: &str,
        dir: Dir,
        id: u32,
    ) -> Result<(Message, FileInfo), &'static str> {
        let message = self
            .journal()
            .conversation(callsign)
            .and_then(|c| c.message(dir, id))
            .filter(|m| m.kind == MessageKind::File)
            .cloned()
            .ok_or("there is no such file")?;
        let file = message.file.clone().ok_or("there is no such file")?;
        Ok((message, file))
    }

    /// A file's part changed; written when `keep`. The changed message, shown.
    fn change_file(
        &mut self,
        callsign: &str,
        dir: Dir,
        id: u32,
        file: FileInfo,
        keep: bool,
    ) -> Option<Message> {
        let changed = self.journal_mut().set_file(callsign, dir, id, file, keep)?;
        self.changed.push(changed.clone());
        Some(changed)
    }

    /// A file offered by `remote` came: taken without asking when the operator named the
    /// station.
    pub(super) fn offered(&mut self, remote: &str, id: u32, _now_ms: u64) {
        let trusted = self
            .journal()
            .accept_files_from()
            .iter()
            .any(|call| call.eq_ignore_ascii_case(remote));
        if !trusted {
            return;
        }
        if let Ok((_, file)) = self.file_of(remote, Dir::In, id) {
            if file.size > FILE_MAX as u64 || file.state != FileState::Offered {
                return;
            }
            self.change_file(
                remote,
                Dir::In,
                id,
                FileInfo {
                    state: FileState::Accepted,
                    ..file
                },
                true,
            );
        }
    }

    /// File data or a file's end from the session's station.
    pub(super) fn file_record(&mut self, remote: &str, record: &Record, now_ms: u64) {
        match record.known_kind() {
            Some(aether_chat::Kind::FileData) => {
                let Ok((offset, bytes)) = records::read_file_data(record) else {
                    return;
                };
                if bytes.is_empty() {
                    self.wanted(remote, record.counter, offset, now_ms);
                } else {
                    self.piece(remote, record.counter, offset, &bytes);
                }
            }
            Some(aether_chat::Kind::FileEnd) => {
                let Ok(why) = records::read_file_end(record) else {
                    return;
                };
                if why == FileEnd::Refused as u8 {
                    self.refused(remote, record.counter, now_ms);
                } else {
                    self.ended(remote, record.counter, why);
                }
            }
            _ => {}
        }
    }

    /// A file of this station's, found by its offer's counter.
    fn out_file(&self, remote: &str, counter: u32) -> Option<(Message, FileInfo)> {
        let message = self
            .journal()
            .conversation(remote)?
            .messages
            .iter()
            .find(|m| m.dir == Dir::Out && m.kind == MessageKind::File && m.counter == counter)?
            .clone();
        let file = message.file.clone()?;
        Some((message, file))
    }

    /// A file of the other station's, found by its offer's counter in the store it now uses.
    fn in_file(&self, remote: &str, counter: u32) -> Option<(Message, FileInfo)> {
        let conversation = self.journal().conversation(remote)?;
        let store = conversation.peer.store;
        let message = conversation
            .messages
            .iter()
            .rev()
            .find(|m| {
                m.dir == Dir::In
                    && m.kind == MessageKind::File
                    && m.counter == counter
                    && m.file.as_ref().is_some_and(|f| f.store == store)
            })?
            .clone();
        let file = message.file.clone()?;
        Some((message, file))
    }

    /// The other station wants this station's file from `offset`: an acceptance, a resume, or
    /// at the size its word that the file came whole.
    fn wanted(&mut self, remote: &str, counter: u32, offset: u64, now_ms: u64) {
        let Some((message, file)) = self.out_file(remote, counter) else {
            return;
        };
        match file.state {
            FileState::Offered | FileState::Accepted if offset >= file.size => {
                if let Some(session) = self.session.as_mut() {
                    session.sending.remove(&message.id);
                }
                self.change_file(
                    remote,
                    Dir::Out,
                    message.id,
                    FileInfo {
                        state: FileState::Complete,
                        done: file.size,
                        ..file
                    },
                    true,
                );
                if !matches!(
                    message.state,
                    MessageState::Received | MessageState::Acknowledged
                ) {
                    self.set(
                        remote,
                        message.id,
                        MessageState::Received,
                        None,
                        Some("the file came whole"),
                        now_ms,
                    );
                }
            }
            FileState::Offered | FileState::Accepted => {
                if let Some(session) = self.session.as_mut() {
                    session.sending.insert(message.id, offset);
                    session.ended.remove(&message.id);
                    session.backlog = true;
                }
                self.change_file(
                    remote,
                    Dir::Out,
                    message.id,
                    FileInfo {
                        state: FileState::Accepted,
                        done: offset,
                        ..file
                    },
                    file.state != FileState::Accepted,
                );
            }
            FileState::Cancelled if file.end_due.is_none() => {
                // its end was lost: say it again
                self.change_file(
                    remote,
                    Dir::Out,
                    message.id,
                    FileInfo {
                        end_due: Some(FileEnd::Cancelled as u8),
                        ..file
                    },
                    true,
                );
            }
            _ => {}
        }
    }

    /// A piece of the other station's file.
    fn piece(&mut self, remote: &str, counter: u32, offset: u64, bytes: &[u8]) {
        let Some((message, file)) = self.in_file(remote, counter) else {
            return;
        };
        if file.state != FileState::Accepted {
            return;
        }
        let key = partial_key(remote, file.store, counter);
        let held = self.files.len(&key);
        if offset > held {
            // a gap: ask again from what is held, once
            if !file.want_due {
                if let Some(session) = self.session.as_mut() {
                    session.wanted.remove(&message.id);
                }
                self.change_file(
                    remote,
                    Dir::In,
                    message.id,
                    FileInfo {
                        want_due: true,
                        ..file
                    },
                    false,
                );
            }
            return;
        }
        let skip = usize::try_from(held - offset).unwrap_or(usize::MAX);
        let Some(new) = bytes.get(skip..) else {
            return;
        };
        let room = usize::try_from(file.size.saturating_sub(held)).unwrap_or(usize::MAX);
        let new = &new[..new.len().min(room)];
        if !new.is_empty() && self.files.append(&key, new).is_err() {
            return;
        }
        let held = self.files.len(&key);
        let file = FileInfo {
            done: held,
            want_due: false,
            ..file
        };
        if held >= file.size {
            self.whole(remote, &message, file);
        } else {
            self.change_file(remote, Dir::In, message.id, file, false);
        }
    }

    /// The other station's file is held whole: its SHA-256 says whether it is the file offered.
    fn whole(&mut self, remote: &str, message: &Message, file: FileInfo) {
        let key = partial_key(remote, file.store, message.counter);
        let matches = self
            .files
            .sha256(&key)
            .is_ok_and(|sha| hex(&sha) == file.sha256.to_ascii_lowercase());
        let file = if matches {
            match self.files.settle(&key, &callsign_part(remote), &file.name) {
                Ok(path) => FileInfo {
                    state: FileState::Complete,
                    path: Some(path),
                    want_due: true,
                    ..file
                },
                Err(_) => return,
            }
        } else {
            self.files.remove(&key);
            let mismatches = file.mismatches.saturating_add(1);
            if let Some(session) = self.session.as_mut() {
                session.wanted.remove(&message.id);
            }
            if mismatches >= 2 {
                FileInfo {
                    state: FileState::Corrupt,
                    done: 0,
                    mismatches,
                    end_due: Some(FileEnd::Refused as u8),
                    ..file
                }
            } else {
                FileInfo {
                    done: 0,
                    mismatches,
                    want_due: true,
                    ..file
                }
            }
        };
        self.change_file(remote, Dir::In, message.id, file, true);
    }

    /// The other station refused this station's file.
    fn refused(&mut self, remote: &str, counter: u32, now_ms: u64) {
        let Some((message, file)) = self.out_file(remote, counter) else {
            return;
        };
        if matches!(file.state, FileState::Complete | FileState::Refused) {
            return;
        }
        if let Some(session) = self.session.as_mut() {
            session.sending.remove(&message.id);
        }
        self.change_file(
            remote,
            Dir::Out,
            message.id,
            FileInfo {
                state: FileState::Refused,
                end_due: None,
                ..file
            },
            true,
        );
        self.set(
            remote,
            message.id,
            MessageState::Failed,
            None,
            Some("refused"),
            now_ms,
        );
    }

    /// The other station's file ended: complete (ask for the rest if any is missing) or
    /// cancelled.
    fn ended(&mut self, remote: &str, counter: u32, why: u8) {
        let Some((message, file)) = self.in_file(remote, counter) else {
            return;
        };
        if why == FileEnd::Cancelled as u8 {
            if matches!(file.state, FileState::Complete | FileState::Cancelled) {
                return;
            }
            self.files.remove(&partial_key(remote, file.store, counter));
            self.change_file(
                remote,
                Dir::In,
                message.id,
                FileInfo {
                    state: FileState::Cancelled,
                    done: 0,
                    want_due: false,
                    end_due: None,
                    ..file
                },
                true,
            );
        } else if file.state == FileState::Complete && !file.want_due {
            // the sender did not hear that it came whole: say it again
            self.change_file(
                remote,
                Dir::In,
                message.id,
                FileInfo {
                    want_due: true,
                    ..file
                },
                false,
            );
        } else if file.state == FileState::Accepted {
            let held = self.files.len(&partial_key(remote, file.store, counter));
            if held < file.size && !file.want_due {
                if let Some(session) = self.session.as_mut() {
                    session.wanted.remove(&message.id);
                }
                self.change_file(
                    remote,
                    Dir::In,
                    message.id,
                    FileInfo {
                        want_due: true,
                        ..file
                    },
                    false,
                );
            }
        }
    }

    /// Whether files give the session anything to hand the link.
    pub(super) fn file_work(&self, remote: &str) -> bool {
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        if !session.sending.is_empty() {
            return true;
        }
        self.journal().conversation(remote).is_some_and(|c| {
            c.messages.iter().any(|m| {
                let Some(file) = m.file.as_ref() else {
                    return false;
                };
                match (m.dir, file.state) {
                    (Dir::In, FileState::Accepted) => {
                        file.want_due || !session.wanted.contains(&m.id)
                    }
                    (Dir::In, FileState::Complete) => file.want_due,
                    (Dir::Out, FileState::Accepted) => {
                        file.done >= file.size
                            && !session.sending.contains_key(&m.id)
                            && !session.ended.contains(&m.id)
                    }
                    _ => file.end_due.is_some(),
                }
            })
        })
    }

    /// What files hand the link: wants and ends first, then pieces as the pacing allows.
    pub(super) fn file_outs(&mut self, remote: &str, _now_ms: u64) -> Vec<Out> {
        let Some(conversation) = self.journal().conversation(remote) else {
            return Vec::new();
        };
        let peer_store = conversation.peer.store;
        let messages: Vec<Message> = conversation
            .messages
            .iter()
            .filter(|m| m.kind == MessageKind::File)
            .cloned()
            .collect();
        let suspended = self.journal().suspended();
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let accepted = session.accepted.clone();
        let asked = session.asked.clone();
        let wanted = session.wanted.clone();
        let ended = session.ended.clone();
        let session_sending = |chat: &Self, id: u32| {
            chat.session
                .as_ref()
                .is_some_and(|s| s.sending.contains_key(&id))
        };
        let mut outs = Vec::new();
        for message in &messages {
            let Some(file) = message.file.clone() else {
                continue;
            };
            let id = message.id;
            // while suspended only what the operator did in this session goes
            let allowed = |list: &Vec<u32>| !suspended || list.contains(&id);
            match (message.dir, file.state) {
                (Dir::In, FileState::Accepted) if allowed(&accepted) => {
                    if file.store != peer_store || (!file.want_due && wanted.contains(&id)) {
                        continue;
                    }
                    outs.extend(self.want(remote, message, file));
                }
                (Dir::In, FileState::Complete) if file.want_due && file.store == peer_store => {
                    if let Some(bytes) = encoded(records::file_want(message.counter, file.size)) {
                        outs.push(Out::Send(bytes));
                    }
                    self.change_file(
                        remote,
                        Dir::In,
                        id,
                        FileInfo {
                            want_due: false,
                            ..file
                        },
                        true,
                    );
                }
                (Dir::Out, FileState::Accepted)
                    if file.done >= file.size
                        && !session_sending(self, id)
                        && !ended.contains(&id)
                        && allowed(&asked) =>
                {
                    // sent whole in an earlier session, no word since that it came: end again
                    if let Ok(bytes) =
                        records::file_end(message.counter, FileEnd::Complete).encode()
                    {
                        outs.push(Out::Send(bytes));
                    }
                    if let Some(session) = self.session.as_mut() {
                        session.ended.insert(id);
                    }
                }
                (_, _) if file.end_due.is_some() && (allowed(&asked) || allowed(&accepted)) => {
                    let Some(why) = file.end_due else {
                        continue;
                    };
                    if message.dir == Dir::In && file.store != peer_store {
                        continue;
                    }
                    if let Ok(bytes) = records::file_end(message.counter, end_of(why)).encode() {
                        outs.push(Out::Send(bytes));
                    }
                    self.change_file(
                        remote,
                        message.dir,
                        id,
                        FileInfo {
                            end_due: None,
                            ..file
                        },
                        true,
                    );
                }
                _ => {}
            }
        }
        outs.extend(self.pieces(remote, &messages, suspended, &asked));
        outs
    }

    /// The want for a file coming: from what is held.
    fn want(&mut self, remote: &str, message: &Message, file: FileInfo) -> Option<Out> {
        let id = message.id;
        let held = self
            .files
            .len(&partial_key(remote, file.store, message.counter));
        let out = encoded(records::file_want(message.counter, held)).map(Out::Send);
        if let Some(session) = self.session.as_mut() {
            session.wanted.insert(id);
        }
        if file.want_due || file.done != held {
            let keep = file.want_due;
            self.change_file(
                remote,
                Dir::In,
                id,
                FileInfo {
                    want_due: false,
                    done: held,
                    ..file
                },
                keep,
            );
        }
        out
    }

    /// Pieces of the files going, as the pacing allows; a file's end after its last piece.
    fn pieces(
        &mut self,
        remote: &str,
        messages: &[Message],
        suspended: bool,
        asked: &[u32],
    ) -> Vec<Out> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let mut going: Vec<(u32, u64)> = session
            .sending
            .iter()
            .map(|(id, offset)| (*id, *offset))
            .filter(|(id, _)| !suspended || asked.contains(id))
            .collect();
        let precedence_of = |id: u32| {
            messages
                .iter()
                .find(|m| m.dir == Dir::Out && m.id == id)
                .map_or(0, |m| m.precedence)
        };
        going.sort_by_key(|(id, _)| (std::cmp::Reverse(precedence_of(*id)), *id));
        let mut room = self.room;
        let mut outs = Vec::new();
        let mut held_back = false;
        for (id, mut offset) in going {
            let Some(message) = messages.iter().find(|m| m.dir == Dir::Out && m.id == id) else {
                continue;
            };
            let Some(file) = message.file.clone() else {
                continue;
            };
            let Some(key) = file.path.clone() else {
                continue;
            };
            while offset < file.size {
                let budget = if room.link_empty {
                    PIECE_MAX
                } else {
                    room.left.saturating_sub(PIECE_OVERHEAD).min(PIECE_MAX)
                };
                if budget < PIECE_MIN && !room.link_empty {
                    held_back = true;
                    break;
                }
                let Ok(chunk) = self.files.read_at(&key, offset, budget) else {
                    break;
                };
                if chunk.is_empty() {
                    break;
                }
                let Some(bytes) = encoded(records::file_data(message.counter, offset, &chunk))
                else {
                    break;
                };
                room.left = room.left.saturating_sub(bytes.len());
                room.link_empty = false;
                offset += u64::try_from(chunk.len()).unwrap_or(0);
                outs.push(Out::Send(bytes));
            }
            let finished = offset >= file.size;
            if finished
                && let Ok(bytes) = records::file_end(message.counter, FileEnd::Complete).encode()
            {
                outs.push(Out::Send(bytes));
            }
            if let Some(session) = self.session.as_mut() {
                if finished {
                    session.sending.remove(&id);
                    session.ended.insert(id);
                } else {
                    session.sending.insert(id, offset);
                }
            }
            self.change_file(
                remote,
                Dir::Out,
                id,
                FileInfo {
                    done: offset,
                    ..file
                },
                false,
            );
            if held_back {
                break;
            }
        }
        self.room = room;
        if let Some(session) = self.session.as_mut() {
            session.backlog |= !session.sending.is_empty();
        }
        outs
    }

    /// Name the stations whose files are taken without asking.
    pub fn set_accept_files_from(&mut self, stations: Vec<String>) {
        self.journal_mut().set_accept_files_from(stations);
    }
}

const fn end_of(code: u8) -> FileEnd {
    match code {
        0 => FileEnd::Complete,
        2 => FileEnd::Refused,
        _ => FileEnd::Cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::super::journal::Journal;
    use super::super::service::Room;
    use super::*;

    const A: &str = "KK4ODA";
    const B: &str = "KK4ODA-2";

    fn chat(store: u32) -> Chat {
        Chat::new(Journal::in_memory(store))
    }

    /// A file of `n` bytes no two runs of which repeat soon.
    fn file(n: usize) -> Vec<u8> {
        let mut x: u32 = 0x1234_5678;
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x.to_le_bytes()[0]
            })
            .collect()
    }

    /// What one side hands the link, carried until `budget` bytes have crossed; what is past
    /// the budget is lost with the session. Whether all of it crossed.
    fn carry(
        from: &mut Chat,
        to: &mut Chat,
        outs: Vec<Out>,
        t: u64,
        budget: &mut usize,
    ) -> (bool, Vec<Out>) {
        let mut answers = Vec::new();
        for out in outs {
            let (bytes, reference) = match out {
                Out::Send(b) => (b, None),
                Out::Track(b, r) => (b, Some(r)),
                Out::Datagram(_) => continue,
            };
            if bytes.len() > *budget {
                *budget = 0;
                return (false, answers);
            }
            *budget -= bytes.len();
            if let Some(r) = reference {
                from.delivered(&r, true, t);
            }
            let (took, answer) = to.received(&bytes, t);
            assert!(took, "chat should take its own records");
            answers.extend(answer);
        }
        (true, answers)
    }

    /// A session between `a` and `b`, run until quiet or until `budget` bytes have crossed.
    /// Whether it ran until quiet.
    fn session(a: &mut Chat, b: &mut Chat, t: &mut u64, mut budget: usize) -> bool {
        let mut to_b = a.session_up(B, true, *t);
        let mut to_a = b.session_up(A, true, *t);
        let mut quiet = 0;
        let whole = loop {
            *t += 1000;
            a.set_room(Room::of(1200, 0));
            b.set_room(Room::of(1200, 0));
            to_b.extend(a.tick(*t));
            to_a.extend(b.tick(*t));
            if to_a.is_empty() && to_b.is_empty() {
                quiet += 1;
                if quiet > 8 {
                    break true;
                }
                continue;
            }
            quiet = 0;
            let (ok, back) = carry(a, b, std::mem::take(&mut to_b), *t, &mut budget);
            to_a.extend(back);
            if !ok {
                break false;
            }
            let (ok, back) = carry(b, a, std::mem::take(&mut to_a), *t, &mut budget);
            to_b.extend(back);
            if !ok {
                break false;
            }
        };
        a.session_down(*t);
        b.session_down(*t);
        whole
    }

    fn in_file(chat: &Chat, from: &str) -> FileInfo {
        chat.journal()
            .conversation(from)
            .and_then(|c| {
                c.messages
                    .iter()
                    .find(|m| m.dir == Dir::In && m.kind == MessageKind::File)
            })
            .and_then(|m| m.file.clone())
            .expect("a file offered")
    }

    fn out_file(chat: &Chat, to: &str, id: u32) -> (MessageState, FileInfo) {
        let m = chat
            .journal()
            .conversation(to)
            .and_then(|c| c.message(Dir::Out, id))
            .expect("the offer");
        (m.state, m.file.clone().expect("its file"))
    }

    #[test]
    fn a_file_over_a_session_dropped_twice_comes_whole() {
        let (mut a, mut b) = (chat(1), chat(2));
        let data = file(20_000);
        let mut t = 0;
        let (offer, _) = a
            .send_file(B, "map.png", "image/png", &data, 0, t)
            .expect("offered");
        // the offer crosses; nobody has accepted it yet
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        assert_eq!(in_file(&b, A).state, FileState::Offered);
        b.accept_file(A, in_file_id(&b), t).expect("accepted");
        // two sessions cut part way
        assert!(!session(&mut a, &mut b, &mut t, 6_000));
        let first = in_file(&b, A).done;
        assert!(first > 0 && first < 20_000, "part of it came: {first}");
        assert!(!session(&mut a, &mut b, &mut t, 7_000));
        let second = in_file(&b, A).done;
        assert!(
            second > first,
            "the rest went on from where it stopped: {second} after {first}"
        );
        // the third carries the rest
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        let got = in_file(&b, A);
        assert_eq!(got.state, FileState::Complete);
        let (_, bytes) = b.file_bytes(A, Dir::In, in_file_id(&b)).expect("its bytes");
        assert!(bytes == data, "the file should come byte for byte");
        let (state, sent) = out_file(&a, B, offer.id);
        assert_eq!(sent.state, FileState::Complete);
        assert_eq!(state, MessageState::Received);
    }

    fn in_file_id(chat: &Chat) -> u32 {
        chat.journal()
            .conversation(A)
            .and_then(|c| {
                c.messages
                    .iter()
                    .find(|m| m.dir == Dir::In && m.kind == MessageKind::File)
            })
            .map(|m| m.id)
            .expect("a file offered")
    }

    #[test]
    fn a_file_refused_ends_at_its_sender() {
        let (mut a, mut b) = (chat(1), chat(2));
        let mut t = 0;
        let (offer, _) = a
            .send_file(B, "big.bin", "", &file(4000), 0, t)
            .expect("offered");
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        b.refuse_file(A, in_file_id(&b), t).expect("refused");
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        let (state, sent) = out_file(&a, B, offer.id);
        assert_eq!(
            (sent.state, state),
            (FileState::Refused, MessageState::Failed)
        );
        assert_eq!(in_file(&b, A).state, FileState::Refused);
    }

    #[test]
    fn a_file_cancelled_part_way_is_dropped_at_its_receiver() {
        let (mut a, mut b) = (chat(1), chat(2));
        b.set_accept_files_from(vec![A.to_owned()]);
        let mut t = 0;
        let (offer, _) = a
            .send_file(B, "big.bin", "", &file(20_000), 0, t)
            .expect("offered");
        assert!(!session(&mut a, &mut b, &mut t, 5_000));
        assert!(in_file(&b, A).done > 0, "it was taken without asking");
        a.cancel_file(B, offer.id, t).expect("cancelled");
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        let got = in_file(&b, A);
        assert_eq!((got.state, got.done), (FileState::Cancelled, 0));
        assert!(b.file_bytes(A, Dir::In, in_file_id(&b)).is_err());
    }

    #[test]
    fn a_file_whose_bytes_do_not_match_is_asked_again_then_given_up() {
        let (mut a, mut b) = (chat(1), chat(2));
        b.set_accept_files_from(vec![A.to_owned()]);
        let mut t = 0;
        let data = file(3000);
        let (offer, _) = a
            .send_file(B, "a.txt", "text/plain", &data, 0, t)
            .expect("offered");
        // the sender's copy changes under it: the SHA-256 offered no longer matches
        let key = out_key(B, offer.id);
        a.files
            .write(
                &key,
                &file(2999).iter().chain(b"!").copied().collect::<Vec<_>>(),
            )
            .unwrap();
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        let got = in_file(&b, A);
        assert_eq!((got.state, got.mismatches), (FileState::Corrupt, 2));
        let (_, sent) = out_file(&a, B, offer.id);
        assert_eq!(sent.state, FileState::Refused, "the receiver's end said so");
        // and a good copy the second time comes whole
        let (mut a, mut b) = (chat(1), chat(2));
        b.set_accept_files_from(vec![A.to_owned()]);
        let (offer, _) = a
            .send_file(B, "a.txt", "text/plain", &data, 0, t)
            .expect("offered");
        let key = out_key(B, offer.id);
        a.files
            .write(&key, &file(3000).iter().map(|b| b ^ 1).collect::<Vec<_>>())
            .unwrap();
        assert!(!session(&mut a, &mut b, &mut t, 2_000));
        a.files.write(&key, &data).unwrap();
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        let got = in_file(&b, A);
        assert_eq!((got.state, got.mismatches), (FileState::Complete, 1));
    }

    #[test]
    fn a_message_written_during_a_file_goes_between_its_pieces() {
        let (mut a, mut b) = (chat(1), chat(2));
        b.set_accept_files_from(vec![A.to_owned()]);
        let mut t = 0;
        a.send_file(B, "big.bin", "", &file(20_000), 0, t)
            .expect("offered");
        let mut to_b = a.session_up(B, true, t);
        let mut to_a = b.session_up(A, true, t);
        let mut budget = usize::MAX;
        let mut pieces_before = 0;
        let mut written = None;
        for _ in 0..200 {
            t += 1000;
            a.set_room(Room::of(1200, 0));
            b.set_room(Room::of(1200, 0));
            to_b.extend(a.tick(t));
            to_a.extend(b.tick(t));
            let started = b
                .journal()
                .conversation(A)
                .is_some_and(|c| c.messages.iter().any(|m| m.kind == MessageKind::File));
            if written.is_none() && started && in_file(&b, A).done > 2000 {
                pieces_before = in_file(&b, A).done;
                written = Some(a.send(B, "MAYDAY", 3, true, t).0.id);
            }
            if let Some(id) = written
                && b.journal().conversation(A).is_some_and(|c| {
                    c.messages
                        .iter()
                        .any(|m| m.dir == Dir::In && m.text == "MAYDAY")
                })
            {
                let done = in_file(&b, A).done;
                assert!(
                    done < 20_000,
                    "the emergency came before the file ended: {done}"
                );
                assert!(
                    done <= pieces_before + 2 * 1200,
                    "within a transmission or two: {done} after {pieces_before}"
                );
                let _ = id;
                return;
            }
            let (_, back) = carry(&mut a, &mut b, std::mem::take(&mut to_b), t, &mut budget);
            to_a.extend(back);
            let (_, back) = carry(&mut b, &mut a, std::mem::take(&mut to_a), t, &mut budget);
            to_b.extend(back);
        }
        panic!("the emergency never came");
    }

    #[test]
    fn while_suspended_a_file_waits_until_the_operator_acts() {
        let (mut a, mut b) = (chat(1), chat(2));
        let mut t = 0;
        a.send_file(B, "map.png", "image/png", &file(5000), 0, t)
            .expect("offered");
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        b.suspend(true, t);
        // accepted before the session, while suspended: no want goes by itself
        b.accept_file(A, in_file_id(&b), t).expect("accepted");
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        assert_eq!(in_file(&b, A).done, 0, "nothing was asked for");
        // accepted again in the session: that is the operator's act now
        let mut to_b = a.session_up(B, true, t);
        let mut to_a = b.session_up(A, true, t);
        let mut budget = usize::MAX;
        let file_id = in_file_id(&b);
        let file = in_file(&b, A);
        b.change_file(
            A,
            Dir::In,
            file_id,
            FileInfo {
                state: FileState::Offered,
                ..file
            },
            true,
        );
        to_a.extend(b.accept_file(A, file_id, t).expect("accepted").1);
        for _ in 0..40 {
            t += 1000;
            a.set_room(Room::of(1200, 0));
            b.set_room(Room::of(1200, 0));
            to_b.extend(a.tick(t));
            to_a.extend(b.tick(t));
            let (_, back) = carry(&mut a, &mut b, std::mem::take(&mut to_b), t, &mut budget);
            to_a.extend(back);
            let (_, back) = carry(&mut b, &mut a, std::mem::take(&mut to_a), t, &mut budget);
            to_b.extend(back);
        }
        assert_eq!(in_file(&b, A).state, FileState::Complete);
    }

    #[test]
    fn a_file_name_from_the_air_is_kept_under_a_safe_name() {
        let (mut a, mut b) = (chat(1), chat(2));
        b.set_accept_files_from(vec![A.to_owned()]);
        let mut t = 0;
        a.send_file(B, "../../etc/passwd", "", &file(100), 0, t)
            .expect("offered");
        assert!(session(&mut a, &mut b, &mut t, usize::MAX));
        let got = in_file(&b, A);
        assert_eq!(got.state, FileState::Complete);
        let path = got.path.expect("kept");
        assert!(!path.contains(".."), "kept as {path}");
        assert!(path.ends_with("passwd"), "kept as {path}");
    }
}
