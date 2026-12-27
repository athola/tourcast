//! The screen that describes a cut, beside a live picture of it.

use leptos::ev::SubmitEvent;
use leptos::html;
use leptos::prelude::*;
use tourcast_core::{Aspect, IngestError, Job, ModelId, parse_link};

use crate::api::{ListingInput, StartJobInput, message, start_job};
use crate::stage::{EndCard, Frame, Scene, Watermark, shape_class};

/// Everything typed so far.
#[derive(Clone, Copy)]
pub struct FormState {
    link: RwSignal<String>,
    aspect: RwSignal<Aspect>,
    basis: RwSignal<&'static str>,
    licensor: RwSignal<String>,
    reference: RwSignal<String>,
    end_card: RwSignal<bool>,
    listing: RwSignal<ListingInput>,
}

impl Default for FormState {
    fn default() -> Self {
        Self {
            link: RwSignal::default(),
            aspect: RwSignal::new(Aspect::Vertical),
            basis: RwSignal::new("preview"),
            licensor: RwSignal::default(),
            reference: RwSignal::default(),
            end_card: RwSignal::new(false),
            listing: RwSignal::default(),
        }
    }
}

impl FormState {
    /// Bring a job's tour and shape back to a form a reload has emptied. Rights
    /// are left alone: they are declared afresh each time.
    pub fn refill(self, job: &Job) {
        if self.link.with_untracked(String::is_empty) {
            self.link.set(job.model.to_string());
            self.aspect.set(job.aspect);
        }
    }

    fn input(self) -> StartJobInput {
        StartJobInput {
            link: self.link.get_untracked(),
            aspect: self.aspect.get_untracked(),
            basis: self.basis.get_untracked().to_owned(),
            licensor: self.licensor.get_untracked(),
            reference: self.reference.get_untracked(),
            listing: self
                .end_card
                .get_untracked()
                .then(|| self.listing.get_untracked()),
        }
    }
}

fn link_help(error: &IngestError) -> &'static str {
    match error {
        IngestError::UnknownHost(_) => {
            "That isn\u{2019}t a Matterport link. It should start with my.matterport.com."
        }
        IngestError::MissingModelId => {
            "That link doesn\u{2019}t name a tour. Copy the one from the tour\u{2019}s Share button."
        }
        IngestError::Malformed(_) | IngestError::BadModelId(_) => {
            "That isn\u{2019}t a whole link. Copy the one from the tour\u{2019}s Share button."
        }
    }
}

#[component]
pub fn CutForm(form: FormState, on_start: Callback<Job>) -> impl IntoView {
    let FormState {
        link,
        aspect,
        basis,
        end_card,
        listing,
        ..
    } = form;

    // Checked in the browser with the server's own parser.
    let tour = Memo::new(move |_| parse_link(&link.get()).map_err(|e| link_help(&e)));
    // Errors wait until the field is left, so they don't interrupt typing.
    let link_done = RwSignal::new(false);
    let link_error = move || {
        (link_done.get() && !link.with(|l| l.trim().is_empty()))
            .then(|| tour.get().err())
            .flatten()
    };
    let link_input = NodeRef::<html::Input>::new();

    let sending = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);
    let show_card = RwSignal::new(false);

    let submit = move |ev: SubmitEvent| {
        ev.prevent_default();
        if tour.get_untracked().is_err() {
            link_done.set(true);
            if let Some(input) = link_input.get_untracked() {
                let _ = input.focus();
            }
            return;
        }
        if sending.get_untracked() {
            return;
        }
        sending.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            let result = start_job(form.input()).await;
            sending.set(false);
            match result {
                Ok(job) => on_start.run(job),
                Err(e) => error.set(Some(message(e))),
            }
        });
    };

    view! {
        <main class="page">
            <div class="entry">
                <h1>"Turn a home tour into a video"</h1>
                <label for="link">"Matterport tour link"</label>
                <input
                    id="link"
                    class="link"
                    form="cut"
                    type="text"
                    inputmode="url"
                    autocomplete="off"
                    spellcheck="false"
                    placeholder="my.matterport.com/show/?m="
                    required
                    node_ref=link_input
                    aria-describedby="link-help"
                    aria-invalid=move || link_error().is_some().to_string()
                    prop:value=link
                    on:input:target=move |ev| {
                        link_done.set(false);
                        link.set(ev.target().value());
                    }
                    on:change=move |_| link_done.set(true)
                />
                <p id="link-help" class="link-help" aria-live="polite">
                    {move || match (tour.get(), link_error()) {
                        (Ok(id), _) => format!("Got it. This is tour {id}."),
                        (_, Some(help)) => help.to_owned(),
                        _ => "Paste the link from the tour\u{2019}s Share button.".to_owned(),
                    }}
                </p>
            </div>

            <form id="cut" class="settings" on:submit=submit>
                <Shape aspect />
                <Preview
                    tour=Signal::derive(move || tour.get().ok())
                    aspect
                    basis
                    end_card
                    listing
                    show_card
                />
                <Rights form show_card />
                <EndCardChoice form show_card />

                <div class="dock">
                    <p class="error" role="alert">
                        {error}
                    </p>
                    <p class="summary">
                        {move || {
                            format!(
                                "{} video, about {} seconds{}",
                                match aspect.get() {
                                    Aspect::Vertical => "Vertical",
                                    Aspect::Landscape => "Landscape",
                                    Aspect::Square => "Square",
                                },
                                if end_card.get() { 46 } else { 40 },
                                if basis.get() == "preview" { ", with a watermark" } else { "" },
                            )
                        }}
                    </p>
                    <button class="primary" aria-disabled=move || sending.get().to_string()>
                        {move || if sending.get() { "Starting\u{2026}" } else { "Make the video" }}
                    </button>
                </div>
            </form>
        </main>
    }
}

