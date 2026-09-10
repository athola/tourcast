//! Reads a tour's structure from Matterport's Model API.
//!
//! # Why this exists, and why it does not need a GPU
//!
//! Recording footage needs a GPU, because Matterport draws through WebGL.
//! Learning what is *in* a tour does not. The Model API is GraphQL over plain
//! HTTP and returns the tour's locations — each with a label, a position, and
//! the floor and room it belongs to — as JSON. No rendering, no display, no
//! GPU, and it runs in CI.
//!
//! That is the difference between a camera path that is a guess and one that
//! is [`Provenance::Verified`]: the room set and the sweep ids come from the
//! tour itself rather than from someone's assumption about how a house is
//! laid out.
//!
//! # The query is written from documentation, not from a live call
//!
//! Nothing here has been run against the real endpoint — this environment's
//! egress policy refuses `api.matterport.com`. The endpoint, the basic-auth
//! scheme and the `locations { … floor { } room { } }` shape all come from
//! Matterport's published docs. Two things follow:
//!
//! * Every field below is optional in the parsing types. A schema that returns
//!   one fewer field degrades the path instead of failing the run.
//! * [`ProbeRequest::query`] can be overridden with a file, and the CLI can
//!   print the query without sending it, so the exact text can be pasted into
//!   Matterport's GraphiQL console and checked before anyone depends on it.

use camino::Utf8Path;
use serde::{Deserialize, Serialize};
use tourcast_core::ModelId;

use crate::{Beat, CameraPath, Provenance};

/// Matterport's Model API endpoint.
pub const DEFAULT_ENDPOINT: &str = "https://api.matterport.com/api/models/graph";

/// The default query. Asks only for what a camera path needs.
pub const DEFAULT_QUERY: &str = r#"query TourcastTour($id: ID!) {
  model(id: $id) {
    id
    name
    locations {
      id
      label
      position { x y z }
      floor { id label }
      room { id label }
    }
  }
}"#;

/// Why reading the tour failed.
#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error(
        "no Matterport API credentials. Set MATTERPORT_TOKEN_ID and \
         MATTERPORT_TOKEN_SECRET. They are account-scoped, so the account that \
         owns the tour has to issue them."
    )]
    NoCredentials,

    #[error("could not read the query file `{path}`: {source}")]
    QueryFile {
        path: String,
        #[source]
        source: std::io::Error,
    },

    #[error("the Model API request failed: {0}")]
    Transport(#[from] reqwest::Error),

    #[error("the Model API returned {status}: {body}")]
    Status { status: u16, body: String },

    #[error("the Model API reported: {0}")]
    Graphql(String),

    #[error("no model `{0}` came back; check the id and that the token's account owns this tour")]
    NoModel(String),

    #[error("model `{0}` has no locations, so there is no room order to read")]
    NoLocations(String),
}

/// Credentials and endpoint.
#[derive(Debug, Clone)]
pub struct ModelClient {
    endpoint: String,
    token_id: String,
    token_secret: String,
}

impl ModelClient {
    /// Build a client from the environment.
    ///
    /// Matterport authenticates the Model API with HTTP basic auth: the token
    /// id is the username and the secret is the password. The docs are blunt
    /// that these are administrative credentials for the whole account, so
    /// they are read from the environment and never taken as an argument that
    /// could end up in a shell history or a job record.
    pub fn from_env() -> Result<Self, ModelError> {
        let token_id = std::env::var("MATTERPORT_TOKEN_ID").ok();
        let token_secret = std::env::var("MATTERPORT_TOKEN_SECRET").ok();
        let endpoint =
            std::env::var("MATTERPORT_ENDPOINT").unwrap_or_else(|_| DEFAULT_ENDPOINT.to_owned());

        match (token_id, token_secret) {
            (Some(id), Some(secret)) if !id.is_empty() && !secret.is_empty() => Ok(Self {
                endpoint,
                token_id: id,
                token_secret: secret,
            }),
            _ => Err(ModelError::NoCredentials),
        }
    }

