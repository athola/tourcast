//! Renders cards by shelling out to the Typst CLI, a more stable contract than
//! Typst's embedding API.

use camino::Utf8Path;
use tokio::process::Command;
use tourcast_core::{Aspect, Listing};

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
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
    /// Full-frame closing card.
    End,
    /// Print business card, 3.5x2in with bleed.
    Business,
    /// Transparent overlay for the opening seconds of the video.
    LowerThird,
}

impl Card {
    /// Template path and output density.
    ///
    /// Typst pages are physical, so ppi decides the pixel size. Screen cards
    /// must agree with `ppi` in `brand.typ`; the business card is for print.
    fn template(self) -> (&'static str, &'static str) {
        match self {
            Self::End => ("typst/endcard.typ", "96"),
            Self::Business => ("typst/business-card.typ", "300"),
            Self::LowerThird => ("typst/lower-third.typ", "96"),
        }
    }
}

/// Render `card` to a PNG at `out`. The business card ignores `aspect`.
///
/// The listing travels as one JSON input because plain `--input` values are
/// strings, and this keeps its numbers numbers.
pub async fn render(
    card: Card,
    listing: &Listing,
    aspect: Aspect,
    out: &Utf8Path,
) -> Result<(), RenderError> {
    let (template, ppi) = card.template();
    let (width, height) = aspect.dimensions();

    let output = Command::new("typst")
        .args(["compile", "--format", "png", "--ppi", ppi])
        .args([
            "--input",
            &format!("listing={}", serde_json::to_string(listing)?),
        ])
        .args(["--input", &format!("width={width}")])
        .args(["--input", &format!("height={height}")])
        .args([template, out.as_str()])
        .output()
        .await
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => RenderError::NotInstalled,
            _ => e.into(),
        })?;

    if !output.status.success() {
        return Err(RenderError::Typst {
            code: output.status.code().unwrap_or(-1),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(())
}
