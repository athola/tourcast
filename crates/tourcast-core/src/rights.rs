//! Republication rights.
//!
//! A publicly viewable Matterport tour is *not* licensed for commercial
//! republication. Viewing a space and cutting its footage into a marketing
//! video are different acts, and only the second one needs permission from the
//! rights holder.
//!
//! This is a product constraint rather than a disclaimer, so it is modelled
//! here: [`Job`](crate::Job) cannot be constructed without an attestation, and
//! [`Attestation::permits_publication`] gates anything that leaves the machine.

use serde::{Deserialize, Serialize};

/// The basis on which a tour is being republished.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case", tag = "basis")]
pub enum Attestation {
    /// The requester owns the space.
    Owner {
        /// Who is claiming ownership, for the audit trail.
        declared_by: String,
    },
    /// The requester holds written permission from the rights holder.
    Licensed {
        /// Who granted it.
        licensor: String,
        /// Free-text reference to the agreement.
        reference: String,
    },
    /// No rights claimed. Internal preview only.
    ///
    /// Output produced under this basis must be watermarked and must not be
    /// published. This is the default precisely because it is the safe one.
    #[default]
    PreviewOnly,
}

impl Attestation {
    /// Whether output from this job may be published commercially.
    pub fn permits_publication(&self) -> bool {
        match self {
            Attestation::Owner { .. } | Attestation::Licensed { .. } => true,
            Attestation::PreviewOnly => false,
        }
    }

    /// Whether renders under this basis must carry a preview watermark.
    pub fn requires_watermark(&self) -> bool {
        !self.permits_publication()
    }

    /// Short label for the UI.
    pub fn label(&self) -> &'static str {
        match self {
            Attestation::Owner { .. } => "Owner",
            Attestation::Licensed { .. } => "Licensed",
            Attestation::PreviewOnly => "Preview only",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_basis_is_the_safe_one() {
        assert!(!Attestation::default().permits_publication());
    }

    #[test]
    fn preview_only_output_is_watermarked() {
        assert!(Attestation::PreviewOnly.requires_watermark());
    }

    #[test]
    fn licensed_output_is_not_watermarked() {
        let attestation = Attestation::Licensed {
            licensor: "Example Realty".to_owned(),
            reference: "MSA-2026-01".to_owned(),
        };
        assert!(attestation.permits_publication());
        assert!(!attestation.requires_watermark());
    }
}
