//! The travel desk (travel-adapter.md "Built (A4, first half)"): what a provider sells to a buyer, as the service list's
//! rows, and the plan a purchase runs. Bevy-free; the host owns one [`TravelDesk`], supplies the facts of the moment
//! ([`DeskCall`]) and executes the plan's effects in order.
//!
//! Every quote goes through the `sf.travel.gates` profile of the desk ([`ProfileGate`]): an absent operator, a script's
//! travel ban or hunting enemies refuse a row only when the profile record says so.

use std::collections::BTreeMap;

use mw_stats::MwGmst;
use sf_ids::GameInstant;
use sf_records::{RecordDb, RecordId};
use sf_rpg::service::{EntryDetail, EntryId, EntryRefusal, EntryState, LabelRef, ServiceEntry};
use sf_rpg::{ActorKey, PlayerId};
use sf_travel::{
    BuyerView, CALLER_SERVICE, GateFacts, GateProfile, PlanError, PlanRequest, ProfileGate, Quote, QuoteCtx, Refusal, RideId,
    StopKey, TravelBook, TravelParams, TravelPlan, TravelRules, gate_profile, plan_instant,
};

use super::rules::{self, stat};
use super::{TravelBuild, TravelOptions, build};
use crate::services::{BarterTerms, FollowerPricing, PartyTerms};

/// Prefix of a refusal's Fluent key: `<prefix><reason>`; an adapter gate's key is the prefix and its id, dots as dashes.
pub const REFUSED_PREFIX: &str = "travel-refused-";

/// The facts of one call: who buys, when, with whom, on which terms.
pub struct DeskCall<'a> {
    pub player: PlayerId,
    pub now: GameInstant,
    pub tick: u64,
    /// The game clock's scale (route time).
    pub time_scale: f32,
    /// The actors that travel with the buyer. Empty where the host has no follower query: nobody moves, nobody pays.
    pub followers: &'a [ActorKey],
    pub terms: BarterTerms,
    pub gmst: &'a MwGmst,
    pub follower_pricing: FollowerPricing,
    pub facts: &'a dyn GateFacts,
}

/// The fare rules' view of one call ([`stat`]).
struct Buyer<'a>(&'a DeskCall<'a>);

impl BuyerView for Buyer<'_> {
    fn stat(&self, id: &str) -> f64 {
        let DeskCall { terms, gmst, follower_pricing, .. } = self.0;
        let party = |p: &PartyTerms, what: &str| {
            f64::from(match what {
                "mercantile" => p.mercantile,
                "luck" => p.luck,
                "personality" => p.personality,
                _ => p.fatigue_term,
            })
        };
        let flag = |on: bool| f64::from(u8::from(on));
        match id {
            stat::DISPOSITION => f64::from(terms.disposition),
            stat::MERCHANT_CREATURE => flag(terms.merchant_is_creature),
            stat::PC_MERCANTILE => party(&terms.pc, "mercantile"),
            stat::PC_LUCK => party(&terms.pc, "luck"),
            stat::PC_PERSONALITY => party(&terms.pc, "personality"),
            stat::PC_FATIGUE_TERM => party(&terms.pc, "fatigue"),
            stat::NPC_MERCANTILE => party(&terms.npc, "mercantile"),
            stat::NPC_LUCK => party(&terms.npc, "luck"),
            stat::NPC_PERSONALITY => party(&terms.npc, "personality"),
            stat::NPC_FATIGUE_TERM => party(&terms.npc, "fatigue"),
            stat::TRAVEL_MULT => f64::from(gmst.travel_mult),
            stat::TRAVEL_TIME_MULT => f64::from(gmst.travel_time_mult),
            stat::MAGES_GUILD_TRAVEL => f64::from(gmst.mages_guild_travel),
            stat::FOLLOWER_PRICING_VANILLA => flag(*follower_pricing == FollowerPricing::Vanilla),
            _ => 0.0,
        }
    }
}

/// Every provider's counter: the networks, the rules, the gate profile and the place names.
pub struct TravelDesk {
    pub book: TravelBook,
    pub rules: TravelRules,
    pub profile: GateProfile,
    pub params: TravelParams,
    /// The name of each route's landing place, by (origin, destination).
    names: BTreeMap<(StopKey, StopKey), String>,
}

impl TravelDesk {
    /// The desk of `db`'s providers (operators bound to the placed NPCs), with the build's log lines.
    #[must_use]
    pub fn new(db: &RecordDb, opts: &TravelOptions, params: TravelParams) -> (Self, Vec<String>) {
        let TravelBuild { networks, names, report, .. } = build(db, opts);
        let mut lines = report.lines();
        // The content's own networks join the providers'.
        let own = db.iter::<sf_travel::TravelNetwork>().map(|(id, n)| (id.clone(), n.clone()));
        let (book, issues) = TravelBook::build(networks.into_iter().chain(own));
        lines.extend(issues.iter().map(|i| format!("travel: {i:?}")));
        let mut rules = TravelRules::default();
        rules::register(&mut rules);
        (Self { book, rules, profile: gate_profile(db, CALLER_SERVICE), params, names }, lines)
    }

