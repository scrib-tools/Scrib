//! Cover for fighters that shoot (row `ranged-cover`; docs/specs/ranged-cover.md): [`sf_ai::cover`] on the bodies, the navmesh and
//! the ground probe.
//!
//! - **Who**: a fighter (an action character) with a [`Launcher`], in an `Engage` fight, whose style the host named
//!   ([`AiUsesCover`], a row of [`AiCoverStyles`]). It carries an [`AiCover`] for as long as that holds; its fight, its launcher, its
//!   life or the switch gone, so are its place, its way and what this module wrote on it.
//! - **On its way** it follows its [`NavCorridor`], looking where it runs; the last steps, and every step between its hide and the
//!   place beside it, it walks sideways with its face to the foe and brakes to a stand. [`crate::fighter`] keeps it engaged and leaves its steer alone,
//!   [`crate::chase`] leaves it its corridor.
//! - **It loses its foe** (`Search`): its cover stays, with the foe where it was last seen; it comes out, looks there, and without a
//!   sight lets the place go and searches like anybody. A search begins no cover.
//! - **Its shots** are combat's own: it only holds its fire ([`HoldsFire`]) on its way and while nobody sees it, and goes back when
//!   the brain says its shot left.
//! - **Order**: after [`engage_fighters`], before [`chase_targets`]. Nobody who may use cover shoots at anybody: nothing runs.
//! - Not saved: a load searches again.
//! - **Tunables** ([`COVER_TUNABLES`]), bound to [`AiCoverConfig`] by [`crate::AiConcernPlugin`].

use std::collections::HashMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_action::Tick;
use sf_action_bevy::{ActionBody, ActionCharacter, Operated};
use sf_ai::{CombatMethod, CoverAsk, CoverConfig, CoverDesk, CoverPhase, CoverPlace, CoverRun, CoverSeen, CoverStyleId, CoverStyles, CoverWorld, PerceptTarget};
use sf_combat_bevy::Combatant;
use sf_combat_bevy::npc::{NpcBrain, NpcLook, NpcSteer};
use sf_combat_bevy::npc_shot::{HoldsFire, Launcher};
use sf_controller::{ArrivalParams, Gait, GroundProbe, LocomotionIntent, ProbeQuery};
use sf_controller_bevy::{Dormant, Held};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{AgentClassId, NavBackend, PolyFlags, QueryFilter};
use sf_nav_bevy::{NavBody, NavCorridor, NavSystems};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{Location, WorldspaceId};

use crate::chase::{Ways, chase_targets};
use crate::fighter::{engage_fighters, stick_of};
use crate::link_cross::LentBody;
use crate::sight::AiPerceptClock;
use crate::{AiActor, AiCombat, AiDamaged, AiFlight, AiObserver, Perceivable};

/// The shared metadata: gameplay, live, a guess until played.
const fn gp<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

const fn meters(d: Def<f32>) -> Def<f32> {
    gp(d).unit(Unit::Meters)
}

const fn seconds(d: Def<f32>) -> Def<f32> {
    gp(d).unit(Unit::Seconds)
}

// tunables: const (where the numbers below come from; the links are in the spec)
const HL2: Source = Source::Reference("Half-Life 2, ai_tacticalservices.cpp and ai_behavior_standoff.cpp");
// tunables: const (as above)
const FEAR: Source = Source::Reference("F.E.A.R., AINode.cpp");

// spec: superfargoth/docs/specs/ranged-cover.md
pub const ENABLED: Def<bool> = gp(def!(bool "ai.cover.enabled" = false).help("Off: a fighter that shoots stands in the open, as without cover"));
pub const NEAR_M: Def<f32> =
    meters(def!(float "ai.cover.near_m" = 5.0).range(1.0, 30.0).help("A shooter first looks for a place to hide this far from it (Half-Life 2: 4.6 m)")).source(HL2);
pub const FAR_M: Def<f32> =
    meters(def!(float "ai.cover.far_m" = 12.0).range(2.0, 60.0).help("With no place nearer, a shooter looks this far from it (Half-Life 2: 12.2 m)")).source(HL2);
