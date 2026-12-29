//! Reads a tour's rooms from Matterport's Model API: GraphQL over HTTP, so no
//! GPU and no browser.
//!
//! The endpoint, auth scheme and query come from Matterport's published docs
//! and **have never been run against the live API**. Every response field is
//! optional, so a schema that differs degrades the path rather than failing.

use serde::Deserialize;
use tourcast_core::ModelId;

use crate::{CameraPath, Provenance, advance, hold, rotate};

pub const DEFAULT_QUERY: &str = r#"query TourcastTour($id: ID!) {
  model(id: $id) {
    name
    locations {
      room { id label }
    }
  }
}"#;

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error(
        "`{0}` is not set. Matterport API credentials are account-scoped, so the account that \
         owns the tour has to issue them"
    )]
    NoCredentials(&'static str),
    #[error("the Model API request failed: {0}")]
    Transport(#[from] reqwest::Error),
    #[error("the Model API returned {status}: {body}")]
    Status { status: u16, body: String },
    #[error("the Model API reported: {0}")]
    Graphql(String),
    #[error("no model `{0}` came back; check the id and that the token's account owns this tour")]
    NoModel(ModelId),
    #[error("model `{0}` has no locations, so there is no room order to read")]
    NoLocations(ModelId),
}

/// The endpoint [`fetch`] calls. `MATTERPORT_ENDPOINT` overrides it.
pub fn endpoint() -> String {
    std::env::var("MATTERPORT_ENDPOINT")
        .unwrap_or_else(|_| "https://api.matterport.com/api/models/graph".to_owned())
}

/// Credentials come from the environment only: they administer the whole
/// account and must not end up in a shell history.
fn credential(name: &'static str) -> Result<String, ModelError> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.is_empty())
        .ok_or(ModelError::NoCredentials(name))
}

/// Fetch a tour's rooms.
pub async fn fetch(model: &ModelId, query: &str) -> Result<TourModel, ModelError> {
    let token_id = credential("MATTERPORT_TOKEN_ID")?;
    let token_secret = credential("MATTERPORT_TOKEN_SECRET")?;

    let response = reqwest::Client::new()
        .post(endpoint())
        .basic_auth(token_id, Some(token_secret))
        .json(&serde_json::json!({
            "query": query,
            "variables": { "id": model.as_str() },
        }))
        .send()
        .await?;

    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        return Err(ModelError::Status {
            status: status.as_u16(),
            body: body.chars().take(400).collect(),
        });
    }

    let Envelope { data, errors } = response.json().await?;
    if let Some(errors) = errors.filter(|e| !e.is_empty()) {
        let messages: Vec<_> = errors.into_iter().map(|e| e.message).collect();
        return Err(ModelError::Graphql(messages.join("; ")));
    }
    let tour = data
        .and_then(|d| d.model)
        .ok_or_else(|| ModelError::NoModel(model.clone()))?;
    if tour.locations.is_empty() {
        return Err(ModelError::NoLocations(model.clone()));
    }
    Ok(tour)
}

#[derive(Deserialize)]
struct Envelope {
    data: Option<Data>,
    errors: Option<Vec<GraphqlError>>,
}

#[derive(Deserialize)]
struct Data {
    model: Option<TourModel>,
}

#[derive(Deserialize)]
struct GraphqlError {
    message: String,
}

#[derive(Debug, Deserialize)]
pub struct TourModel {
    pub name: Option<String>,
    #[serde(default)]
    locations: Vec<Location>,
}

/// One sweep: somewhere the camera can stand.
#[derive(Debug, Deserialize)]
struct Location {
    room: Option<Room>,
}

#[derive(Debug, Deserialize)]
struct Room {
    id: Option<String>,
    label: Option<String>,
}

impl Location {
    fn room_name(&self) -> &str {
        self.room
            .as_ref()
            .and_then(|room| {
                let label = room.label.as_deref().filter(|l| !l.trim().is_empty());
                label.or(room.id.as_deref())
            })
            .unwrap_or("Unlabelled")
    }
}

/// A room, and how many sweeps stand in it.
#[derive(Debug, PartialEq, Eq)]
pub struct RoomStop {
    pub label: String,
    pub sweeps: usize,
}

