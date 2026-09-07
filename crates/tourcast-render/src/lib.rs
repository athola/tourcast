//! Renders cards and overlays by shelling out to the Typst CLI.
//!
//! Typst is also available as a library crate, but its embedding API churns
//! between releases and pulling it in drags the whole compiler into our
//! build. The CLI is a stable contract and one process spawn per card is
//! not a bottleneck.

use camino::{Utf8Path, Utf8PathBuf};
use tokio::process::Command;
use tourcast_core::{Aspect, Listing};

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// The output path was absolute.
    #[error(
        "output path `{0}` is absolute; typst resolves the listing JSON against `--root`, \
         so render targets must be relative to the workspace root"
    )]
    AbsoluteOutput(Utf8PathBuf),
    #[error("typst exited {code}: {stderr}")]
    Typst { code: i32, stderr: String },
    #[error("typst not found on PATH -- run `make tools`")]
    NotInstalled,
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, Copy)]
pub enum Card {
    /// Full-frame end card with QR to the tour.
    End,
    /// Print business card, 3.5x2in with bleed.
    Business,
    /// Lower third for the opening seconds of the video.
    LowerThird,
}

impl Card {
    fn entrypoint(self) -> &'static str {
        match self {
            Self::End => "typst/endcard.typ",
            Self::Business => "typst/business-card.typ",
            Self::LowerThird => "typst/lower-third.typ",
        }
    }
}

/// Renders to PNG at the given aspect. Typst reads the listing from a JSON
/// file rather than from `--input`, because `--input` values are strings and
/// we would rather not hand-parse numbers inside Typst.
pub async fn render(
    card: Card,
    listing: &Listing,
    aspect: Aspect,
    out: &Utf8Path,
) -> Result<Utf8PathBuf, RenderError> {
    // The listing JSON is written next to the output and handed to typst as a
    // root-relative path, so an absolute target would resolve to
    // `<root>/<abs path>` and fail inside the template rather than here.
    if out.is_absolute() {
        return Err(RenderError::AbsoluteOutput(out.to_owned()));
    }

    let (width, height) = aspect.dimensions();

    let data_path = out.with_extension("json");
    tokio::fs::write(&data_path, serde_json::to_vec_pretty(listing)?).await?;

    let status = Command::new("typst")
        .arg("compile")
        .arg("--root")
        .arg(".")
        .arg("--format")
        .arg("png")
        .arg("--ppi")
        .arg(ppi_for(card).to_string())
        .arg("--input")
        .arg(format!("data={data_path}"))
        .arg("--input")
        .arg(format!("width={width}"))
        .arg("--input")
        .arg(format!("height={height}"))
        .arg(card.entrypoint())
        .arg(out.as_str())
        .output()
        .await
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RenderError::NotInstalled
            } else {
                RenderError::Io(e)
            }
        })?;

    if !status.status.success() {
        return Err(RenderError::Typst {
            code: status.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&status.stderr).into_owned(),
        });
    }

    Ok(out.to_owned())
}

/// Typst pages are defined in physical units, so PPI is what actually controls
/// output pixel dimensions. The `.typ` files assume these values via
/// `brand.px()`.
///
/// Density is a property of the card, not the aspect: screen cards are sized to
/// match video frames, while the business card is a print artifact and 96 ppi
/// would render it at 360x216 px.
fn ppi_for(card: Card) -> u32 {
    match card {
        Card::End | Card::LowerThird => 96,
        Card::Business => 300,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_cards_render_at_print_density() {
        assert_eq!(ppi_for(Card::Business), 300);
    }

    #[test]
    fn screen_cards_match_the_video_density() {
        assert_eq!(ppi_for(Card::End), 96);
        assert_eq!(ppi_for(Card::LowerThird), 96);
    }

    #[tokio::test]
    async fn an_absolute_output_path_is_rejected_with_the_reason() {
        let listing: Listing =
            serde_json::from_str(include_str!("../../../assets/listing.example.json")).unwrap();
        let err = render(
            Card::End,
            &listing,
            Aspect::Vertical,
            "/tmp/card.png".into(),
        )
        .await
        .unwrap_err();
        assert!(matches!(err, RenderError::AbsoluteOutput(_)));
    }

    #[test]
    fn every_card_maps_to_a_typst_entrypoint() {
        for card in [Card::End, Card::Business, Card::LowerThird] {
            assert!(card.entrypoint().ends_with(".typ"));
        }
    }
}
