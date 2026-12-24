//! Flight (the first piece of `AI37`; ai-combat.md "Morale"): an actor whose temperament answers a hit with Flee gets
//! away from who struck it, stands looking back, and goes home when it is safe. No ladder, no dice, no yielding yet.
//!
//! - **Start** ([`start_flights`]): an [`AiFleeRequest`] (a hit, or the host's own reason) with a known threat puts an
//!   [`AiFlight`] on the actor, cues [`crate::barks::FLEE`] once and drops its own fight with that threat. Struck again,
//!   the same flight goes on from the new blow.
//! - **Not a fight**: a flight is no hostility, so nothing that asks who the player's enemies are counts a fleeing
//!   person; the combat drive never wins while one runs ([`crate::combat::decide_combat`]). Sight and hearing count the
//!   threat as a concern ([`crate::concerned`]), so the actor knows when it is followed.
//! - **Where to** ([`run_flights`]): a [`Goal::Away`] path query on the actor's own navmesh class and filter (its
//!   [`NavCorridor`]) but over no link, at least `ai.morale.flee_m` from the threat's last known place; asked again when that place moved
//!   `ai.morale.replan_m`, after a new blow, or when a navmesh tile was replaced under the search. Struck from farther off than that, a place that much farther still. The way is kept as points ([`AiFlight::way`]): the host's walkers go to
//!   the last through their corridor, a fighter is steered from one to the next. The end of the way: stand and face the
//!   threat ([`AiFlight::next`] is `None`), which is also what a cornered actor does (a partial way) and one with no way.
//!   A way that leads past the threat, nearer than `ai.morale.clear_m`, is no way, nor is one that comes more than
//!   `ai.morale.nearer_m` nearer to it than the actor stands: nobody runs at who struck them. Struck from afar with such a
//!   way only, the actor asks for half as much farther, and half again, down to `ai.morale.replan_m`: to the end of the street.
//! - **Over**: standing farther than `ai.morale.rally_m` with the threat unseen for `ai.morale.rally_s`, or
//!   `ai.morale.give_up_s` after the last blow, unless the threat is still at its heels (known within `ai.morale.rally_m`
//!   during the last `ai.morale.rally_s`) and it has somewhere to run. The threat's awareness entry goes (else the actor would search for it) and
//!   [`AiFlight::over`] asks the host to walk it to [`AiFlight::home`] and take the component off.
//! - **Cut short** ([`release`], [`sleep`]): the host takes the component off (a death) or the actor despawns: its path
//!   request, its pin and its steering go with it. One that goes [`Dormant`] drops its request and asks again awake.
//! - Per-tick state, not saved: a load ends every flight where the actor stands.
//! - **Tunables** ([`FLIGHT_TUNABLES`]), bound to [`AiFlightConfig`] by [`crate::AiConcernPlugin`].

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use sf_ai::{PerceptTarget, Pin};
use sf_combat_bevy::npc::{NpcEngage, NpcLook, NpcSteer};
use sf_controller_bevy::Dormant;
use sf_coords::WorldPos;
use sf_nav::{Goal, NavError, PathPriority, PathQuery, PolyFlags, RequestId};
use sf_nav_bevy::{NavCorridor, NavQueries, NavSystems};
use sf_rpg::rules::DialogueTick;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::Location;

use crate::alloc::AiPin;
use crate::barks::{BarkCue, BarkUrgency, FLEE, cue};
use crate::body::{AiBody, loco};
use crate::combat::{AiFleeRequest, AiHostilities, answer_hits, decide_combat};
use crate::perception::AiAwareness;
use crate::rest::CombatStage;
use crate::sight::AiPerceptClock;
use crate::{AiActor, AiEngaged, AiFighterConfig};

/// The shared metadata: gameplay, live, a guess until played.
const fn gp<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

pub const ENABLED: Def<bool> = gp(def!(bool "ai.flight.enabled" = false)
    .help("Off: an NPC whose temperament flees stands where it was struck instead of running away"));
