//! Server-side job helpers.
//!
//! The job types themselves live in `tourcast-core` so the browser can render
//! status without depending on this crate. What stays here is the part that is
//! native-only: reading the clock and minting identifiers.

pub use tourcast_core::{Job, JobStatus, Phase, UnixMillis};

/// Current wall-clock time.
///
/// Lives here rather than in core because `SystemTime::now` is a native-only
/// capability and core compiles to wasm.
pub fn now_millis() -> UnixMillis {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as UnixMillis)
        .unwrap_or_default()
}

/// Server-side job id minting.
///
/// `tourcast_core::JobId` deliberately cannot generate ids: v4 UUIDs need a
/// getrandom backend, which does not exist on wasm32-unknown-unknown without
/// an extra feature. Generation therefore lives on this side of the boundary.
pub trait JobIdExt {
    /// Mint a fresh identifier.
    fn generate() -> Self;
}

impl JobIdExt for tourcast_core::JobId {
    fn generate() -> Self {
        Self::new(uuid::Uuid::new_v4().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tourcast_core::JobId;

    #[test]
    fn generated_ids_are_unique() {
        assert_ne!(JobId::generate(), JobId::generate());
    }

    #[test]
    fn the_clock_returns_a_plausible_epoch() {
        // Sanity check that we are returning millis, not seconds or nanos.
        assert!(now_millis() > 1_700_000_000_000, "expected unix millis");
    }
}
