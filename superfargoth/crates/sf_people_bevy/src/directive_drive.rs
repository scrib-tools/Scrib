//! A person's stack of directives drives its body: each fixed tick [`drive_directives`] advances every [`AiActor`]'s
//! [`DirectiveStack`] on the game clock, under the game's rules ([`Routines::Policy`]), and carries out the one it serves.
//! What a game has beside the stack (a wander, records, locks, scripts) it hands in as [`Routines`].
//!
//! - **`StayNear`** (and `UseNear`, `Do`, whose hosts are elsewhere): the game's own routine runs around the home and radius
//!   ([`Stay`], [`Routines::retarget`]). The home is where the person stands when the directive first serves, not saved; a
//!   schedule's post, or a record's ([`Extras::posted`]), is the directive's own place with the placement's yaw. Somebody
//!   without a routine gets one ([`Routines::walker`]), unless it is [`Scripted`].
//! - **`GoTo(location)`**: the routine pauses ([`Part::Walk`] has the pose) and the body walks its [`NavCorridor`]. Done when
//!   the corridor arrives or after [`TRAVEL_FINISH_S`] within [`TRAVEL_END_TOLERANCE_M`] (in a crowd it may never arrive).
//!   Farther than [`TRAVEL_MAX_RANGE_M`] it is not walked, except a schedule's. A failed walk tries again after
//!   [`TRAVEL_RETRY_S`].
//! - **`Investigate(location)`**: walked as a `GoTo` in the same worldspace, then it stands there until the `Limit`.
//!   With an [`AiStandBefore`](sf_ai_bevy::body::AiStandBefore) it stands where it is and turns to that point.
//! - **An empty stack**: the person stands where it is ([`DirectiveDrive::stands`]).
//! - **A `GoTo` into another worldspace**: routed over the [`NavWorldGraph`] with the doors as this person finds them
//!   ([`Routines::door`]); the first leg runs as `MoveTo(depart)`, `Traverse`. It holds at the door while a player's view has
//!   either end ([`seen_at`]) and crosses the first tick both are unseen: an [`AiLinkCrossed`] the game moves the body
//!   for. A refused door fails the walk. Without a route the routine goes on. Counts: [`AiLinkStats`].
//! - **`Follow(who)`**: [`crate::follow`]; finished at its end point.
//! - **`Escort { who, to }`**: a `GoTo` without its range that stands while `who` is too far behind (`ai.escort.*`), done only
//!   with them near, never through a door.
//! - **A fighter** (an action body): without a fight of its own it goes on with a `Follow` or an `Escort` ([`AiWalks`]); a
//!   fight or a flight ([`AiFlight`]) stops that walk. Under any other directive its stack waits.
//! - **Others** (`Use`, `Fight`, `Custom`): their own hosts, or none; the routine runs on.
//!
//! A repeating directive comes back under a new id; the homes and the game's [`Extras`] move to it ([`Renewing`]).
//! While a reaction owns the body nothing is written (the stack still advances); then the walk starts again from there.
//! Somebody without a body ([`AiLogicalBody`]) is skipped: the far tier runs its stack.

use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use bevy_app::{App, FixedUpdate};
use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::*;
use bevy_ecs::system::{StaticSystemParam, SystemParam, SystemParamItem};
use bevy_log::debug;
use bevy_math::Vec3;
use bevy_time::prelude::*;
use sf_ai::{
    Directive, DirectiveDone, DirectiveEnd, DirectiveId, DirectiveKind, DirectiveSource, DirectiveStack, ExecConfig, ExecContext, ExecGait,
    GameTime, LinkCross, LinkInput, MoveOperatorIds, NavCommand, OperatorKind, Operators, StackEdit, StackPolicy, leg_operators,
    register_move_operators,
};
use sf_ai_bevy::body::AiBody;
use sf_ai_bevy::link_cross::LentBody;
use sf_ai_bevy::{
    AiActor, AiCombat, AiDirectives, AiExecSettings, AiFlight, AiLinkCrossed, AiLinkStats, AiLogicalBody, AiWalks, clear_corridor_goal,
    nav_move_state,
};
use sf_combat_bevy::npc::NpcEngage;
use sf_controller::LocomotionIntent;
use sf_controller_bevy::{Avoider, ControllerSystems, Dormant, MoveIntent, MoverMode};
use sf_coords::WorldPos;
use sf_ids::{ActorKey, GameClock};
use sf_interaction_bevy::sf_interaction::performer::{Channel, Channels};
use sf_nav::{DEFAULT_EXTENT, DoorState, RouteLeg, RouteRules, TraverseTimes};
use sf_nav_bevy::{NavBody, NavCorridor, NavDoorStates, NavMeshes, NavQueries, NavSystems, NavWorldGraph};
use sf_physics_bevy::body_block::BodySpace;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::{LinkId, Location, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;

use crate::Scripted;
use crate::follow::{self, Following, Leaders};
use crate::in_view::{AiViewer, InViewSettings, ViewRules, WorldView, body_radius_m, seen_at, views_in};
use crate::mesh_memo::{MeshMemo, MeshRevision};
use crate::performer::{Part, WalkerBody, ask_for, displace};
use crate::run_ops::{OpRunner, RunStep};
use crate::slot_use::{NoOrder, Routine};

/// [`drive_directives`]: after the navmesh published and the game's reactions, before the hosts and the corridor.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DirectiveSystems;

/// Runs the directives of a game's people on the fixed tick, with the `ai.travel.*` tunables. The game orders its own
/// routine after [`DirectiveSystems`], and [`follow::face_leaders`] after whatever writes the intent of who stands.
pub fn add<R: Routines>(app: &mut App) {
    add_travel_tunables(app);
    app.add_message::<AiLinkCrossed>().add_systems(
        FixedUpdate,
        drive_directives::<R>
            .in_set(sf_ai_bevy::AiThinkSystems)
            .in_set(DirectiveSystems)
            .in_set(ControllerSystems::Drive)
            .after(NavSystems::Publish)
            .before(NavSystems::Corridor),
    );
}

/// What a game has beside a person's stack of directives. `()`: nothing; its people are [`crate::Person`]s who stand where
/// no directive moves them, and open every door that is not locked.
pub trait Routines: Send + Sync + 'static {
    /// The rules of the stack: what a push goes under, what repeats.
    type Policy: StackPolicy + Default;
    /// What a person does under a [`Stay`] (a wander).
    type Walker: Routine;
    type Reaction: Reacts;
    /// What the game keeps by directive.
    type Extras: Extras;
    /// What a stack served before the tick, for [`Routines::ran`].
    type Served;
    /// Who asks for a door, as its lock sees them.
    type Opener;
    /// What the hooks read and write.
    type World: SystemParam + 'static;

    /// The worldspace the players are in before one is active.
    fn outside() -> Option<WorldspaceId> {
        None
    }

    fn operators(_: &SystemParamItem<'_, '_, Self::World>) -> MoveOperatorIds {
        register_move_operators(&mut Operators::default())
    }

    /// The feet and velocity of the player `who`; none: no player's key, or no body.
    fn player(_: &SystemParamItem<'_, '_, Self::World>, _who: ActorKey) -> Option<(WorldPos, Vec3)> {
        None
    }

    /// Where the follow `id` of `follower` ends, if somebody gave it an end.
    fn follow_end<'a>(_: &'a SystemParamItem<'_, '_, Self::World>, _follower: ActorKey, _id: DirectiveId) -> Option<&'a Location> {
        None
    }

    /// Whether `body` goes through doors into other worldspaces.
    fn opens_doors(_: &SystemParamItem<'_, '_, Self::World>, _body: Entity) -> bool {
        true
    }

    fn opener(_: &SystemParamItem<'_, '_, Self::World>, _body: Entity) -> Option<Self::Opener> {
        None
    }

    /// A door in `state` as the opener finds it (looked up on the first ask).
    fn door<'o>(
        _: &SystemParamItem<'_, '_, Self::World>,
        _link: LinkId,
        state: DoorState,
        _opener: &dyn Fn() -> Option<&'o Self::Opener>,
    ) -> DoorState
    where
        Self::Opener: 'o,
    {
        state
    }

    /// The walking speed of `body` by its record, m/s.
    fn walk_speed(_: &SystemParamItem<'_, '_, Self::World>, _body: Entity) -> Option<f32> {
        None
    }

    /// The routine of a `body` that has none, for `stay` in `space` at `speed` m/s.
    fn walker(
        _: &SystemParamItem<'_, '_, Self::World>,
        _body: Entity,
        _stay: &Stay,
        _extras: Option<&Self::Extras>,
        _space: &WorldspaceId,
        _speed: f32,
    ) -> Option<(Self::Walker, Avoider)> {
        None
    }

    /// Points the routine at `stay`, for a body that faces `yaw`; true if that changed something.
    fn retarget(_: &mut Self::Walker, _stay: &Stay, _extras: Option<&Self::Extras>, _yaw: f32) -> bool {
        false
    }

    fn served(stack: &DirectiveStack) -> Self::Served;

    /// After the tick: who ran with what, and what ended.
    fn ran(_: &mut SystemParamItem<'_, '_, Self::World>, _ran: &[(ActorKey, Self::Served)], _events: &[DirectiveDone]) {}
}