pub const CANDIDATES: Def<i64> = gp(def!(int "ai.cover.candidates" = 24).range(3, 128).help("Places tried round a shooter, near ones and again far ones"));
pub const RAYS_PER_TICK: Def<i64> =
    gp(def!(int "ai.cover.rays_per_tick" = 8).range(1, 256).help("Rays the search for places casts a tick, over all shooters; more finds one sooner"));
pub const NEARER: Def<f32> = gp(def!(float "ai.cover.nearer" = 1.22)
    .range(1.0, 10.0)
    .help("How many times as near the foe as it stands a shooter goes for a place (Half-Life 2: 1.22)")).source(HL2);
pub const SIDE_M: Def<f32> =
    meters(def!(float "ai.cover.side_m" = 0.9).range(0.3, 3.0).help("How far to the side a shooter steps from where it hides to where it shoots from"));
pub const SIDE_STEPS: Def<i64> = gp(def!(int "ai.cover.side_steps" = 3)
    .range(1, 10)
    .help("How many such steps the search goes along behind a wall to find the end of it"));
pub const TOWARD_M: Def<f32> = meters(def!(float "ai.cover.toward_m" = 4.0)
    .range(0.0, 50.0)
    .help("A place in the direction of the foe counts as this much farther than one beside or behind the shooter"));
pub const CROWD_M: Def<f32> =
    meters(def!(float "ai.cover.crowd_m" = 3.0).range(0.0, 30.0).help("A place nearer than this to another shooter's counts as that much farther"));
pub const SPACING_M: Def<f32> = meters(def!(float "ai.cover.spacing_m" = 1.5).range(0.5, 10.0).help("How far apart the places of two shooters are"));
pub const CLOSED_S: Def<f32> =
    seconds(def!(float "ai.cover.closed_s" = 10.0).range(0.0, 120.0).help("How long nobody takes a place somebody was driven out of (F.E.A.R.: 10 s)")).source(FEAR);
pub const RECHECK_S: Def<f32> = seconds(def!(float "ai.cover.recheck_s" = 0.5)
    .range(0.05, 10.0)
    .help("Between two looks whether the foe sees a shooter's hiding place; two in a row drive it out"));
pub const SETTLE_S: Def<f32> =
    seconds(def!(float "ai.cover.settle_s" = 2.0).range(0.0, 30.0).help("Being seen or struck drives a shooter out only after this long in its place (F.E.A.R.: 2 s)")).source(FEAR);
pub const STAY_MIN_S: Def<f32> =
    seconds(def!(float "ai.cover.stay_min_s" = 8.0).range(0.0, 300.0).help("The least time before a shooter looks for a better place than its own (Half-Life 2: 8 s)")).source(HL2);
pub const STAY_MAX_S: Def<f32> =
    seconds(def!(float "ai.cover.stay_max_s" = 16.0).range(0.0, 300.0).help("The most time before a shooter looks for a better place than its own (Half-Life 2: 16 s)")).source(HL2);
pub const BETTER: Def<f32> =
    gp(def!(float "ai.cover.better" = 0.2).range(0.0, 1.0).unit(Unit::Ratio).help("By what share another place must be better before a shooter moves there"));
pub const RETRY_S: Def<f32> =
    seconds(def!(float "ai.cover.retry_s" = 4.0).range(0.1, 60.0).help("A shooter that found no place looks again after this long, its foe or itself elsewhere by then"));
pub const OUT_MIN_S: Def<f32> =
    seconds(def!(float "ai.cover.out_min_s" = 1.0).range(0.0, 30.0).help("A shooter that came out stands there at least this long, however soon its shot left"));
pub const GO_MAX_S: Def<f32> =
    seconds(def!(float "ai.cover.go_max_s" = 5.0).range(0.5, 60.0).help("A shooter not at its place after this long gives it up: the way leads round a house"));

/// This module's tunables (the game's catalog lists them).
pub const COVER_TUNABLES: &[&dyn AnyDef] = &[
    &ENABLED, &NEAR_M, &FAR_M, &CANDIDATES, &RAYS_PER_TICK, &NEARER, &SIDE_M, &SIDE_STEPS, &TOWARD_M, &CROWD_M, &SPACING_M, &CLOSED_S, &RECHECK_S,
    &SETTLE_S, &STAY_MIN_S, &STAY_MAX_S, &BETTER, &RETRY_S, &OUT_MIN_S, &GO_MAX_S,
];

