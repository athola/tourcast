//! The ingest interface: paste a Matterport link, get social cuts.
//!
//! Reactive APIs here were checked against the versions this workspace
//! resolves to (leptos 0.8.20, leptos_router 0.8.15), not recalled.

use leptos::prelude::*;
// Job status types come from `tourcast-core`, not `tourcast-jobs`: the browser
// renders status, and `tourcast-jobs` is server-only (tokio, filesystem).
use tourcast_core::{JobStatus, Phase, parse_link};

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

    // Validation runs client-side against the same parser the CLI uses, so
    // the user finds out a link is wrong before a job is queued.
    let parsed = Memo::new(move |_| {
        let raw = link.get();
        if raw.trim().is_empty() {
            None
        } else {
            Some(
                parse_link(&raw)
                    .map(|id| id.to_string())
                    .map_err(|e| e.to_string()),
            )
        }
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
                // A server error here is a rejected submission, not a crash.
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
                    "Leave blank to produce the walkthrough with no end card.
                     Filling this in adds the closing card with the listing and
                     agent details."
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

            <Show when=move || error.get().is_some()>
                <p class="err" role="alert">
                    {move || error.get().unwrap_or_default()}
                </p>
            </Show>

            <Show when=move || job_id.get().is_some()>
                <JobProgress job_id=Signal::derive(move || job_id.get().unwrap_or_default()) />
            </Show>
        </div>
    }
}

/// The listing fields, kept out of [`Ingest`] so that function stays readable.
///
/// Every field is text. Parsing happens on the server so there is one
/// implementation of what counts as valid, rather than one here and another
/// behind the server function.
#[component]
fn ListingFields(
    listing: ReadSignal<ListingInput>,
    set_listing: WriteSignal<ListingInput>,
) -> impl IntoView {
    // Each input reads one field and writes it back through a setter, so the
    // markup below stays one line per field instead of thirteen closures.
    macro_rules! field {
        ($id:expr, $label:expr, $get:ident, $placeholder:expr) => {
            view! {
                <label for=$id>{$label}</label>
                <input
                    id=$id
                    type="text"
                    placeholder=$placeholder
                    prop:value=move || listing.get().$get.clone()
                    on:input:target=move |ev| {
                        let value = ev.target().value();
                        set_listing.update(|l| l.$get = value);
                    }
                />
            }
        };
    }

    view! {
        <div class="listing-fields">
            {field!("model_name", "Property name", model_name, "KB-3251 Odessa")}
            {field!("builder", "Builder (optional)", builder, "Kabco Builders")}
            {field!("beds", "Beds", beds, "4")} {field!("baths", "Baths", baths, "3")}
            {field!("square_feet", "Square feet", square_feet, "2340")}
            {field!("dimensions", "Dimensions (optional)", dimensions, "32x82")}
            {field!("agent_name", "Agent name", agent_name, "Jareth Guerra")}
            {field!("agent_title", "Agent title", agent_title, "General manager")}
            {field!("agent_company", "Company", agent_company, "Longview Home Center")}
            {field!("agent_phone", "Phone", agent_phone, "(903) 212-1440")}
            {field!("agent_email", "Email", agent_email, "name@example.com")}
            {field!("agent_address", "Address", agent_address, "2403 S Eastman Rd, Longview, TX")}
            {field!("agent_website", "Website", agent_website, "example.com")}
        </div>
    }
}

/// Polls a job until it reaches a terminal phase.
///
/// Polling rather than streaming: a capture runs for minutes and may outlive
/// the tab. Status lives on the server, so reconnecting is just another poll.
#[component]
fn JobProgress(job_id: Signal<String>) -> impl IntoView {
    let (tick, set_tick) = signal(0_u32);
    let (done, set_done) = signal(false);

    // Effects do not run during SSR, so this timer is client-only.
    Effect::new(move |_| {
        if done.get_untracked() {
            return;
        }
        leptos::leptos_dom::helpers::set_interval(
            move || {
                if !done.get_untracked() {
                    set_tick.update(|t| *t = t.wrapping_add(1));
                }
            },
            std::time::Duration::from_secs(2),
        );
    });

    let status = Resource::new(
        move || (job_id.get(), tick.get()),
        |(id, _)| async move { job_progress(id).await },
    );

    view! {
        <section class="progress" aria-live="polite">
            <h2>"Job status"</h2>
            <p class="job-id">"Job " <code>{move || job_id.get()}</code></p>
            <Suspense fallback=move || {
                view! { <p>"Checking..."</p> }
            }>
                {move || {
                    status
                        .get()
                        .map(|result| match result {
                            Ok(status) => {
                                if status.phase.is_terminal() {
                                    set_done.set(true);
                                }
                                view! { <StatusView status=status /> }.into_any()
                            }
                            Err(e) => view! { <p class="err">{e.to_string()}</p> }.into_any(),
                        })
                }}
            </Suspense>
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
            <p class="detail">{status.detail.clone()}</p>
            {status
                .output
                .clone()
                .map(|out| view! { <p class="ok">"Output: " <code>{out.to_string()}</code></p> })}
            {status.error.clone().map(|err| view! { <p class="err">{err}</p> })}
        </div>
    }
}

