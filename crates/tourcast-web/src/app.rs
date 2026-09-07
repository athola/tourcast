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
                <link rel="stylesheet" href="/pkg/tourcast.css" />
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
            basis: basis.get_untracked(),
            licensor: licensor.get_untracked(),
            reference: reference.get_untracked(),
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

/// Everything the ingest form sends to the server.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StartJobInput {
    /// Raw text from the link field.
    pub link: String,
    /// One of `preview`, `owner`, `licensed`.
    pub basis: String,
    /// Licensor name, when `basis` is `licensed`.
    pub licensor: String,
    /// Agreement reference, when `basis` is `licensed`.
    pub reference: String,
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

    // No listing facts are collected by this form yet, so the job produces
    // footage without an end card. See `Job::listing`.
    let id = state
        .queue
        .submit(&input.link, Aspect::Vertical, None, rights)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;

    tracing::info!(job = %id, "job queued");
    Ok(id.to_string())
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