/// The values of [`COVER_TUNABLES`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct AiCoverConfig {
    pub enabled: bool,
    pub cover: CoverConfig,
}

/// A count from the store, never negative.
fn count(v: i64) -> u32 {
    u32::try_from(v).unwrap_or_default()
}

impl Default for AiCoverConfig {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            cover: CoverConfig {
                near_m: NEAR_M.default_value(),
                far_m: FAR_M.default_value(),
                candidates: count(CANDIDATES.default_value()),
                rays_per_tick: count(RAYS_PER_TICK.default_value()),
                nearer: NEARER.default_value(),
                side_m: SIDE_M.default_value(),
                side_steps: count(SIDE_STEPS.default_value()),
                toward_m: TOWARD_M.default_value(),
                crowd_m: CROWD_M.default_value(),
                spacing_m: SPACING_M.default_value(),
                closed_s: CLOSED_S.default_value(),
                recheck_s: RECHECK_S.default_value(),
                settle_s: SETTLE_S.default_value(),
                stay_s: (STAY_MIN_S.default_value(), STAY_MAX_S.default_value()),
                better: BETTER.default_value(),
                retry_s: RETRY_S.default_value(),
                out_min_s: OUT_MIN_S.default_value(),
                go_max_s: GO_MAX_S.default_value(),
            },
        }
    }
}

/// The loaded styles ([`crate::load_concern_feeds`]); empty: nobody uses cover.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct AiCoverStyles(pub CoverStyles);

/// The host's word how this actor uses cover, picked from [`AiCoverStyles`]; without it, never.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiUsesCover(pub CoverStyleId);

/// Everybody's places and the one search ([`CoverDesk`]).
#[derive(Resource, Clone, Debug, Default)]
pub struct AiCoverDesk(pub CoverDesk);

/// A fighter that may use cover, in a fight (module docs).
#[derive(Component, Clone, Debug)]
pub struct AiCover {
    who: ActorKey,
    run: CoverRun,
    /// The goal its corridor was given.
    asked: Option<WorldPos>,
    /// The [`NpcLook`] is this module's.
    looks: bool,
    /// The tick of combat its last shot left on, and the one here.
    left: Option<Tick>,
    shot: Option<u64>,
}

impl AiCover {
    #[must_use]
    pub fn phase(&self) -> CoverPhase {
        self.run.phase()
    }

    #[must_use]
    pub fn place(&self) -> Option<CoverPlace> {
        self.run.place()
    }

    /// Whether it says where the fighter goes and stands; else the fight does.
    #[must_use]
    pub fn steers(&self) -> bool {
        self.run.goal().is_some()
    }

    fn drop_way(&mut self, nav: &mut NavCorridor) {
        if let Some(at) = self.asked.take()
            && nav.goal.as_ref().is_some_and(|g| g.pos == at)
        {
            nav.clear_goal();
        }
    }
}

