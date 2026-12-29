//! Stands in for the server in the `demo` build, which GitHub Pages serves as
//! plain files. It checks a request the way the server does, then pretends to
//! work on it: every finished video is a sample clip from `demo/`.

use leptos::prelude::*;
use tourcast_core::{Job, JobId, Phase, UnixMillis, parse_link};

use crate::api::{StartJobInput, parse_listing, rights};
use crate::stage::shape_class;

/// The last job, kept so a reload finds it.
const KEY: &str = "tourcast-demo-job";

/// When each phase starts, in milliseconds after the job was made.
const TIMELINE: [(UnixMillis, Phase); 5] = [
    (0, Phase::Queued),
    (2_000, Phase::Capturing),
    (9_000, Phase::RenderingCard),
    (12_000, Phase::Assembling),
    (15_000, Phase::Complete),
];

fn now() -> UnixMillis {
    js_sys::Date::now() as UnixMillis
}

fn storage() -> Result<web_sys::Storage, ServerFnError> {
    window()
        .local_storage()
        .ok()
        .flatten()
        .ok_or_else(|| ServerFnError::new("This demo needs a browser that lets sites store data."))
}

pub async fn start_job(input: StartJobInput) -> Result<Job, ServerFnError> {
    let rights = rights(&input).map_err(ServerFnError::new)?;
    let listing = input
        .listing
        .as_ref()
        .map(parse_listing)
        .transpose()
        .map_err(ServerFnError::new)?;
    let model = parse_link(&input.link).map_err(|e| ServerFnError::new(e.to_string()))?;

    let now = now();
    let id = JobId::new(format!("demo-{now}"));
    let job = Job::new(id, model, input.aspect, listing, rights, now);
    let record = serde_json::to_string(&job).map_err(|e| ServerFnError::new(e.to_string()))?;
    storage()?
        .set_item(KEY, &record)
        .map_err(|_| ServerFnError::new("This browser\u{2019}s storage is full."))?;
    Ok(job)
}

pub async fn get_job(id: String) -> Result<Job, ServerFnError> {
    let record = storage()?.get_item(KEY).ok().flatten();
    let mut job: Job = record
        .and_then(|record| serde_json::from_str(&record).ok())
        .filter(|job: &Job| job.id.as_str() == id)
        .ok_or_else(|| ServerFnError::new("no such job"))?;

    let elapsed = now() - job.created_at;
    let has_card = job.listing.is_some();
    let reached = TIMELINE
        .into_iter()
        .rfind(|(start, phase)| *start <= elapsed && (has_card || *phase != Phase::RenderingCard));
    if let Some((start, phase)) = reached {
        let since = job.created_at + start;
        match phase {
            Phase::Complete => job.status.complete(sample(&job).into(), since),
            phase => job.status.advance(phase, since),
        }
    }
    Ok(job)
}

/// The clip that plays in place of this job's video.
pub fn sample(job: &Job) -> String {
    let suffix = if job.may_publish() { "" } else { "-preview" };
    format!("sample-{}{suffix}.mp4", shape_class(job.aspect))
}

pub fn notice() -> impl IntoView {
    view! {
        <p class="demo-notice">
            <strong>"This is a demo."</strong>
            " It plays a sample clip instead of recording your tour. What you type stays in this browser."
        </p>
    }
}
