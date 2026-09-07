//! Renders [`CardSpec`]s into transparent PNG overlays using Typst.
//!
//! Typst is invoked as a subprocess rather than linked in: the template files
//! in `cards/templates/` are then editable without a Rust rebuild, which is how
//! anyone actually iterates on card design.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};

use thiserror::Error;
use tokio::process::Command;
use tourcast_core::{Attestation, CardSpec};

/// Where templates live and which binary renders them.
#[derive(Debug, Clone)]
pub struct CardRenderer {
    typst_bin: PathBuf,
    template_dir: PathBuf,
}

/// Why a card could not be rendered.
#[derive(Debug, Error)]
pub enum CardError {
    /// The template file is missing.
    #[error("card template `{0}` not found")]
    TemplateMissing(PathBuf),

    /// Typst is not installed or not on PATH.
    #[error("could not run typst (`{binary}`): {source}. Install it from https://typst.app")]
    TypstUnavailable {
        /// The binary we tried to run.
        binary: String,
        /// Underlying spawn error.
        #[source]
        source: std::io::Error,
    },

    /// Typst ran and rejected the document.
    #[error("typst failed rendering `{template}`: {stderr}")]
    RenderFailed {
        /// Template that failed.
        template: String,
        /// Typst's diagnostics.
        stderr: String,
    },

    /// Writing the input or reading the output failed.
    #[error("i/o error rendering card: {0}")]
    Io(#[from] std::io::Error),

    /// The card inputs could not be encoded.
    #[error("could not encode card inputs: {0}")]
    Encode(#[from] serde_json::Error),
}

impl CardRenderer {
    /// Build a renderer over the given template directory.
    pub fn new(typst_bin: impl Into<PathBuf>, template_dir: impl Into<PathBuf>) -> Self {
        Self {
            typst_bin: typst_bin.into(),
            template_dir: template_dir.into(),
        }
    }

    /// Default layout, relative to the workspace root.
    pub fn from_workspace_root(root: &Path) -> Self {
        Self::new("typst", root.join("cards/templates"))
    }

    /// Render one card to a transparent PNG at `output`.
    ///
    /// `watermark` is threaded through to the template. It is driven by the
    /// job's rights basis, not by a user preference: preview-only renders are
    /// watermarked so an unlicensed cut cannot be mistaken for a publishable
    /// one after it leaves this process.
    pub async fn render(
        &self,
        card: &CardSpec,
        watermark: bool,
        output: &Path,
    ) -> Result<PathBuf, CardError> {
        let template = self.template_dir.join(card.kind.template());
        if !template.exists() {
            return Err(CardError::TemplateMissing(template));
        }

        if let Some(parent) = output.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        let mut command = Command::new(&self.typst_bin);
        command
            .arg("compile")
            .arg("--format")
            .arg("png")
            .arg("--ppi")
            .arg("144")
            .arg("--input")
            .arg(format!("headline={}", card.headline))
            .arg("--input")
            .arg(format!(
                "subhead={}",
                card.subhead.as_deref().unwrap_or_default()
            ))
            .arg("--input")
            .arg(format!("watermark={}", if watermark { "1" } else { "0" }))
            .arg(&template)
            .arg(output);

        let result = command
            .output()
            .await
            .map_err(|source| CardError::TypstUnavailable {
                binary: self.typst_bin.display().to_string(),
                source,
            })?;

        if !result.status.success() {
            return Err(CardError::RenderFailed {
                template: card.kind.template().to_owned(),
                stderr: String::from_utf8_lossy(&result.stderr).into_owned(),
            });
        }

        Ok(output.to_path_buf())
    }

    /// Render every card for a job into `output_dir`.
    pub async fn render_all(
        &self,
        cards: &[CardSpec],
        rights: &Attestation,
        output_dir: &Path,
    ) -> Result<Vec<PathBuf>, CardError> {
        let watermark = rights.requires_watermark();
        let mut rendered = Vec::with_capacity(cards.len());
        for (index, card) in cards.iter().enumerate() {
            let output = output_dir.join(format!("card-{index:03}.png"));
            rendered.push(self.render(card, watermark, &output).await?);
        }
        Ok(rendered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tourcast_core::CardKind;

    fn card() -> CardSpec {
        CardSpec {
            kind: CardKind::Title,
            headline: "4 bed / 2 bath".to_owned(),
            subhead: Some("Downtown".to_owned()),
            at_ms: 0,
            duration_ms: 3_000,
        }
    }

    #[tokio::test]
    async fn reports_a_missing_template_clearly() {
        let renderer = CardRenderer::new("typst", "definitely/not/here");
        let err = renderer
            .render(&card(), false, Path::new("/tmp/out.png"))
            .await
            .unwrap_err();
        assert!(matches!(err, CardError::TemplateMissing(_)));
    }

    #[test]
    fn preview_jobs_are_watermarked() {
        assert!(Attestation::PreviewOnly.requires_watermark());
    }
}