/// Adds the system, its resources and the tunables (called by [`crate::AiConcernPlugin`]).
pub(crate) fn add<G: GroundProbe + Resource>(app: &mut App) {
    type C = AiCoverConfig;
    app.init_resource::<C>().init_resource::<AiCoverStyles>().init_resource::<AiCoverDesk>().add_systems(
        FixedUpdate,
        take_cover::<G>.in_set(NavSystems::Corridor).after(engage_fighters).before(chase_targets).run_if(crate::rest::cover_awake),
    );
    app.add_observer(release).add_observer(sleep);
    let _ = app.add_tunable(&ENABLED).bind_resource(|c: &mut C, v| c.enabled = v);
    let _ = app.add_tunable(&NEAR_M).bind_resource(|c: &mut C, v| c.cover.near_m = v);
    let _ = app.add_tunable(&FAR_M).bind_resource(|c: &mut C, v| c.cover.far_m = v);
    let _ = app.add_tunable(&CANDIDATES).bind_resource(|c: &mut C, v| c.cover.candidates = count(v));
    let _ = app.add_tunable(&RAYS_PER_TICK).bind_resource(|c: &mut C, v| c.cover.rays_per_tick = count(v));
    let _ = app.add_tunable(&NEARER).bind_resource(|c: &mut C, v| c.cover.nearer = v);
    let _ = app.add_tunable(&SIDE_M).bind_resource(|c: &mut C, v| c.cover.side_m = v);
    let _ = app.add_tunable(&SIDE_STEPS).bind_resource(|c: &mut C, v| c.cover.side_steps = count(v));
    let _ = app.add_tunable(&TOWARD_M).bind_resource(|c: &mut C, v| c.cover.toward_m = v);
    let _ = app.add_tunable(&CROWD_M).bind_resource(|c: &mut C, v| c.cover.crowd_m = v);
    let _ = app.add_tunable(&SPACING_M).bind_resource(|c: &mut C, v| c.cover.spacing_m = v);
    let _ = app.add_tunable(&CLOSED_S).bind_resource(|c: &mut C, v| c.cover.closed_s = v);
    let _ = app.add_tunable(&RECHECK_S).bind_resource(|c: &mut C, v| c.cover.recheck_s = v);
    let _ = app.add_tunable(&SETTLE_S).bind_resource(|c: &mut C, v| c.cover.settle_s = v);
    let _ = app.add_tunable(&STAY_MIN_S).bind_resource(|c: &mut C, v| c.cover.stay_s.0 = v);
    let _ = app.add_tunable(&STAY_MAX_S).bind_resource(|c: &mut C, v| c.cover.stay_s.1 = v);
    let _ = app.add_tunable(&BETTER).bind_resource(|c: &mut C, v| c.cover.better = v);
    let _ = app.add_tunable(&RETRY_S).bind_resource(|c: &mut C, v| c.cover.retry_s = v);
    let _ = app.add_tunable(&OUT_MIN_S).bind_resource(|c: &mut C, v| c.cover.out_min_s = v);
    let _ = app.add_tunable(&GO_MAX_S).bind_resource(|c: &mut C, v| c.cover.go_max_s = v);
}

/// Whoever goes out of it takes its claim, its way and what this module wrote along.
fn release(removed: On<Remove<AiCover>>, mut covers: Query<(&mut AiCover, Option<&mut NavCorridor>)>, mut desk: ResMut<AiCoverDesk>, mut commands: Commands) {
    let Ok((mut cover, nav)) = covers.get_mut(removed.entity) else { return };
    desk.0.drop_out(cover.who);
    if let Some(mut nav) = nav {
        cover.drop_way(&mut nav);
    }
    let Ok(mut e) = commands.get_entity(removed.entity) else { return };
    e.try_remove::<HoldsFire>();
    if cover.looks {
        e.try_remove::<NpcLook>();
    }
}

/// Nobody hides asleep: its place is free.
fn sleep(added: On<Add<Dormant>>, covers: Query<(), With<AiCover>>, mut commands: Commands) {
    if covers.contains(added.entity) {
        commands.entity(added.entity).try_remove::<AiCover>();
    }
}

/// Whom somebody shoots at: feet, and over them the eyes and the middle a shot is aimed at, m.
#[derive(Clone, Copy)]
struct Foe {
    feet: WorldPos,
    eye_m: f32,
    core_m: f32,
}

impl Foe {
    fn of(body: &ActionBody, combatant: Option<&Combatant>, eye_m: f32) -> Self {
        let core_m = combatant.map_or(body.params.height / 2.0, |c| c.fighter.hurt.core(Vec3::ZERO, 0.0).y);
        Self { feet: body.loco.position, eye_m, core_m }
    }
}

/// A fighter that waits for a search, and what its body walks and shoots with.
struct Searcher {
    ask: CoverAsk,
    entity: Entity,
    class: AgentClassId,
    space: WorldspaceId,
    filter: QueryFilter,
    shot_radius: f32,
}

/// How near a candidate the navmesh must be, half extents, m.
// tunables: const (a candidate is a direction to look in: half the way to its neighbour on the ring)
const ON_MESH: Vec3 = Vec3::new(1.0, 2.0, 1.0);

