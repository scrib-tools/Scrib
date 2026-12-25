//! Buying a trip (travel-adapter.md "Built (A4)"): the Travel list of a provider, on the trip executor.
//!
//! - **The desk** ([`keep_desk`]): [`TravelDesk`] is built from the records and the tunables store, again when either changes
//!   (a saved record file, a tunable). Which providers, vehicles, fares and hours there are is its records' business: this
//!   file names none.
//! - **Rows and purchase**: `Rpg::service_entries` and the `BuyEntry` request go to [`Rpg::travel_entries`] and
//!   [`Rpg::ask_trip`] for the travel service. Buying re-checks the row, plans the trip and asks for it; nothing is paid.
//!   While a trip is asked for or runs, another click buys nothing.
//! - **Start** ([`start_asked`]): the plan goes to [`TripStarter`] with the host's camera, as a door or the jail moves it. A
//!   trip that cannot start refuses the row.
//! - **The trip's word** ([`answer_trips`]): `Departed` closes the list and the dialogue, then `Pay` takes the fare (so a
//!   move that never starts costs nothing), `SkipClock` rests the player and skips the clock at full black, `Cancelled`
//!   refuses the row. Between departure and arrival `GetPCTraveling` reads 1.
//!
//! Who follows the player comes along and is paid for ([`keep_company`]): the same people a load door takes
//! (`mw_walkers_bevy::follow_doors`), counted while the talk runs. A player some loaded actor fights is hunted ([`keep_hunted`]);
//! an operator who is dead or hostile is not read yet ([`Facts`]).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::Vec3;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_game_core::doors::{ARRIVAL_EYE_M, DoorUser};
use mw_game_core::player::HOST_KEY;
use mw_rpg::travel::desk::{DeskCall, Followers, REFUSED_PREFIX, TravelDesk};
use mw_rpg::travel::{MwTravelParams, TravelOptions};
use mw_rpg::{BarterTerms, FollowerPricing, MwSheets, MwTradeHost};
use mw_walkers_bevy::follow_doors::{TravelCompany, travel_company};
use mw_walkers_bevy::physics::Dead;
use sf_ai::PerceptTarget;
use sf_ai_bevy::AiCombat;
use sf_controller_bevy::Dormant;
use sf_records::RecordId;
use sf_rpg::service::{EntryId, EntryRefusal, LabelRef, ServiceCtx, ServiceEntry, ServiceEventKind, ServiceKind};
use sf_rpg::{ActorKey, PlayerId};
use sf_sky_bevy::{GameClock, GameInstant};
use sf_stats_bevy::StatCommand;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_travel::{GateCtx, GateFacts, RideId, StopKey, TravelEffect, TravelParams, TravelPlan};
use sf_travel_bevy::{ActiveTrips, SfTravelPlugin, TravelSystems, Traveler, TripMsg, TripStarter};
use sf_tunables_bevy::{Tunables, TunablesAppExt};
use sf_ui_bevy::ScreenStackRes;

use super::service_list_screen::host_list;
use super::services::{advance_sky, event, send_service_events};
use super::{ActiveTalk, Rpg, View, end_closed_talk, host_dialogue, id, player_key};
use crate::inventory::GOLD;

/// What a desk is built with; another value builds another desk.
type Built = (MwTravelParams, TravelParams);

/// A trip the host sold: who bought which row of whose list.
struct Sale {
    ctx: ServiceCtx,
    kind: ServiceKind,
    entry: EntryId,
    price: i64,
}

/// The travel service's state on [`Rpg`] (module docs). Not saved: no game is saved during a trip.
#[derive(Default)]
pub(super) struct TravelCounter {
    desk: Option<(Built, TravelDesk)>,
    /// Bought this frame, not started yet.
    asked: Option<(Sale, TravelPlan)>,
    running: Option<(RideId, Sale)>,
    next_ride: u64,
    /// The game clock's scale (what a route's time is worth in game time).
    time_scale: f32,
    /// An actor fights the host's player now.
    hunted: bool,
    /// Who comes along with the host's player.
    company: TravelCompany,
}

