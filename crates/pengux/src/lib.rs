//! `pengux` — agent-native glue for PenguDroid.
//!
//! The crate is deliberately small and dependency-light so it can run on a
//! bare host before Android's runtime is installed:
//!
//! * [`triage`] — static APK inspection (manifest, DEX, native ELF, WebView)
//!   in well under a second; no Android SDK, no runtime, no boot.
//! * [`png`] — convert the gleshim's PPM frame dumps to PNG without ImageMagick.
//! * [`device`] — edit the virtual device profile (SIM, radio, call, IMEI,
//!   network) that the daemon's telephony stub reads on every transaction.
//! * [`cmd`] — append a live command to a running app's agent channel and wait
//!   for the acknowledgement written by the apphost input pump.
//! * [`mcp`] — expose the above as Model Context Protocol tools over stdio so an
//!   AI agent can triage, tap, type, inspect the view tree and take screenshots.

pub mod axml;
pub mod cmd;
pub mod device;
pub mod mcp;
pub mod png;
pub mod triage;
pub mod zip;
