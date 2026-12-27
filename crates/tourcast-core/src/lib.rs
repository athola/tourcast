//! Domain types shared by every crate, and by the browser: this crate must
//! stay wasm-compatible.

use std::fmt;

use serde::{Deserialize, Serialize};
use url::Url;

mod job;

pub use job::{Job, JobId, JobStatus, Phase, UnixMillis};

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error("not a valid URL: {0}")]
    Malformed(#[from] url::ParseError),
    #[error("host `{0}` is not a recognised Matterport host")]
    UnknownHost(String),
    #[error("no `m=` model id found in the link")]
    MissingModelId,
    #[error("model id `{0}` is not in the expected format")]
    BadModelId(String),
}

/// A Matterport model identifier, e.g. `TpHDzFKGCGi`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelId(String);

impl ModelId {
    /// Checks shape only: 11 alphanumeric characters. Whether the model exists
    /// is a network question.
    pub fn new(raw: impl Into<String>) -> Result<Self, IngestError> {
        let raw = raw.into();
        if raw.len() == 11 && raw.chars().all(|c| c.is_ascii_alphanumeric()) {
            Ok(Self(raw))
        } else {
            Err(IngestError::BadModelId(raw))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Showcase URL with the viewer's UI stripped for recording.
    ///
    /// The `matterport-capture` skill says what each parameter does. The
    /// dollhouse fly-in is left on: it is the opening shot.
    pub fn capture_url(&self) -> String {
        format!(
            "https://my.matterport.com/show/?m={self}&play=1&mls=2&portal=0&mt=0&help=0&gt=0\
             &measurements=0&fp=0&hl=2"
        )
    }
}

impl fmt::Display for ModelId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

const KNOWN_HOSTS: &[&str] = &["my.matterport.com", "matterport.com", "mpembed.com"];

/// Accepts a full Showcase URL, an embed URL, or a bare model id.
pub fn parse_link(input: &str) -> Result<ModelId, IngestError> {
    let trimmed = input.trim();

    if !trimmed.contains('/') {
        return ModelId::new(trimmed);
    }

    let url = Url::parse(trimmed)?;
    let host = url
        .host_str()
        .unwrap_or_default()
        .trim_start_matches("www.");
    if !KNOWN_HOSTS.contains(&host) {
        return Err(IngestError::UnknownHost(host.to_owned()));
    }

    let (_, id) = url
        .query_pairs()
        .find(|(key, _)| key == "m")
        .ok_or(IngestError::MissingModelId)?;
    ModelId::new(id)
}

/// The facts that end up on a card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub model_name: String,
    pub builder: Option<String>,
    pub beds: u8,
    pub baths: f32,
    pub square_feet: u32,
    pub dimensions: Option<String>,
    pub agent: Agent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agent {
    pub name: String,
    pub title: String,
    pub company: String,
    pub phone: String,
    pub email: String,
    pub address: String,
    pub website: String,
}

/// The basis on which a tour is being republished.
///
/// A publicly viewable tour is **not** licensed for commercial republication.
/// The restrictive variant is the [`Default`], and its cuts are watermarked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case", tag = "basis")]
pub enum Attestation {
    /// The operator owns the space.
    Owner {
        /// Who is claiming ownership, for the audit trail.
        declared_by: String,
    },
    /// Written permission is held from the rights holder.
    Licensed { licensor: String, reference: String },
    /// No rights claimed: watermarked, and must not be published.
    #[default]
    PreviewOnly,
}

impl Attestation {
    pub fn permits_publication(&self) -> bool {
        match self {
            Self::Owner { .. } | Self::Licensed { .. } => true,
            Self::PreviewOnly => false,
        }
    }

    pub fn requires_watermark(&self) -> bool {
        !self.permits_publication()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aspect {
    /// YouTube, website embeds.
    Landscape,
    /// Reels, TikTok, Stories.
    Vertical,
    /// Feed posts.
    Square,
}

impl Aspect {
    /// Width and height in pixels.
    pub fn dimensions(self) -> (u32, u32) {
        match self {
            Self::Landscape => (1920, 1080),
            Self::Vertical => (1080, 1920),
            Self::Square => (1080, 1080),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_urls_and_bare_ids() {
        for link in [
            "https://my.matterport.com/show/?m=TpHDzFKGCGi",
            " TpHDzFKGCGi ",
        ] {
            assert_eq!(parse_link(link).unwrap().as_str(), "TpHDzFKGCGi");
        }
    }

    #[test]
    fn rejects_foreign_hosts_and_bad_ids() {
        assert!(matches!(
            parse_link("https://example.com/show/?m=TpHDzFKGCGi"),
            Err(IngestError::UnknownHost(_))
        ));
        assert!(matches!(
            parse_link("https://my.matterport.com/show/"),
            Err(IngestError::MissingModelId)
        ));
        assert!(matches!(parse_link("abc"), Err(IngestError::BadModelId(_))));
    }

    #[test]
    fn capture_hides_the_floor_rings() {
        let url = ModelId::new("TpHDzFKGCGi").unwrap().capture_url();
        assert!(url.contains("m=TpHDzFKGCGi&") && url.contains("&portal=0&"));
    }

    #[test]
    fn the_default_rights_basis_is_the_restrictive_one() {
        assert!(Attestation::default().requires_watermark());
    }
}