pub const FLEE_M: Def<f32> = gp(def!(float "ai.morale.flee_m" = 30.0)
    .range(5.0, 200.0)
    .unit(Unit::Meters)
    .help("A fleeing NPC runs to the nearest place at least this far from the threat; struck from farther off than this, at least this much farther still"));
pub const REPLAN_M: Def<f32> = gp(def!(float "ai.morale.replan_m" = 5.0)
    .range(0.5, 50.0)
    .unit(Unit::Meters)
    .help("A fleeing NPC picks a new way when the threat moved this far since it last picked one"));
pub const CLEAR_M: Def<f32> = gp(def!(float "ai.morale.clear_m" = 2.0)
    .range(0.0, 20.0)
    .unit(Unit::Meters)
    .help("A fleeing NPC never takes a way that leads past the threat nearer than this; with no other way it stands cornered"));
pub const NEARER_M: Def<f32> = gp(def!(float "ai.morale.nearer_m" = 5.0)
    .range(0.0, 50.0)
    .unit(Unit::Meters)
    .help("A fleeing NPC never takes a way that comes more than this nearer to the threat than it stands"));
pub const RALLY_M: Def<f32> = gp(def!(float "ai.morale.rally_m" = 20.0)
    .range(1.0, 200.0)
    .unit(Unit::Meters)
    .help("A fleeing NPC calms down only farther than this from where it last knew the threat"));
pub const RALLY_S: Def<f32> = gp(def!(float "ai.morale.rally_s" = 5.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Sim seconds without seeing or hearing the threat, standing out of its reach, before a fleeing NPC goes home"));
pub const GIVE_UP_S: Def<f32> = gp(def!(float "ai.morale.give_up_s" = 30.0)
    .range(1.0, 600.0)
    .unit(Unit::Seconds)
    .help("Sim seconds after the last blow when a fleeing NPC goes home, unless the threat still chases it"));
pub const HURRY: Def<f32> = gp(def!(float "ai.morale.hurry" = 2.5)
    .range(1.0, 4.0)
    .help("A fleeing walker's speed as a multiple of its walk"));

/// This module's tunables (the game's catalog lists them).
pub const FLIGHT_TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &FLEE_M, &REPLAN_M, &CLEAR_M, &NEARER_M, &RALLY_M, &RALLY_S, &GIVE_UP_S, &HURRY];

/// The values of [`FLIGHT_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiFlightConfig {
    pub enabled: bool,
    pub flee_m: f32,
    pub replan_m: f32,
    pub clear_m: f32,
    pub nearer_m: f32,
    pub rally_m: f32,
    pub rally_s: f32,
    pub give_up_s: f32,
    pub hurry: f32,
}

impl Default for AiFlightConfig {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            flee_m: FLEE_M.default_value(),
            replan_m: REPLAN_M.default_value(),
            clear_m: CLEAR_M.default_value(),
            nearer_m: NEARER_M.default_value(),
            rally_m: RALLY_M.default_value(),
            rally_s: RALLY_S.default_value(),
            give_up_s: GIVE_UP_S.default_value(),
            hurry: HURRY.default_value(),
        }
    }
}

/// An actor getting away from someone (module docs).
#[derive(Component, Clone, Debug, PartialEq)]
pub struct AiFlight {
    /// Who it runs from.
    pub from: PerceptTarget,
    /// Where it last knew them (feet).
    pub threat_at: WorldPos,
    /// Where it was and how it faced (yaw) when it ran.
    pub home: (WorldPos, f32),
    /// The points still ahead; empty: none found yet, or at the end.
    pub way: Vec<WorldPos>,
    /// It is safe: the host walks it home and takes the component off.
    pub over: bool,
    /// The perception tick of the last blow.
    struck: u64,
    /// The perception tick it came to stand on, while it stands.
    stood: Option<u64>,
    /// Where the threat was when the way was asked for.
    planned: Option<WorldPos>,
    /// The way of the last blow has not come yet.
    fresh: bool,
    /// Struck from afar: how much farther from the threat than it stood the place last asked for is; 0: none asked yet.
    farther: f32,
    request: Option<RequestId>,
}

