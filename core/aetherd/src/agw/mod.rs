// SPDX-License-Identifier: MIT OR Apache-2.0
//! The AGW port (ADR-0125 §8, roadmap P10-10): AGWPE's TCP interface, which packet programs
//! (RMS Packet, Winlink Express's packet mode, Pat, APRS programs) use to reach a TNC. On the
//! FM air the station is that TNC: UI frames and raw frames go out as 1200 Bd packet, and the
//! port runs AX.25 connected mode itself, as AGWPE and Dire Wolf do.

pub mod frame;
pub mod links;
pub mod server;