/// How near its end a ray along the navmesh must get to count as there, m.
// tunables: const (rounding of a ray that ends on the mesh's edge; far below a body's width)
const RAY_END_M: f32 = 0.1;

/// Goes the last way to its place sideways instead of running, m.
// tunables: const (two steps: turning round for less takes longer than it saves)
const STRAFE_M: f32 = 2.0;

/// The last steps to `goal`: a walk that brakes as the body's own mover does ([`ArrivalParams::speed`]), so it comes to rest there. A run
/// that eases off with the distance goes on past it and sways to and fro.
fn step_to(character: &ActionCharacter, body: &ActionBody, goal: WorldPos) -> NpcSteer {
    let to = body.loco.position.delta_f32(goal).with_y(0.0);
    let (dist, way) = (to.length(), to.normalize_or_zero());
    let (motion, mover, p) = (&body.loco.motion, &body.params, &character.params);
    let speed = motion.velocity.dot(way).max(0.0);
    let coast = ArrivalParams::coast_distance(mover.springs.halflife_for(speed, 0.0), speed, motion.acceleration.dot(way));
    let cruise = p.gaits.get(Gait::Walk).forward * p.profile(character.state.mode.mode).speed_scale;
    let v = mover.arrival.speed(Gait::Walk, cruise, dist, coast).unwrap_or(0.0);
    NpcSteer { to: goal, gait: stick_of(character, &LocomotionIntent { desired_velocity: way * v, gait: Gait::Walk, ..LocomotionIntent::IDLE }) }
}

/// Where `from` leads straight on the mesh toward `to`: there, or `None`.
fn walk_on(mesh: &dyn NavBackend, s: (&WorldspaceId, AgentClassId, &QueryFilter), from: WorldPos, to: WorldPos) -> Option<WorldPos> {
    let start = mesh.nearest(&Location::new(s.0.clone(), from), s.1, ON_MESH, s.2)?;
    let end = mesh.raycast(&start, &Location::new(s.0.clone(), to), s.2).ok()?.end.pos;
    (end.delta_f32(to).with_y(0.0).length() <= RAY_END_M).then_some(end)
}

/// Whether nothing stands between `a` and `b`, for a ray `radius` thick.
fn flies(probe: &impl GroundProbe, a: WorldPos, b: WorldPos, radius: f32) -> bool {
    let d = a.delta_f32(b);
    let (len, dir) = (d.length(), d.normalize_or_zero());
    let ray = if radius > 0.0 { ProbeQuery::sphere(a, dir, len, radius) } else { ProbeQuery::ray(a, dir, len) };
    len <= f32::EPSILON || probe.probe_one(ray).is_none()
}

/// The search's world for the body whose turn it is.
struct Yard<'a, G> {
    mesh: &'a dyn NavBackend,
    probe: &'a G,
    searchers: &'a [Searcher],
    now: usize,
}

impl<G> Yard<'_, G> {
    fn walks(&self) -> (&WorldspaceId, AgentClassId, &QueryFilter) {
        let s = &self.searchers[self.now];
        (&s.space, s.class, &s.filter)
    }
}

impl<G: GroundProbe> CoverWorld for Yard<'_, G> {
    fn turn(&mut self, who: ActorKey) -> Option<CoverAsk> {
        self.now = self.searchers.iter().position(|s| s.ask.who == who)?;
        Some(self.searchers[self.now].ask)
    }

    fn stand(&mut self, at: WorldPos) -> Option<WorldPos> {
        let (space, class, filter) = self.walks();
        self.mesh.nearest(&Location::new(space.clone(), at), class, ON_MESH, filter).map(|p| p.loc.pos)
    }

    fn walk(&mut self, from: WorldPos, to: WorldPos) -> Option<WorldPos> {
        walk_on(self.mesh, self.walks(), from, to)
    }

    fn sees(&mut self, eye: WorldPos, at: WorldPos) -> bool {
        flies(self.probe, eye, at, 0.0)
    }

    fn shoots(&mut self, muzzle: WorldPos, at: WorldPos) -> bool {
        flies(self.probe, muzzle, at, self.searchers[self.now].shot_radius)
    }
}

