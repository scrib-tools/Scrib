//! The travel data model (travel.md "Data model"): networks of stops and routes, operators, rides.
//!
//! Everything here is content or saved state; no type names a game. Opaque `RecordId` tags (`kind`,
//! `tags`, `template`, vehicle profiles, rule ids) are keyed on by data and adapters, never matched by
//! code.

use serde::{Deserialize, Serialize};
use sf_ids::{ActorKey, GameInstant, PlayerId};
use sf_records::RecordId;
use sf_world::Location;

/// Record kind of a [`TravelNetwork`].
pub const NETWORK_KIND: &str = "sf.travel.network";

/// A place and a facing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub at: Location,
    /// Radians about +Y.
    #[serde(default)]
    pub yaw: f32,
}

/// A stop's stable key, unique across all loaded networks (never an index).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct StopKey(pub RecordId);

impl StopKey {
    pub fn new(id: &str) -> Self {
        Self(RecordId::new(id))
    }
}

/// An opaque baked-path id (TV2); [`PathRef::Baked`].
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PathId(pub RecordId);

/// A ride's id: a host counter, saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct RideId(pub u64);

/// Where a stop's discovery is read from; never stored here.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Discover {
    #[default]
    Always,
    /// Known once the discovery source says this place is.
    Place(RecordId),
}

/// Why an operator is absent (opaque, adapter data).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbsentReason(pub RecordId);

/// An operator's state (travel.md "Operators and replacement").
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperatorStatus {
    /// Offers rides.
    #[default]
    Live,
    /// Asleep, hostile to this player, quest-closed: no rides, no replacement.
    Absent(AbsentReason),
    /// Dead or despawned: no rides.
    Vacant { since: GameInstant },
    Pending { spawn_after: GameInstant },
}

/// An operator bound to a stop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperatorSlot {
    /// Adapter template for a replacement.
    pub template: RecordId,
    /// The live operator, if any. Bound at load by the host, never in the record (RON has no 128-bit
    /// integers); the save carries it ([`crate::SavedSlot`]).
    #[serde(skip)]
    pub actor: Option<ActorKey>,
    #[serde(default)]
    pub status: OperatorStatus,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub key: StopKey,
    /// Where travellers appear.
    pub arrive: Pose,
    /// Where the operator stands; `None`: an arrival-only stop.
    #[serde(default)]
    pub board: Option<Location>,
    /// The place it belongs to (map, discovery, nearest-place tags).
    #[serde(default)]
    pub place: Option<RecordId>,
    #[serde(default)]
    pub discover: Discover,
    #[serde(default)]
    pub operator: Option<OperatorSlot>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RouteMode {
    /// No vehicle (a guide that teleports).
    Teleport,
    /// A vehicle profile record.
    Vehicle(RecordId),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum PathRef {
    /// Stage 1 scaffold: a length the adapter measured (nav route, else 2D distance times
    /// `travel.route.detour_ratio`, see [`crate::estimate_length_m`]). Removal path: TV2.
    Estimate { length_m: f32 },
    /// TV2/TV12: arc-length spline with clearance; replaces `Estimate`.
    Baked(PathId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Schedule {
    #[default]
    Always,
    OnCall,
    Timetable { period_ms: u64, departures_ms: Vec<u64> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TravelRoute {
    pub from: StopKey,
    pub to: StopKey,
    /// `false`: usable both ways.
    #[serde(default)]
    pub directed: bool,
    pub mode: RouteMode,
    pub path: PathRef,
    /// `None`: the destination stop's `arrive`; `Some`: this route's own landing pose (forward direction only).
    #[serde(default)]
    pub arrive: Option<Pose>,
    /// `None`: the profile's, else `travel.route.speed_mps`.
    #[serde(default)]
    pub speed_mps: Option<f32>,
    /// Adapter pure rule id ([`crate::TravelRules`]).
    pub price_rule: RecordId,
    /// `None`: route time (length / speed).
    #[serde(default)]
    pub time_rule: Option<RecordId>,
    #[serde(default)]
    pub schedule: Schedule,
    /// Gate data, read by adapter gates.
    #[serde(default)]
    pub tags: Vec<RecordId>,
}

/// Record `sf.travel.network`, mod-patchable; adapters may synthesize them at load.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TravelNetwork {
    /// Opaque tag ("caravan", "ferry"): data profiles key on it, code never matches it.
    pub kind: RecordId,
    #[serde(default)]
    pub stops: Vec<Stop>,
    #[serde(default)]
    pub routes: Vec<TravelRoute>,
}

/// Why a ride is held.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HaltReason(pub RecordId);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RidePhase {
    Boarding,
    UnderWay,
    Halted(HaltReason),
    Arrived,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Passenger {
    Player(PlayerId),
    Actor(ActorKey),
}

/// A need a trip costs (food, rest...): an adapter-defined id and an amount.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NeedCost {
    pub need: RecordId,
    pub amount: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TravelCost {
    pub gold: i64,
    pub game_ms: u64,
    pub needs: Vec<NeedCost>,
    pub encounter_risk: f32,
}

/// One per player.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RecallAnchor {
    pub player: PlayerId,
    pub at: Pose,
}
