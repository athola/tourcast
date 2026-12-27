//! What the browser and server say to each other.
//!
//! Compiles for both, so server-only imports sit inside the `#[server]` bodies.

use leptos::prelude::*;
use tourcast_core::Aspect;
#[cfg(not(feature = "demo"))]
use tourcast_core::Job;

#[cfg(feature = "demo")]
pub use crate::demo::{get_job, start_job};

/// Listing facts as typed. The server parses them, so there is one definition of
/// what counts as valid.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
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

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct StartJobInput {
    pub link: String,
    pub aspect: Aspect,
    /// One of `preview`, `owner`, `licensed`.
    pub basis: String,
    pub licensor: String,
    pub reference: String,
    /// Facts for the end card, or `None` for a cut without one.
    pub listing: Option<ListingInput>,
}

/// The part of a server function's error a person can use.
pub fn message(error: ServerFnError) -> String {
    match error {
        ServerFnError::ServerError(message) => message,
        _ => {
            "Tourcast isn\u{2019}t answering. Check that it is running, then try again.".to_owned()
        }
    }
}

#[cfg(feature = "ssr")]
fn queue() -> Result<crate::server::Queue, ServerFnError> {
    use_context().ok_or_else(|| ServerFnError::new("job queue is not configured"))
}

/// Queue a job. The work takes minutes; poll [`get_job`].
#[cfg(not(feature = "demo"))]
#[server(StartJob)]
pub async fn start_job(input: StartJobInput) -> Result<Job, ServerFnError> {
    let rights = rights(&input).map_err(ServerFnError::new)?;
    let listing = input
        .listing
        .as_ref()
        .map(parse_listing)
        .transpose()
        .map_err(ServerFnError::new)?;

    let queue = queue()?;
    let id = queue
        .submit(&input.link, input.aspect, listing, rights)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    tracing::info!(job = %id, "job queued");
    queue
        .job(&id)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

#[cfg(not(feature = "demo"))]
#[server(GetJob)]
pub async fn get_job(id: String) -> Result<Job, ServerFnError> {
    queue()?
        .job(&tourcast_core::JobId::new(id))
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))
}

/// What the answer about publishing permits.
#[cfg(any(feature = "ssr", feature = "demo"))]
pub(crate) fn rights(input: &StartJobInput) -> Result<tourcast_core::Attestation, String> {
    use tourcast_core::Attestation;

    Ok(match input.basis.as_str() {
        "owner" => Attestation::Owner {
            declared_by: "web".to_owned(),
        },
        "licensed" => {
            if input.licensor.trim().is_empty() || input.reference.trim().is_empty() {
                return Err("Say who gave permission and which agreement it is in.".to_owned());
            }
            Attestation::Licensed {
                licensor: input.licensor.trim().to_owned(),
                reference: input.reference.trim().to_owned(),
            }
        }
        // Anything unrecognised gets the restrictive basis.
        _ => Attestation::PreviewOnly,
    })
}

/// Turn typed text into a listing. A card missing its phone number is worse than
/// no card, so the fields the card is built around are required.
#[cfg(any(feature = "ssr", feature = "demo"))]
pub(crate) fn parse_listing(input: &ListingInput) -> Result<tourcast_core::Listing, String> {
    use tourcast_core::{Agent, Listing};

    let missing: Vec<&str> = [
        ("home name", &input.model_name),
        ("beds", &input.beds),
        ("baths", &input.baths),
        ("square feet", &input.square_feet),
        ("contact name", &input.agent_name),
        ("company", &input.agent_company),
        ("phone", &input.agent_phone),
    ]
    .iter()
    .filter(|(_, value)| value.trim().is_empty())
    .map(|(label, _)| *label)
    .collect();
    if !missing.is_empty() {
        return Err(format!("The end card still needs: {}.", missing.join(", ")));
    }

    fn number<T: std::str::FromStr>(label: &str, raw: &str) -> Result<T, String> {
        let raw = raw.trim();
        raw.parse().map_err(|_| {
            format!("\u{201c}{raw}\u{201d} isn\u{2019}t a number of {label} the card can show.")
        })
    }
    let text = |raw: &str| raw.trim().to_owned();
    let optional = |raw: &str| Some(text(raw)).filter(|s| !s.is_empty());

    Ok(Listing {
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
    })
}
