//! The ingest interface: paste a Matterport link, get social cuts.
//!
//! Compiles for the browser and the server, so server-only imports sit inside
//! the `#[server]` bodies.

use std::time::Duration;

use leptos::leptos_dom::helpers::{TimeoutHandle, set_timeout_with_handle};
use leptos::prelude::*;
use tourcast_core::{JobStatus, Phase, parse_link};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// The HTML document shell rendered on the server.
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <AutoReload options=options.clone() />
                <HydrationScripts options />
                <link rel="stylesheet" href="/tourcast.css" />
                <title>"Tourcast"</title>
            </head>
            <body>
                <App />
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    view! {
        <main class="shell">
            <h1>"Tourcast"</h1>
            <p class="lede">
                "Paste a Matterport link. Get a walkthrough cut for landscape, vertical, and square."
            </p>
            <Ingest />
        </main>
    }
}

#[component]
fn Ingest() -> impl IntoView {
    let (link, set_link) = signal(String::new());
    let (aspect, set_aspect) = signal("vertical".to_string());
    let (listing, set_listing) = signal(ListingInput::default());
    let (show_listing, set_show_listing) = signal(false);
    let (basis, set_basis) = signal("preview".to_string());
    let (licensor, set_licensor) = signal(String::new());
    let (reference, set_reference) = signal(String::new());
    let (job_id, set_job_id) = signal(Option::<String>::None);
    let (error, set_error) = signal(Option::<String>::None);
    let (submitting, set_submitting) = signal(false);

    // Checked in the browser with the server's own parser.
    let parsed = Memo::new(move |_| {
        let raw = link.get();
        (!raw.trim().is_empty()).then(|| {
            parse_link(&raw)
                .map(|id| id.to_string())
                .map_err(|e| e.to_string())
        })
    });

    let start = move |_| {
        set_error.set(None);
        set_submitting.set(true);

        let input = StartJobInput {
            link: link.get_untracked(),
            aspect: aspect.get_untracked(),
            basis: basis.get_untracked(),
            licensor: licensor.get_untracked(),
            reference: reference.get_untracked(),
            listing: listing.get_untracked(),
        };

        leptos::task::spawn_local(async move {
            match start_job(input).await {
                Ok(id) => set_job_id.set(Some(id)),
                Err(e) => set_error.set(Some(e.to_string())),
            }
            set_submitting.set(false);
        });
    };

    view! {
        <div class="ingest">
            <label for="link">"Matterport link or model id"</label>
            <input
                id="link"
                type="text"
                placeholder="https://my.matterport.com/show/?m=..."
                prop:value=move || link.get()
                on:input:target=move |ev| set_link.set(ev.target().value())
            />

            {move || match parsed.get() {
                None => ().into_any(),
                Some(Ok(id)) => {
                    view! { <p class="ok">"Model " <code>{id}</code> " looks valid."</p> }
                        .into_any()
                }
                Some(Err(msg)) => view! { <p class="err">{msg}</p> }.into_any(),
            }}

            <label for="aspect">"Aspect"</label>
            <select
                id="aspect"
                prop:value=move || aspect.get()
                on:change:target=move |ev| set_aspect.set(ev.target().value())
            >
                <option value="vertical">"Vertical — Reels, TikTok, Stories"</option>
                <option value="landscape">"Landscape — YouTube, embeds"</option>
                <option value="square">"Square — feed posts"</option>
            </select>

            <fieldset class="listing">
                <legend>"End card"</legend>
                <p class="note">
                    "Closing card with the listing and agent details. Leave blank for none."
                </p>
                <button
                    type="button"
                    class="linkish"
                    on:click=move |_| set_show_listing.update(|v| *v = !*v)
                >
                    {move || {
                        if show_listing.get() {
                            "Hide listing fields"
                        } else {
                            "Add listing details"
                        }
                    }}
                </button>

                <Show when=move || show_listing.get()>
                    <ListingFields listing=listing set_listing=set_listing />
                </Show>
            </fieldset>

            <fieldset class="rights">
                <legend>"Republication rights"</legend>
                <p class="note">
                    "A publicly viewable tour is not licensed for commercial republication.
                     Preview cuts are watermarked and must not be published."
                </p>
                <select
                    prop:value=move || basis.get()
                    on:change:target=move |ev| set_basis.set(ev.target().value())
                >
                    <option value="preview">"Preview only (watermarked)"</option>
                    <option value="owner">"I own this space"</option>
                    <option value="licensed">"I have written permission"</option>
                </select>

                <Show when=move || basis.get() == "licensed">
                    <input
                        type="text"
                        placeholder="Licensor"
                        prop:value=move || licensor.get()
                        on:input:target=move |ev| set_licensor.set(ev.target().value())
                    />
                    <input
                        type="text"
                        placeholder="Agreement reference"
                        prop:value=move || reference.get()
                        on:input:target=move |ev| set_reference.set(ev.target().value())
                    />
                </Show>
            </fieldset>

            <button
                disabled=move || !matches!(parsed.get(), Some(Ok(_))) || submitting.get()
                on:click=start
            >
                {move || if submitting.get() { "Queueing..." } else { "Build cuts" }}
            </button>

            {move || {
                error
                    .get()
                    .map(|e| {
                        view! {
                            <p class="err" role="alert">
                                {e}
                            </p>
                        }
                    })
            }}

            <Show when=move || job_id.get().is_some()>
                <JobProgress job_id=Signal::derive(move || job_id.get().unwrap_or_default()) />
            </Show>
        </div>
    }
}

