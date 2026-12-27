//! The screen that follows a job, then plays the cut it made.

use std::time::Duration;

use leptos::html;
use leptos::prelude::*;
use tourcast_core::{Job, Phase};

use crate::api::get_job;
use crate::stage::{Frame, Rooms, Scene, shape_class};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Fetch the job, and again every [`POLL_INTERVAL`] until it stops moving.
fn poll(id: String, job: RwSignal<Option<Job>>, trouble: RwSignal<Option<String>>) {
    leptos::task::spawn_local(async move {
        let answer = get_job(id.clone()).await;
        // The screen may have gone while this was in flight.
        if job.is_disposed() {
            return;
        }
        let again = match answer {
            Ok(found) => {
                let again = !found.status.phase.is_terminal();
                trouble.set(None);
                job.set(Some(found));
                again
            }
            // The server answered: there is no such job.
            Err(ServerFnError::ServerError(_)) => {
                trouble.set(Some("Tourcast has no video at this address.".to_owned()));
                false
            }
            Err(_) => {
                trouble.set(Some("Lost touch with Tourcast. Trying again.".to_owned()));
                true
            }
        };
        if again {
            set_timeout(
                move || {
                    if !job.is_disposed() {
                        poll(id, job, trouble);
                    }
                },
                POLL_INTERVAL,
            );
        }
    });
}

#[component]
pub fn JobScreen(
    id: String,
    started: Option<Job>,
    on_leave: Callback<Option<Job>>,
) -> impl IntoView {
    let job = RwSignal::new(started);
    let trouble = RwSignal::new(None::<String>);
    let heading = NodeRef::<html::H1>::new();

    // Memos, so a poll that changes nothing leaves the page alone.
    let phase = Memo::new(move |_| job.with(|j| j.as_ref().map(|j| j.status.phase)));
    let failure = Memo::new(move |_| job.with(|j| j.as_ref()?.status.error.clone()));
    let headline = move || match (phase.get(), trouble.get()) {
        (Some(phase), _) => phase.label(),
        (None, Some(_)) => "This video isn\u{2019}t here",
        (None, None) => "Looking for your video",
    };

    Effect::new({
        let id = id.clone();
        move |_| poll(id.clone(), job, trouble)
    });
    Effect::new(move |_| document().set_title(&format!("{} | Tourcast", headline())));
    Effect::new(move |_| {
        if let Some(heading) = heading.get() {
            let _ = heading.focus();
        }
    });
    on_cleanup(|| {
        #[cfg(feature = "hydrate")]
        document().set_title("Tourcast");
    });

    let about = move || {
        job.with(|j| {
            j.as_ref()
                .map(|j| format!("Tour {}, {}", j.model, shape_class(j.aspect)))
        })
    };
    let source = format!("/cuts/{id}");

    let stage = {
        let source = source.clone();
        move || {
            // Read first: returning before it would leave nothing to wake this.
            let phase = phase.get()?;
            let aspect = job.with_untracked(|j| j.as_ref().map(|j| j.aspect))?;
            let picture = match phase {
                Phase::Complete => {
                    view! { <video src=source.clone() controls playsinline autoplay muted></video> }
                        .into_any()
                }
                phase => view! { <Scene moving=!phase.is_terminal() /> }.into_any(),
            };
            Some(view! { <Frame aspect>{picture}</Frame> })
        }
    };

    let leave = move |label: &'static str| {
        view! {
            <button type="button" class="plain" on:click=move |_| on_leave.run(job.get_untracked())>
                {label}
            </button>
        }
    };
    let details = move || {
        match phase.get() {
        Some(Phase::Complete) => {
            let publishable = job.with_untracked(|j| j.as_ref().is_some_and(Job::may_publish));
            let file = job.with_untracked(|j| {
                let suffix = if publishable { "" } else { "-preview" };
                j.as_ref().map(|j| format!("tourcast-{}{suffix}.mp4", j.model))
            });
            view! {
                <p>
                    {if publishable {
                        "Watch all of it before you publish. Nobody has checked the camera\u{2019}s route through this tour."
                    } else {
                        "This is a preview with a watermark. Don\u{2019}t publish it."
                    }}
                </p>
                <div class="actions">
                    <a class="record" href=source.clone() download=file>
                        "Download the video"
                    </a>
                    {leave("Make another video")}
                </div>
            }
            .into_any()
        }
        Some(Phase::Failed) => view! {
            <h2>"What went wrong"</h2>
            <pre class="failure">{failure}</pre>
            <div class="actions">{leave("Go back and try again")}</div>
        }
        .into_any(),
        Some(now) => view! {
            <Steps
                now
                has_card=job.with_untracked(|j| j.as_ref().is_some_and(|j| j.listing.is_some()))
            />
            <p class="hint">
                "This takes a few minutes. You can close this page and come back to the same address."
            </p>
        }
        .into_any(),
        None => {
            view! { <div class="actions">{trouble.get().map(|_| leave("Make a new video"))}</div> }
                .into_any()
        }
    }
    };

    // The same plan as the form's timeline, filling in as each part is made.
    let plan = move || {
        let now = phase.get()?;
        let has_card = job.with_untracked(|j| j.as_ref().is_some_and(|j| j.listing.is_some()));
        let state = move |step| (now != Phase::Failed).then(|| step_state(step, now));
        Some(view! {
            <div class="dock" aria-hidden="true">
                <div class="timeline">
                    <div class=format!(
                        "part walkthrough {}",
                        state(Phase::Capturing).unwrap_or("next"),
                    )>
                        <Rooms />
                        <span class="part-name">"Walkthrough"</span>
                    </div>
                    {has_card
                        .then(|| {
                            view! {
                                <div class=format!(
                                    "part card {}",
                                    state(Phase::RenderingCard).unwrap_or("next"),
                                )>
                                    <span class="annex"></span>
                                    <span class="part-name">"End card"</span>
                                </div>
                            }
                        })}
                </div>
            </div>
        })
    };
    let shape = move || {
        phase.get();
        job.with_untracked(|j| j.as_ref().map(|j| shape_class(j.aspect)))
    };

    view! {
        <main class="page" data-shape=shape>
            <header class="entry">
                <p class="wordmark">"Tourcast"</p>
                <h1 tabindex="-1" node_ref=heading aria-live="polite">
                    {headline}
                </h1>
                <p class="link-help">{about}</p>
            </header>
            <section class="stage" aria-label="Your video">
                {stage}
            </section>
            <section class="settings">
                {details} <p class="error" role="alert">
                    {trouble}
                </p>
            </section>
            {plan}
        </main>
    }
}

fn step_state(step: Phase, now: Phase) -> &'static str {
    match (step as u8).cmp(&(now as u8)) {
        std::cmp::Ordering::Less => "done",
        std::cmp::Ordering::Equal => "now",
        std::cmp::Ordering::Greater => "next",
    }
}

#[component]
fn Steps(now: Phase, has_card: bool) -> impl IntoView {
    let steps = [
        Some(Phase::Capturing),
        has_card.then_some(Phase::RenderingCard),
        Some(Phase::Assembling),
    ];
    view! {
        <ol class="steps">
            {steps
                .into_iter()
                .flatten()
                .map(|step| {
                    let state = step_state(step, now);
                    view! {
                        <li class=state aria-current=(state == "now").then_some("step")>
                            {step.label()}
                            {(state == "done")
                                .then(|| view! { <span class="hint">", done"</span> })}
                        </li>
                    }
                })
                .collect_view()}
        </ol>
    }
}
