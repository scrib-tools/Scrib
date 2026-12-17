//! Pure price and time rules an adapter registers by id (travel.md "Rules are pure functions"), the gate
//! seam, and the default route-time maths.

use std::collections::HashMap;

use sf_ids::GameInstant;
use sf_records::RecordId;
use sf_world::Location;

use crate::model::{Stop, TravelCost, TravelRoute};

/// A read-only view of the buyer's stats for price rules (barter and the like); the adapter implements it.
pub trait BuyerView {
    /// A stat by adapter id; 0 when unknown.
    fn stat(&self, id: &str) -> f64;
}

/// No buyer stats.
pub struct NoBuyer;

impl BuyerView for NoBuyer {
    fn stat(&self, _: &str) -> f64 {
        0.0
    }
}

pub struct PriceCtx<'a> {
    pub route: &'a TravelRoute,
    pub length_m: f32,
    pub dist3d_m: f32,
    pub dist2d_m: f32,
    /// Followers that travel with the buyer.
    pub followers: u32,
    pub buyer: &'a dyn BuyerView,
}

pub struct TimeCtx<'a> {
    pub now: GameInstant,
    pub route: &'a TravelRoute,
    pub length_m: f32,
    pub speed_mps: f32,
    pub time_scale: f32,
    pub dist3d_m: f32,
    pub dist2d_m: f32,
    /// What the default rule gives (game ms): a rule may build on it.
    pub route_game_ms: u64,
    /// The buyer's stats, as a price rule sees them (a time rule may read a setting through it too).
    pub buyer: &'a dyn BuyerView,
}

/// Game gold for a trip.
pub type PriceRule = fn(&PriceCtx<'_>) -> i64;
/// Game ms a trip takes.
pub type TimeRule = fn(&TimeCtx<'_>) -> u64;

/// The adapter's registered rules, by record id.
#[derive(Default)]
pub struct TravelRules {
    price: HashMap<RecordId, PriceRule>,
    time: HashMap<RecordId, TimeRule>,
}

impl TravelRules {
    pub fn register_price(&mut self, id: &str, rule: PriceRule) {
        self.price.insert(RecordId::new(id), rule);
    }

    pub fn register_time(&mut self, id: &str, rule: TimeRule) {
        self.time.insert(RecordId::new(id), rule);
    }

    pub fn price(&self, id: &RecordId) -> Option<PriceRule> {
        self.price.get(id).copied()
    }

    pub fn time(&self, id: &RecordId) -> Option<TimeRule> {
        self.time.get(id).copied()
    }
}

/// Why a quote row or a trip is refused. The gate refusals are in the spec's check order
/// ([`crate::GateKind`]); the last two are not gates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    TeleportBlocked,
    HostilesAlerted,
    NoTravel,
    Undiscovered,
    OperatorAbsent,
    Needs,
    CannotAfford,
    NotAboard,
    /// An adapter gate refused (its id).
    Adapter(RecordId),
    /// The route names a rule nobody registered.
    UnknownRule(RecordId),
}

/// What a gate sees; a field is `None` where the caller has none (a recall has no route), and a gate
/// that needs it then passes.
pub struct GateCtx<'a> {
    pub network: Option<&'a RecordId>,
    pub from: Option<&'a Stop>,
    pub to: Option<&'a Stop>,
    pub route: Option<&'a TravelRoute>,
    pub cost: &'a TravelCost,
}

/// The seam for gates: the first refusal, or `None`. [`crate::ProfileGate`] is the standard one.
pub trait RouteGate {
    fn check(&self, ctx: &GateCtx<'_>) -> Option<Refusal>;
}

/// Every route open (no gate, not even an absent operator).
pub struct OpenGates;

impl RouteGate for OpenGates {
    fn check(&self, _: &GateCtx<'_>) -> Option<Refusal> {
        None
    }
}

/// Default route time in game ms: `ceil(length / speed * 1000) * time_scale`, in integers (the scale as
/// whole thousandths), so a skipped ride passes exactly what the real ride would have.
pub fn route_game_ms(length_m: f32, speed_mps: f32, time_scale: f32) -> u64 {
    if length_m.is_nan() || speed_mps.is_nan() || length_m <= 0.0 || speed_mps <= 0.0 {
        return 0;
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a non-negative ms count")]
    let real_ms = (f64::from(length_m) / f64::from(speed_mps) * 1000.0).ceil() as u64;
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a non-negative thousandths count")]
    let scale_milli = (f64::from(time_scale.max(0.0)) * 1000.0).round() as u128;
    let game = (u128::from(real_ms) * scale_milli).div_ceil(1000);
    u64::try_from(game).unwrap_or(u64::MAX)
}

/// `(3D, 2D)` metres between two places of one worldspace; `None` across worldspaces.
pub fn distances_m(a: &Location, b: &Location) -> Option<(f32, f32)> {
    if a.worldspace != b.worldspace {
        return None;
    }
    let d = a.pos.delta(b.pos);
    #[expect(clippy::cast_possible_truncation, reason = "metres, f32 is plenty")]
    Some((d.length() as f32, d.x.hypot(d.z) as f32))
}

/// Stage 1 scaffold length: 2D distance times `detour_ratio` (travel.md `PathRef::Estimate`); `None`
/// across worldspaces. The adapter prefers a nav route's length where it has one.
pub fn estimate_length_m(a: &Location, b: &Location, detour_ratio: f32) -> Option<f32> {
    distances_m(a, b).map(|(_, flat)| flat * detour_ratio)
}
