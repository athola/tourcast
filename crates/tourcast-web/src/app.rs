//! The tourcast front end.
//!
//! Every reactive API used here was checked against the versions this
//! workspace actually resolves to (leptos 0.8.20, leptos_router 0.8.15,
//! leptos_meta 0.8.6) rather than recalled. The signatures that matter:
//!
//! * `signal(value) -> (ReadSignal<T>, WriteSignal<T>)`
//! * `Resource::new(source, fetcher)` where `source: Fn() -> S` and `S: PartialEq + Clone`
//! * `<Routes fallback=..>` takes a `FnOnce() -> impl IntoView`
//! * `<Route path=path!("/") view=..>`

use leptos::prelude::*;
use leptos_meta::{provide_meta_context, MetaTags, Stylesheet, Title};
use leptos_router::components::{Route, Router, Routes};
use leptos_router::path;
use tourcast_core::{JobPhase, JobStatus};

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
                <MetaTags />
            </head>
            <body>
                <App />
            </body>
        </html>
    }
}

/// Root component.
#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Stylesheet id="leptos" href="/pkg/tourcast.css" />
        <Title text="tourcast" />
        <Router>
            <main>
                <Routes fallback=|| view! { <NotFound /> }>
                    <Route path=path!("/") view=SubmitPage />
                </Routes>
            </main>
        </Router>
    }
}

/// Shown when no route matches.
#[component]
fn NotFound() -> impl IntoView {
    view! {
        <section class="panel">
            <h1>"Not found"</h1>
            <a href="/">"Back to tourcast"</a>
        </section>
    }
}

/// The submit form and, once a job exists, its live status.
#[component]
fn SubmitPage() -> impl IntoView {
    let (link, set_link) = signal(String::new());
    let (basis, set_basis) = signal("preview".to_string());
    let (licensor, set_licensor) = signal(String::new());
    let (reference, set_reference) = signal(String::new());
    let (job_id, set_job_id) = signal(Option::<String>::None);
    let (error, set_error) = signal(Option::<String>::None);
    let (submitting, set_submitting) = signal(false);

    let submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        set_error.set(None);
        set_submitting.set(true);

        let payload = StartJobInput {
            link: link.get_untracked(),
            basis: basis.get_untracked(),
            licensor: licensor.get_untracked(),
            reference: reference.get_untracked(),
        };

        leptos::task::spawn_local(async move {
            match start_job(payload).await {
                Ok(id) => {
                    set_job_id.set(Some(id));
                    set_error.set(None);
                }
                // A server error here is a rejected submission, not a crash:
                // show it next to the field rather than swallowing it.
                Err(err) => set_error.set(Some(err.to_string())),
            }
            set_submitting.set(false);
        });
    };

    view! {
        <section class="panel">
            <h1>"tourcast"</h1>
            <p class="lede">"Turn a Matterport walkthrough into social-ready video."</p>

            <form on:submit=submit>
                <label for="link">"Matterport link or model ID"</label>
                <input
                    id="link"
                    type="text"
                    placeholder="https://my.matterport.com/show/?m=..."
                    prop:value=move || link.get()
                    on:input=move |ev| set_link.set(event_target_value(&ev))
                />

                <fieldset class="rights">
                    <legend>"Republication rights"</legend>
                    <p class="note">
                        "A publicly viewable tour is not licensed for commercial republication.
                         Preview renders are watermarked and must not be published."
                    </p>
                    <select
                        prop:value=move || basis.get()
                        on:change=move |ev| set_basis.set(event_target_value(&ev))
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
                            on:input=move |ev| set_licensor.set(event_target_value(&ev))
                        />
                        <input
                            type="text"
                            placeholder="Agreement reference"
                            prop:value=move || reference.get()
                            on:input=move |ev| set_reference.set(event_target_value(&ev))
                        />
                    </Show>
                </fieldset>

                <button type="submit" disabled=move || submitting.get()>
                    {move || if submitting.get() { "Submitting..." } else { "Start capture" }}
                </button>
            </form>

            <Show when=move || error.get().is_some()>
                <p class="error" role="alert">{move || error.get().unwrap_or_default()}</p>
            </Show>

            <Show when=move || job_id.get().is_some()>
                <JobProgress job_id=Signal::derive(move || job_id.get().unwrap_or_default()) />
            </Show>
        </section>
    }
}

/// Polls a job's status until it reaches a terminal phase.
///
/// Polling rather than streaming because a capture runs for minutes and may
/// outlive the tab: the status lives on the server, and reconnecting is just
/// another poll.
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
        |(id, _)| async move { fetch_job_status(id).await },
    );

    view! {
        <section class="progress" aria-live="polite">
            <h2>"Capture status"</h2>
            <p class="job-id">"Job " <code>{move || job_id.get()}</code></p>
            <Suspense fallback=move || view! { <p>"Checking..."</p> }>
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
                            Err(err) => {
                                view! { <p class="error">{err.to_string()}</p> }.into_any()
                            }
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
    let phase_class = match status.phase {
        JobPhase::Failed => "phase failed",
        JobPhase::Complete => "phase complete",
        _ => "phase running",
    };

    view! {
        <div class=phase_class>
            <p class="phase-label">{status.phase.label()}</p>
            <progress max="100" value=percent.to_string()></progress>
            <p class="detail">{status.detail.clone()}</p>
            {status
                .output
                .clone()
                .map(|output| view! { <p class="output">"Output: " <code>{output}</code></p> })}
            {status
                .error
                .clone()
                .map(|error| view! { <p class="error">{error}</p> })}
        </div>
    }
}

/// Everything the submit form sends to the server.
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

/// Accept a capture job and return its ID.
///
/// This returns as soon as the job is persisted and queued. It does **not**
/// wait for the capture, which takes minutes -- far past any request timeout.
/// The client polls [`fetch_job_status`].
#[server]
pub async fn start_job(input: StartJobInput) -> Result<String, ServerFnError> {
    use crate::server::AppState;
    use tourcast_core::{Attestation, CameraPath};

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
        // Anything unrecognised falls back to the restrictive basis rather
        // than the permissive one.
        _ => Attestation::PreviewOnly,
    };

    let id = state
        .queue
        .submit(
            &input.link,
            CameraPath::unverified_default(),
            Vec::new(),
            rights,
        )
        .await
        .map_err(|err| ServerFnError::new(err.to_string()))?;

    Ok(id.to_string())
}

/// Current status of a job.
///
/// Named `fetch_job_status` rather than `job_status` because `#[server]`
/// generates a struct from the function name, and `JobStatus` would collide
/// with the domain type imported above.
#[server]
pub async fn fetch_job_status(id: String) -> Result<JobStatus, ServerFnError> {
    use crate::server::AppState;
    use tourcast_core::JobId;

    let state = use_context::<AppState>()
        .ok_or_else(|| ServerFnError::new("job queue is not configured"))?;

    state
        .queue
        .status(&JobId::new(id))
        .await
        .map_err(|err| ServerFnError::new(err.to_string()))
}