impl AiFlight {
    /// A flight that starts at perception tick `now`, with no way yet.
    #[must_use]
    pub fn begin(from: PerceptTarget, threat_at: WorldPos, home: (WorldPos, f32), now: u64) -> Self {
        Self { from, threat_at, home, way: Vec::new(), over: false, struck: now, stood: None, planned: None, fresh: true, farther: 0.0, request: None }
    }

    /// The point to run to next; `None`: stand and face [`Self::threat_at`].
    #[must_use]
    pub fn next(&self) -> Option<WorldPos> {
        self.way.first().copied()
    }

    /// The end of the way, for a host that paths there itself.
    #[must_use]
    pub fn refuge(&self) -> Option<WorldPos> {
        self.way.last().copied()
    }

    /// Whether it asked for a way that has not come yet.
    #[must_use]
    pub fn waits_for_a_way(&self) -> bool {
        self.request.is_some()
    }

    /// Whether it is running from `target` right now.
    #[must_use]
    pub fn flees(&self, target: PerceptTarget) -> bool {
        !self.over && self.from == target
    }
}

/// Adds the steps and the tunables (called by [`crate::AiConcernPlugin`] after the combat drive).
pub(crate) fn add(app: &mut App) {
    type C = AiFlightConfig;
    app.init_resource::<AiFlightConfig>().add_systems(
        FixedUpdate,
        (start_flights.after(answer_hits).before(decide_combat), run_flights.after(decide_combat).before(NavSystems::Queries)).in_set(CombatStage),
    );
    app.add_observer(release).add_observer(sleep);
    let _ = app.add_tunable(&ENABLED).bind_resource(|c: &mut C, v| c.enabled = v);
    let _ = app.add_tunable(&FLEE_M).bind_resource(|c: &mut C, v| c.flee_m = v);
    let _ = app.add_tunable(&REPLAN_M).bind_resource(|c: &mut C, v| c.replan_m = v);
    let _ = app.add_tunable(&CLEAR_M).bind_resource(|c: &mut C, v| c.clear_m = v);
    let _ = app.add_tunable(&NEARER_M).bind_resource(|c: &mut C, v| c.nearer_m = v);
    let _ = app.add_tunable(&RALLY_M).bind_resource(|c: &mut C, v| c.rally_m = v);
    let _ = app.add_tunable(&RALLY_S).bind_resource(|c: &mut C, v| c.rally_s = v);
    let _ = app.add_tunable(&GIVE_UP_S).bind_resource(|c: &mut C, v| c.give_up_s = v);
    let _ = app.add_tunable(&HURRY).bind_resource(|c: &mut C, v| c.hurry = v);
}

/// A flight that goes before it is over takes what it put on the actor with it (module docs, "Cut short").
fn release(removed: On<Remove<AiFlight>>, flights: Query<(&AiFlight, Option<&AiPin>, Has<AiEngaged>)>, queries: Option<ResMut<NavQueries>>, mut commands: Commands) {
    let Ok((flight, pin, engaged)) = flights.get(removed.entity) else { return };
    if flight.over {
        return;
    }
    if let (Some(id), Some(mut q)) = (flight.request, queries) {
        let _ = q.cancel(id);
    }
    let Ok(mut e) = commands.get_entity(removed.entity) else { return };
    if pin.is_some_and(|p| p.0 == Pin::Combat) {
        e.try_remove::<AiPin>();
    }
    if engaged {
        e.try_remove::<(NpcEngage, NpcSteer, NpcLook, AiEngaged)>();
    }
}

/// Nobody takes a sleeping actor's reply: it asks again awake.
fn sleep(added: On<Add<Dormant>>, mut flights: Query<&mut AiFlight>, queries: Option<ResMut<NavQueries>>) {
    let Ok(mut flight) = flights.get_mut(added.entity) else { return };
    if let Some(id) = flight.request.take() {
        flight.planned = None;
        if let Some(mut q) = queries {
            let _ = q.cancel(id);
        }
    }
}