/// Listing facts, as typed. Every field arrives as text and is parsed on the
/// server, so a bad number comes back as a message beside the form rather than
/// being silently coerced.
///
/// Optional as a whole: leave it blank and the job produces footage with no end
/// card, which is the honest outcome when nobody has supplied the facts.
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

impl ListingInput {
    /// Whether the operator entered anything at all.
    pub fn is_blank(&self) -> bool {
        *self == Self::default()
    }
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

/// Kicks off a capture-render-assemble job.
///
/// Returns a job id immediately rather than blocking: a capture involves a
/// real browser loading real geometry and takes minutes, which is far past
/// any sensible request timeout. Poll [`job_progress`].
#[server(StartJob)]
pub async fn start_job(input: StartJobInput) -> Result<String, ServerFnError> {
    use crate::server::AppState;
    // Server-only: `Attestation` is used solely in this body, and importing it
    // at module scope leaves an unused import in the wasm build.
    use tourcast_core::{Aspect, Attestation};

    let state = use_context::<AppState>()
        .ok_or_else(|| ServerFnError::new("job queue is not configured"))?;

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
        // Anything unrecognised falls back to the restrictive basis, never
        // the permissive one.
        _ => Attestation::PreviewOnly,
    };

    let aspect = match input.aspect.as_str() {
        "landscape" => Aspect::Landscape,
        "square" => Aspect::Square,
        _ => Aspect::Vertical,
    };

    let listing = build_listing(&input.listing, &input.link).map_err(ServerFnError::new)?;

    let id = state
        .queue
        .submit(&input.link, aspect, listing, rights)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    tracing::info!(job = %id, "job queued");
    Ok(id.to_string())
}

/// Turn typed listing text into a [`Listing`], or nothing if it was left blank.
///
/// Server-side because it is only needed inside `start_job`, and importing
/// `Listing` at module scope would leave a dead import in the wasm build.
#[cfg(feature = "ssr")]
fn build_listing(
    input: &ListingInput,
    link: &str,
) -> Result<Option<tourcast_core::Listing>, String> {
    use tourcast_core::{Agent, Listing, ShowcaseOptions};

    if input.is_blank() {
        return Ok(None);
    }

    // Partially filled is a mistake, not a shortcut: a card missing its
    // square footage or its phone number is worse than no card.
    let required = [
        ("property name", &input.model_name),
        ("beds", &input.beds),
        ("baths", &input.baths),
        ("square feet", &input.square_feet),
        ("agent name", &input.agent_name),
        ("company", &input.agent_company),
        ("phone", &input.agent_phone),
    ];
    let missing: Vec<&str> = required
        .iter()
        .filter(|(_, v)| v.trim().is_empty())
        .map(|(label, _)| *label)
        .collect();
    if !missing.is_empty() {
        return Err(format!(
            "the end card needs {}. Clear every listing field to build footage \
             without a card instead.",
            missing.join(", ")
        ));
    }

    let number = |label: &str, raw: &str| -> Result<f32, String> {
        raw.trim()
            .parse::<f32>()
            .map_err(|_| format!("`{}` is not a number for {label}", raw.trim()))
    };

    let beds = number("beds", &input.beds)?;
    let square_feet = number("square feet", &input.square_feet)?;
    let optional = |v: &String| {
        let v = v.trim();
        (!v.is_empty()).then(|| v.to_owned())
    };

    let model_id = tourcast_core::parse_link(link).map_err(|e| e.to_string())?;

    Ok(Some(Listing {
        model_name: input.model_name.trim().to_owned(),
        builder: optional(&input.builder),
        beds: beds as u8,
        baths: number("baths", &input.baths)?,
        square_feet: square_feet as u32,
        dimensions: optional(&input.dimensions),
        agent: Agent {
            name: input.agent_name.trim().to_owned(),
            title: input.agent_title.trim().to_owned(),
            company: input.agent_company.trim().to_owned(),
            phone: input.agent_phone.trim().to_owned(),
            email: input.agent_email.trim().to_owned(),
            address: input.agent_address.trim().to_owned(),
            website: input.agent_website.trim().to_owned(),
        },
        tour_url: ShowcaseOptions::default().to_url(&model_id),
    }))
}

/// Current status of a job.
///
/// Named `job_progress` rather than `job_status` because `#[server]` generates
/// a struct from the function name, and `JobStatus` would collide with the
/// status type imported above.
#[server(JobProgressQuery)]
pub async fn job_progress(id: String) -> Result<JobStatus, ServerFnError> {
    use crate::server::AppState;
    use tourcast_jobs::JobId;

    let state = use_context::<AppState>()
        .ok_or_else(|| ServerFnError::new("job queue is not configured"))?;

    state
        .queue
        .status(&JobId::new(id))
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}
