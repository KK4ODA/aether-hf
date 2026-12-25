//! The Aether box's front door (ROADMAP P8-1): Aether and the RadioPost client run on a small
//! computer at the radio, their panels on loopback, and a phone reaches them over Wi-Fi through
//! this program alone. It asks for one passcode, keeps the phone signed in with a cookie, and
//! stops the station answering and beaconing when no phone has been around for ten minutes.

// product names (RadioPost, PBKDF2) read better without backticks
#![allow(clippy::doc_markdown)]

pub mod auth;
pub mod door;
pub mod http;
pub mod watch;