// These erase their types. Left whole, the form's type is too deep for
// the compiler.

#[component]
fn Shape(aspect: RwSignal<Aspect>) -> impl IntoView {
    view! {
        <fieldset>
            <legend>"Where will it play?"</legend>
            <div class="shapes">
                {[
                    (Aspect::Vertical, "Vertical", "Reels, TikTok, Stories"),
                    (Aspect::Landscape, "Landscape", "YouTube, your website"),
                    (Aspect::Square, "Square", "Feed posts"),
                ]
                    .map(|(value, name, places)| {
                        view! {
                            <label class="shape">
                                <input
                                    type="radio"
                                    name="aspect"
                                    prop:checked=move || aspect.get() == value
                                    checked=value == Aspect::Vertical
                                    on:change=move |_| aspect.set(value)
                                />
                                <span class=format!("shape-icon {}", shape_class(value))></span>
                                <span class="choice">{name}</span>
                                <span class="hint">{places}</span>
                            </label>
                        }
                    })
                    .collect_view()}
            </div>
        </fieldset>
    }
    .into_any()
}

#[component]
fn Rights(form: FormState, show_card: RwSignal<bool>) -> impl IntoView {
    let FormState {
        basis,
        licensor,
        reference,
        ..
    } = form;
    view! {
        <fieldset class="rights">
            <legend>"Are you allowed to publish it?"</legend>
            <RightsInfo />
            <p class="hint">
                "Anyone can view a public tour. Publishing video of it needs the owner\u{2019}s permission."
            </p>
            {[
                (
                    "preview",
                    "Not yet, this is a preview",
                    "The video carries a watermark. Don\u{2019}t publish it.",
                ),
                ("owner", "Yes, we own this space", "No watermark."),
                ("licensed", "Yes, we have written permission", "No watermark."),
            ]
                .map(|(value, name, effect)| {
                    view! {
                        <label class="option">
                            <input
                                type="radio"
                                name="basis"
                                prop:checked=move || basis.get() == value
                                checked=value == "preview"
                                on:change=move |_| {
                                    basis.set(value);
                                    show_card.set(false);
                                }
                            />
                            <span class="choice">{name}</span>
                            <span class="hint">{effect}</span>
                        </label>
                    }
                })
                .collect_view()}
            <Show when=move || basis.get() == "licensed">
                <div class="fields revealed">
                    <label class="field">
                        "Who gave permission" <input type="text" required bind:value=licensor />
                    </label>
                    <label class="field">
                        "Agreement name or number"
                        <input type="text" required bind:value=reference />
                    </label>
                </div>
            </Show>
            <Show when=move || basis.get() != "preview">
                <p class="caution">
                    "The camera follows a standard route that nobody has checked against this tour. Watch the whole video before you publish it."
                </p>
            </Show>
        </fieldset>
    }
    .into_any()
}

