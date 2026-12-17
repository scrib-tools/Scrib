//! Generic travel (travel.md): data-driven networks of stops and routes, pure price and time rules the
//! adapter registers, instant travel as a ride skipped at boarding, ride maths and the `sf/travel` save
//! section. Bevy-free; nothing names a game.
//!
//! Networks are records ([`NETWORK_KIND`]; a later definition of an id replaces it, so a mod can change
//! one). [`TravelBook`] indexes them once; [`TravelBook::destinations`] quotes, [`plan_instant`] plans.
//! Out of TV1: gates (TV10, the seam is [`RouteGate`]), operator replacement (TV26), nearest place
//! (TV14), baked paths (TV2).

mod anchors;
mod book;
mod gates;
mod model;
mod operators;
mod params;
mod places;
mod plan;
mod ride;
mod rules;
mod save;

#[cfg(test)]
mod tests;

use sf_records::{RecordDb, RecordError};

pub use anchors::{RecallAnchors, RecallPlan, plan_recall};
pub use gates::*;
pub use operators::{Orphan, ReplacementState, SpawnRequest, ViewSample};
pub use places::{Place, PlaceMetric, PlaceWorld, nearest_place};
pub use book::{BuildIssue, Quote, QuoteCtx, RouteRef, TravelBook};
pub use model::*;
pub use params::*;
pub use plan::{PlanError, PlanRequest, TravelEffect, TravelEvent, TravelEventKind, TravelPlan, plan_instant};
pub use ride::RideState;
pub use rules::{
    BuyerView, GateCtx, NoBuyer, OpenGates, PriceCtx, PriceRule, Refusal, RouteGate, TimeCtx, TimeRule,
    TravelRules, distances_m, estimate_length_m, route_game_ms,
};
pub use save::{
    LoadReport, LoadedRide, RideOutcome, SAVE_VERSION, SECTION, SaveError, SavedSlot, TravelSave, anchor_of,
};

/// Registers [`NETWORK_KIND`]. Call once before loading mods.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<TravelNetwork>(NETWORK_KIND)
}