type Shooters = (
    Entity,
    &'static AiActor,
    (Option<&'static AiCombat>, Option<&'static AiUsesCover>, Option<&'static mut AiCover>),
    (&'static ActionCharacter, &'static ActionBody, Option<&'static Combatant>, Option<&'static AiObserver>),
    (Option<&'static Launcher>, Option<&'static NpcBrain>),
    &'static mut NavCorridor,
    (Has<LentBody>, Has<NavBody>, Option<&'static AiFlight>, Has<Operated>),
    (Option<&'static NpcSteer>, Option<&'static NpcLook>, Has<HoldsFire>),
);

/// Every shooter's cover (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments, clippy::too_many_lines)] // system parameters
pub(crate) fn take_cover<G: GroundProbe + Resource>(
    (cfg, styles, clock): (Res<AiCoverConfig>, Res<AiCoverStyles>, Res<AiPerceptClock>),
    probe: Option<Res<G>>,
    mut ways: Ways,
    mut desk: ResMut<AiCoverDesk>,
    mut blows: MessageReader<AiDamaged>,
    mut shooters: Query<Shooters, (Or<(With<AiUsesCover>, With<AiCover>)>, Without<Dormant>, Without<Held>)>,
    perceivable: Query<(&Perceivable, &ActionBody, Option<&Combatant>)>,
    npcs: Query<(&AiActor, &ActionBody, Option<&Combatant>, Option<&AiObserver>)>,
    mut commands: Commands,
) {
    let desk = &mut desk.0;
    let clock = clock.clock();
    let struck: Vec<Entity> = blows.read().map(|b| b.victim).collect();
    let mut foes: HashMap<PerceptTarget, Foe> = HashMap::new();
    if cfg.enabled {
        foes.extend(npcs.iter().map(|(a, b, c, o)| (PerceptTarget::Actor(a.0), Foe::of(b, c, o.map_or(b.params.height, |o| o.eye_m)))));
        foes.extend(perceivable.iter().map(|(p, b, c)| (p.target, Foe::of(b, c, p.head_m))));
    }
    let mut searchers: Vec<Searcher> = Vec::new();
    let mut looked = 0;
    for (entity, actor, (fight, uses, cover), (character, body, combatant, observer), (launcher, brain), mut nav, busy, (steer, look, holds)) in &mut shooters {
        let (lent, walked, flight, operated) = busy;
        let own = !lent && !walked && flight.is_none_or(|f| f.over) && !combatant.is_some_and(|c| c.fighter.dead());
        let lost = fight.is_some_and(|f| f.method == CombatMethod::Search);
        let foe = fight.filter(|f| own && (f.method == CombatMethod::Engage || (lost && cover.is_some()))).and_then(|f| {
            let foe = *foes.get(&f.target.target)?;
            // Lost, it knows only where it last saw it.
            Some(if lost { Foe { feet: f.goal, ..foe } } else { foe })
        });
        let style = uses.and_then(|u| styles.0.get(u.0));
        let (Some(foe), Some(style), Some(launcher), Some(probe), true) = (foe, style, launcher, probe.as_deref(), ways.ready()) else {
            if cover.is_some() {
                commands.entity(entity).remove::<AiCover>();
            }
            continue;
        };
        let Some(mut cover) = cover else {
            let run = CoverRun::new(actor.0, *style, clock.tick);
            commands.entity(entity).insert(AiCover { who: actor.0, run, asked: None, looks: false, left: brain.and_then(|b| b.shot_left), shot: None });
            continue;
        };
        let cover = &mut *cover;
        let feet = body.loco.position;
        let last_shot = brain.and_then(|b| b.shot_left);
        if last_shot != cover.left {
            (cover.left, cover.shot) = (last_shot, Some(clock.tick));
        }
        let far_m = brain.map_or(0.0, |b| b.standing.iter().filter(|s| s.shoots).map(|s| s.far_m).fold(0.0, f32::max));
        let ask = CoverAsk {
            who: actor.0,
            feet,
            eye_m: observer.map_or(body.params.height, |o| o.eye_m),
            muzzle_m: launcher.muzzle_m,
            foe: foe.feet,
            foe_eye_m: foe.eye_m,
            foe_core_m: foe.core_m,
            band_m: (style.leave_m, far_m),
            held: cover.run.held(),
        };
        let hide_seen = cover.run.place().filter(|_| !lost && cover.run.looks(clock.tick)).map(|p| {
            ask.hides(p.hide).into_iter().any(|(eye, at)| {
                looked += 1;
                flies(probe, eye, at, 0.0)
            })
        });
        let seen = CoverSeen {
            feet,
            foe: foe.feet,
            hide_seen,
            struck: struck.contains(&entity),
            shooting: brain.is_some_and(|b| b.shot.is_some()),
            shot: cover.shot,
            no_way: cover.asked.is_some() && !nav.awaits_tiles() && (nav.failed.is_some() || nav.falls_short().is_some()),
            lost,
        };
        cover.run.step(&seen, &cfg.cover, clock, desk);
        if !desk.is_idle() && matches!(cover.run.phase(), CoverPhase::Seek | CoverPhase::Hidden) {
            let filter = nav.filter.clone().excluding(PolyFlags::LINK);
            searchers.push(Searcher { ask, entity, class: nav.class, space: nav.worldspace.clone(), filter, shot_radius: launcher.radius });
        }
        let mut e = commands.entity(entity);
        if cover.run.holds_fire() != holds {
            if holds { e.remove::<HoldsFire>() } else { e.insert(HoldsFire) };
        }
        let Some(goal) = cover.run.goal() else {
            cover.drop_way(&mut nav);
            if std::mem::take(&mut cover.looks) {
                e.remove::<NpcLook>();
            }
            continue;
        };
        if operated {
            continue;
        }
        let near = feet.delta_f32(goal).with_y(0.0).length() <= STRAFE_M;
        let straight = cover.run.phase() != CoverPhase::Go
            || (near && ways.mesh().is_some_and(|m| walk_on(m, (&nav.worldspace, nav.class, &nav.filter), feet, goal).is_some()));
        let (want, ahead) = if straight {
            cover.drop_way(&mut nav);
            (step_to(character, body, goal), None)
        } else {
            if cover.asked != Some(goal) {
                let to = Location::new(nav.worldspace.clone(), goal);
                nav.set_goal(to);
                cover.asked = Some(goal);
            }
            match ways.step(&mut nav, (character, body)).filter(|v| *v != Vec3::ZERO) {
                Some(v) => {
                    let ahead = feet.offset(v.with_y(0.0).normalize_or_zero());
                    (NpcSteer { to: ahead, gait: v.length().min(1.0) }, Some(NpcLook(ahead)))
                }
                None => (NpcSteer { to: feet, gait: 0.0 }, None),
            }
        };
        if steer != Some(&want) {
            e.insert(want);
        }
        // Without a look it faces its foe; one that lost it is engaged with nobody, and looks where it last saw it.
        let look_at = ahead.or_else(|| lost.then_some(NpcLook(foe.feet)));
        cover.looks = look_at.is_some();
        match look_at {
            Some(ahead) if look != Some(&ahead) => {
                e.insert(ahead);
            }
            None if look.is_some() => {
                e.remove::<NpcLook>();
            }
            _ => {}
        }
    }
    if desk.is_idle() {
        return;
    }
    let (Some(mesh), Some(probe)) = (ways.mesh(), probe.as_deref()) else { return };
    let mut answers = Vec::new();
    let mut yard = Yard { mesh, probe, searchers: &searchers, now: 0 };
    let rays = cfg.cover.rays_per_tick.saturating_sub(looked);
    desk.tick(&cfg.cover, clock.tick, rays, &mut yard, |who, answer| answers.push((who, answer)));
    for (who, answer) in answers {
        let Some(s) = searchers.iter().find(|s| s.ask.who == who) else { continue };
        if let Ok((_, _, (_, _, Some(mut cover)), ..)) = shooters.get_mut(s.entity) {
            cover.run.found(answer, &cfg.cover, clock);
        }
    }
}