/// [`AiFleeRequest`] to [`AiFlight`] (module docs, "Start").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub fn start_flights(
    cfg: Res<AiFlightConfig>,
    clock: Res<AiPerceptClock>,
    tick: Option<Res<DialogueTick>>,
    mut requests: MessageReader<AiFleeRequest>,
    mut actors: Query<(&AiAwareness, AiBody, Option<&mut AiFlight>), Without<Dormant>>,
    mut book: ResMut<AiHostilities>,
    mut cues: MessageWriter<BarkCue>,
    mut commands: Commands,
    mut started: Local<Vec<Entity>>,
) {
    if !cfg.enabled {
        requests.clear();
        return;
    }
    started.clear();
    let now = clock.clock().tick;
    for r in requests.read() {
        let Ok((meter, body, flight)) = actors.get_mut(r.victim) else { continue };
        let Some(from) = r.from else { continue };
        let Some(threat_at) = meter.0.get(from).map(|a| a.last_seen.pos).or(r.at) else { continue };
        if book.hostile(r.actor, from) {
            let _ = book.entry(r.actor).drop_target(from);
        }
        let body = loco(body);
        let home = match flight {
            Some(mut f) if !f.over => {
                (f.from, f.threat_at, f.struck, f.stood, f.planned, f.fresh, f.farther) = (from, threat_at, now, None, None, true, 0.0);
                continue;
            }
            Some(f) => f.home,
            None => (body.position, body.motion.yaw),
        };
        if started.contains(&r.victim) {
            continue;
        }
        started.push(r.victim);
        cues.write(cue(r.actor, FLEE, BarkUrgency::Combat, None, tick.as_deref().copied().unwrap_or_default()));
        commands.entity(r.victim).insert(AiFlight::begin(from, threat_at, home, now));
    }
}

/// Every flight's way and its end (module docs, "Where to", "Over").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn run_flights(
    cfg: Res<AiFlightConfig>,
    fighter: Res<AiFighterConfig>,
    clock: Res<AiPerceptClock>,
    mut queries: Option<ResMut<NavQueries>>,
    mut actors: Query<(Entity, &AiActor, &mut AiAwareness, AiBody, &mut AiFlight, Option<&NavCorridor>, Option<&AiPin>), Without<Dormant>>,
    mut commands: Commands,
) {
    let now = clock.clock();
    #[allow(clippy::cast_precision_loss)] // ticks of one flight
    let since = |t: u64| now.tick.saturating_sub(t) as f32 * now.tick_s;
    for (entity, actor, mut meter, body, mut flight, nav, pin) in &mut actors {
        if flight.over {
            continue;
        }
        let flight = &mut *flight;
        let pos = loco(body).position;
        let seen = meter.0.get(flight.from).map(|a| (a.last_seen.tick, a.last_seen.pos));
        if let Some((_, at)) = seen {
            flight.threat_at = at;
        }
        // The farthest point reached: a walker's own corridor cuts the corners between them.
        if let Some(i) = flight.way.iter().rposition(|p| pos.delta_f32(*p).length() <= fighter.arrive_m) {
            flight.way.drain(..=i);
        }
        let standing = flight.way.is_empty() && flight.request.is_none() && flight.planned.is_some();
        flight.stood = if standing { flight.stood.or(Some(now.tick)) } else { None };

        let safe = flight.stood.is_some_and(|stood| {
            pos.delta_f32(flight.threat_at).length() > cfg.rally_m && since(stood.max(seen.map_or(0, |s| s.0))) >= cfg.rally_s
        });
        // At its heels, with somewhere to run: no clock ends that. A stand that lasts is a corner.
        let chased = flight.planned.is_some()
            && flight.stood.is_none_or(|stood| since(stood) < cfg.rally_s)
            && pos.delta_f32(flight.threat_at).length() <= cfg.rally_m
            && seen.is_some_and(|(t, _)| since(t) < cfg.rally_s);
        if safe || (since(flight.struck) >= cfg.give_up_s && !chased) || !cfg.enabled {
            if let (Some(id), Some(q)) = (flight.request.take(), queries.as_deref_mut()) {
                let _ = q.cancel(id);
            }
            flight.way.clear();
            flight.over = true;
            let _ = meter.0.forget(flight.from);
            if pin.is_some_and(|p| p.0 == Pin::Combat) {
                commands.entity(entity).remove::<AiPin>();
            }
            continue;
        }
        if pin.is_none() {
            commands.entity(entity).insert(AiPin(Pin::Combat));
        }
        if let (Some(q), Some(nav)) = (queries.as_deref_mut(), nav) {
            plan(flight, &cfg, q, nav, actor, pos);
        }
    }
}