#[component]
fn ListingFields(
    listing: ReadSignal<ListingInput>,
    set_listing: WriteSignal<ListingInput>,
) -> impl IntoView {
    macro_rules! field {
        ($name:ident, $label:expr, $placeholder:expr) => {
            view! {
                <label for=stringify!($name)>{$label}</label>
                <input
                    id=stringify!($name)
                    type="text"
                    placeholder=$placeholder
                    prop:value=move || listing.get().$name
                    on:input:target=move |ev| {
                        let value = ev.target().value();
                        set_listing.update(|l| l.$name = value);
                    }
                />
            }
        };
    }

    view! {
        <div class="listing-fields">
            {field!(model_name, "Property name", "KB-3251 Odessa")}
            {field!(builder, "Builder (optional)", "Kabco Builders")} {field!(beds, "Beds", "4")}
            {field!(baths, "Baths", "3")} {field!(square_feet, "Square feet", "2340")}
            {field!(dimensions, "Dimensions (optional)", "32x82")}
            {field!(agent_name, "Agent name", "Jareth Guerra")}
            {field!(agent_title, "Agent title", "General manager")}
            {field!(agent_company, "Company", "Longview Home Center")}
            {field!(agent_phone, "Phone", "(903) 212-1440")}
            {field!(agent_email, "Email", "name@example.com")}
            {field!(agent_address, "Address", "2403 S Eastman Rd, Longview, TX")}
            {field!(agent_website, "Website", "example.com")}
        </div>
    }
}

/// Polls a job until it reaches a terminal phase.
#[component]
fn JobProgress(job_id: Signal<String>) -> impl IntoView {
    let status = Resource::new(move || job_id.get(), job_progress);

    // Each answer that is not final schedules the next poll. Effects do not run
    // during SSR, so the timer is client-only.
    Effect::new(move |pending: Option<Option<TimeoutHandle>>| {
        if let Some(timer) = pending.flatten() {
            timer.clear();
        }
        let answer = status.get()?;
        if answer.is_ok_and(|s| s.phase.is_terminal()) {
            return None;
        }
        set_timeout_with_handle(move || status.refetch(), POLL_INTERVAL).ok()
    });

    view! {
        <section class="progress" aria-live="polite">
            <h2>"Job status"</h2>
            <p class="job-id">"Job " <code>{job_id}</code></p>
            <Transition fallback=|| {
                view! { <p>"Checking..."</p> }
            }>
                {move || Suspend::new(async move {
                    match status.await {
                        Ok(status) => view! { <StatusView status=status /> }.into_any(),
                        Err(e) => view! { <p class="err">{e.to_string()}</p> }.into_any(),
                    }
                })}
            </Transition>
        </section>
    }
}

/// Renders one status snapshot.
#[component]
fn StatusView(status: JobStatus) -> impl IntoView {
    let percent = (status.phase.progress() * 100.0).round() as i32;
    let class = match status.phase {
        Phase::Failed => "phase failed",
        Phase::Complete => "phase complete",
        _ => "phase running",
    };

    view! {
        <div class=class>
            <p class="phase-label">{status.phase.label()}</p>
            <progress max="100" value=percent.to_string()></progress>
            {status
                .output
                .map(|out| view! { <p class="ok">"Output: " <code>{out.to_string()}</code></p> })}
            {status.error.map(|err| view! { <p class="err">{err}</p> })}
        </div>
    }
}