    /// The stop `provider` operates.
    #[must_use]
    pub fn stop_of(&self, provider: ActorKey) -> Option<&StopKey> {
        self.book
            .networks()
            .flat_map(|(_, n)| &n.stops)
            .find(|s| s.operator.as_ref().is_some_and(|o| o.actor == Some(provider)))
            .map(|s| &s.key)
    }

    /// The name of where the route lands (the destination's key without one).
    #[must_use]
    pub fn place_name<'a>(&'a self, from: &StopKey, to: &'a StopKey) -> &'a str {
        self.place(from, to).unwrap_or(to.0.as_str())
    }

    /// The name of where the route lands, if it has one.
    #[must_use]
    pub fn place(&self, from: &StopKey, to: &StopKey) -> Option<&str> {
        self.names.get(&(from.clone(), to.clone())).map(String::as_str)
    }

    fn with_ctx<T>(&self, call: &DeskCall<'_>, f: impl FnOnce(&QuoteCtx<'_>) -> T) -> T {
        f(&QuoteCtx {
            now: call.now,
            time_scale: call.time_scale,
            followers: u32::try_from(call.followers.len()).unwrap_or(u32::MAX),
            params: &self.params,
            rules: &self.rules,
            gate: &ProfileGate { profile: &self.profile, facts: call.facts },
            buyer: &Buyer(call),
        })
    }

    /// `provider`'s destinations now, refused ones included.
    #[must_use]
    pub fn quotes(&self, provider: ActorKey, call: &DeskCall<'_>) -> Vec<Quote> {
        self.stop_of(provider).map_or_else(Vec::new, |from| self.with_ctx(call, |cx| self.book.destinations(from, cx)))
    }

    /// The service list's rows: one per destination, keyed by its stop.
    #[must_use]
    pub fn entries(&self, provider: ActorKey, call: &DeskCall<'_>) -> Vec<ServiceEntry> {
        self.quotes(provider, call).iter().map(entry).collect()
    }

    /// Buying `row` now: re-quoted, re-checked and planned (`Pay` first).
    ///
    /// # Errors
    /// The row is gone, refused or too expensive.
    pub fn plan(&self, provider: ActorKey, row: &EntryId, ride: RideId, call: &DeskCall<'_>) -> Result<TravelPlan, EntryRefusal> {
        let quotes = self.quotes(provider, call);
        let quote = quotes.iter().find(|q| q.to.0 == row.0).ok_or(EntryRefusal::Unknown)?;
        let req = PlanRequest { player: call.player, tick: call.tick, ride_id: ride, followers: call.followers };
        self.with_ctx(call, |cx| plan_instant(&self.book, cx, quote, &req)).map_err(|e| match e {
            PlanError::Refused(Refusal::CannotAfford) => EntryRefusal::TooExpensive,
            PlanError::Refused(why) => EntryRefusal::Refused(refusal_label(&why)),
            PlanError::Stale | PlanError::Gone => EntryRefusal::Unknown,
        })
    }
}

fn entry(q: &Quote) -> ServiceEntry {
    let label = LabelRef(q.to.0.clone());
    ServiceEntry {
        id: EntryId(q.to.0.clone()),
        label: label.clone(),
        detail: EntryDetail::Destination { place: label, hours: hours(q.cost.game_ms) },
        price: q.cost.gold,
        state: match &q.refusal {
            None => EntryState::Available,
            Some(Refusal::CannotAfford) => EntryState::TooExpensive,
            Some(why) => EntryState::Refused(refusal_label(why)),
        },
    }
}

/// Whole hours shown for a trip, rounded to the nearest (the clock skips the exact span).
fn hours(ms: u64) -> u16 {
    const MS_PER_HOUR: u64 = 3_600_000; // tunables: const (unit)
    u16::try_from((ms + MS_PER_HOUR / 2) / MS_PER_HOUR).unwrap_or(u16::MAX)
}

/// The Fluent key of a refusal's text.
#[must_use]
pub fn refusal_label(why: &Refusal) -> LabelRef {
    let reason = match why {
        Refusal::TeleportBlocked => "teleport-blocked".to_owned(),
        Refusal::HostilesAlerted => "hostiles".to_owned(),
        Refusal::NoTravel => "no-travel".to_owned(),
        Refusal::Undiscovered => "undiscovered".to_owned(),
        Refusal::OperatorAbsent => "operator-absent".to_owned(),
        Refusal::Needs => "needs".to_owned(),
        Refusal::CannotAfford => "cannot-afford".to_owned(),
        Refusal::NotAboard => "not-aboard".to_owned(),
        Refusal::Adapter(id) => id.as_str().replace('.', "-"),
        Refusal::UnknownRule(_) => "unavailable".to_owned(),
    };
    LabelRef(RecordId::new(&format!("{REFUSED_PREFIX}{reason}")))
}