    /// The endpoint this client will call.
    pub fn endpoint(&self) -> &str {
        &self.endpoint
    }

    /// Fetch a tour's locations.
    pub async fn fetch(&self, model: &ModelId, query: &str) -> Result<TourModel, ModelError> {
        let body = serde_json::json!({
            "query": query,
            "variables": { "id": model.as_str() },
        });

        let response = reqwest::Client::new()
            .post(&self.endpoint)
            .basic_auth(&self.token_id, Some(&self.token_secret))
            .json(&body)
            .send()
            .await?;

        let status = response.status();
        if !status.is_success() {
            // The body carries Matterport's own explanation, which is more
            // useful than the status alone -- a 401 here nearly always means
            // the token belongs to a different account than the tour.
            let body = response.text().await.unwrap_or_default();
            return Err(ModelError::Status {
                status: status.as_u16(),
                body: body.chars().take(400).collect(),
            });
        }

        let envelope: GraphqlEnvelope = response.json().await?;
        if let Some(errors) = envelope.errors.filter(|e| !e.is_empty()) {
            let joined: Vec<String> = errors.into_iter().map(|e| e.message).collect();
            return Err(ModelError::Graphql(joined.join("; ")));
        }

        let model_data = envelope
            .data
            .and_then(|d| d.model)
            .ok_or_else(|| ModelError::NoModel(model.to_string()))?;

        if model_data.locations.is_empty() {
            return Err(ModelError::NoLocations(model.to_string()));
        }

        Ok(model_data)
    }
}

/// Read a query from a file, or fall back to [`DEFAULT_QUERY`].
pub fn load_query(path: Option<&Utf8Path>) -> Result<String, ModelError> {
    match path {
        None => Ok(DEFAULT_QUERY.to_owned()),
        Some(p) => std::fs::read_to_string(p).map_err(|source| ModelError::QueryFile {
            path: p.to_string(),
            source,
        }),
    }
}

#[derive(Debug, Deserialize)]
struct GraphqlEnvelope {
    data: Option<GraphqlData>,
    errors: Option<Vec<GraphqlError>>,
}

#[derive(Debug, Deserialize)]
struct GraphqlData {
    model: Option<TourModel>,
}

#[derive(Debug, Deserialize)]
struct GraphqlError {
    message: String,
}

/// A tour as the Model API describes it.
///
/// Every field but the locations list is optional. The point of this call is
/// the room order; a missing name or an absent label should degrade the
/// result, not fail the run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TourModel {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub locations: Vec<Location>,
}

/// One sweep: somewhere the camera can stand.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Location {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub position: Option<Position>,
    #[serde(default)]
    pub floor: Option<Named>,
    #[serde(default)]
    pub room: Option<Named>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct Position {
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub z: f64,
}

/// A floor or a room: an id and, usually, a label.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Named {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

impl Named {
    fn display(&self) -> Option<&str> {
        self.label
            .as_deref()
            .filter(|l| !l.trim().is_empty())
            .or(self.id.as_deref())
    }
}

/// A room, and how many sweeps stand in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomStop {
    /// Room label as Matterport reports it.
    pub label: String,
    /// How many sweeps belong to this room.
    pub sweeps: usize,
}

