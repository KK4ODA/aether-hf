//! Aether Chat's records (ADR-0154, `docs/spec/chat-protocol.md`): the port of
//! `aether_model.chat`.
//!
//! Two stations that both state the chat capability (ADR-0155) put their conversation in the
//! session's byte stream as records, and a station speaking to every station in range, or to one
//! without a session, puts the same records in a datagram of frame type 3 (ADR-0156). Sans-IO:
//! bytes in, records out. Nothing here hides what a record says: text is UTF-8, numbers are
//! plain, every encoding is published.

pub mod coding;
pub mod records;

pub use records::{
    AckKind, ChatDatagram, Error, FileEnd, FileOffer, Greeting, Kind, Precedence, Record, Seal,
    Status, StreamReader, TaskState,
};
