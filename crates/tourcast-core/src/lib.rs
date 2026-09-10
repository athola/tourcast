//! Domain types shared by every crate in the workspace.
//!
//! The only thing this crate knows how to do on its own is turn a
//! user-supplied Matterport link into a validated [`ModelId`], and turn a
//! [`ModelId`] plus [`ShowcaseOptions`] back into a clean Showcase URL.

use std::fmt;

use serde::{Deserialize, Serialize};

pub mod job;

pub use job::{Job, JobId, JobStatus, Phase, UnixMillis};
use url::Url;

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
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ModelId(String);

impl ModelId {
    /// Matterport ids are 11 characters of base62. We validate shape only --
    /// whether the model exists and is public is a network question.
    pub fn new(raw: impl Into<String>) -> Result<Self, IngestError> {
        let raw = raw.into();
        let ok = raw.len() == 11 && raw.chars().all(|c| c.is_ascii_alphanumeric());
        if ok {
            Ok(Self(raw))
        } else {
            Err(IngestError::BadModelId(raw))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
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

    if !trimmed.contains("://") && !trimmed.contains('/') {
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

    let id = url
        .query_pairs()
        .find(|(k, _)| k == "m")
        .map(|(_, v)| v.into_owned())
        .ok_or(IngestError::MissingModelId)?;

    ModelId::new(id)
}

/// Showcase URL parameters that strip the UI down for clean capture.
///
/// Defaults are tuned for video: no branding, no About panel, no floor
/// rings, no tags, collapsed highlight reel. The dollhouse fly-in is
/// deliberately left on -- it is the best opening shot the viewer has.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShowcaseOptions {
    pub autoplay: bool,
    /// `mls=2`: strip branding and the top-left About panel.
    pub mls_mode: u8,
    /// `portal=0`: hide the navigation rings on the floor.
    pub show_portals: bool,
    pub show_tags: bool,
    pub show_help: bool,
    pub show_guided_tour_buttons: bool,
    pub show_measurements: bool,
    pub show_floorplan_button: bool,
    /// `hl`: 0 brief, 1 always visible, 2 collapsed.
    pub highlight_reel: u8,
}

impl Default for ShowcaseOptions {
    fn default() -> Self {
        Self {
            autoplay: true,
            mls_mode: 2,
            show_portals: false,
            show_tags: false,
            show_help: false,
            show_guided_tour_buttons: false,
            show_measurements: false,
            show_floorplan_button: false,
            highlight_reel: 2,
        }
    }
}

impl ShowcaseOptions {
    pub fn to_url(&self, id: &ModelId) -> String {
        let b = |v: bool| if v { "1" } else { "0" };
        format!(
            "https://my.matterport.com/show/?m={id}&play={play}&mls={mls}&portal={portal}\
             &mt={mt}&help={help}&gt={gt}&measurements={meas}&fp={fp}&hl={hl}",
            id = id,
            play = b(self.autoplay),
            mls = self.mls_mode,
            portal = b(self.show_portals),
            mt = b(self.show_tags),
            help = b(self.show_help),
            gt = b(self.show_guided_tour_buttons),
            meas = b(self.show_measurements),
            fp = b(self.show_floorplan_button),
            hl = self.highlight_reel,
        )
    }
}

/// The facts that end up on a Typst-rendered card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listing {
    pub model_name: String,
    pub builder: Option<String>,
    pub beds: u8,
    pub baths: f32,
    pub square_feet: u32,
    pub dimensions: Option<String>,
    pub agent: Agent,
    pub tour_url: String,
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
/// A publicly viewable Matterport tour is **not** licensed for commercial
/// republication: being able to view a space and being allowed to cut its
/// footage into marketing content are different things, and only the second
/// needs permission from the operator.
///
/// That is a product constraint, so it is modelled here rather than left to a
/// line in the README. Every job carries one of these, the restrictive variant
/// is the [`Default`], and [`Attestation::requires_watermark`] marks any cut
/// produced without rights so it cannot be mistaken for a publishable one
/// after it leaves the pipeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case", tag = "basis")]
pub enum Attestation {
    /// The operator owns the space.
    Owner {
        /// Who is claiming ownership, for the audit trail.
        declared_by: String,
    },
    /// Written permission is held from the rights holder.
    Licensed {
        /// Who granted it.
        licensor: String,
        /// Free-text reference to the agreement.
        reference: String,
    },
    /// No rights claimed. Internal preview only; output is watermarked and
    /// must not be published.
    #[default]
    PreviewOnly,
}

impl Attestation {
    /// Whether output produced under this basis may be published commercially.
    pub fn permits_publication(&self) -> bool {
        match self {
            Self::Owner { .. } | Self::Licensed { .. } => true,
            Self::PreviewOnly => false,
        }
    }

    /// Whether the final cut must carry a preview watermark.
    pub fn requires_watermark(&self) -> bool {
        !self.permits_publication()
    }

    /// Short label for the UI.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Owner { .. } => "Owner",
            Self::Licensed { .. } => "Licensed",
            Self::PreviewOnly => "Preview only",
        }
    }
}

/// Output aspect ratios we render for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Aspect {
    /// 1920x1080 -- YouTube, website embeds.
    Landscape,
    /// 1080x1920 -- Reels, TikTok, Stories.
    Vertical,
    /// 1080x1080 -- feed posts.
    Square,
}

impl Aspect {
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
    fn parses_a_full_showcase_url() {
        let id = parse_link("https://my.matterport.com/show/?m=TpHDzFKGCGi").unwrap();
        assert_eq!(id.as_str(), "TpHDzFKGCGi");
    }

    #[test]
    fn parses_a_bare_model_id() {
        assert_eq!(parse_link("TpHDzFKGCGi").unwrap().as_str(), "TpHDzFKGCGi");
    }

    #[test]
    fn rejects_a_foreign_host() {
        assert!(matches!(
            parse_link("https://example.com/show/?m=TpHDzFKGCGi"),
            Err(IngestError::UnknownHost(_))
        ));
    }

    #[test]
    fn rejects_a_short_id() {
        assert!(parse_link("abc").is_err());
    }

    #[test]
    fn default_options_hide_the_floor_rings() {
        let id = ModelId::new("TpHDzFKGCGi").unwrap();
        assert!(ShowcaseOptions::default().to_url(&id).contains("portal=0"));
    }

    #[test]
    fn the_default_rights_basis_is_the_restrictive_one() {
        assert!(!Attestation::default().permits_publication());
        assert!(Attestation::default().requires_watermark());
    }

    #[test]
    fn licensed_output_is_publishable_and_unmarked() {
        let a = Attestation::Licensed {
            licensor: "Example Realty".to_owned(),
            reference: "MSA-2026-01".to_owned(),
        };
        assert!(a.permits_publication());
        assert!(!a.requires_watermark());
    }
}