/// The gates' facts. TODO(travel-adapter.md "Gates (TV10)"): an operator who is hostile or dead, read from the AI;
/// scripts' travel ban with `DisableTeleporting`.
struct Facts {
    gold: i64,
    hunted: bool,
}

impl GateFacts for Facts {
    fn teleport_blocked(&self) -> bool {
        false
    }
    fn hostiles_alerted(&self) -> bool {
        self.hunted
    }
    fn no_travel(&self, _: &GateCtx<'_>) -> bool {
        false
    }
    fn discovered(&self, _: &RecordId) -> bool {
        true
    }
    fn needs_met(&self, _: &GateCtx<'_>) -> bool {
        true
    }
    fn gold(&self) -> i64 {
        self.gold
    }
    fn all_aboard(&self) -> bool {
        true
    }
    fn adapter_ok(&self, _: &RecordId, _: &GateCtx<'_>) -> bool {
        true
    }
}

/// The refusal of a trip the world could not start (a fade runs, no streamed world).
fn unavailable() -> EntryRefusal {
    EntryRefusal::Refused(LabelRef(id(&format!("{REFUSED_PREFIX}unavailable"))))
}

impl Rpg {
    /// `f` over the desk and the facts of `player`'s call at `provider`'s now; `None` before the desk is built.
    fn at_desk<T>(
        &self,
        player: PlayerId,
        provider: ActorKey,
        sheets: &dyn MwSheets,
        tick: u64,
        f: impl FnOnce(&TravelDesk, &DeskCall<'_>) -> T,
    ) -> Option<T> {
        let (_, desk) = self.travel.desk.as_ref()?;
        let v = View { c: &self.content, s: &self.state, g: &self.script_locals, sheets };
        // No sheets to haggle with: the base price, as the other services price without them.
        let base_price = BarterTerms { merchant_is_creature: true, ..BarterTerms::default() };
        let facts = Facts { gold: i64::try_from(self.state.pc.loadout.count(&id(GOLD))).unwrap_or(i64::MAX), hunted: self.travel.hunted };
        let call = DeskCall {
            player,
            now: self.clock.unwrap_or_default(),
            tick,
            time_scale: self.travel.time_scale,
            followers: Followers { outside: &self.travel.company.outside, inside: &self.travel.company.inside },
            terms: v.barter_terms(player, provider).unwrap_or(base_price),
            gmst: &self.content.gmst,
            follower_pricing: FollowerPricing::default(),
            facts: &facts,
        };
        Some(f(desk, &call))
    }

    /// `provider`'s destinations as list rows.
    pub(super) fn travel_entries(&self, player: PlayerId, provider: ActorKey, sheets: &dyn MwSheets, tick: u64) -> Vec<ServiceEntry> {
        self.at_desk(player, provider, sheets, tick, |desk, call| desk.entries(provider, call)).unwrap_or_default()
    }

    /// The place a row of `provider`'s list lands at, by the row's label key; `None` when it is no destination.
    pub(super) fn travel_place(&self, provider: ActorKey, key: &RecordId) -> Option<&str> {
        let (_, desk) = self.travel.desk.as_ref()?;
        desk.place(desk.stop_of(provider)?, &StopKey(key.clone()))
    }

    /// Buying `entry`: planned and asked for, or refused with its reason. Nothing is paid before the trip departs.
    pub(super) fn ask_trip(&mut self, ctx: &ServiceCtx, kind: &ServiceKind, entry: &EntryId, sheets: &dyn MwSheets) {
        if self.travel.asked.is_some() || self.travel.running.is_some() {
            info!("travel: a trip is already bought: {entry:?} ignored");
            return;
        }
        let ride = RideId(self.travel.next_ride);
        let plan = self
            .at_desk(ctx.player, ctx.provider, sheets, ctx.tick, |desk, call| desk.plan(ctx.provider, entry, ride, call))
            .unwrap_or_else(|| Err(unavailable()));
        match plan {
            Ok(plan) => {
                self.travel.next_ride += 1;
                let price = plan.ride.fare_paid;
                let sale = Sale { ctx: ctx.clone(), kind: kind.clone(), entry: entry.clone(), price };
                self.travel.asked = Some((sale, plan));
            }
            Err(reason) => {
                let kind = ServiceEventKind::EntryRefused { kind: kind.clone(), entry: entry.clone(), reason };
                self.service_events.push(event(ctx, kind));
            }
        }
    }

    /// `ms` of sleep for `player` (the rest rules) and for every clock.
    #[allow(clippy::cast_possible_truncation, reason = "a trip's hours are far below f32's whole range")]
    fn rest_through(&mut self, player: PlayerId, ms: u64) {
        if let Some(pk) = player_key(player) {
            let hours = GameInstant(ms).hours() as f32;
            self.stat_commands.push(StatCommand::new(StatOwner::Player(pk), CauseKind::Rest, vec![StatOp::Rest { hours, sleep: true }]));
        }
        self.pass_time_ms(ms);
    }

    /// Whether an actor fights the host's player now ([`keep_hunted`]).
    pub(super) fn hunted(&self) -> bool {
        self.travel.hunted
    }

    fn refuse_trip(&mut self, sale: Sale) {
        let Sale { ctx, kind, entry, .. } = sale;
        self.service_events.push(event(&ctx, ServiceEventKind::EntryRefused { kind, entry, reason: unavailable() }));
    }

    /// Whether `player` is between a trip's departure and its arrival (`GetPCTraveling`).
    #[must_use]
    pub fn pc_traveling(&self, player: PlayerId) -> bool {
        self.content.travelling.contains(&player)
    }
}

/// Registers the travel tunables and adds the purchase (from `dialogue::add`); the trip executor with it.
pub(super) fn add(app: &mut App) {
    app.register_tunables(sf_travel::TUNABLES).register_tunables(mw_rpg::travel::TUNABLES);
    if !app.is_plugin_added::<SfTravelPlugin>() {
        app.add_plugins(SfTravelPlugin);
    }
    super::script_places::add(app);
    app.add_systems(
        Update,
        (
            (keep_desk, keep_hunted, travel_company.pipe(keep_company).run_if(resource_exists::<ActiveTalk>)).before(host_dialogue),
            answer_trips.after(TravelSystems).after(host_dialogue).before(end_closed_talk).before(advance_sky),
            start_asked.after(answer_trips).after(host_list).before(send_service_events),
        ),
    );
}

/// Whether a loaded actor fights the player, for the trips' "not while hunted" check. A corpse and a fighter left behind keep
/// their [`AiCombat`]: they are [`Dormant`], and the dead lie there before that.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(super) fn keep_hunted(mut rpg: ResMut<Rpg>, fights: Query<&AiCombat, (Without<Dormant>, Without<Dead>)>) {
    let hunted = fights.iter().any(|f| f.target.target == PerceptTarget::Player(HOST_KEY));
    if rpg.travel.hunted != hunted {
        rpg.bypass_change_detection().travel.hunted = hunted;
    }
}