/// Takes a published way and asks for a new one when the threat moved (module docs, "Where to").
fn plan(flight: &mut AiFlight, cfg: &AiFlightConfig, q: &mut NavQueries, nav: &NavCorridor, actor: &AiActor, pos: WorldPos) {
    if let Some(id) = flight.request {
        if let Some(reply) = q.take(id) {
            flight.request = None;
            if matches!(reply.result, Err(NavError::MeshChanged)) {
                // A tile was replaced under the search, which says nothing about the way: ask for the same again.
                flight.planned = None;
                return;
            }
            // Struck again since it asked: that blow's way is still to come.
            flight.fresh &= flight.planned.is_none();
            // No way at all: it stands until the threat moves.
            flight.way = reply.result.map(|r| r.waypoints.into_iter().map(|l| l.pos).collect()).unwrap_or_default();
            if leads_at(pos, &flight.way, flight.threat_at, cfg) {
                flight.way.clear();
                // As far as asked lies only behind the threat: less far may still lie on this side.
                if !flight.fresh && flight.farther > cfg.replan_m {
                    (flight.planned, flight.fresh, flight.farther) = (None, true, (0.5 * flight.farther).max(cfg.replan_m));
                }
            }
        } else if q.is_pending(id) {
            return;
        } else {
            // The corridor dropped every request of this actor (a replan of its own): ask again.
            flight.request = None;
            flight.planned = None;
        }
    }
    let moved = flight.planned.is_none_or(|p| p.delta_f32(flight.threat_at).length() >= cfg.replan_m);
    let away = pos.delta_f32(flight.threat_at).length();
    let near = flight.planned.is_none() || away < cfg.flee_m;
    if !moved || !near {
        return;
    }
    // Struck from beyond `flee_m`, they stand far enough already; any place that much farther from the threat is at least
    // `flee_m` from here. Nearer, more than `flee_m` could leave only a place behind the threat, which is no way.
    flight.farther = match flight.farther {
        _ if !flight.fresh || away < cfg.flee_m => 0.0,
        0.0 => cfg.flee_m,
        less => less,
    };
    let min_dist = if flight.farther > 0.0 { away + flight.farther } else { cfg.flee_m };
    let ws = &nav.worldspace;
    let goal = Goal::Away { from: Location::new(ws.clone(), flight.threat_at), min_dist };
    // No links: a fighter is steered straight from one point of the way to the next, over a ledge too.
    let query = PathQuery::new(nav.class, Location::new(ws.clone(), pos), goal, nav.filter.clone().excluding(PolyFlags::LINK));
    flight.request = Some(q.request(actor.0, query, PathPriority::Combat));
    flight.planned = Some(flight.threat_at);
}

/// Whether the way from `pos` leads at `threat`: past it nearer than `clear_m`, and nearer than half of what lies between them
/// now (who stands right beside the threat may still slip off), or more than `nearer_m` nearer than `pos` is.
fn leads_at(pos: WorldPos, way: &[WorldPos], threat: WorldPos, cfg: &AiFlightConfig) -> bool {
    let away = pos.delta_f32(threat).length();
    let near = cfg.clear_m.min(0.5 * away).max(away - cfg.nearer_m);
    std::iter::once(&pos).chain(way).zip(way).any(|(a, b)| {
        let (leg, to) = (a.delta_f32(*b), a.delta_f32(threat));
        let t = (to.dot(leg) / leg.length_squared().max(f32::EPSILON)).clamp(0.0, 1.0);
        (to - leg * t).length() < near
    })
}