impl Routines for () {
    type Policy = sf_ai::ModernPolicy;
    type Walker = crate::Person;
    type Reaction = NoOrder;
    type Extras = NoExtras;
    type Served = ();
    type Opener = ();
    type World = ();

    fn served(_: &DirectiveStack) {}
}

/// What pre-empts the routine and may walk a body that has none.
pub trait Reacts: Component {
    fn walk_speed(&self) -> Option<f32>;
}

impl Reacts for NoOrder {
    fn walk_speed(&self) -> Option<f32> {
        match *self {}
    }
}

/// What a game keeps beside a stack, by directive id.
pub trait Extras: Component<Mutability = Mutable> {
    /// Moves what it keeps to the new ids (old, new).
    fn follow(&mut self, renewed: &[(DirectiveId, DirectiveId)]);
    /// Whether the record's directive `id` keeps its person at one fixed place.
    fn posted(&self, id: DirectiveId) -> bool;
    /// Where the follow `id` ends.
    fn follow_until(&self, id: DirectiveId) -> Option<&Location>;
}

/// A game that keeps nothing beside a stack.
#[derive(Component, Clone, Copy, Debug)]
pub enum NoExtras {}

impl Extras for NoExtras {
    fn follow(&mut self, _: &[(DirectiveId, DirectiveId)]) {
        match *self {}
    }
    fn posted(&self, _: DirectiveId) -> bool {
        match *self {}
    }
    fn follow_until(&self, _: DirectiveId) -> Option<&Location> {
        match *self {}
    }
}

/// Where a directive that moves nobody itself keeps a person.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stay {
    pub id: DirectiveId,
    pub home: WorldPos,
    /// The yaw at `home`.
    pub facing: f32,
    /// How far it may go from `home`, m.
    pub radius: f32,
}

/// A place and the engine yaw somebody faces there.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub at: Location,
    pub yaw: f32,
}

/// How far apart two notes of the same place may be, m.
// tunables: const (numeric noise: the same point through f32 offsets from different origins)
const SAME_SPOT_M: f32 = 0.01;

impl Spot {
    /// The yaw, if `at` is this place.
    pub fn yaw_at(&self, at: &Location) -> Option<f32> {
        let here = self.at.worldspace == at.worldspace && self.at.pos.delta_f32(at.pos).with_y(0.0).length() <= SAME_SPOT_M;
        here.then_some(self.yaw)
    }
}

/// The fixed place the served `d` keeps an actor in `space` at (module docs); `None`: where it first serves.
pub fn kept<'a, E: Extras>(d: &'a Directive, extras: Option<&E>, space: &WorldspaceId) -> Option<&'a Location> {
    let (DirectiveKind::StayNear { .. } | DirectiveKind::Do(_)) = &d.spec.kind else { return None };
    let (home, radius) = d.spec.kind.stay_near()?;
    let fixed = match d.spec.source {
        DirectiveSource::Schedule => true,
        DirectiveSource::Record => extras.is_some_and(|e| e.posted(d.id)),
        _ => false,
    };
    (fixed && radius <= 0.0 && home.worldspace == *space).then_some(home)
}

/// A game's [`StackPolicy`] that also notes each repeat's new id: pass it to the
/// stack's edits, then move what rides by id with [`Renewing::take`]'s pairs.
#[derive(Debug, Default)]
pub struct Renewing<P>(P, Mutex<Vec<(DirectiveId, DirectiveId)>>);

