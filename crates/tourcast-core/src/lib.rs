//! Shared domain types for tourcast.
//!
//! This crate is the one piece of the workspace that runs in both the server
//! and the browser, so it is kept free of tokio, the filesystem, the clock and
//! the network. See `Cargo.toml` for the full constraint list.

#![forbid(unsafe_code)]

pub mod camera;
pub mod card;
pub mod job;
pub mod rights;
pub mod tour;

pub use camera::{CameraPath, Easing, Provenance, Waypoint};
pub use card::{CardKind, CardSpec};
pub use job::{Job, JobError, JobId, JobPhase, JobStatus};
pub use rights::Attestation;
pub use tour::{ParseTourError, TourRef};

/// Milliseconds since the unix epoch.
///
/// Deliberately a plain integer rather than a datetime type: reading the clock
/// differs between the server and wasm, so the host supplies the value and this
/// crate only ever moves it around.
pub type UnixMillis = i64;