impl TourModel {
    /// Rooms in the order the path will visit them.
    ///
    /// Ordering is a house-shaped heuristic over the labels Matterport
    /// returns, following the sequencing in the `matterport-capture` skill:
    /// arrive somewhere, work through the shared living space, then the
    /// private end, and finish on the primary suite because it is the closing
    /// argument. Rooms whose labels match nothing keep their original order
    /// and sit in the middle.
    ///
    /// The *rooms* are real: they come from the tour. The *sequence* is this
    /// function's opinion, which is why `tourcast probe` prints it — someone
    /// reading the list can tell instantly whether it walks the house sensibly.
    pub fn room_order(&self) -> Vec<RoomStop> {
        let mut seen: Vec<(String, usize)> = Vec::new();
        for location in &self.locations {
            let label = location
                .room
                .as_ref()
                .and_then(|r| r.display())
                .unwrap_or("Unlabelled")
                .to_owned();
            match seen.iter_mut().find(|(l, _)| *l == label) {
                Some((_, n)) => *n += 1,
                None => seen.push((label, 1)),
            }
        }

        seen.sort_by_key(|(label, _)| room_rank(label));
        seen.into_iter()
            .map(|(label, sweeps)| RoomStop { label, sweeps })
            .collect()
    }

    /// Build a camera path that visits every room this tour actually has.
    pub fn camera_path(&self, model: &ModelId) -> CameraPath {
        let rooms = self.room_order();
        let mut beats = Vec::new();

        // Open on a hold. The dollhouse fly-in is the best opening shot the
        // viewer gets and it costs nothing to let it finish.
        beats.push(Beat::Hold { seconds: 6.0 });
        beats.push(Beat::Rotate {
            seconds: 1.6,
            clockwise: true,
        });

        for (index, room) in rooms.iter().enumerate() {
            if index > 0 {
                beats.push(Beat::Advance { seconds: 1.2 });
            }
            // A room with more sweeps is bigger, so it earns a rotation to
            // show more than one wall. Holds stay inside the 2-4s the skill
            // calls for: under two the viewer cannot take the room in, over
            // four without narration feels dead.
            if room.sweeps > 2 {
                beats.push(Beat::Advance { seconds: 1.2 });
                beats.push(Beat::Rotate {
                    seconds: 1.0,
                    clockwise: index % 2 == 0,
                });
            }
            let seconds = if index + 1 == rooms.len() { 4.0 } else { 2.5 };
            beats.push(Beat::Hold { seconds });
        }

        CameraPath {
            provenance: Provenance::Verified {
                model_id: model.as_str().to_owned(),
            },
            beats,
        }
    }
}

