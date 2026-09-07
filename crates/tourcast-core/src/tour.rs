//! Parsing of Matterport tour references.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

/// Hosts we accept a tour link from.
const KNOWN_HOSTS: &[&str] = &[
    "matterport.com",
    "my.matterport.com",
    "discover.matterport.com",
    "showcase.matterport.com",
];

/// A reference to a Matterport space, reduced to its model ID.
///
/// Matterport identifies a space by an 11-character model ID (the `m` query
/// parameter). Everything else in a showcase URL is presentation state, so we
/// normalise to the ID and rebuild canonical URLs from it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TourRef {
    model_id: String,
}

/// Why a string could not be read as a Matterport tour reference.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ParseTourError {
    /// The input was empty or only whitespace.
    #[error("no tour link was provided")]
    Empty,

    /// The input was neither a bare model ID nor a parseable URL.
    #[error("`{0}` is not a valid URL or Matterport model ID")]
    Malformed(String),

    /// The URL parsed but pointed somewhere other than Matterport.
    #[error("`{0}` is not a Matterport host")]
    ForeignHost(String),

    /// The URL was a Matterport URL but carried no `m=` parameter.
    #[error("no model ID found in the link; a showcase URL looks like https://my.matterport.com/show/?m=MODELID")]
    MissingModelId,

    /// The model ID was present but not shaped like a Matterport ID.
    #[error("`{0}` is not a well-formed Matterport model ID")]
    InvalidModelId(String),
}

impl TourRef {
    /// Parse a user-supplied string: either a full showcase URL or a bare model ID.
    pub fn parse(input: &str) -> Result<Self, ParseTourError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(ParseTourError::Empty);
        }

        // A bare model ID is the most common thing pasted after a URL, and it
        // is unambiguous: model IDs never contain `/`, `:` or `.`.
        if !trimmed.contains(['/', ':', '.', '?']) {
            return Self::from_model_id(trimmed);
        }

        // `my.matterport.com/show/?m=...` has no scheme but is clearly a URL.
        let candidate = if trimmed.contains("://") {
            trimmed.to_owned()
        } else {
            format!("https://{trimmed}")
        };

        let url =
            Url::parse(&candidate).map_err(|_| ParseTourError::Malformed(trimmed.to_owned()))?;

        let host = url
            .host_str()
            .ok_or_else(|| ParseTourError::Malformed(trimmed.to_owned()))?
            .trim_start_matches("www.")
            .to_ascii_lowercase();

        if !KNOWN_HOSTS.contains(&host.as_str()) {
            return Err(ParseTourError::ForeignHost(host));
        }

        let model_id = url
            .query_pairs()
            .find(|(key, _)| key == "m")
            .map(|(_, value)| value.into_owned())
            .ok_or(ParseTourError::MissingModelId)?;

        Self::from_model_id(&model_id)
    }

    /// Build a reference from an already-isolated model ID.
    pub fn from_model_id(model_id: &str) -> Result<Self, ParseTourError> {
        if is_valid_model_id(model_id) {
            Ok(Self {
                model_id: model_id.to_owned(),
            })
        } else {
            Err(ParseTourError::InvalidModelId(model_id.to_owned()))
        }
    }

    /// The bare model ID.
    pub fn model_id(&self) -> &str {
        &self.model_id
    }

    /// The canonical showcase URL for this space.
    pub fn showcase_url(&self) -> String {
        format!("https://my.matterport.com/show/?m={}", self.model_id)
    }

    /// The showcase URL with the parameters the capture sidecar needs.
    ///
    /// `play=1` starts the tour, `qs=1` skips the splash screen and `help=0`
    /// suppresses the help overlay, all of which would otherwise appear in the
    /// footage.
    pub fn capture_url(&self) -> String {
        format!(
            "https://my.matterport.com/show/?m={}&play=1&qs=1&help=0&brand=0",
            self.model_id
        )
    }
}

/// Matterport model IDs are 11 characters of URL-safe base62.
fn is_valid_model_id(candidate: &str) -> bool {
    candidate.len() == 11 && candidate.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "SxQL3iGyoDo";

    #[test]
    fn parses_canonical_showcase_url() {
        let tour = TourRef::parse(&format!("https://my.matterport.com/show/?m={ID}")).unwrap();
        assert_eq!(tour.model_id(), ID);
    }

    #[test]
    fn parses_url_with_extra_parameters() {
        let tour = TourRef::parse(&format!(
            "https://my.matterport.com/show/?m={ID}&play=1&sr=-.05"
        ))
        .unwrap();
        assert_eq!(tour.model_id(), ID);
    }

    #[test]
    fn parses_url_without_scheme() {
        let tour = TourRef::parse(&format!("my.matterport.com/show/?m={ID}")).unwrap();
        assert_eq!(tour.model_id(), ID);
    }

    #[test]
    fn parses_bare_model_id() {
        assert_eq!(TourRef::parse(ID).unwrap().model_id(), ID);
    }

    #[test]
    fn trims_surrounding_whitespace() {
        assert_eq!(TourRef::parse(&format!("  {ID}  ")).unwrap().model_id(), ID);
    }

    #[test]
    fn rejects_empty_input() {
        assert_eq!(TourRef::parse("   "), Err(ParseTourError::Empty));
    }

    #[test]
    fn rejects_foreign_host() {
        let err = TourRef::parse("https://example.com/show/?m=SxQL3iGyoDo").unwrap_err();
        assert!(matches!(err, ParseTourError::ForeignHost(_)));
    }

    #[test]
    fn rejects_matterport_url_without_model_id() {
        let err = TourRef::parse("https://my.matterport.com/show/").unwrap_err();
        assert_eq!(err, ParseTourError::MissingModelId);
    }

    #[test]
    fn rejects_wrong_length_model_id() {
        assert!(matches!(
            TourRef::parse("tooshort"),
            Err(ParseTourError::InvalidModelId(_))
        ));
    }

    #[test]
    fn rejects_model_id_with_punctuation() {
        assert!(matches!(
            TourRef::from_model_id("SxQL3iGyoD-"),
            Err(ParseTourError::InvalidModelId(_))
        ));
    }

    #[test]
    fn capture_url_suppresses_chrome() {
        let tour = TourRef::from_model_id(ID).unwrap();
        let url = tour.capture_url();
        assert!(url.contains("qs=1"), "splash screen must be skipped");
        assert!(url.contains("help=0"), "help overlay must be suppressed");
    }
}
