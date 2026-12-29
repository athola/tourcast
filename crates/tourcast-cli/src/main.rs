//! `tourcast` -- ingest a Matterport link, produce social cuts.

use anyhow::{Context, Result, bail, ensure};
use camino::{Utf8Path, Utf8PathBuf};
use clap::{Args, Parser, Subcommand, ValueEnum};
use tourcast_capture::{CameraPath, CaptureResult, Route, ViewList, model};
use tourcast_core::{Aspect, Attestation, Listing, ModelId, parse_link};
use tourcast_render::Card;
use tourcast_video::straighten::{Plan, straighten};
use tourcast_video::{AssembleRequest, END_CARD_SECONDS};

#[derive(Parser)]
#[command(version, about = "Matterport tours to social content")]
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
        #[command(flatten)]
        route: RouteArgs,
    },
    /// Render a card from a listing JSON file.
    Render {
        #[arg(long)]
        listing: Utf8PathBuf,
        #[arg(long, value_enum, default_value_t = CardArg::End)]
        card: CardArg,
        /// Ignored for `business`, which has a fixed print size.
        #[arg(long, value_enum, default_value_t = AspectArg::Landscape)]
        aspect: AspectArg,
        #[arg(long, default_value = "out/endcard.png")]
        out: Utf8PathBuf,
    },
    /// Read a tour's rooms from Matterport's Model API. No GPU or browser.
    ///
    /// Needs MATTERPORT_TOKEN_ID and MATTERPORT_TOKEN_SECRET, issued by the
    /// account that owns the tour.
    Probe {
        /// Showcase URL, embed URL, or bare model id.
        link: String,
        /// Write the camera path here.
        #[arg(long)]
        out: Option<Utf8PathBuf>,
        /// Print the GraphQL and exit, to check it in Matterport's console.
        ///
        /// It was written from their documentation and has not been run
        /// against the live endpoint.
        #[arg(long)]
        print_query: bool,
        /// Use a query from this file instead of the built-in one.
        #[arg(long)]
        query: Option<Utf8PathBuf>,
    },
    /// Assemble a cut from footage and a card that already exist.
    Assemble {
        #[arg(long)]
        footage: Utf8PathBuf,
        #[arg(long)]
        end_card: Option<Utf8PathBuf>,
        /// Seconds to drop from the head.
        #[arg(long, default_value_t = 0.0)]
        trim_head: f32,
        #[arg(long, default_value_t = END_CARD_SECONDS)]
        end_card_seconds: f32,
        #[arg(long, default_value = "out/cut.mp4")]
        out: Utf8PathBuf,
        #[command(flatten)]
        cut: CutArgs,
    },
    /// Straighten edges the scan left ragged, such as a counter or fan blade.
    ///
    /// Moves pixels already in the footage; generates nothing.
    Straighten {
        #[arg(long)]
        footage: Utf8PathBuf,
        /// JSON listing the edges, described in the walkthrough-video skill.
        #[arg(long)]
        edges: Utf8PathBuf,
        #[arg(long, default_value = "out/straightened.mp4")]
        out: Utf8PathBuf,
    },
    /// Capture, render, and assemble in one pass.
    Build {
        link: String,
        #[arg(long)]
        listing: Utf8PathBuf,
        #[arg(long, default_value = "out/walkthrough.mp4")]
        out: Utf8PathBuf,
        #[command(flatten)]
        route: RouteArgs,
        /// Publish from a camera path nobody has checked against this tour.
        #[arg(long)]
        allow_unverified_path: bool,
        #[command(flatten)]
        cut: CutArgs,
    },
}

/// Where the camera goes. Without any of these, it visits every stop in the tour's
/// own highlight reel.
#[derive(Args)]
struct RouteArgs {
    /// Keep only these stops of the highlight reel, such as `1,2,8`.
    #[arg(long, value_delimiter = ',', conflicts_with = "camera_path",
          value_parser = clap::value_parser!(u32).range(1..))]
    stops: Vec<u32>,
    /// Follow this JSON camera path, from `probe`, instead of the highlights.
    #[arg(long)]
    camera_path: Option<Utf8PathBuf>,
    /// Film the views in this JSON file, one clip each, instead of the
    /// highlights. The matterport-capture skill describes it.
    #[arg(long, conflicts_with_all = ["stops", "camera_path"])]
    views: Option<Utf8PathBuf>,
}

