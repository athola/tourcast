//! Specifications for the Typst-rendered cards cut into the video.

use serde::{Deserialize, Serialize};

/// Which template a card is rendered with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardKind {
    /// Opening card: property name and headline figure.
    Title,
    /// Mid-roll card: a single statistic over the footage.
    Stat,
    /// Closing card: call to action and attribution.
    Outro,
}

impl CardKind {
    /// The Typst template file this kind renders with.
    pub fn template(self) -> &'static str {
        match self {
            CardKind::Title => "title.typ",
            CardKind::Stat => "stat.typ",
            CardKind::Outro => "outro.typ",
        }
    }
}

/// A card to render and cut into the timeline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardSpec {
    /// Template to use.
    pub kind: CardKind,
    /// Primary line.
    pub headline: String,
    /// Optional secondary line.
    pub subhead: Option<String>,
    /// Where in the timeline this card starts, in milliseconds.
    pub at_ms: u64,
    /// How long the card stays on screen, in milliseconds.
    pub duration_ms: u32,
}

impl CardSpec {
    /// Millisecond offset at which this card leaves the screen.
    pub fn end_ms(&self) -> u64 {
        self.at_ms + u64::from(self.duration_ms)
    }

    /// Whether two cards would be on screen at the same time.
    pub fn overlaps(&self, other: &CardSpec) -> bool {
        self.at_ms < other.end_ms() && other.at_ms < self.end_ms()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(at_ms: u64, duration_ms: u32) -> CardSpec {
        CardSpec {
            kind: CardKind::Stat,
            headline: "headline".to_owned(),
            subhead: None,
            at_ms,
            duration_ms,
        }
    }

    #[test]
    fn detects_overlapping_cards() {
        assert!(card(0, 3_000).overlaps(&card(2_000, 3_000)));
    }

    #[test]
    fn adjacent_cards_do_not_overlap() {
        assert!(!card(0, 3_000).overlaps(&card(3_000, 3_000)));
    }

    #[test]
    fn overlap_is_symmetric() {
        let (a, b) = (card(0, 5_000), card(1_000, 1_000));
        assert_eq!(a.overlaps(&b), b.overlaps(&a));
    }

    #[test]
    fn each_kind_maps_to_a_template() {
        for kind in [CardKind::Title, CardKind::Stat, CardKind::Outro] {
            assert!(kind.template().ends_with(".typ"));
        }
    }
}
