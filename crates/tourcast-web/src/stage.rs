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

/// Stands in for footage: a home on its way, since nobody has seen the tour yet.
/// The road moves while a job is running.
#[component]
pub fn Scene(#[prop(into)] moving: Signal<bool>) -> impl IntoView {
    view! {
        <div class="scene" class:moving=moving aria-hidden="true">
            <div class="road">
                <div class="lane"></div>
            </div>
            <svg class="home" viewBox="0 0 400 128">
                <path class="steel" d="M22 98h40v7H22zM62 98h306v8H62z" />
                <path class="roof" d="M52 32 72 12h284l20 20z" />
                <path class="wall" d="M62 32h304v66H62z" />
                <path class="seam" d="M62 43h304M62 54h304M62 65h304M62 76h304M62 87h304" />
                <path class="trim" d="M82 44h38v28H82zM262 44h38v28h-38zM318 44h30v28h-30z" />
                <path class="glass" d="M86 48h30v20H86zM266 48h30v20h-30zM322 48h22v20h-22z" />
                <path class="door" d="M216 42h28v56h-28z" />
                <path class="load" d="M80 77h118v17H80z" />
                <text class="load-text" x="139" y="90" textLength="104">
                    "WIDE LOAD"
                </text>
                <path class="flag" d="M54 32v-20l-14 6 14 6M374 32v-20l14 6-14 6" />
                <g class="wheels">
                    <circle cx="254" cy="111" r="12" />
                    <circle cx="282" cy="111" r="12" />
                    <circle cx="310" cy="111" r="12" />
                    <circle cx="338" cy="111" r="12" />
                </g>
            </svg>
        </div>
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
