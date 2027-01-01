//! Aether HF link layer.
//!
//! The production port of `model/aether_model/link/`. The Python model remains the
//! specification (ADR-0001), and `tests/model_vectors.rs` and `tests/granted_vectors.rs` check
//! this crate against vectors it generates.
//!
//! * [`frames`] — the wire formats, data and control.
//! * [`rate`] — the rate controller: the rung a station's own data goes at (ADR-0099).
//! * [`phy`] — what the engine needs from a physical layer, and nothing more.
//! * [`granted`] — the link engine, granted slots (ADR-0069).
//! * [`datagram`] — another program's frames outside sessions (ADR-0019).
//! * [`digipeater`] — a station that relays an FM session inside the master's schedule
//!   (ADR-0152).

pub mod datagram;
pub mod digipeater;
pub mod frames;
pub mod granted;
pub mod phy;
pub mod rate;

pub use digipeater::{DigiAction, Digipeater, Relay};
pub use frames::{
    BeaconBody, BeaconLevels, BeaconPosition, CAP_VIA, CONTROL_BYTES, ConnectBody, DATA_HEADER,
    DataHeader, DataKind, FrameError, GRANT_WIDE_BYTES, GrantFrame, GrantKind, HeardLevel,
    IdentFrame, ProbeBody, VIA_BODY_BYTES, ViaBody, WIDE_WINDOW, WINDOW, beacon_code,
    ident_callsign, identification_frames, is_identification,
};
pub use granted::{
    Action, CALLER_IDENTIFIED, DataHeard, GrantConfig, GrantStats, GrantedEngine, IdentifyBy,
    LadderRung, MAX_CALL_TRIES, ProbeResult, QUICK_FIRST_TRIES, State, rate_controller_for,
};
pub use phy::{Container, HarqBuffer, PhyTiming, SoftFrame, TxFrame};
pub use rate::{AWGN_THRESHOLD_DB, FrameOutcome, RateController, usable_modes};
