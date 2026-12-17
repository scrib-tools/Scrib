//! The ordered gate check (travel.md "`TravelCost` and gates"): one rule for services, rides, teleport
//! effects and opt-in map travel. Facts come in through [`GateFacts`]; nothing is looked up here.
//! Which gates apply is data: a `sf.travel.gates` profile per caller.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::model::Discover;
use crate::rules::{GateCtx, Refusal, RouteGate};

/// Record kind of a [`GateProfile`].
pub const GATE_PROFILE_KIND: &str = "sf.travel.gates";
/// Conventional profile ids of the four callers; a game may add more. A missing profile means every
/// gate on.
pub const CALLER_SERVICE: &str = "service";
pub const CALLER_RIDE: &str = "ride";
pub const CALLER_TELEPORT: &str = "teleport";
pub const CALLER_MAP: &str = "map";

/// The gates, in check order (first failure is returned).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GateKind {
    /// A global or region flag scripts set.
    TeleportBlocked,
    /// An enemy has the player as target.
    HostilesAlerted,
    /// A place or region flag.
    NoTravel,
    /// The destination is not discovered.
    Undiscovered,
    OperatorAbsent,
    /// Items, rank (adapter).
    Needs,
    CannotAfford,
    /// Co-op: the party is not all aboard.
    NotAboard,
}

impl GateKind {
    pub const ALL: [GateKind; 8] = [
        Self::TeleportBlocked,
        Self::HostilesAlerted,
        Self::NoTravel,
        Self::Undiscovered,
        Self::OperatorAbsent,
        Self::Needs,
        Self::CannotAfford,
        Self::NotAboard,
    ];

    /// The refusal this gate gives.
    pub const fn refusal(self) -> Refusal {
        match self {
            Self::TeleportBlocked => Refusal::TeleportBlocked,
            Self::HostilesAlerted => Refusal::HostilesAlerted,
            Self::NoTravel => Refusal::NoTravel,
            Self::Undiscovered => Refusal::Undiscovered,
            Self::OperatorAbsent => Refusal::OperatorAbsent,
            Self::Needs => Refusal::Needs,
            Self::CannotAfford => Refusal::CannotAfford,
            Self::NotAboard => Refusal::NotAboard,
        }
    }
}

/// Which gates one caller applies (record [`GATE_PROFILE_KIND`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateProfile {
    /// The built-in gates that apply (their order is fixed, not this list's).
    pub on: Vec<GateKind>,
    /// Adapter gate ids, checked last in this order ([`Refusal::Adapter`]).
    #[serde(default)]
    pub adapter: Vec<RecordId>,
}

impl GateProfile {
    pub fn all_on() -> Self {
        Self { on: GateKind::ALL.to_vec(), adapter: Vec::new() }
    }

    pub fn is_on(&self, gate: GateKind) -> bool {
        self.on.contains(&gate)
    }
}

/// Registers [`GATE_PROFILE_KIND`].
pub fn register_gate_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<GateProfile>(GATE_PROFILE_KIND)
}

/// The profile record `caller`, or every gate on when no content defines it.
pub fn gate_profile(db: &RecordDb, caller: &str) -> GateProfile {
    db.get::<GateProfile>(&RecordId::new(caller)).cloned().unwrap_or_else(GateProfile::all_on)
}

/// The facts the gates read, supplied by the host (AI, scripts, map, inventory, party). Each is a plain
/// answer for the caller's player.
pub trait GateFacts {
    fn teleport_blocked(&self) -> bool;
    fn hostiles_alerted(&self) -> bool;
    /// A place or region flag applies to this trip.
    fn no_travel(&self, ctx: &GateCtx<'_>) -> bool;
    /// The discovery source's answer for a place.
    fn discovered(&self, place: &RecordId) -> bool;
    /// Items and rank the trip needs are held.
    fn needs_met(&self, ctx: &GateCtx<'_>) -> bool;
    fn gold(&self) -> i64;
    /// Co-op: everyone is aboard (always true alone).
    fn all_aboard(&self) -> bool;
    /// An adapter gate passes.
    fn adapter_ok(&self, id: &RecordId, ctx: &GateCtx<'_>) -> bool;
}

/// The standard [`RouteGate`]: a profile and the facts.
pub struct ProfileGate<'a> {
    pub profile: &'a GateProfile,
    pub facts: &'a dyn GateFacts,
}

impl RouteGate for ProfileGate<'_> {
    fn check(&self, ctx: &GateCtx<'_>) -> Option<Refusal> {
        let f = self.facts;
        for gate in GateKind::ALL {
            if !self.profile.is_on(gate) {
                continue;
            }
            let fails = match gate {
                GateKind::TeleportBlocked => f.teleport_blocked(),
                GateKind::HostilesAlerted => f.hostiles_alerted(),
                GateKind::NoTravel => f.no_travel(ctx),
                GateKind::Undiscovered => ctx
                    .to
                    .is_some_and(|s| matches!(&s.discover, Discover::Place(p) if !f.discovered(p))),
                GateKind::OperatorAbsent => ctx
                    .from
                    .and_then(|s| s.operator.as_ref())
                    .is_some_and(|o| o.status != crate::OperatorStatus::Live),
                GateKind::Needs => !f.needs_met(ctx),
                GateKind::CannotAfford => f.gold() < ctx.cost.gold,
                GateKind::NotAboard => !f.all_aboard(),
            };
            if fails {
                return Some(gate.refusal());
            }
        }
        self.profile.adapter.iter().find(|id| !f.adapter_ok(id, ctx)).map(|id| Refusal::Adapter(id.clone()))
    }
}