/// What each answer means, for someone unsure which to pick. Opened by a press
/// rather than by hovering, so it works by touch and keyboard too.
#[component]
fn RightsInfo() -> impl IntoView {
    let open = RwSignal::new(false);
    let button = NodeRef::<html::Button>::new();
    let panel = NodeRef::<html::Div>::new();

    // Focus lets a screen reader read it, and scrolls it clear of the dock.
    Effect::new(move |_| {
        if let Some(panel) = panel.get() {
            let _ = panel.focus();
        }
    });
    Effect::new(move |_| {
        let click = window_event_listener(leptos::ev::click, move |ev| {
            let target = event_target::<web_sys::Node>(&ev);
            // Choosing an answer leaves it open, to read while deciding.
            let in_question = button
                .get_untracked()
                .and_then(|b| b.parent_element())
                .is_some_and(|question| question.contains(Some(&target)));
            if !in_question {
                open.set(false);
            }
        });
        let key = window_event_listener(leptos::ev::keydown, move |ev| {
            if ev.key() == "Escape" && open.get_untracked() {
                open.set(false);
                if let Some(button) = button.get_untracked() {
                    let _ = button.focus();
                }
            }
        });
        on_cleanup(move || {
            click.remove();
            key.remove();
        });
    });

    view! {
        <button
            type="button"
            class="info"
            aria-label="About permission to publish"
            aria-expanded=move || open.get().to_string()
            aria-controls="rights-info"
            node_ref=button
            on:click=move |_| open.update(|open| *open = !*open)
        >
            <span aria-hidden="true">"i"</span>
        </button>
        <Show when=move || open.get()>
            <div
                id="rights-info"
                class="info-panel revealed"
                role="group"
                aria-label="About permission to publish"
                tabindex="-1"
                node_ref=panel
            >
                <p>
                    <strong>"Not sure? Choose preview. "</strong>
                    "You can make the video again later, without the watermark."
                </p>
                <p>
                    <strong>"We own this space: "</strong>
                    "your business owns the home in the tour. Having the link isn\u{2019}t enough."
                </p>
                <p>
                    <strong>"We have written permission: "</strong>
                    "the owner agreed in a contract or an email. We\u{2019}ll ask for their name and the agreement."
                </p>
                <p>"Tourcast saves your answer but doesn\u{2019}t check it."</p>
            </div>
        </Show>
    }
    .into_any()
}

#[component]
fn EndCardChoice(form: FormState, show_card: RwSignal<bool>) -> impl IntoView {
    let FormState {
        end_card, listing, ..
    } = form;
    view! {
        <fieldset>
            <legend>"Finish with an end card?"</legend>
            <label class="option">
                <input
                    type="checkbox"
                    prop:checked=end_card
                    on:change:target=move |ev| {
                        end_card.set(ev.target().checked());
                        show_card.set(ev.target().checked());
                    }
                />
                <span class="choice">"Add an end card"</span>
                <span class="hint">
                    "Six more seconds, with the home\u{2019}s details and who to call."
                </span>
            </label>
            <Show when=move || end_card.get()>
                <div class="revealed" on:focusin=move |_| show_card.set(true)>
                    <ListingFields listing />
                </div>
            </Show>
        </fieldset>
    }
    .into_any()
}

