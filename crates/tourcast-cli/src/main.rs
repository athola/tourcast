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
        /// JSON camera path. Defaults to the built-in, unverified one.
        #[arg(long)]
        camera_path: Option<Utf8PathBuf>,
    },
    /// Render a card from a listing JSON file.
    Render {
        #[arg(long)]
        listing: Utf8PathBuf,
        /// Which card to render.
        #[arg(long, value_enum, default_value_t = CardArg::End)]
        card: CardArg,
        /// Ignored for `business`, which is a print artifact at a fixed
        /// physical size rather than a video frame.
        #[arg(long, value_enum, default_value_t = AspectArg::Landscape)]
        aspect: AspectArg,
        #[arg(long, default_value = "out/endcard.png")]
        out: Utf8PathBuf,
    },
    /// Assemble a cut from footage and a card that already exist.
    ///
    /// `build` runs capture, render and assembly together, but capture needs a
    /// GPU and several minutes. This is the second half on its own, so a cut
    /// can be re-timed, re-captioned or re-rights-stamped without paying for
    /// another capture.
    Assemble {
        #[arg(long)]
        footage: Utf8PathBuf,
        #[arg(long)]
        end_card: Utf8PathBuf,
        #[arg(long)]
        captions: Option<Utf8PathBuf>,
        #[arg(long)]
        voiceover: Option<Utf8PathBuf>,
        #[arg(long, value_enum, default_value_t = AspectArg::Landscape)]
        aspect: AspectArg,
        /// Seconds to drop from the head. `build` takes this from the
        /// sidecar's measured offset; supply it by hand here.
        #[arg(long, default_value_t = 0.0)]
        trim_head: f32,
        #[arg(long, default_value_t = 6.0)]
        end_card_seconds: f32,
        #[arg(long, value_enum, default_value_t = RightsArg::Preview)]
        rights: RightsArg,
        #[arg(long)]
        licensor: Option<String>,
        #[arg(long)]
        agreement: Option<String>,
        #[arg(long, default_value = "out/cut.mp4")]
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
        /// JSON camera path. Defaults to the built-in, unverified one.
        #[arg(long)]
        camera_path: Option<Utf8PathBuf>,
        /// Publish from a camera path nobody has checked against this tour.
        #[arg(long)]
        allow_unverified_path: bool,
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

/// Say plainly that a cut may not be published, on the stream a human reads.
fn warn_if_unlicensed(rights: &Attestation) {
    if rights.requires_watermark() {
        eprintln!(
            "note: produced under `{}` rights, so the cut is watermarked and must not be \
             published. Re-run with --rights once permission is held.",
            rights.label()
        );
    }
}

/// Best-effort identity for the audit trail on an ownership claim.
fn whoami() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "unknown".to_owned())
}

#[derive(Copy, Clone, ValueEnum)]
enum CardArg {
    /// Full-frame closing card with the listing and agent details.
    End,
    /// 3.5x2in print business card with bleed.
    Business,
    /// Transparent overlay for the opening seconds of the cut.
    LowerThird,
}

impl From<CardArg> for tourcast_render::Card {
    fn from(c: CardArg) -> Self {
        match c {
            CardArg::End => Self::End,
            CardArg::Business => Self::Business,
            CardArg::LowerThird => Self::LowerThird,
        }
    }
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

        Command::Capture {
            link,
            aspect,
            out,
            camera_path,
        } => {
            let id = parse_link(&link)?;
            let path = match &camera_path {
                Some(file) => tourcast_capture::CameraPath::load(file)?,
                None => tourcast_capture::CameraPath::unverified_default(),
            };
            if !path.is_verified_for(&id) {
                eprintln!(
                    "note: using an unverified camera path. Nobody has checked this tour's \
                     room order, so the walk may not follow the plan."
                );
            }

            tokio::fs::create_dir_all(&out).await?;
            let result = tourcast_capture::capture(
                &id,
                &ShowcaseOptions::default(),
                aspect.into(),
                path.beats,
                &out,
            )
            .await?;
            println!("{} ({:.1}s)", result.video_path, result.duration_seconds);
        }

        Command::Render {
            listing,
            card,
            aspect,
            out,
        } => {
            let listing: Listing = serde_json::from_slice(&tokio::fs::read(&listing).await?)?;
            if let Some(parent) = out.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }
            let path = tourcast_render::render(card.into(), &listing, aspect.into(), &out).await?;
            println!("{path}");
        }

        Command::Assemble {
            footage,
            end_card,
            captions,
            voiceover,
            aspect,
            trim_head,
            end_card_seconds,
            rights,
            licensor,
            agreement,
            out,
        } => {
            let rights = rights.into_attestation(licensor, agreement)?;
            if let Some(parent) = out.parent() {
                tokio::fs::create_dir_all(parent).await?;
            }

            let final_cut = tourcast_video::assemble(
                &tourcast_video::AssembleRequest {
                    footage,
                    end_card,
                    end_card_seconds,
                    voiceover,
                    captions,
                    aspect: aspect.into(),
                    trim_head_seconds: trim_head,
                    watermark: rights.requires_watermark(),
                },
                &out,
            )
            .await?;

            println!("{final_cut}");
            warn_if_unlicensed(&rights);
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
            camera_path,
            allow_unverified_path,
        } => {
            let rights = rights.into_attestation(licensor, agreement)?;
            let id = parse_link(&link)?;

            let path = match &camera_path {
                Some(file) => tourcast_capture::CameraPath::load(file)?,
                None => tourcast_capture::CameraPath::unverified_default(),
            };

            // A guessed room order is fine for a preview nobody ships. It is
            // not fine for a cut that goes out under a rights claim: the
            // walkthrough would be asserting a tour of a house it has never
            // been shown. Refuse, and name both ways out.
            if rights.permits_publication() && !path.is_verified_for(&id) && !allow_unverified_path
            {
                anyhow::bail!(
                    "refusing to build a publishable cut from an unverified camera path.\n\
                     The built-in path is a guess: nobody has checked this tour's room order.\n\
                     Either walk the tour and pass --camera-path with a verified path, or \
                     pass --allow-unverified-path to accept it deliberately."
                );
            }
            let listing: Listing = serde_json::from_slice(&tokio::fs::read(&listing).await?)?;
            let aspect: Aspect = aspect.into();

            tokio::fs::create_dir_all("out").await?;

            let footage = tourcast_capture::capture(
                &id,
                &ShowcaseOptions::default(),
                aspect,
                path.beats.clone(),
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
                    footage: footage.video_path.clone(),
                    end_card,
                    end_card_seconds: 6.0,
                    voiceover,
                    captions,
                    aspect,
                    // Measured by the sidecar rather than guessed: everything
                    // before the first beat is page load and warmup.
                    trim_head_seconds: footage.beats_started_at_seconds,
                    watermark: rights.requires_watermark(),
                },
                &out,
            )
            .await?;

            println!("{final_cut}");
            warn_if_unlicensed(&rights);
        }
    }

    Ok(())
}
