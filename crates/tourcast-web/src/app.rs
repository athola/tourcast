//! The page shell, and which of its two screens is showing.

use leptos::prelude::*;
use tourcast_core::Job;

use crate::form::{CutForm, FormState};
use crate::job::JobScreen;

/// The HTML document shell rendered on the server.
pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta
                    name="viewport"
                    content="width=device-width, initial-scale=1, viewport-fit=cover"
                />
                <meta name="theme-color" content="#345478" />
                <link rel="icon" href="/favicon.svg" type="image/svg+xml" />
                <link
                    rel="preload"
                    href="/archivo.woff2"
                    r#as="font"
                    type="font/woff2"
                    crossorigin="anonymous"
                />
                <link rel="stylesheet" href="/tourcast.css" />
                <AutoReload options=options.clone() />
                <HydrationScripts options />
                <title>"Tourcast"</title>
            </head>
            <body>
                <App />
            </body>
        </html>
    }
}

/// The job named in the address, so a reload or a shared link comes back to it.
fn job_in_address() -> Option<String> {
    #[cfg(feature = "ssr")]
    let query = use_context::<axum::http::request::Parts>()?
        .uri
        .query()?
        .to_owned();
    #[cfg(not(feature = "ssr"))]
    let query = window().location().search().ok()?;

    query
        .trim_start_matches('?')
        .strip_prefix("job=")
        .map(str::to_owned)
}

fn set_address(address: &str) {
    if let Ok(history) = window().history() {
        let _ = history.replace_state_with_url(&Default::default(), "", Some(address));
    }
}

#[cfg(not(feature = "demo"))]
fn demo_notice() {}

#[cfg(feature = "demo")]
use crate::demo::notice as demo_notice;

#[component]
pub fn App() -> impl IntoView {
    // Held here so the form keeps its contents while a job is on screen.
    let form = FormState::default();
    let job_id = RwSignal::new(job_in_address());
    let started = RwSignal::new(None::<Job>);

    let on_start = Callback::new(move |job: Job| {
        let id = job.id.to_string();
        set_address(&format!("?job={id}"));
        started.set(Some(job));
        job_id.set(Some(id));
    });
    let on_leave = Callback::new(move |job: Option<Job>| {
        if let Some(job) = job {
            form.refill(&job);
        }
        set_address("./");
        started.set(None);
        job_id.set(None);
    });

    view! {
        <header class="masthead">
            <p class="wordmark">"Tourcast"</p>
        </header>
        {demo_notice()}
        {move || match job_id.get() {
            None => view! { <CutForm form on_start /> }.into_any(),
            Some(id) => {
                view! { <JobScreen id started=started.get_untracked() on_leave /> }.into_any()
            }
        }}
    }
}