/// Sort key for a room label. Lower sorts earlier.
fn room_rank(label: &str) -> u8 {
    let l = label.to_ascii_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| l.contains(n));

    // Primary suite last: it is the closing argument, and checked before the
    // generic bedroom rule so "Primary Bedroom" does not match as a bedroom.
    if has(&["primary", "master"]) {
        return 90;
    }
    if has(&["entry", "foyer", "porch", "hall"]) {
        return 10;
    }
    if has(&["living", "family", "great"]) {
        return 20;
    }
    if has(&["kitchen", "dining", "nook", "breakfast"]) {
        return 30;
    }
    if has(&["utility", "laundry", "mud", "pantry"]) {
        return 40;
    }
    if has(&["bath"]) {
        return 60;
    }
    if has(&["bed"]) {
        return 70;
    }
    if has(&["exterior", "outside", "yard", "deck"]) {
        return 95;
    }
    50
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A response shaped like the documented schema.
    fn fixture() -> TourModel {
        serde_json::from_str(
            r#"{
              "id": "TpHDzFKGCGi",
              "name": "KB-3251 Odessa",
              "locations": [
                {"id":"s1","label":"","position":{"x":0.0,"y":0.0,"z":0.0},
                 "floor":{"id":"f1","label":"First Floor"},"room":{"id":"r1","label":"Kitchen"}},
                {"id":"s2","position":{"x":1.0,"y":0.0,"z":0.0},
                 "floor":{"id":"f1","label":"First Floor"},"room":{"id":"r1","label":"Kitchen"}},
                {"id":"s3","position":{"x":2.0,"y":0.0,"z":0.0},
                 "floor":{"id":"f1","label":"First Floor"},"room":{"id":"r1","label":"Kitchen"}},
                {"id":"s4","room":{"id":"r2","label":"Primary Bedroom"}},
                {"id":"s5","room":{"id":"r3","label":"Living Room"}},
                {"id":"s6","room":{"id":"r4","label":"Entry"}},
                {"id":"s7","room":{"id":"r5","label":"Bedroom 2"}}
              ]
            }"#,
        )
        .expect("fixture parses")
    }

    #[test]
    fn parses_the_documented_response_shape() {
        let m = fixture();
        assert_eq!(m.name.as_deref(), Some("KB-3251 Odessa"));
        assert_eq!(m.locations.len(), 7);
    }

    #[test]
    fn tolerates_missing_optional_fields() {
        // Every field but the locations array is optional, so a schema that
        // returns one fewer field degrades the path rather than failing.
        let m: TourModel =
            serde_json::from_str(r#"{"locations":[{"id":"s1"},{"room":{"id":"r9"}}]}"#).unwrap();
        assert_eq!(m.locations.len(), 2);
        assert!(m.name.is_none());
        assert!(m.locations[0].position.is_none());
    }

    #[test]
    fn walks_the_house_in_a_sensible_order() {
        let order: Vec<String> = fixture()
            .room_order()
            .into_iter()
            .map(|r| r.label)
            .collect();
        assert_eq!(
            order,
            vec![
                "Entry",
                "Living Room",
                "Kitchen",
                "Bedroom 2",
                "Primary Bedroom"
            ]
        );
    }

    #[test]
    fn the_primary_suite_comes_last_not_with_the_bedrooms() {
        // "Primary Bedroom" contains "bed", so the generic bedroom rule would
        // swallow it if the checks were ordered the other way round.
        assert!(room_rank("Primary Bedroom") > room_rank("Bedroom 2"));
        assert!(room_rank("Master Bath") > room_rank("Bath 2"));
    }

    #[test]
    fn a_room_label_that_matches_nothing_lands_in_the_middle() {
        let unknown = room_rank("Bonus Space");
        assert!(unknown > room_rank("Kitchen"));
        assert!(unknown < room_rank("Primary Bedroom"));
    }

    #[test]
    fn the_path_is_verified_for_the_model_it_came_from() {
        let id = ModelId::new("TpHDzFKGCGi").unwrap();
        let path = fixture().camera_path(&id);
        assert!(path.is_verified_for(&id));
        assert!(!path.is_verified_for(&ModelId::new("SxQL3iGyoDo").unwrap()));
    }

    #[test]
    fn the_path_opens_on_a_hold_and_covers_every_room() {
        let path = fixture().camera_path(&ModelId::new("TpHDzFKGCGi").unwrap());
        assert!(matches!(path.beats.first(), Some(Beat::Hold { .. })));
        let holds = path
            .beats
            .iter()
            .filter(|b| matches!(b, Beat::Hold { .. }))
            .count();
        // One opening hold plus one per room.
        assert_eq!(holds, 1 + fixture().room_order().len());
    }

    #[test]
    fn a_bigger_room_earns_a_rotation() {
        // The kitchen has three sweeps in the fixture; the others have one.
        let path = fixture().camera_path(&ModelId::new("TpHDzFKGCGi").unwrap());
        let rotates = path
            .beats
            .iter()
            .filter(|b| matches!(b, Beat::Rotate { .. }))
            .count();
        assert_eq!(rotates, 2, "the opening rotate plus one for the kitchen");
    }

    #[test]
    fn credentials_are_required() {
        // Guards against a client that silently sends unauthenticated
        // requests and reports a confusing 401 much later.
        unsafe {
            std::env::remove_var("MATTERPORT_TOKEN_ID");
            std::env::remove_var("MATTERPORT_TOKEN_SECRET");
        }
        assert!(matches!(
            ModelClient::from_env(),
            Err(ModelError::NoCredentials)
        ));
    }

    #[test]
    fn the_default_query_asks_for_what_a_path_needs() {
        for field in ["locations", "room", "floor", "label", "position"] {
            assert!(DEFAULT_QUERY.contains(field), "query is missing {field}");
        }
    }
}