/// Listing facts as typed. The server parses them, so there is one definition of
/// what counts as valid.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ListingInput {
    pub model_name: String,
    pub builder: String,
    pub beds: String,
    pub baths: String,
    pub square_feet: String,
    pub dimensions: String,
    pub agent_name: String,
    pub agent_title: String,
    pub agent_company: String,
    pub agent_phone: String,
    pub agent_email: String,
    pub agent_address: String,
    pub agent_website: String,
}

/// Everything the ingest form sends to the server.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StartJobInput {
    /// Raw text from the link field.
    pub link: String,
    /// One of `landscape`, `vertical`, `square`.
    pub aspect: String,
    /// One of `preview`, `owner`, `licensed`.
    pub basis: String,
    /// Licensor name, when `basis` is `licensed`.
    pub licensor: String,
    /// Agreement reference, when `basis` is `licensed`.
    pub reference: String,
    /// Listing facts for the end card. Blank means footage only.
    pub listing: ListingInput,
}

#[cfg(feature = "ssr")]
fn queue() -> Result<crate::server::Queue, ServerFnError> {
    use_context().ok_or_else(|| ServerFnError::new("job queue is not configured"))
}

/// Queue a job and return its id. The work takes minutes; poll
/// [`job_progress`].
#[server(StartJob)]
pub async fn start_job(input: StartJobInput) -> Result<String, ServerFnError> {
    use tourcast_core::{Aspect, Attestation};

    let rights = match input.basis.as_str() {
        "owner" => Attestation::Owner {
            declared_by: "web".to_owned(),
        },
        "licensed" => {
            if input.licensor.trim().is_empty() || input.reference.trim().is_empty() {
                return Err(ServerFnError::new(
                    "a licensed capture needs both a licensor and an agreement reference",
                ));
            }
            Attestation::Licensed {
                licensor: input.licensor.trim().to_owned(),
                reference: input.reference.trim().to_owned(),
            }
        }
        // Anything unrecognised gets the restrictive basis.
        _ => Attestation::PreviewOnly,
    };

    let aspect = match input.aspect.as_str() {
        "landscape" => Aspect::Landscape,
        "square" => Aspect::Square,
        _ => Aspect::Vertical,
    };

    let listing = build_listing(&input.listing).map_err(ServerFnError::new)?;

    let id = queue()?
        .submit(&input.link, aspect, listing, rights)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    tracing::info!(job = %id, "job queued");
    Ok(id.to_string())
}

/// Turn typed listing text into a listing, or nothing if it was left blank.
#[cfg(feature = "ssr")]
fn build_listing(input: &ListingInput) -> Result<Option<tourcast_core::Listing>, String> {
    use tourcast_core::{Agent, Listing};

    if *input == ListingInput::default() {
        return Ok(None);
    }

    // Partially filled is a mistake: a card missing its phone number is worse
    // than no card.
    let missing: Vec<&str> = [
        ("property name", &input.model_name),
        ("beds", &input.beds),
        ("baths", &input.baths),
        ("square feet", &input.square_feet),
        ("agent name", &input.agent_name),
        ("company", &input.agent_company),
        ("phone", &input.agent_phone),
    ]
    .iter()
    .filter(|(_, value)| value.trim().is_empty())
    .map(|(label, _)| *label)
    .collect();
    if !missing.is_empty() {
        return Err(format!(
            "the end card needs {}. Clear every listing field to build without a card.",
            missing.join(", ")
        ));
    }

    fn number<T: std::str::FromStr>(label: &str, raw: &str) -> Result<T, String> {
        let raw = raw.trim();
        raw.parse()
            .map_err(|_| format!("`{raw}` is not a valid number of {label}"))
    }
    let text = |raw: &str| raw.trim().to_owned();
    let optional = |raw: &str| Some(text(raw)).filter(|s| !s.is_empty());

    Ok(Some(Listing {
        model_name: text(&input.model_name),
        builder: optional(&input.builder),
        beds: number("beds", &input.beds)?,
        baths: number("baths", &input.baths)?,
        square_feet: number("square feet", &input.square_feet)?,
        dimensions: optional(&input.dimensions),
        agent: Agent {
            name: text(&input.agent_name),
            title: text(&input.agent_title),
            company: text(&input.agent_company),
            phone: text(&input.agent_phone),
            email: text(&input.agent_email),
            address: text(&input.agent_address),
            website: text(&input.agent_website),
        },
    }))
}

/// Current status of a job. Not called `job_status`: `#[server]` would generate
/// a `JobStatus` struct that collides with the domain type.
#[server(JobProgressQuery)]
pub async fn job_progress(id: String) -> Result<JobStatus, ServerFnError> {
    queue()?
        .status(&tourcast_core::JobId::new(id))
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}