impl RouteArgs {
    /// Film the tour. `may_guess` accepts a route nobody has checked.
    async fn capture(
        self,
        id: &ModelId,
        aspect: Aspect,
        may_guess: bool,
        out: &Utf8Path,
    ) -> Result<CaptureResult> {
        if let Some(file) = self.views {
            let ViewList { views, .. } = read_json(&file)?;
            return Ok(tourcast_capture::capture(id, aspect, Route::Views { views }, out).await?);
        }
        let Some(file) = self.camera_path else {
            return Ok(tourcast_capture::capture_highlights(
                id, aspect, self.stops, may_guess, out,
            )
            .await?);
        };
        let CameraPath { beats, .. } = read_json(&file)?;
        Ok(tourcast_capture::capture(id, aspect, Route::Beats { beats }, out).await?)
    }

    /// Stop before any work if the path given cannot be used.
    fn check(&self, id: &ModelId, may_guess: bool) -> Result<()> {
        if let Some(file) = &self.views {
            let list: ViewList = read_json(file)?;
            return list
                .check(id)
                .map_err(|why| anyhow::anyhow!("cannot use `{file}`: {why}"));
        }
        let Some(file) = &self.camera_path else {
            return Ok(());
        };
        let path: CameraPath = read_json(file)?;
        ensure!(!path.beats.is_empty(), "camera path `{file}` has no beats");
        if path.is_verified_for(id) {
            return Ok(());
        }
        ensure!(
            may_guess,
            "refusing to build a publishable cut from an unverified camera path: nobody has \
             checked this tour's room order.\n\
             Leave out --camera-path to follow the tour's highlights, or pass \
             --allow-unverified-path to accept it deliberately."
        );
        eprintln!("note: nobody has checked this camera path against this tour.");
        Ok(())
    }
}

/// Options shared by everything that produces a finished cut.
#[derive(Args)]
struct CutArgs {
    #[arg(long)]
    voiceover: Option<Utf8PathBuf>,
    #[arg(long)]
    captions: Option<Utf8PathBuf>,
    #[arg(long, value_enum, default_value_t = AspectArg::Landscape)]
    aspect: AspectArg,
    /// Basis on which this tour is being republished.
    ///
    /// A publicly viewable tour is not licensed for commercial republication,
    /// so the default is a watermarked preview.
    #[arg(long, value_enum, default_value_t = RightsArg::Preview)]
    rights: RightsArg,
    /// Who granted permission. Required with `--rights licensed`.
    #[arg(long)]
    licensor: Option<String>,
    /// Reference to the agreement. Required with `--rights licensed`.
    #[arg(long)]
    agreement: Option<String>,
}

impl CutArgs {
    fn attestation(&self) -> Result<Attestation> {
        Ok(match self.rights {
            RightsArg::Preview => Attestation::PreviewOnly,
            RightsArg::Owner => Attestation::Owner {
                declared_by: std::env::var("USER")
                    .or_else(|_| std::env::var("USERNAME"))
                    .unwrap_or_else(|_| "unknown".to_owned()),
            },
            RightsArg::Licensed => match (&self.licensor, &self.agreement) {
                (Some(licensor), Some(reference)) => Attestation::Licensed {
                    licensor: licensor.clone(),
                    reference: reference.clone(),
                },
                _ => bail!("--rights licensed requires both --licensor and --agreement"),
            },
        })
    }

    async fn assemble(
        self,
        footage: Utf8PathBuf,
        trim_head_seconds: f32,
        end_card: Option<Utf8PathBuf>,
        end_card_seconds: f32,
        out: &Utf8Path,
    ) -> Result<()> {
        let watermark = self.attestation()?.requires_watermark();
        tourcast_video::assemble(
            &AssembleRequest {
                footage,
                end_card,
                end_card_seconds,
                voiceover: self.voiceover,
                captions: self.captions,
                aspect: self.aspect.into(),
                trim_head_seconds,
                watermark,
            },
            out,
        )
        .await?;

        println!("{out}");
        if watermark {
            eprintln!(
                "note: preview only, so the cut is watermarked and must not be published. \
                 Re-run with --rights once permission is held."
            );
        }
        Ok(())
    }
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

#[derive(Copy, Clone, ValueEnum)]
enum CardArg {
    /// Full-frame closing card with the listing and agent details.
    End,
    /// 3.5x2in print business card with bleed.
    Business,
    /// Transparent overlay for the opening seconds of the cut.
    LowerThird,
}

impl From<CardArg> for Card {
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
            AspectArg::Landscape => Self::Landscape,
            AspectArg::Vertical => Self::Vertical,
            AspectArg::Square => Self::Square,
        }
    }
}