#[component]
fn Preview(
    tour: Signal<Option<ModelId>>,
    aspect: RwSignal<Aspect>,
    basis: RwSignal<&'static str>,
    end_card: RwSignal<bool>,
    listing: RwSignal<ListingInput>,
    show_card: RwSignal<bool>,
) -> impl IntoView {
    let on_card = Memo::new(move |_| end_card.get() && show_card.get());
    // Matterport is heavy, so a tour loads when asked for.
    let opened = RwSignal::new(None::<ModelId>);
    let playing = Memo::new(move |_| tour.get().filter(|t| opened.get().as_ref() == Some(t)));

    let walkthrough = move || {
        match (playing.get(), tour.get()) {
        (Some(id), _) => view! { <iframe title="The tour" src=id.capture_url() allow="xr-spatial-tracking"></iframe> }
        .into_any(),
        (None, found) => view! {
            <Scene moving=false />
            <div class="scene-note">
                {match found {
                    None => view! { <p>"Your tour goes here"</p> }.into_any(),
                    Some(id) => {
                        view! {
                            <button type="button" on:click=move |_| opened.set(Some(id.clone()))>
                                "Check it\u{2019}s the right tour"
                            </button>
                        }
                            .into_any()
                    }
                }}
            </div>
        }
        .into_any(),
    }
    };

    view! {
        <section class="stage" aria-label="Preview of your video">
            <Frame aspect>
                {move || {
                    if on_card.get() {
                        view! { <EndCard listing /> }.into_any()
                    } else {
                        walkthrough().into_any()
                    }
                }} <Show when=move || basis.get() == "preview">
                    <Watermark />
                </Show>
            </Frame>
            <Show when=move || end_card.get()>
                <div class="parts" role="group" aria-label="Part of the video to show">
                    <button
                        type="button"
                        aria-pressed=move || (!on_card.get()).to_string()
                        on:click=move |_| show_card.set(false)
                    >
                        "Walkthrough"
                    </button>
                    <button
                        type="button"
                        aria-pressed=move || on_card.get().to_string()
                        on:click=move |_| show_card.set(true)
                    >
                        "End card"
                    </button>
                </div>
            </Show>
        </section>
    }
}

/// One listing fact. `autocomplete` lets the browser remember the contact.
#[component]
fn ListingField(
    listing: RwSignal<ListingInput>,
    field: fn(&mut ListingInput) -> &mut String,
    label: &'static str,
    #[prop(optional)] optional: bool,
    /// Step of a number field; a text field if absent.
    #[prop(optional)]
    step: Option<&'static str>,
    #[prop(default = "off")] autocomplete: &'static str,
) -> impl IntoView {
    view! {
        <label class="field">
            <span>
                {label} {optional.then(|| view! { <span class="hint">" (optional)"</span> })}
            </span>
            <input
                type=if step.is_some() { "number" } else { "text" }
                min=step.map(|_| "0")
                step=step
                required=!optional
                autocomplete=autocomplete
                prop:value=move || listing.with(|l| field(&mut l.clone()).clone())
                on:input:target=move |ev| {
                    let value = ev.target().value();
                    listing.update(|l| *field(l) = value);
                }
            />
        </label>
    }
}

#[component]
fn ListingFields(listing: RwSignal<ListingInput>) -> impl IntoView {
    view! {
        <fieldset class="fields">
            <legend>"The home"</legend>
            <ListingField listing field=|l| &mut l.model_name label="Home name" />
            <ListingField listing field=|l| &mut l.builder label="Builder" optional=true />
            <div class="trio">
                <ListingField listing field=|l| &mut l.beds label="Beds" step="1" />
                <ListingField listing field=|l| &mut l.baths label="Baths" step="0.5" />
                <ListingField listing field=|l| &mut l.square_feet label="Square feet" step="1" />
            </div>
            <ListingField listing field=|l| &mut l.dimensions label="Dimensions" optional=true />
        </fieldset>
        <fieldset class="fields">
            <legend>"Who to call"</legend>
            <ListingField
                listing
                field=|l| &mut l.agent_name
                label="Contact name"
                autocomplete="name"
            />
            <ListingField
                listing
                field=|l| &mut l.agent_phone
                label="Phone"
                autocomplete="tel-national"
            />
            <ListingField
                listing
                field=|l| &mut l.agent_company
                label="Company"
                autocomplete="organization"
            />
            <ListingField
                listing
                field=|l| &mut l.agent_title
                label="Job title"
                optional=true
                autocomplete="organization-title"
            />
            <ListingField
                listing
                field=|l| &mut l.agent_email
                label="Email"
                optional=true
                autocomplete="email"
            />
            <ListingField
                listing
                field=|l| &mut l.agent_website
                label="Website"
                optional=true
                autocomplete="url"
            />
            <ListingField
                listing
                field=|l| &mut l.agent_address
                label="Address"
                optional=true
                autocomplete="street-address"
            />
        </fieldset>
    }
}