impl TourModel {
    /// Rooms in walk order. The rooms are the tour's; the order is
    /// [`room_rank`]'s opinion of their labels.
    pub fn room_order(&self) -> Vec<RoomStop> {
        let mut rooms: Vec<RoomStop> = Vec::new();
        for location in &self.locations {
            let label = location.room_name();
            match rooms.iter_mut().find(|r| r.label == label) {
                Some(room) => room.sweeps += 1,
                None => rooms.push(RoomStop {
                    label: label.to_owned(),
                    sweeps: 1,
                }),
            }
        }
        rooms.sort_by_key(|room| room_rank(&room.label));
        rooms
    }

    /// A camera path paced for this tour: one hold per room, longer for a room
    /// with more sweeps.
    ///
    /// The beats are still relative moves. Nothing steers the camera to a named
    /// room, so only watching the footage shows that it reached each one.
    pub fn camera_path(&self, model: &ModelId) -> CameraPath {
        let rooms = self.room_order();
        let mut beats = vec![hold(6.0), rotate(1.6, true)];

        for (index, room) in rooms.iter().enumerate() {
            if index > 0 {
                beats.push(advance());
            }
            if room.sweeps > 2 {
                beats.extend([advance(), rotate(1.0, index % 2 == 0)]);
            }
            let last = index + 1 == rooms.len();
            beats.push(hold(if last { 4.0 } else { 2.5 }));
        }

        CameraPath {
            provenance: Provenance::Verified {
                model_id: model.to_string(),
            },
            beats,
        }
    }
}

/// Sort key for a room label, following the sequence in the
/// `matterport-capture` skill. First match wins, so the primary suite is tested
/// before the bedroom and bath rules that would otherwise claim it.
fn room_rank(label: &str) -> u8 {
    const RANKS: &[(u8, &[&str])] = &[
        (90, &["primary", "master"]),
        (10, &["entry", "foyer", "porch", "hall"]),
        (20, &["living", "family", "great"]),
        (30, &["kitchen", "dining", "nook", "breakfast"]),
        (40, &["utility", "laundry", "mud", "pantry"]),
        (60, &["bath"]),
        (70, &["bed"]),
        (95, &["exterior", "outside", "yard", "deck"]),
    ];
    const UNRECOGNISED: u8 = 50;

    let label = label.to_ascii_lowercase();
    RANKS
        .iter()
        .find(|(_, words)| words.iter().any(|w| label.contains(w)))
        .map_or(UNRECOGNISED, |(rank, _)| *rank)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Beat;

    /// Made-up rooms in the documented response shape. The third kitchen sweep
    /// makes it the one room big enough to earn a rotation.
    fn fixture() -> TourModel {
        serde_json::from_str(
            r#"{
              "name": "Example",
              "locations": [
                {"room":{"id":"r1","label":"Kitchen"}},
                {"room":{"id":"r1","label":"Kitchen"}},
                {"room":{"id":"r1","label":"Kitchen"}},
                {"room":{"id":"r2","label":"Primary Bedroom"}},
                {"room":{"id":"r3","label":"Living Room"}},
                {"room":{"id":"r6","label":"Bonus Space"}},
                {"room":{"id":"r4","label":"Entry"}},
                {"room":{"id":"r5","label":"Bedroom 2"}}
              ]
            }"#,
        )
        .unwrap()
    }

    #[test]
    fn walks_the_house_in_a_sensible_order() {
        let rooms = fixture().room_order();
        let labels: Vec<_> = rooms.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Entry",
                "Living Room",
                "Kitchen",
                "Bonus Space",
                "Bedroom 2",
                "Primary Bedroom"
            ]
        );
        assert_eq!(rooms[2].sweeps, 3);
    }

    #[test]
    fn missing_fields_degrade_the_labels_rather_than_failing() {
        let tour: TourModel = serde_json::from_str(
            r#"{"locations":[{},{"room":{"id":"r9"}},{"room":{"id":"r8","label":" "}}]}"#,
        )
        .unwrap();
        let rooms = tour.room_order();
        let labels: Vec<_> = rooms.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(labels, ["Unlabelled", "r9", "r8"]);
    }

    #[test]
    fn the_path_holds_once_per_room_and_is_stamped_for_its_own_tour() {
        let id = ModelId::new("TpHDzFKGCGi").unwrap();
        let path = fixture().camera_path(&id);
        assert!(path.is_verified_for(&id));

        let count = |wanted: fn(&Beat) -> bool| path.beats.iter().filter(|b| wanted(b)).count();
        assert!(matches!(path.beats[0], Beat::Hold { .. }));
        assert_eq!(count(|b| matches!(b, Beat::Hold { .. })), 1 + 6);
        assert_eq!(count(|b| matches!(b, Beat::Rotate { .. })), 1 + 1);
    }
}