fn create_parent(out: &Utf8Path) -> Result<()> {
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("could not create `{parent}`"))?;
    }
    Ok(())
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Utf8Path) -> Result<T> {
    let bytes = std::fs::read(path).with_context(|| format!("could not read `{path}`"))?;
    serde_json::from_slice(&bytes).with_context(|| format!("could not parse `{path}`"))
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    match Cli::parse().command {
        Command::Inspect { link } => {
            let id = parse_link(&link)?;
            println!("model id: {id}");
            println!("capture url: {}", id.capture_url());
        }

        Command::Capture {
            link,
            aspect,
            out,
            route,
        } => {
            let id = parse_link(&link)?;
            route.check(&id, true)?;
            let footage = route.capture(&id, aspect.into(), true, &out).await?;
            println!("{} ({:.1}s)", footage.video_path, footage.duration_seconds);
        }

        Command::Render {
            listing,
            card,
            aspect,
            out,
        } => {
            let listing: Listing = read_json(&listing)?;
            create_parent(&out)?;
            tourcast_render::render(card.into(), &listing, aspect.into(), &out).await?;
            println!("{out}");
        }

        Command::Probe {
            link,
            out,
            print_query,
            query,
        } => {
            let id = parse_link(&link)?;
            let query = match query {
                Some(file) => std::fs::read_to_string(&file)
                    .with_context(|| format!("could not read `{file}`"))?,
                None => model::DEFAULT_QUERY.to_owned(),
            };
            if print_query {
                println!("# endpoint: {}", model::endpoint());
                println!("# variables: {{\"id\": \"{id}\"}}");
                println!("{query}");
                return Ok(());
            }

            let tour = model::fetch(&id, &query).await?;
            // The order is a guess from the labels, so show it to someone who
            // can tell whether it walks the house sensibly.
            println!("{} ({id})", tour.name.as_deref().unwrap_or("unnamed tour"));
            for (i, room) in tour.room_order().iter().enumerate() {
                println!("  {:>2}. {} ({} sweeps)", i + 1, room.label, room.sweeps);
            }

            let path = tour.camera_path(&id);
            let json = serde_json::to_string_pretty(&path)?;
            match out {
                Some(out) => {
                    create_parent(&out)?;
                    std::fs::write(&out, json)?;
                    println!("\nwrote {out}; pass it with --camera-path");
                }
                None => println!("\n{json}"),
            }
        }

        Command::Assemble {
            footage,
            end_card,
            trim_head,
            end_card_seconds,
            out,
            cut,
        } => {
            create_parent(&out)?;
            cut.assemble(footage, trim_head, end_card, end_card_seconds, &out)
                .await?;
        }

        Command::Straighten {
            footage,
            edges,
            out,
        } => {
            ensure!(footage != out, "--out would overwrite the footage");
            let plan: Plan = read_json(&edges)?;
            create_parent(&out)?;
            straighten(&footage, &plan, &out)?;
            println!("{out}");
        }

        Command::Build {
            link,
            listing,
            out,
            route,
            allow_unverified_path,
            cut,
        } => {
            let id = parse_link(&link)?;
            let may_guess = allow_unverified_path || !cut.attestation()?.permits_publication();
            route.check(&id, may_guess)?;
            let listing: Listing = read_json(&listing)?;
            create_parent(&out)?;

            // Rendered first: it takes a second, and a bad template should not
            // cost a capture.
            let end_card = Utf8PathBuf::from("out/endcard.png");
            create_parent(&end_card)?;
            let aspect = cut.aspect.into();
            tourcast_render::render(Card::End, &listing, aspect, &end_card).await?;

            let footage = route
                .capture(&id, aspect, may_guess, "out/capture".into())
                .await?;
            cut.assemble(
                footage.video_path,
                0.0,
                Some(end_card),
                END_CARD_SECONDS,
                &out,
            )
            .await?;
        }
    }

    Ok(())
}
