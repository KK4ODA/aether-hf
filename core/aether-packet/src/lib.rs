//! Legacy packet beside Aether FM (ADR-0125, FM-13): the port of `aether_model.packet`.
//!
//! Built from public specifications only: AX.25 2.2 (TAPR) for the frame, its address field,
//! HDLC's flags, bit stuffing and frame check sequence; Bell 202 for 1200 baud AFSK. Dire Wolf
//! (GPL-2.0) is a test instrument, never a source of code.
//!
//! [`hdlc`] is the bit layer, [`afsk`] the 1200 baud modem (a streaming [`afsk::Receiver`] and a
//! [`afsk::modulate`]), [`ax25`] the address field and UI frames.

pub mod afsk;
pub mod ax25;
pub mod hdlc;
