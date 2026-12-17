//! Morrowind's travel providers as `sf_travel` networks (docs/specs/travel-adapter.md, TV5).
//!
//! At load, [`build`] reads every `NPC_` with a destination list (`DODT`) and turns the providers into one stop each, their
//! destinations into directed routes with their own raw landing poses, and groups the stops into one network per kind. Which
//! kinds there are, which class or vehicle or cell makes a provider one, and its mode, schedule, price rule, time rule, cue and
//! speed are records ([`KIND_RECORD`], `bevyrrowind/base/records/travel.ron`): this module names no class, vehicle or kind.
//! The Morrowind knowledge in Rust is the reader of the `NPC_` format ([`build`]) and the fare and hours formula
//! ([`rules`]), registered by id.
//!
//! Headless and deterministic: the same records give the same networks whatever order they were loaded in.

mod build;
pub mod desk;
mod params;
pub mod rules;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_install;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};
use sf_travel::{RouteMode, Schedule};

pub use build::{TravelBuild, TravelOptions, VehicleBinding, build};
pub use params::{MwTravelParams, OPERATOR_LEASH_M, ROUTE_TIME, STOP_MERGE_M, TUNABLES, VEHICLE_BIND_M};

/// `sf_records` kind of [`TravelKind`].
// content: code (the record kind this module reads)
pub const KIND_RECORD: &str = "mw.travel.kind";

/// Route tag of a route that starts in an interior cell (the flat guild fare keys on it, never on a class).
pub const TAG_PROVIDER_INTERIOR: &str = "mw.travel.provider_interior";

/// Prefix of a provider stop's key: `<prefix><kind>:<npc id>`.
pub const STOP_PREFIX: &str = "mw.travel.stop:";
/// Prefix of a replacement operator's template record: `<prefix><stop key>`.
pub const OPERATOR_PREFIX: &str = "mw.travel.op:";

/// Which cells a kind catches providers of when no class or vehicle did (lookup step 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fallback {
    Interior,
    Exterior,
    Any,
}

/// A kind of transport (`mw.travel.kind`): how a provider is recognised and what its network looks like.
/// First match wins by [`order`](Self::order), then by id: the provider's class in some row's `classes`, else the nearest
/// vehicle reference in some row's `vehicles` within `mw.travel.vehicle_bind_m`, else the first row whose `fallback` fits the
/// provider's cell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TravelKind {
    /// The kind's short name: in stop keys and the log; stops merge only within one name.
    pub name: String,
    /// The `sf.travel.network` record its stops and routes go into, and the network's kind tag. Rows may share one.
    pub network: RecordId,
    #[serde(default)]
    pub order: i32,
    /// Class ids of providers that are this kind.
    #[serde(default)]
    pub classes: Vec<String>,
    /// Vehicle reference ids that make a provider near one this kind, and the ones it binds to.
    #[serde(default)]
    pub vehicles: Vec<String>,
    #[serde(default)]
    pub fallback: Option<Fallback>,
    pub mode: RouteMode,
    #[serde(default)]
    pub schedule: Schedule,
    /// Pure rule id of the fare.
    pub price_rule: RecordId,
    /// Pure rule id of the trip time when the preset keeps Morrowind's hours.
    #[serde(default)]
    pub time_rule: Option<RecordId>,
    /// Same for the modern preset (`None`: route length over speed).
    #[serde(default)]
    pub modern_time_rule: Option<RecordId>,
    /// Presentation cue, a route tag (`fade`, `cast`...), read by the host.
    #[serde(default)]
    pub cue: Option<RecordId>,
    /// The vehicle's speed on a route, m/s (`None`: the profile's, else `travel.route.speed_mps`).
    #[serde(default)]
    pub speed_mps: Option<f32>,
}

/// Registers [`KIND_RECORD`]. Call once with the game's other kinds.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<TravelKind>(KIND_RECORD)
}

/// The kinds of `db`, by [`TravelKind::order`] then id.
#[must_use]
pub fn kinds(db: &RecordDb) -> Vec<(RecordId, TravelKind)> {
    let mut all: Vec<_> = db.iter::<TravelKind>().map(|(id, k)| (id.clone(), k.clone())).collect();
    all.sort_by(|a, b| a.1.order.cmp(&b.1.order).then_with(|| a.0.cmp(&b.0)));
    all
}
