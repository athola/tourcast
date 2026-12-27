//! The frame: what the finished cut will look like.

use leptos::prelude::*;
use tourcast_core::Aspect;

use crate::api::ListingInput;

pub fn shape_class(aspect: Aspect) -> &'static str {
    match aspect {
        Aspect::Vertical => "vertical",
        Aspect::Landscape => "landscape",
        Aspect::Square => "square",
    }
}

/// A frame in the cut's own proportions.
#[component]
pub fn Frame(#[prop(into)] aspect: Signal<Aspect>, children: Children) -> impl IntoView {
    view! {
        <div class="frame-room">
            <div class=move || format!("frame {}", shape_class(aspect.get()))>{children()}</div>
        </div>
    }
}

/// Stands in for footage: rooms seen through each other's doorways, since nobody
/// has seen the tour yet. The camera walks on while a job is running.
#[component]
pub fn Scene(#[prop(into)] moving: Signal<bool>) -> impl IntoView {
    // Each room is the last one drawn smaller, about the point they all shrink
    // towards. The doorway is 34% of the room and its sill is on the floor line,
    // so scaling by two rooms lands exactly on the first frame again.
    let rooms = (0..6)
        .map(|depth| {
            let scale = 0.34_f64.powi(depth);
            view! {
                <g
                    class=if depth % 2 == 0 { "room pink" } else { "room mint" }
                    transform=format!(
                        "translate(50 54.545) scale({scale:.6}) translate(-50 -54.545)",
                    )
                >
                    <path class="ceiling" d="M0 0H100L78 22H22z" />
                    <path class="side" d="M0 0 22 22V70L0 100zM100 0 78 22V70L100 100z" />
                    <path class="floor" d="M0 100H100L78 70H22z" />
                    <path class="back" d="M22 22H78V70H22z" />
                    <path class="glass" d="M6.6 27.7 15.4 31.3V50.4L6.6 53z" />
                    <path class="leaf" d="M92.3 32.2 85.7 34.2V80.5L92.3 89.5z" />
                    <ellipse class="sweep" cx="50" cy="86" rx="9" ry="2.6" />
                </g>
            }
        })
        .collect_view();
    view! {
        <svg
            class="scene"
            class:moving=moving
            viewBox="0 0 100 100"
            preserveAspectRatio="none"
            aria-hidden="true"
        >
            <g class="walk">{rooms}</g>
        </svg>
    }
}

/// Seconds the camera spends in each part of its route, split at the moves
/// forward. Follows `CameraPath::unverified_default` in `tourcast-capture`.
/// The rooms have no names because nobody knows which rooms they are.
const STOPS: [f32; 7] = [9.6, 3.2, 5.2, 6.8, 3.2, 4.5, 7.4];

/// The walkthrough as a floor plan, each room as wide as its time on screen.
#[component]
pub fn Rooms() -> impl IntoView {
    view! {
        <span class="rooms" aria-hidden="true">
            {STOPS
                .map(|seconds| view! { <span style=format!("flex-grow:{seconds}")></span> })
                .collect_view()}
            <span class="camera"></span>
        </span>
    }
}

/// `typst/endcard.typ` redrawn in HTML so it can follow each keystroke. Change
/// the two together.
#[component]
pub fn EndCard(listing: RwSignal<ListingInput>) -> impl IntoView {
    // What was typed, or a dimmed prompt in its place.
    let line = move |field: fn(&ListingInput) -> &String, prompt: &'static str| {
        move || {
            let typed = listing.with(|l| field(l).trim().to_owned());
            let empty = typed.is_empty();
            view! { <span class:prompt=empty>{if empty { prompt.to_owned() } else { typed }}</span> }
        }
    };
    let joined = move |fields: [fn(&ListingInput) -> &String; 2]| {
        move || {
            listing.with(|l| {
                fields
                    .map(|field| field(l).trim())
                    .into_iter()
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
        }
    };
    let email = move || listing.with(|l| l.agent_email.trim().to_lowercase());
    let builder = move || listing.with(|l| l.builder.trim().to_owned());
    let dimensions = move || listing.with(|l| l.dimensions.trim().to_owned());

    view! {
        <div class="end-card">
            <p class="ec-name">{line(|l| &l.model_name, "Home name")}</p>
            <p class="ec-facts">
                {line(|l| &l.beds, "0")} " bed · " {line(|l| &l.baths, "0")} " bath · "
                {line(|l| &l.square_feet, "0")} " sq ft"
                {move || Some(dimensions()).filter(|d| !d.is_empty()).map(|d| format!(" · {d}"))}
            </p>
            <p class="ec-builder">
                {move || Some(builder()).filter(|b| !b.is_empty()).map(|b| format!("Built by {b}"))}
            </p>
            <div class="ec-contact">
                <p class="ec-agent">{line(|l| &l.agent_name, "Contact name")}</p>
                <p class="ec-company">
                    {move || {
                        Some(joined([|l| &l.agent_title, |l| &l.agent_company])())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| "Company".to_owned())
                    }}
                </p>
                <p class="ec-reach">{line(|l| &l.agent_phone, "Phone")}</p>
                <p class="ec-reach">{email}</p>
                <p class="ec-reach">{joined([|l| &l.agent_address, |l| &l.agent_website])}</p>
            </div>
        </div>
    }
}

/// The mark `tourcast-video` burns into a preview, at the same size and place.
#[component]
pub fn Watermark() -> impl IntoView {
    view! { <p class="watermark">"PREVIEW — NOT LICENSED FOR PUBLICATION"</p> }
}