/// Whom the trips take along and charge for.
fn keep_company(In(company): In<TravelCompany>, mut rpg: ResMut<Rpg>) {
    if rpg.travel.company != company {
        rpg.bypass_change_detection().travel.company = company;
    }
}

/// Builds the desk, and again when its tunables or the live records change.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn keep_desk(
    mut rpg: ResMut<Rpg>,
    tunables: Option<Res<Tunables>>,
    live: Option<Res<LiveRecords>>,
    clock: Option<Res<GameClock>>,
) {
    let time_scale = clock.map_or_else(|| GameClock::default().time_scale, |c| c.time_scale);
    if rpg.travel.time_scale.to_bits() != time_scale.to_bits() {
        rpg.bypass_change_detection().travel.time_scale = time_scale;
    }
    let first = rpg.travel.desk.is_none();
    let new_records = live.as_ref().is_some_and(DetectChanges::is_changed);
    if !first && !new_records && !tunables.as_ref().is_some_and(DetectChanges::is_changed) {
        return;
    }
    let read = |t: &Tunables| MwTravelParams::from_store(t).and_then(|mw| TravelParams::from_store(t).map(|core| (mw, core)));
    let built = match tunables.as_deref().map(read) {
        Some(Ok(b)) => b,
        None => Built::default(),
        Some(Err(e)) => {
            warn!("travel: {e}: the defaults stand");
            Built::default()
        }
    };
    if !first && !new_records && rpg.travel.desk.as_ref().is_some_and(|(b, _)| *b == built) {
        return;
    }
    let records = live.as_ref().map_or_else(|| rpg.content.records.clone(), |l| l.0.clone());
    let options = TravelOptions { modern: built.0.route_time, params: built.0, detour_ratio: built.1.detour_ratio };
    let (desk, lines) = TravelDesk::new(&records, &options, built.1);
    for line in lines {
        info!("{line}");
    }
    rpg.travel.desk = Some((built, desk));
}

