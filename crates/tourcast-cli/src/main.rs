//! `tourcast` -- ingest a Matterport link, produce social cuts.

use anyhow::{Context, Result};
use camino::Utf8PathBuf;
use clap::{Parser, Subcommand, ValueEnum};
use tourcast_core::{Aspect, Attestation, Listing, ShowcaseOptions, parse_link};

#[derive(Parser)]
#[command(
    name = "tourcast",
    version,
    about = "Matterport tours to social content"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Validate a link and print the capture-ready Showcase URL.
    Inspect {
        /// Showcase URL, embed URL, or bare model id.
        link: String,
    },
    /// Record footage via the Playwright sidecar.
    Capture {
        link: String,
        #[arg(long, value_enum, default_value_t = AspectArg::Landscape)]
        aspect: AspectArg,
        #[arg(long, default_value = "out/capture")]
        out: Utf8PathBuf,
    },
    /// Render a card from a listing JSON file.
    Render {
        #[arg(long)]
        listing: Utf8PathBuf,
        #[arg(long, value_enum, default_value_t = AspectArg::Landscape)]
        aspect: AspectArg,
        #[arg(long, default_value = "out/endcard.png")]
        out: Utf8PathBuf,
    },
    /// Capture, render, and assemble in one pass.
    Build {
        link: String,
        #[arg(long)]
        listing: Utf8PathBuf,
        #[arg(long)]
        voiceover: Option<Utf8PathBuf>,
        #[arg(long)]
        captions: Option<Utf8PathBuf>,
        #[arg(long, value_enum, default_value_t = AspectArg::Landscape)]
        aspect: AspectArg,
        #[arg(long, default_value = "out/walkthrough.mp4")]
        out: Utf8PathBuf,
        /// Basis on which this tour is being republished.
        ///
        /// Defaults to the restrictive option. A publicly viewable Matterport
        /// tour is not licensed for commercial republication, and a preview
        /// cut is watermarked so it cannot be mistaken for a publishable one.
        #[arg(long, value_enum, default_value_t = RightsArg::Preview)]
        rights: RightsArg,
        /// Who granted permission. Required with `--rights licensed`.
        #[arg(long)]
        licensor: Option<String>,
        /// Reference to the agreement. Required with `--rights licensed`.
        #[arg(long)]
        agreement: Option<String>,
    },
}

#[derive(Copy, Clone, ValueEnum)]
enum RightsArg {
    /// No rights claimed. Output is watermarked and must not be published.
    Preview,
    /// The operator owns the space.
    Owner,
    /// Written permission is held from the rights holder.
    Licensed,
}

impl RightsArg {
    fn into_attestation(
        self,
        licensor: Option<String>,
        agreement: Option<String>,
    ) -> Result<Attestation> {
        Ok(match self {
            Self::Preview => Attestation::PreviewOnly,
            Self::Owner => Attestation::Owner {
                declared_by: whoami(),
            },
            Self::Licensed => match (licensor, agreement) {
                (Some(licensor), Some(reference)) => Attestation::Licensed {
                    licensor,
                    reference,
                },
                _ => anyhow::bail!("--rights licensed requires both --licensor and --agreement"),
            },
        })
    }
}

/// Best-effort identity for the audit trail on an ownership claim.
fn whoami() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "unknown".to_owned())
}

#[derive(Copy, Clone, ValueEnum)]
enum AspectArg {
    Landscape,
    Vertical,
    Square,
}

impl From<AspectArg> for Aspect {
    fn from(a: AspectArg) -> Self {
        match a {
            AspectArg::Landscape => Aspect::Landscape,
            AspectArg::Vertical => Aspect::Vertical,
            AspectArg::Square => Aspect::Square,
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    match Cli::parse().command {
        Command::Inspect { link } => {
            let id = parse_link(&link).context("could not read that as a Matterport link")?;
            println!("model id: {id}");
            println!("capture url: {}", ShowcaseOptions::default().to_url(&id));
        }

        Command::Capture { link, aspect, out } => {
            let id = parse_link(&link)?;
            tokio::fs::create_dir_all(&out).await?;
            let result = tourcast_capture::capture(
                &id,
                &ShowcaseOptions::default(),
                aspect.into(),
                tourcast_capture::default_walkthrough(),
                &out,
            )
            .await?;
            println!("{} ({:.1}s)", result.video_path, result.duration_seconds);
        }

        Command::Render {
            listing,
            aspect,
            out,
        } => {
            let listing: Listing = serde_json::from_slice(&tokio::fs::read(&listing).await?)?;
            if let Some(parent) = out.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let path =
                tourcast_render::render(tourcast_render::Card::End, &listing, aspect.into(), &out)
                    .await?;
            println!("{path}");
        }

        Command::Build {
            link,
            listing,
            voiceover,
            captions,
            aspect,
            out,
            rights,
            licensor,
            agreement,
        } => {
            let rights = rights.into_attestation(licensor, agreement)?;
            let id = parse_link(&link)?;
            let listing: Listing = serde_json::from_slice(&tokio::fs::read(&listing).await?)?;
            let aspect: Aspect = aspect.into();

            tokio::fs::create_dir_all("out").await?;

            let footage = tourcast_capture::capture(
                &id,
                &ShowcaseOptions::default(),
                aspect,
                tourcast_capture::default_walkthrough(),
                "out/capture".into(),
            )
            .await?;

            let end_card = tourcast_render::render(
                tourcast_render::Card::End,
                &listing,
                aspect,
                "out/endcard.png".into(),
            )
            .await?;

            let final_cut = tourcast_video::assemble(
                &tourcast_video::AssembleRequest {
                    footage: footage.video_path,
                    end_card,
                    end_card_seconds: 6.0,
                    voiceover,
                    captions,
                    aspect,
                    trim_head_seconds: 2.0,
                    watermark: rights.requires_watermark(),
                },
                &out,
            )
            .await?;

            println!("{final_cut}");
            if rights.requires_watermark() {
                eprintln!(
                    "note: produced under `{}` rights, so the cut is watermarked and \
                     must not be published. Re-run with --rights once permission is held.",
                    rights.label()
                );
            }
        }
    }

    Ok(())
}
