// SPDX-License-Identifier: MIT OR Apache-2.0
//! `RadioPost`'s modem interface, RPMI (`RadioPost`'s RP-4), spoken by the modem itself
//! (ADR-0153).
//!
//! A `RadioPost` program (the client, `RadioPost` Gateway) connects to a TCP port on loopback
//! and speaks JSON lines: `hello`, `callsigns`, `listen`, `connect`, `send`, and the events back.
//! Until ADR-0153 a translator inside `RadioPost` (its Aether adapter) turned those lines into
//! this daemon's control API over a WebSocket. That translator now lives here and talks to the
//! station in-process, as the VARA-compatible host interface does:
//!
//! * [`wire`] and [`base64`]: RP-4's lines, read and checked member by member (§2, §4).
//! * [`position`]: where a beacon says its station is (§4.4).
//! * [`bridge`]: one host's lines against one control connection (RP-4 §9.1's table), with no
//!   input or output of its own.
//! * [`server`]: the port, one thread a host, each with its own control connection, so its
//!   callsigns are its own claim (ADR-0106) and go with it.
//!
//! The first four came from `RadioPost`'s repository at `1f32420` (`core/rpmi`,
//! `adapters/aether`), the same author's, under the same licences.

pub mod base64;
pub mod bridge;
pub mod position;
pub mod server;
pub mod wire;

pub use server::{RpmiServer, port_for};