/// The trip bought this frame starts (module docs).
fn start_asked(mut rpg: ResMut<Rpg>, mut starter: TripStarter, travelers: Query<Entity, With<DoorUser>>) {
    if rpg.travel.asked.is_none() {
        return;
    }
    let Some((sale, plan)) = rpg.travel.asked.take() else { return };
    let ride = plan.departed.ride;
    let Some(entity) = travelers.iter().next() else {
        warn!("travel: nobody to move: {:?} refused", sale.entry);
        rpg.refuse_trip(sale);
        return;
    };
    match starter.start(plan, Traveler { entity, offset: Vec3::Y * ARRIVAL_EYE_M }) {
        Ok(()) => rpg.travel.running = Some((ride, sale)),
        Err(e) => {
            warn!("travel: {:?} cannot start: {e:?}", sale.entry);
            rpg.refuse_trip(sale);
        }
    }
}

/// The running trip's messages (module docs). A trip the executor dropped (a load) is forgotten here.
fn answer_trips(mut messages: MessageReader<TripMsg>, trips: Res<ActiveTrips>, mut rpg: ResMut<Rpg>, mut stack: ResMut<ScreenStackRes>) {
    for message in messages.read() {
        let ride = match message {
            TripMsg::Departed(e) | TripMsg::Arrived(e) => e.ride,
            TripMsg::Effect { ride, .. } | TripMsg::Cancelled { ride, .. } => *ride,
        };
        let Some((_, sale)) = rpg.travel.running.take_if(|(r, _)| *r == ride) else { continue };
        let ctx = sale.ctx.clone();
        match message {
            TripMsg::Departed(_) => {
                info!("travel: departed ({:?}, {} gold)", sale.entry, sale.price);
                let kind = ServiceEventKind::EntryBought { kind: sale.kind.clone(), entry: sale.entry.clone(), price: sale.price };
                rpg.service_events.push(event(&ctx, kind));
                stack.0.close("dialogue");
            }
            TripMsg::Effect { effect: TravelEffect::Pay { amount }, .. } => _ = rpg.pay(&ctx, *amount),
            TripMsg::Effect { effect: TravelEffect::SkipClock { ms }, .. } => rpg.rest_through(ctx.player, *ms),
            TripMsg::Effect { .. } => {}
            TripMsg::Arrived(_) => {
                info!("travel: arrived ({:?})", sale.entry);
                continue;
            }
            TripMsg::Cancelled { .. } => {
                rpg.refuse_trip(sale);
                continue;
            }
        }
        rpg.travel.running = Some((ride, sale));
    }
    let Some(player) = rpg.travel.running.as_ref().map(|(_, s)| s.ctx.player) else {
        if !rpg.content.travelling.is_empty() {
            rpg.bypass_change_detection().content.travelling.clear();
        }
        return;
    };
    if trips.get(player).is_none() {
        rpg.travel.running = None;
    }
    let on = trips.travelling(player);
    if on != rpg.content.travelling.contains(&player) {
        let set = &mut rpg.bypass_change_detection().content.travelling;
        if on { set.insert(player) } else { set.remove(&player) };
    }
}

#[cfg(test)]
#[path = "travel_tests.rs"]
mod tests;