impl<P> Renewing<P> {
    /// The (old, new) id of every repeat since the last call, in the order they repeated.
    pub fn take(&self) -> Vec<(DirectiveId, DirectiveId)> {
        std::mem::take(&mut *self.1.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl<P: StackPolicy> StackPolicy for Renewing<P> {
    fn push(&self, stack: &mut StackEdit<'_>, d: Directive) {
        self.0.push(stack, d);
    }

    fn on_end(&self, stack: &mut StackEdit<'_>, ended: &Directive, end: DirectiveEnd) {
        let newest = stack.iter().map(|d| d.id).max();
        self.0.on_end(stack, ended, end);
        // A renewal's id is fresh: above every id already on the stack.
        if let Some(id) = stack.iter().map(|d| d.id).max().filter(|id| newest.is_none_or(|n| *id > n)) {
            self.1.lock().unwrap_or_else(PoisonError::into_inner).push((ended.id, id));
        }
    }
}

/// `ai.travel.end_tolerance_m`: [`TravelSettings::end_tolerance_m`].
pub const TRAVEL_END_TOLERANCE_M: Def<f32> = def!(float "ai.travel.end_tolerance_m" = 1.0)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("A GoTo is done once the actor stays this close (planar, minus half its height) for the finish time")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.travel.finish_s`: [`TravelSettings::finish_s`].
pub const TRAVEL_FINISH_S: Def<f32> = def!(float "ai.travel.finish_s" = 2.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Seconds within the end tolerance before a GoTo the corridor did not reach counts as done")
    .source(Source::Reference("OpenMW aitravel.cpp TRAVEL_FINISH_TIME"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.travel.max_range_m`: [`TravelSettings::max_range_m`].
pub const TRAVEL_MAX_RANGE_M: Def<f32> = def!(float "ai.travel.max_range_m" = 10_000.0)
    .range(0.0, 10_000.0)
    .unit(Unit::Meters)
    .help("A GoTo destination farther than this is not walked (the actor stands, the directive stays); the default is no limit in practice, a game sets its own")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.travel.retry_s`: [`TravelSettings::retry_s`].
pub const TRAVEL_RETRY_S: Def<f32> = def!(float "ai.travel.retry_s" = 2.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Seconds a GoTo whose walk failed (no path) stands before it tries again")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The `GoTo` executor's live values, bound from the `ai.travel.*` tunables.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct TravelSettings {
    pub end_tolerance_m: f32,
    pub finish_s: f32,
    pub max_range_m: f32,
    pub retry_s: f32,
}

impl Default for TravelSettings {
    fn default() -> Self {
        Self {
            end_tolerance_m: TRAVEL_END_TOLERANCE_M.default_value(),
            finish_s: TRAVEL_FINISH_S.default_value(),
            max_range_m: TRAVEL_MAX_RANGE_M.default_value(),
            retry_s: TRAVEL_RETRY_S.default_value(),
        }
    }
}

/// The travel tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&TRAVEL_END_TOLERANCE_M, &TRAVEL_FINISH_S, &TRAVEL_MAX_RANGE_M, &TRAVEL_RETRY_S];

/// Binds the `ai.travel.*` tunables to [`TravelSettings`].
fn add_travel_tunables(app: &mut App) {
    app.init_resource::<TravelSettings>();
    let _tol = app
        .add_tunable(&TRAVEL_END_TOLERANCE_M)
        .bind_resource(|s: &mut TravelSettings, v| s.end_tolerance_m = v);
    let _finish = app.add_tunable(&TRAVEL_FINISH_S).bind_resource(|s: &mut TravelSettings, v| s.finish_s = v);
    let _range = app.add_tunable(&TRAVEL_MAX_RANGE_M).bind_resource(|s: &mut TravelSettings, v| s.max_range_m = v);
    let _retry = app.add_tunable(&TRAVEL_RETRY_S).bind_resource(|s: &mut TravelSettings, v| s.retry_s = v);
}

/// The worldspace graph a cross-worldspace `GoTo` routes over (`AI12d`; each part optional) and
/// the players' views its door crossings wait out (`AI12e2`).
#[derive(SystemParam)]
pub struct GoToLinks<'w, 's> {
    graph: Option<Res<'w, NavWorldGraph>>,
    doors: Option<Res<'w, NavDoorStates>>,
    tunables: Option<Res<'w, sf_tunables_bevy::Tunables>>,
    viewers: Query<'w, 's, &'static AiViewer>,
    view_settings: Option<Res<'w, InViewSettings>>,
    active: Option<Res<'w, ActiveWorldspace>>,
    crossed: MessageWriter<'w, AiLinkCrossed>,
    stats: Option<ResMut<'w, AiLinkStats>>,
}

impl GoToLinks<'_, '_> {
    /// Adds one walk tick's link counts to [`AiLinkStats`] (`AI12g`), when the game keeps them.
    fn count(&mut self, tick: AiLinkStats) {
        if tick == AiLinkStats::default() {
            return;
        }
        if let Some(s) = self.stats.as_mut() {
            s.crossed = s.crossed.saturating_add(tick.crossed);
            s.held_seen = s.held_seen.saturating_add(tick.held_seen);
            s.refused = s.refused.saturating_add(tick.refused);
        }
    }

    /// The worldspace the players are in; before one is known the game's `outside`.
    fn active(&self, outside: Option<WorldspaceId>) -> Option<WorldspaceId> {
        self.active.as_ref().and_then(|a| a.0.clone()).or(outside)
    }

    /// This tick's views in `active` and the live view rules.
    fn views(&self, active: Option<&WorldspaceId>) -> (Vec<WorldView>, ViewRules) {
        let views = active.map_or_else(Vec::new, |ws| views_in(self.viewers.iter(), ws));
        (views, self.view_settings.as_ref().map_or_else(ViewRules::default, |s| s.rules))
    }

    /// The state of link `id` (`Closed` without `NavDoorStates`).
    fn door(&self, id: LinkId) -> DoorState {
        self.doors.as_ref().map_or(DoorState::Closed, |d| d.state(id))
    }

    /// The first leg of the route `from -> to` at `speed` (m/s), the doors as `door` has them (no
    /// other lock opened); `None`: no graph, no passable chain of links, or no link to take.
    fn first_leg(&self, from: &Location, to: &Location, speed: f32, door: &dyn Fn(LinkId) -> DoorState) -> Option<RouteLeg> {
        let graph = &self.graph.as_ref()?.0;
        let traverse = self.tunables.as_ref().map_or_else(TraverseTimes::default, |t| TraverseTimes::from_tunables(&t.0));
        let unlock = |_: LinkId| false;
        let rules = RouteRules { speed_mps: f64::from(speed), traverse, unlock: &unlock };
        graph.route(from, to, door, &rules)?.legs.into_iter().next()
    }
}

/// What an actor's directives did since spawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirectiveDriveStats {
    /// `GoTo` directives taken up.
    pub goto_started: u32,
    /// `Follow` directives that set off, and those that reached their end point.
    pub follow_started: u32,
    pub follow_finished: u32,
    /// `GoTo` directives finished (arrived).
    pub goto_finished: u32,
    /// `GoTo` walks that failed (no path, a refused door) and wait to retry.
    pub goto_failed_walks: u32,
    /// Door links a cross-worldspace `GoTo` crossed (`AI12d`; the body move is the host's, `AI12e2`).
    pub goto_crossings: u32,
    /// Times a `StayNear` re-targeted the wander (a home, radius or idle table it did not have).
    pub wander_retargets: u32,
    /// Walkers given to the actor by a `StayNear` (it spawned without one).
    pub walkers_given: u32,
    /// Times it asked the navmesh whether it stands on it, to walk to a place: once while it stands still ([`MeshMemo`]).
    pub navmesh_asked: u32,
}

/// The `GoTo` being served.
#[derive(Debug)]
struct GoTo {
    id: DirectiveId,
    goal: Location,
    /// A cross-worldspace goal's first leg (`AI12d`): the walk goes to its `depart` and traverses.
    leg: Option<RouteLeg>,
    runner: OpRunner,
    /// Whether `runner` holds the walk (false: start it, after `retry_left`).
    running: bool,
    /// Seconds spent within the end tolerance.
    near_s: f32,
    retry_left: f32,
    /// The running `Traverse` was held last tick because a player saw an end (`AI12g`: a hold
    /// counts once, on its first tick).
    held: bool,
    /// The travel range applies: false for a `Schedule` walk (`AI11f`).
    ranged: bool,
    /// What arriving does.
    on_arrival: OnArrival,
    /// The yaw it stands at before whom it came up to (`AiStandBefore`).
    facing: Option<f32>,
}

/// What a walk does at its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OnArrival {
    /// Finishes the directive (a `GoTo`, an `Escort`).
    Finish,
    /// Stands there until the directive's `Limit` ends it (an `Investigate`, `AI21b`).
    Stand,
}

/// An actor's directive executor state (module docs). Inserted with the stack's extras when the
/// stack is seeded.
#[derive(Component, Debug, Default)]
#[require(WalkerBody)]
pub struct DirectiveDrive {
    goto: Option<GoTo>,
    follow: Option<Following>,
    /// The last follow that set off, and its number among all that did ([`crate::follow::firsts`]).
    set_off: Option<(DirectiveId, u64)>,
    /// Where the content places the actor.
    placed: Option<Spot>,
    /// Each `StayNear`'s home and the yaw there, by directive id, noted when it first served (module docs).
    homes: Vec<(DirectiveId, WorldPos, f32)>,
    /// The stack is empty: the walker stands.
    stands: bool,
    /// The `Escort` being walked stands and waits for whom it leads.
    waits: bool,
    /// A cross-worldspace `GoTo` that found no route, and the seconds before it routes again.
    unrouted: Option<(DirectiveId, f32)>,
    /// What it last asked the navmesh about where it stands.
    mesh: MeshMemo,
    pub stats: DirectiveDriveStats,
}

impl DirectiveDrive {
    /// The drive of an actor placed at `spot`.
    pub fn placed(spot: Spot) -> Self {
        Self { placed: Some(spot), ..Self::default() }
    }

    /// Whether the actor has no directive left: its walker stands where it is (module docs).
    pub fn stands(&self) -> bool {
        self.stands
    }

    /// Drops the `GoTo` walk in progress: the next serve starts it again from where the actor
    /// stands (a tier-0 promotion placed the body).
    pub fn restart_walk(&mut self) {
        self.goto = None;
        self.follow = None;
    }

    /// The yaw it stands at before whom it came up to.
    pub fn faces(&self) -> Option<f32> {
        self.goto.as_ref().and_then(|g| g.facing)
    }

    /// The follow being served.
    pub fn following(&self) -> Option<&Following> {
        self.follow.as_ref()
    }

    /// The number of the follow `id` among those that set off, once it did.
    fn since(&self, id: DirectiveId) -> Option<u64> {
        self.set_off.filter(|(d, _)| *d == id).map(|(_, n)| n)
    }

    /// The first leg the `GoTo` in progress walks (`AI12d`; none: same worldspace or no `GoTo`).
    pub fn go_to_leg(&self) -> Option<&RouteLeg> {
        self.goto.as_ref().and_then(|g| g.leg.as_ref())
    }

    /// The link of the `Traverse` the `GoTo` in progress runs, if it runs one.
    pub fn go_to_traversing(&self) -> Option<(LinkId, sf_nav::LinkSide)> {
        self.goto.as_ref().and_then(|g| g.runner.active_link())
    }

    /// The home of the `StayNear` `id`, once it served.
    pub fn home(&self, id: DirectiveId) -> Option<WorldPos> {
        self.homes.iter().find(|(d, ..)| *d == id).map(|&(_, p, _)| p)
    }

    /// The home of `id` and the yaw there, noted on its first serve: the place it keeps ([`kept`]), else
    /// where the actor stands; none while a reaction owns the actor (`owned`) before it has one.
    fn home_at_first_serve(&mut self, id: DirectiveId, kept: Option<&Location>, (pos, yaw): (WorldPos, f32), owned: bool) -> Option<(WorldPos, f32)> {
        if let Some(&(_, pos, yaw)) = self.homes.iter().find(|(d, ..)| *d == id) {
            return Some((pos, yaw));
        }
        if owned {
            return None;
        }
        let placed_yaw = kept.and_then(|at| self.placed.as_ref()?.yaw_at(at));
        let home = (kept.map_or(pos, |at| at.pos), placed_yaw.unwrap_or(yaw));
        self.homes.push((id, home.0, home.1));
        Some(home)
    }

    /// Moves the homes to each repeat's new id (`renewed`: old, new) and drops those of
    /// directives no longer on `stack`.
    pub fn follow(&mut self, renewed: &[(DirectiveId, DirectiveId)], stack: &DirectiveStack) {
        for &(old, new) in renewed {
            for (d, ..) in self.homes.iter_mut().filter(|(d, ..)| *d == old) {
                *d = new;
            }
        }
        self.homes.retain(|(d, ..)| stack.get(*d).is_some());
    }
}

/// Moves `extras` and `drive`'s homes to the new ids of what `policy` saw repeat; returns those (old, new).
pub fn follow_renewals<P, E: Extras>(
    policy: &Renewing<P>,
    drive: Option<&mut DirectiveDrive>,
    extras: Option<&mut Mut<'_, E>>,
    stack: &DirectiveStack,
) -> Vec<(DirectiveId, DirectiveId)> {
    let renewed = policy.take();
    if !renewed.is_empty()
        && let Some(extras) = extras
    {
        extras.follow(&renewed);
    }
    if let Some(drive) = drive {
        drive.follow(&renewed, stack);
    }
    renewed
}

/// Whether an actor served `kind` walks with somebody, which it does on as a fighter without a fight.
fn in_company(kind: &DirectiveKind) -> bool {
    matches!(kind, DirectiveKind::Follow(_) | DirectiveKind::Escort { .. })
}

/// What one `GoTo` step decided.
enum GoToStep {
    /// The corridor walks toward the goal.
    Walking,
    /// Out of range, or waiting to retry a failed walk.
    Standing,
    /// The walk failed this tick (no path, a refused door): stands, retries later.
    Failed,
    /// Arrived.
    Done,
    /// A `Traverse` crossed its door link (`AI12d`): not done, the host moves the body (`AI12e2`).
    Crossed(LinkCross),
}

/// `FixedUpdate`, after the reactions and before the wander drive and [`sf_nav_bevy::NavSystems::Corridor`]:
/// advances every stack and runs its serving directive (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)]
pub fn drive_directives<R: Routines>(
    time: Res<Time>,
    clock: Option<Res<GameClock>>,
    store: Option<ResMut<AiDirectives>>,
    exec_settings: Option<Res<AiExecSettings>>,
    travel: Option<Res<TravelSettings>>,
    meshes: Option<Res<NavMeshes>>,
    mut queries: Option<ResMut<NavQueries>>,
    mut world: StaticSystemParam<R::World>,
    mut links: GoToLinks,
    mut leaders: Leaders,
    mut commands: Commands,
    (mut logged, mut mesh_revision): (Local<BTreeSet<&'static str>>, Local<MeshRevision>),
    mut actors: Query<(
        (
            (Entity, &AiActor, AiBody, &BodySpace, &mut DirectiveDrive, Option<&mut R::Extras>, Has<Dormant>),
            (Has<AiLogicalBody>, Has<Scripted>, Has<LentBody>),
            (Has<AiCombat>, Option<&NpcEngage>, Option<&AiFlight>, Has<AiWalks>, Option<&mut NavBody>),
        ),
        (
            (Option<&R::Reaction>, &mut WalkerBody, Option<&sf_ai_bevy::body::AiHurry>, Option<&sf_ai_bevy::body::AiStandBefore>),
            Option<&mut R::Walker>,
            Option<&mut NavCorridor>,
            &mut MoveIntent,
            Option<&mut Avoider>,
        ),
    )>,
) {
    // Before any return: each run sees only the changes since the last.
    let mesh_revision = mesh_revision.note(meshes.as_ref());
    let Some(mut store) = store else {
        return;
    };
    let now = clock.map_or_else(GameTime::default, |c| GameTime::from(c.now));
    let exec_cfg = exec_settings.map_or_else(ExecConfig::default, |s| s.config);
    let travel = travel.map_or_else(TravelSettings::default, |s| *s);
    let ops = R::operators(&world);
    let dt = time.delta_secs().min(0.1);
    let mut events = Vec::new();
    let mut ran = Vec::new();
    let policy = Renewing::<R::Policy>::default();
    let active = links.active(R::outside());
    let (views, view_rules) = links.views(active.as_ref());
    let follow_tuning = leaders.tuning();
    let first_followers = follow::firsts(actors.iter().filter(|((_, (logical, ..), _), _)| !logical).filter_map(|(((_, actor, _, _, drive, ..), ..), _)| {
        let d = store.get(actor.0)?.serving()?;
        let DirectiveKind::Follow(who) = d.spec.kind else { return None };
        Some((who, drive.since(d.id), actor.0))
    }));
    for (
        ((entity, actor, whose, space, mut drive, mut extras, dormant), (logical, scripted, lent), (fighting, engage, flight, walks, nav_body)),
        ((reaction, mut body, hurry, before), mut walker, mut nav, mut intent, mut avoider),
    ) in &mut actors
    {
        if logical {
            // AI10c2: tier 0 in fact; the tier-0 step advances its stack, never twice.
            continue;
        }
        if lent {
            // On its way over a navmesh link: whoever crosses it owns the body; its directives go on when it walks again.
            continue;
        }
        let Some(stack) = store.get_mut(actor.0) else {
            continue;
        };
        let (loco, params) = (sf_ai_bevy::body::loco(whose), sf_ai_bevy::body::params(whose));
        // A fighter (module docs): only one without a fight or a flight that follows or leads somebody is walked here.
        let fighter = whose.0.is_none();
        let fights = fighting || engage.is_some_and(|e| e.target.is_some());
        let fleeing = flight.is_some_and(|f| !f.over);
        let goes_on = fighter && !fights && !fleeing && !dormant && stack.serving().is_some_and(|d| in_company(&d.spec.kind));
        if goes_on {
            if flight.is_some() {
                // Safe again: its company takes it on from here, not the way home a walker would go.
                commands.entity(entity).try_remove::<AiFlight>();
            }
            let feet = NavBody { position: loco.position, params: *params };
            match nav_body {
                Some(mut b) => *b = feet,
                None => {
                    commands.entity(entity).try_insert((AiWalks, feet));
                }
            }
        } else if walks {
            commands.entity(entity).try_remove::<(AiWalks, NavBody)>();
        }
        if fighter && !goes_on {
            if walks {
                // The walk starts again from where the fight or the flight leaves it.
                drive.goto = None;
                body.set(Part::Walk, None);
                if let Some(n) = nav.as_deref_mut() {
                    match drive.follow.take() {
                        Some(f) => f.end(n, queries.as_deref_mut()),
                        None => clear_corridor_goal(n, queries.as_deref_mut()),
                    }
                }
            }
            continue;
        }
        let served = R::served(stack);
        stack.advance(now, &policy, &mut events);
        follow_renewals(&policy, Some(&mut drive), extras.as_mut(), stack);
        if dormant {
            continue;
        }
        let stood = drive.stands;
        drive.stands = stack.is_empty();
        if stood && !drive.stands {
            resume_wander(walker.as_deref_mut(), loco.motion.yaw);
        }
        ran.push((actor.0, served));
        let pos = loco.position;
        let yaw = loco.motion.yaw;
        let speed = reaction
            .and_then(Reacts::walk_speed)
            .or_else(|| walker.as_ref().and_then(|w| w.walk_speed()))
            .or_else(|| nav.as_ref().map(|n| n.follower.speed))
            .map(|s| s * hurry.map_or(1.0, |h| h.0));
        if let Some((_, left)) = &mut drive.unrouted {
            *left -= dt;
        }
        // MA8g1: what the actor opens locks with, looked up the first time a door asks this tick.
        let opener_cell = OnceCell::new();
        let opener = || opener_cell.get_or_init(|| R::opener(&world, entity)).as_ref();
        let door = |id: LinkId| R::door(&world, id, links.door(id), &opener);
        let serving = stack.serving().map(|d| (d.id, &d.spec.kind)).filter(|(_, kind)| !fighter || in_company(kind));
        let ranged = stack
            .serving()
            .is_none_or(|d| d.spec.source != DirectiveSource::Schedule && !matches!(d.spec.kind, DirectiveKind::Escort { .. }));
        let walkable_goto = match &serving {
            // AI21b: an investigation walks to its place as a go_to does (same worldspace only), then stands.
            Some((id, kind @ (DirectiveKind::GoTo(goal) | DirectiveKind::Investigate(goal) | DirectiveKind::Escort { to: goal, .. }))) => {
                let loc = Location::new(space.0.clone(), pos);
                let on_navmesh = matches!(loco.mode, MoverMode::Ground)
                    && nav.as_ref().zip(meshes.as_ref()).is_some_and(|(n, m)| {
                        let DirectiveDrive { mesh, stats, .. } = &mut *drive;
                        mesh.on(mesh_revision, &loc, (n.class, &n.filter), || {
                            stats.navmesh_asked += 1;
                            m.0.nearest(&loc, n.class, DEFAULT_EXTENT, &n.filter).is_some()
                        })
                    });
                if !on_navmesh {
                    if logged.insert("go_to (off the navmesh)") {
                        debug!("directives: a go_to the walkers cannot run yet; the routine keeps the actor");
                    }
                    None
                } else if goal.worldspace == space.0 || matches!(kind, DirectiveKind::Escort { .. }) {
                    // An escort to another worldspace waits below.
                    Some((*id, goal.clone(), None))
                } else if matches!(kind, DirectiveKind::Investigate(_)) {
                    None
                } else {
                    let opens = R::opens_doors(&world, entity);
                    let leg = if opens { cross_leg(&mut drive, *id, speed, travel.retry_s, &|s| links.first_leg(&loc, goal, s, &door)) } else { None };
                    if leg.is_none() && logged.insert("go_to (other worldspace, no route)") {
                        debug!("directives: a go_to into another worldspace with no route or no door use; the routine keeps the actor");
                    }
                    leg.map(|l| (*id, goal.clone(), Some(l)))
                }
            }
            _ => None,
        };
        // A GoTo that stopped being served (finished, cancelled, out-ranked): the routine resumes.
        if drive.goto.as_ref().is_some_and(|g| walkable_goto.as_ref().is_none_or(|(id, _, _)| *id != g.id)) {
            drive.goto = None;
            if fighter || !body.aborts(Part::Walk) {
                if let Some(n) = nav.as_deref_mut() {
                    clear_corridor_goal(n, queries.as_deref_mut());
                }
                resume_wander(walker.as_deref_mut(), yaw);
            }
        }
        let following = match serving {
            Some((id, DirectiveKind::Follow(who))) if follow::follows(loco.mode, nav.as_deref()) => Some((id, *who)),
            _ => None,
        };
        if let Some(f) = drive.follow.take_if(|f| following.is_none_or(|(id, _)| id != f.id))
            && (fighter || !body.aborts(Part::Walk))
        {
            if let Some(n) = nav.as_deref_mut() {
                f.end(n, queries.as_deref_mut());
            }
            resume_wander(walker.as_deref_mut(), yaw);
        }
        ask_for(&mut body, Part::Walk, (walkable_goto.is_some() || following.is_some()).then(|| displace(Channels::POSE, Channels::NONE)));
        if let Some((id, goal, leg)) = walkable_goto {
            let drive = &mut *drive;
            if drive.goto.is_none() {
                drive.stats.goto_started += 1;
                drive.waits = false;
                let on_arrival =
                    if matches!(serving, Some((_, DirectiveKind::Investigate(_)))) { OnArrival::Stand } else { OnArrival::Finish };
                drive.goto = Some(GoTo {
                    id,
                    goal,
                    leg: None,
                    runner: OpRunner::default(),
                    running: false,
                    near_s: 0.0,
                    retry_left: 0.0,
                    held: false,
                    ranged,
                    on_arrival,
                    facing: None,
                });
            }
            let g = drive.goto.as_mut().expect("set above");
            if !g.running {
                // A cross-worldspace leg is (re-)routed only while no walk runs (`cross_leg`).
                g.leg = leg;
            }
            if let Some(w) = walker.as_deref_mut() {
                // The paused wander's held stand must not overwrite this walk.
                w.release();
            }
            if !fighter && body.taken(Part::Walk, Channel::Pose).is_some() {
                // A reaction drives, a greeting holds the actor still or an activity is on its way
                // out; the walk restarts from wherever it hands back.
                g.running = false;
                g.near_s = 0.0;
                continue;
            }
            let nav = nav.as_deref_mut().expect("a walkable go_to has a corridor");
            g.facing = None;
            if let Some(before) = before.filter(|_| g.on_arrival == OnArrival::Stand) {
                g.running = false;
                g.near_s = 0.0;
                let to = sf_ai::yaw_toward(pos, before.0).unwrap_or(yaw);
                g.facing = Some(to);
                stand(nav, &mut intent, to, queries.as_deref_mut());
                continue;
            }
            if let Some((_, DirectiveKind::Escort { who, to })) = &serving {
                let me = (&Location::new(space.0.clone(), pos), 0.5 * params.height);
                let led = leaders.find(*who, R::player(&world, *who), active.as_ref());
                drive.waits = leaders.escort_waits(me, (led, to), drive.waits);
                if drive.waits {
                    g.running = false;
                    g.near_s = 0.0;
                    stand(nav, &mut intent, yaw, queries.as_deref_mut());
                    continue;
                }
            }
            let speed = speed.unwrap_or(nav.follower.speed);
            let half_height = 0.5 * params.height;
            let ctx = ExecContext { location: Location::new(space.0.clone(), pos), yaw, dt, nav: nav_move_state(nav), decide: true };
            let sight = Sight { views: &views, rules: view_rules, radius_m: whose.0.map_or(half_height.max(params.radius), body_radius_m) };
            let walk = Walk { cfg: &exec_cfg, ops, travel: &travel, speed, half_height, door: &door, sight };
            let mut tally = AiLinkStats::default();
            let on_arrival = g.on_arrival;
            let step = step_goto(g, &ctx, &walk, nav, &mut intent, queries.as_deref_mut(), &mut tally);
            if matches!(step, GoToStep::Crossed(_)) {
                tally.crossed += 1;
            }
            links.count(tally);
            match step {
                GoToStep::Walking => {
                    if let Some(avoider) = avoider.as_deref_mut() {
                        avoider.travel = nav
                            .corridor()
                            .and_then(|c| c.corners().first())
                            .map_or(Vec3::ZERO, |c| pos.delta_f32(c.pos).with_y(0.0).normalize_or_zero());
                    }
                }
                GoToStep::Done if on_arrival == OnArrival::Stand => {
                    // An investigation stands at its place until its limit (module docs).
                    stand(nav, &mut intent, yaw, queries.as_deref_mut());
                }
                GoToStep::Done => {
                    clear_corridor_goal(nav, queries.as_deref_mut());
                    stack.finish(id, now, &policy, &mut events);
                    follow_renewals(&policy, Some(&mut *drive), extras.as_mut(), stack);
                    drive.goto = None;
                    body.set(Part::Walk, None);
                    drive.stats.goto_finished += 1;
                    // An empty stack stands here (module docs); otherwise the next top takes over.
                    drive.stands = stack.is_empty();
                    resume_wander(walker.as_deref_mut(), yaw);
                }
                GoToStep::Failed => drive.stats.goto_failed_walks += 1,
                GoToStep::Crossed(cross) => {
                    // AI12e2: the game moves the body to `cross.arrive`.
                    drive.stats.goto_crossings += 1;
                    let LinkCross { link, side, arrive } = cross;
                    links.crossed.write(AiLinkCrossed { entity, key: Some(actor.0), link, side, arrive });
                }
                GoToStep::Standing => {}
            }
            continue;
        }
        if let Some((id, who)) = following {
            let drive = &mut *drive;
            if let Some(w) = walker.as_deref_mut() {
                w.release();
            }
            let nav = nav.as_deref_mut().expect("follows() asks for a corridor");
            // Its own walking speed: the corridor's is the follow's from here on.
            let own = reaction.is_some_and(|r| r.walk_speed().is_some()) || walker.is_some();
            let f = drive.follow.get_or_insert_with(|| Following::new(id, speed.unwrap_or(nav.follower.speed)));
            if let Some(walk) = speed.filter(|_| own) {
                f.set_walk(walk);
            }
            if !fighter && body.taken(Part::Walk, Channel::Pose).is_some() {
                f.pause();
                continue;
            }
            let at = Location::new(space.0.clone(), pos);
            let leader = leaders.find(who, R::player(&world, who), active.as_ref());
            let tuning = follow_tuning.for_place(first_followers.get(&who) == Some(&actor.0));
            if drive.set_off.is_none_or(|(d, _)| d != id) {
                let near = leader.as_ref().is_some_and(|l| l.at.worldspace == at.worldspace && tuning.joins(pos.delta_f32(l.at.pos).length()));
                if stack.serving().is_some_and(|d| d.spec.source == DirectiveSource::Record) && !near {
                    stand(nav, &mut intent, yaw, queries.as_deref_mut());
                    continue;
                }
                drive.set_off = Some((id, leaders.set_off()));
                drive.stats.follow_started += 1;
            }
            let end = extras.as_deref().and_then(|e| e.follow_until(id)).or_else(|| R::follow_end(&world, actor.0, id));
            if follow::reached(&at, end, &tuning) {
                f.end(nav, queries.as_deref_mut());
                stack.finish(id, now, &policy, &mut events);
                follow_renewals(&policy, Some(&mut *drive), extras.as_mut(), stack);
                drive.follow = None;
                body.set(Part::Walk, None);
                drive.stats.follow_finished += 1;
                drive.stands = stack.is_empty();
                resume_wander(walker.as_deref_mut(), yaw);
                continue;
            }
            let step = follow::Step {
                at: &at,
                yaw,
                glide_m: follow::brake_m(params, loco),
                leader: leader.as_ref(),
                tuning: &tuning,
                retry_s: travel.retry_s,
                meshes: meshes.as_deref(),
                dt,
            };
            follow::step(f, &step, nav, queries.as_deref_mut(), avoider.as_deref_mut());
            continue;
        }
        if let Some((id, kind)) = &serving {
            let owned = body.aborts(Part::Walk);
            let home = if kind.stay_near().is_some() {
                let kept = stack.serving().and_then(|d| kept(d, extras.as_deref(), &space.0));
                drive.home_at_first_serve(*id, kept, (pos, yaw), owned)
            } else {
                None
            };
            if let Some((_, radius)) = kind.stay_near() {
                let Some((home, facing)) = home else { continue };
                let stay = Stay { id: *id, home, facing, radius };
                if let Some(w) = walker.as_deref_mut() {
                    if R::retarget(w, &stay, extras.as_deref(), yaw) {
                        drive.stats.wander_retargets += 1;
                    }
                } else if !scripted {
                    // MA2d4: a StayNear on an actor spawned without a routine gets the one its spawn would have given it.
                    let speed = R::walk_speed(&world, entity)
                        .or_else(|| reaction.and_then(Reacts::walk_speed))
                        .or_else(|| nav.as_ref().map(|n| n.follower.speed));
                    if let Some(speed) = speed {
                        if let Some(routine) = R::walker(&world, entity, &stay, extras.as_deref(), &space.0, speed) {
                            commands.entity(entity).try_insert(routine);
                            drive.stats.walkers_given += 1;
                        }
                    } else if logged.insert("stay_near (no walk speed)") {
                        debug!("directives: a stay_near on an actor with no walk speed; it stands");
                    }
                }
            } else if logged.insert(kind.name()) {
                debug!("directives: no executor for {} yet; the routine keeps the actor", kind.name());
            }
        }
    }
    R::ran(&mut world, &ran, &events);
    for e in &events {
        debug!("directive {:?} of actor {:?} ended ({:?})", e.id, e.actor, e.end);
    }
}

/// The first leg of a cross-worldspace `GoTo` `id` (module docs): the running walk's, else a new
/// route unless the last one failed less than `retry_s` ago (`drive.unrouted`).
fn cross_leg(
    drive: &mut DirectiveDrive,
    id: DirectiveId,
    speed: Option<f32>,
    retry_s: f32,
    route: &dyn Fn(f32) -> Option<RouteLeg>,
) -> Option<RouteLeg> {
    if let Some(g) = drive.goto.as_ref().filter(|g| g.id == id && (g.running || g.retry_left > 0.0))
        && g.leg.is_some()
    {
        return g.leg.clone();
    }
    if drive.unrouted.is_some_and(|(u, left)| u == id && left > 0.0) {
        return None;
    }
    let leg = speed.filter(|s| *s > 0.0 && s.is_finite()).and_then(route);
    drive.unrouted = leg.is_none().then_some((id, retry_s));
    leg
}

/// What a `GoTo` step walks with: the executor config, the move operators, the travel tunables,
/// the walk speed (m/s), half the actor's height (m), the door states (`AI12d`) and the views a
/// door crossing waits out (`AI12e2`).
struct Walk<'a> {
    cfg: &'a ExecConfig,
    ops: MoveOperatorIds,
    travel: &'a TravelSettings,
    speed: f32,
    half_height: f32,
    door: &'a dyn Fn(LinkId) -> DoorState,
    sight: Sight<'a>,
}

/// The players' views a crossing waits out (`AI12e2`) and the actor's body radius (m,
/// [`body_radius_m`]).
struct Sight<'a> {
    views: &'a [WorldView],
    rules: ViewRules,
    radius_m: f32,
}

impl Sight<'_> {
    /// Whether a player sees the body at either end of `leg` (module docs).
    fn holds(&self, leg: &RouteLeg) -> bool {
        [&leg.depart, &leg.arrive].into_iter().any(|at| seen_at(self.views, self.rules, at, self.radius_m))
    }
}

/// One tick of a `GoTo` walk ([`GoToStep`]; arrival: module docs); its link holds and refusals go
/// into `tally` (`AI12g`; the caller counts the crossing).
fn step_goto(
    g: &mut GoTo,
    ctx: &ExecContext,
    walk: &Walk<'_>,
    nav: &mut NavCorridor,
    intent: &mut MoveIntent,
    queries: Option<&mut NavQueries>,
    tally: &mut AiLinkStats,
) -> GoToStep {
    let (travel, speed) = (walk.travel, walk.speed);
    // AI12d: a cross-worldspace goal is in range when its door is.
    let target = g.leg.as_ref().map_or(g.goal.pos, |l| l.depart.pos);
    let to_goal = ctx.location.pos.delta_f32(target);
    if g.ranged && to_goal.length() > travel.max_range_m {
        // Out of range: not walked, the directive stays (a schedule walk is exempt).
        g.running = false;
        stand(nav, intent, ctx.yaw, queries);
        return GoToStep::Standing;
    }
    // Close enough for long enough (the corridor may never arrive in a
    // crowd). Off for a door leg: reaching the door is not the goal.
    let tolerance = travel.end_tolerance_m.max(speed * ctx.dt);
    if g.leg.is_none() && to_goal.with_y(0.0).length() - walk.half_height <= tolerance {
        g.near_s += ctx.dt;
        if g.near_s >= travel.finish_s {
            return GoToStep::Done;
        }
    } else {
        g.near_s = 0.0;
    }
    if !g.running {
        if g.retry_left > 0.0 {
            g.retry_left -= ctx.dt;
            stand(nav, intent, ctx.yaw, queries);
            return GoToStep::Standing;
        }
        let ops = match &g.leg {
            Some(leg) => leg_operators(leg, ExecGait::Walk, speed).map(Some),
            None => [Some(OperatorKind::MoveTo { goal: g.goal.clone(), gait: ExecGait::Walk, speed }), None],
        };
        g.runner.start(ops);
        g.running = true;
        g.held = false;
    }
    if let Some((link, _)) = g.runner.active_link() {
        // AI12e2: held while a player sees either end; a leg-less Traverse never crosses blind.
        let seen = g.leg.as_ref().is_none_or(|leg| walk.sight.holds(leg));
        let state = (walk.door)(link);
        // AI12g: a refusal ends the Traverse this tick (counted once); a hold counts on its first tick.
        let held = seen && state != DoorState::Locked;
        if state == DoorState::Locked {
            tally.refused += 1;
        } else if held && !g.held {
            tally.held_seen += 1;
        }
        g.held = held;
        g.runner.feed_link(LinkInput { state, seen });
    } else {
        g.held = false;
    }
    match g.runner.step(ctx, walk.cfg, walk.ops) {
        RunStep::Running(out) => {
            if let NavCommand::MoveTo { goal, gait, speed } = &out.nav {
                if nav.goal.as_ref() != Some(goal) || nav.is_arrived() || nav.failed.is_some() {
                    clear_corridor_goal(nav, queries);
                    nav.set_goal(goal.clone());
                }
                nav.follower.gait = sf_ai_bevy::to_controller_gait(*gait);
                nav.follower.speed = *speed;
                GoToStep::Walking
            } else {
                stand(nav, intent, ctx.yaw, queries);
                GoToStep::Standing
            }
        }
        RunStep::Done { failed: false } => match g.runner.take_cross() {
            Some(cross) => {
                g.running = false;
                stand(nav, intent, ctx.yaw, queries);
                GoToStep::Crossed(cross)
            }
            None => GoToStep::Done,
        },
        RunStep::Done { failed: true } => {
            g.running = false;
            g.retry_left = travel.retry_s;
            stand(nav, intent, ctx.yaw, queries);
            GoToStep::Failed
        }
    }
}

/// Stands where the actor is, facing `yaw` (no corridor goal).
fn stand(nav: &mut NavCorridor, intent: &mut MoveIntent, yaw: f32, queries: Option<&mut NavQueries>) {
    clear_corridor_goal(nav, queries);
    intent.0 = LocomotionIntent { desired_facing: Some(yaw), ..LocomotionIntent::IDLE };
}

/// The person's own routine goes on from where it stands.
fn resume_wander<W: Routine>(walker: Option<&mut W>, yaw: f32) {
    if let Some(w) = walker {
        w.face(yaw);
    }
}

#[cfg(test)]
#[path = "directive_drive_tests.rs"]
mod tests;
