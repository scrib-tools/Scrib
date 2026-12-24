//! The directive stack drives the routine (`docs/specs/ai-adapter.md` "Packages -> directives",
//! slice `MA2d2`): each fixed tick [`drive_directives`] advances every actor's
//! [`DirectiveStack`] on the game clock (`Limit`s expire through [`mw_ai::MorrowindPolicy`]) and lets
//! the directive it serves pick what the routine does.
//!
//! - **`StayNear { radius, .. }`** (`AI_W`; and `UseNear`, its fallback while no slot is in use, AI14): the wander ([`Walker`]) runs as before, around the
//!   directive's home and radius, with the idle table of its package ([`AiPackageExtras`]). The
//!   home is where the actor stands when the directive first serves (`MA2d4`; `OpenMW`
//!   `aiwander.cpp` @ 5f3aafb, 293-297: `mInitialActorPosition`, stored once), not the spec's
//!   point: an `AI_W` under an `AI_T` wanders around the arrival point. It is taken when no
//!   reaction owns the actor, kept by id through repeats (as `OpenMW`'s clone keeps it) and not
//!   saved: after a load or a respawn the first serve takes it again, where the actor stands
//!   then (`OpenMW` saves it; ours is cheap to re-take and a respawn stands at its placement). A
//!   record wander served at spawn gets the spawn point, the planner's home already, so nothing
//!   changes for it; a different one (the next `AI_W`, a script's) re-targets the planner and
//!   re-chooses. An actor without a [`Walker`] (its record has no `AI_W`) gets one, built as `attach`
//!   builds it ([`crate::walkers::new_walker`]), unless it is [`Scripted`]. A radius of 0 is a post: it stands there, rolls
//!   its idles, and walks and turns back when something took it away (`mw_ai::wander::WanderPlanner::keeps_post`). The
//!   schedule's post and the record's are not where the actor stands first but the directive's saved home with the
//!   placement's yaw, as in the far tier ([`crate::post`]).
//!   The `AI_W` duration is counted once, by the directive's `Limit` (the wander driver keeps no
//!   timer of its own).
//! - **`GoTo(location)`** (`AI_T`): the routine pauses ([`Part::Walk`] has the pose) and the
//!   actor walks there with a `MoveTo` operator ([`OpRunner`]) over its [`NavCorridor`]. It is
//!   done (`finish` through the policy: a repeating one goes to the bottom, the next top takes
//!   over) when the corridor arrives, or by `OpenMW`'s end condition (`aitravel.cpp`
//!   `AiTravel::execute` @ 5f3aafb, lines 101-123): planar distance minus half the actor's
//!   height within `max(64 units, speed * dt)` ([`TRAVEL_END_TOLERANCE_M`]) for
//!   `TRAVEL_FINISH_TIME` = 2 s ([`TRAVEL_FINISH_S`]). A destination farther than 7168 units
//!   (`isWithinMaxRange`, lines 23-29; [`TRAVEL_MAX_RANGE_M`]) is not walked: the actor stands,
//!   the directive stays (as `OpenMW`'s package does); a [`DirectiveSource::Schedule`] walk is
//!   exempt (`AI11f`: a shopkeeper's home door can be farther). A failed walk (no path) retries
//!   after [`TRAVEL_RETRY_S`].
//! - **`Investigate(location)`** (`AI21b`, a `Reaction` a noticed concern pushed): walked as a `GoTo` in the
//!   same worldspace (none into another: the actor stays on its routine), then the actor stands at the place
//!   instead of finishing; the directive's `Limit` ends it and the routine resumes.
//! - **An empty stack** (`MA2d4`): the walker stands where it is ([`DirectiveDrive::stands`]),
//!   as `OpenMW` runs nothing for an empty `AiSequence` (`aisequence.cpp` @ 5f3aafb, 264-268):
//!   after a `GoTo` the actor stays at its destination, after a wander's `Limit` where it was.
//!   A record-only actor reaches an empty stack only when its `AI_W` duration runs out, where it
//!   stood before too.
//! - **A `GoTo` into another worldspace** (`AI12d`, `ai-adapter.md` "Doors and followers"): routed
//!   over the worldspace graph (`NavWorldGraph`, at the walk speed, `NavDoorStates`, no lock
//!   opened, as tier 0's `WorldGraphEnv`), its first leg run as `sf_ai::leg_operators`
//!   (`MoveTo(depart)`, `Traverse`): the range check measures to `depart`, the end condition is
//!   off (never `Done`: a crossing leaves the directive serving). The Traverse is fed the door's
//!   state and `seen` (`AI12e2`): any player's view in either end's worldspace holds the body's
//!   sphere at `depart` or at `arrive` ([`crate::logical::seen_at`], the promotion's own test), so
//!   the actor holds at the door while seen and crosses the first tick both ends are unseen; the
//!   cross is written as an [`AiLinkCrossed`] message for the host ([`crate::link_cross`]). A
//!   refused door (locked since the route) fails the walk; it re-routes after
//!   [`TRAVEL_RETRY_S`]. Crossings, holds (once each, however long) and refusals are counted in
//!   `sf_ai_bevy::AiLinkStats` (`AI12g`; `ai.stats`, and [`crate::link_cross`]'s proof line). No
//!   route, or a creature without `OpenMW`'s `canOpenDoors`
//!   ([`crate::walkers::record_opens_doors`]): the routine keeps the actor, routed again after
//!   the retry time.
//! - **A free-time `Use`** (the lamp round, `AI27e`): its own host ([`crate::lamp_round`]) walks,
//!   relights and finishes it; the routine stays paused while it walks.
//! - **`Custom(id)`** where `id` is an activity record: its own host ([`sf_people_bevy::activity`]) runs and finishes it. While
//!   an activity is still on its way out, a `GoTo` served after it waits, as it does for a reaction.
//! - **`Follow(who)`** (`AI_F`): the actor walks with its leader ([`crate::follow`]), the routine paused; finished at its
//!   end point.
//! - **`Escort { who, to }`** (`AI_E`): walked as a `GoTo` without its range, at a walk, but it stands while `who` is too
//!   far behind ([`sf_ai::follow::EscortTuning`], `ai.escort.*`) or the place is in another worldspace, and is done only with
//!   them near (`OpenMW` `aiescort.cpp` @ 4e718b50, 82-133). It never goes through a door.
//! - **A fighter** (an actor near a drawn weapon is an action character, its `Mover` an `ActionBody`): while it has no
//!   fight of its own a `Follow` or an `Escort` goes on as above ([`in_company`]), its feet given to the corridor
//!   ([`NavBody`]) and its [`MoveIntent`] steered into its own commands ([`AiWalks`], `sf_ai_bevy::fighter`). A fight or
//!   a flight ([`AiFlight`]) stops the walk, which starts again when it is over. Under any other directive its stack waits until it is a walker again.
//! - **Other kinds** (a script's Use, Fight, any other Custom), a `GoTo` off the navmesh: the
//!   routine runs as before (one `debug!` per kind; later slices).
//!
//! **Repeats.** A repeating directive comes back under a new id; its extras and home move to it
//! ([`Renewing`]).
//!
//! **Script reads.** Each tick an actor runs, what its stack served is written to
//! [`AiRuns`] (`GetAIPackageDone`, `GetCurrentAIPackage`: [`crate::script_ai`]).
//!
//! **Priority.** The perception reactions ([`crate::reaction`], which run first) keep priority:
//! while one owns the actor this drive writes nothing (the stack still advances); when it hands
//! back, a `GoTo` restarts its walk from where the reaction left the actor.
//!
//! **Tier 0** (`AI10c2`): an actor with `AiLogicalBody` is skipped whole (no advance): the tier-0
//! step ([`crate::logical`]) runs its stack until it is promoted, then its `GoTo` restarts here.

use sf_people_bevy::Scripted;
use std::cell::OnceCell;
use std::collections::BTreeSet;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::debug;
use bevy_math::Vec3;
use bevy_time::prelude::*;
use mw_ai::Wander;
use mw_ai::packages::PackageExtra;
use sf_ai::{
    DirectiveId, DirectiveKind, DirectiveSource, DirectiveStack, ExecConfig, ExecContext, ExecGait, FaceTarget, GameTime, LinkCross, LinkInput,
    NavCommand, OperatorKind, leg_operators,
};
use sf_ai_bevy::body::AiBody;
use sf_ai_bevy::link_cross::LentBody;
use sf_ai_bevy::{AiActor, AiCombat, AiDirectives, AiExecSettings, AiFlight, AiLinkCrossed, AiLinkStats, AiLogicalBody, AiWalks};
use sf_combat_bevy::npc::NpcEngage;
use sf_controller::LocomotionIntent;
use sf_character_bevy::Character;
use sf_controller_bevy::{Avoider, Dormant, MoveIntent, MoverMode};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::performer::{Channel, Channels};
use sf_nav::{DEFAULT_EXTENT, DoorState, RouteLeg, RouteRules, TraverseTimes};
use sf_nav_bevy::{NavBody, NavCorridor, NavDoorStates, NavMeshes, NavQueries, NavWorldGraph};
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::{LinkId, Location};
use sf_world_bevy::ActiveWorldspace;

use crate::directives::{AiPackageExtras, Renewing};
use crate::door_openers::{DoorOpeners, Opener};
use crate::follow::{self, Following, Leaders};
use crate::in_view::{AiViewer, InViewSettings, ViewRules};
use crate::logical::{WorldView, body_radius_m, seen_at, view_snapshot};
use crate::mesh_memo::{MeshMemo, MeshRevision};
use sf_people_bevy::activity::{DirectiveEnds, End, end_directive};
use sf_people_bevy::performer::{Part, WalkerBody, ask_for, displace};
use crate::post::{self, Spot};
use crate::reaction::{OpRunner, Reaction, RunStep};
use crate::script_ai::{AiRuns, Served, record_runs};
use crate::walkers::{
    ActorSpace, WalkerContent, WanderVocab, Walker, clear_corridor_goal, nav_move_state, new_walker, record_opens_doors,
    record_walk_speed,
};

/// `mw.ai.travel.end_tolerance_m`: [`TravelSettings::end_tolerance_m`].
pub const TRAVEL_END_TOLERANCE_M: Def<f32> = def!(float "mw.ai.travel.end_tolerance_m" = 0.9144)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("A GoTo is done once the actor stays this close (planar, minus half its height) for the finish time")
    .source(Source::Reference("OpenMW aitravel.cpp endTolerance max(64 units, speed * dt)"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.ai.travel.finish_s`: [`TravelSettings::finish_s`].
pub const TRAVEL_FINISH_S: Def<f32> = def!(float "mw.ai.travel.finish_s" = 2.0)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Seconds within the end tolerance before a GoTo the corridor did not reach counts as done")
    .source(Source::Reference("OpenMW aitravel.cpp TRAVEL_FINISH_TIME"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.ai.travel.max_range_m`: [`TravelSettings::max_range_m`].
pub const TRAVEL_MAX_RANGE_M: Def<f32> = def!(float "mw.ai.travel.max_range_m" = 102.4)
    .range(0.0, 10_000.0)
    .unit(Unit::Meters)
    .help("A GoTo destination farther than this is not walked (the actor stands, the directive stays)")
    .source(Source::Reference("OpenMW aitravel.cpp isWithinMaxRange 7168 units"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `mw.ai.travel.retry_s`: [`TravelSettings::retry_s`].
pub const TRAVEL_RETRY_S: Def<f32> = def!(float "mw.ai.travel.retry_s" = 2.0)
    .range(0.0, 60.0)
    .unit(Unit::Seconds)
    .help("Seconds a GoTo whose walk failed (no path) stands before it tries again")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The `GoTo` executor's live values, bound from the `mw.ai.travel.*` tunables.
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

/// Binds the `mw.ai.travel.*` tunables to [`TravelSettings`].
pub(crate) fn add_travel_tunables(app: &mut App) {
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
pub(crate) struct GoToLinks<'w, 's> {
    graph: Option<Res<'w, NavWorldGraph>>,
    doors: Option<Res<'w, NavDoorStates>>,
    /// `MA8g1`: the locked links their owners and key holders pass.
    openers: Option<Res<'w, DoorOpeners>>,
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

    /// This tick's views ([`view_snapshot`]) and the live view rules.
    fn views(&self) -> (Vec<WorldView>, ViewRules) {
        let views = view_snapshot(self.viewers.iter(), self.active.as_ref().and_then(|a| a.0.as_ref()));
        (views, self.view_settings.as_ref().map_or_else(ViewRules::default, |s| s.rules))
    }

    /// The state of link `id` as `opener` sees it (`Closed` without `NavDoorStates`, as the tier-0
    /// env reads it; `MA8g1`: a lock it opens reads `Closed`, [`DoorOpeners::state_for`]).
    fn door(&self, id: LinkId, opener: Option<&Opener>) -> DoorState {
        let state = self.doors.as_ref().map_or(DoorState::Closed, |d| d.state(id));
        self.openers.as_ref().map_or(state, |o| o.state_for(id, state, opener))
    }

    /// The first leg of the route `from -> to` at `speed` (m/s) for `opener` (no other lock
    /// opened); `None`: no graph, no passable chain of links, or no link to take.
    fn first_leg(&self, from: &Location, to: &Location, speed: f32, opener: Option<&Opener>) -> Option<RouteLeg> {
        let graph = &self.graph.as_ref()?.0;
        let traverse = self.tunables.as_ref().map_or_else(TraverseTimes::default, |t| TraverseTimes::from_tunables(&t.0));
        let unlock = |_: LinkId| false;
        let rules = RouteRules { speed_mps: f64::from(speed), traverse, unlock: &unlock };
        let door = |id: LinkId| self.door(id, opener);
        graph.route(from, to, &door, &rules)?.legs.into_iter().next()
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
    /// Seconds spent within the end tolerance (`OpenMW`'s `mDestinationTimer`, counting up).
    near_s: f32,
    retry_left: f32,
    /// The running `Traverse` was held last tick because a player saw an end (`AI12g`: a hold
    /// counts once, on its first tick).
    held: bool,
    /// `OpenMW`'s travel range applies (`isWithinMaxRange`): false for a `Schedule` walk (`AI11f`).
    ranged: bool,
    /// What arriving does.
    on_arrival: OnArrival,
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
/// stack is seeded (`crate::directives::seed_directives`).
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
    pub(crate) fn placed(spot: Spot) -> Self {
        Self { placed: Some(spot), ..Self::default() }
    }

    /// Whether the actor has no directive left: its walker stands where it is (module docs).
    pub fn stands(&self) -> bool {
        self.stands
    }

    /// Drops the `GoTo` walk in progress: the next serve starts it again from where the actor
    /// stands (a tier-0 promotion placed the body, [`crate::logical`]).
    pub(crate) fn restart_walk(&mut self) {
        self.goto = None;
        self.follow = None;
    }

    /// The follow being served.
    pub(crate) fn following(&self) -> Option<&Following> {
        self.follow.as_ref()
    }

    /// The number of the follow `id` among those that set off, once it did.
    fn since(&self, id: DirectiveId) -> Option<u64> {
        self.set_off.filter(|(d, _)| *d == id).map(|(_, n)| n)
    }

    /// The first leg the `GoTo` in progress walks (`AI12d`; none: same worldspace or no `GoTo`).
    #[cfg(test)]
    pub(crate) fn go_to_leg(&self) -> Option<&RouteLeg> {
        self.goto.as_ref().and_then(|g| g.leg.as_ref())
    }

    /// The link of the `Traverse` the `GoTo` in progress runs, if it runs one.
    #[cfg(test)]
    pub(crate) fn go_to_traversing(&self) -> Option<(LinkId, sf_nav::LinkSide)> {
        self.goto.as_ref().and_then(|g| g.runner.active_link())
    }

    /// The home of the `StayNear` `id`, once it served.
    pub fn home(&self, id: DirectiveId) -> Option<WorldPos> {
        self.homes.iter().find(|(d, ..)| *d == id).map(|&(_, p, _)| p)
    }

    /// The home of `id` and the yaw there, noted on its first serve: the place it keeps (`kept`, [`crate::post`]), else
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
    pub(crate) fn follow(&mut self, renewed: &[(DirectiveId, DirectiveId)], stack: &DirectiveStack) {
        for &(old, new) in renewed {
            for (d, ..) in self.homes.iter_mut().filter(|(d, ..)| *d == old) {
                *d = new;
            }
        }
        self.homes.retain(|(d, ..)| stack.get(*d).is_some());
    }
}

/// Moves `extras` and `drive`'s homes to the new ids of what `policy` saw repeat; returns those (old, new).
pub(crate) fn follow_renewals(
    policy: &Renewing,
    drive: Option<&mut DirectiveDrive>,
    extras: Option<&mut Mut<'_, AiPackageExtras>>,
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

/// What Morrowind keeps beside a stack, when an activity ends its directive ([`DirectiveEnds`]): its packages repeat, their
/// extras and the drive's homes follow, and the scripts read what ran.
#[derive(SystemParam)]
pub struct PackageEnds<'w, 's> {
    actors: Query<'w, 's, (&'static AiActor, Option<&'static mut DirectiveDrive>, Option<&'static mut AiPackageExtras>)>,
    runs: Option<ResMut<'w, AiRuns>>,
}

impl DirectiveEnds for PackageEnds<'static, 'static> {
    fn end(param: &mut PackageEnds<'_, '_>, body: Entity, stack: &mut DirectiveStack, how: (DirectiveId, End), now: GameTime) {
        let Ok((actor, mut drive, mut extras)) = param.actors.get_mut(body) else { return };
        let (policy, mut events) = (Renewing::default(), Vec::new());
        let served = Served::of(stack);
        end_directive(stack, how, now, &policy, &mut events);
        follow_renewals(&policy, drive.as_deref_mut(), extras.as_mut(), stack);
        if let Some(runs) = param.runs.as_mut().filter(|_| !events.is_empty()) {
            record_runs(runs, &[(actor.0, served)], &events);
        }
    }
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
    /// A `Traverse` crossed its door link (`AI12d`): not done, the host moves the body (`AI12e2`,
    /// [`crate::link_cross`]).
    Crossed(LinkCross),
}

/// `FixedUpdate`, after the reactions and before the wander drive and [`sf_nav_bevy::NavSystems::Corridor`]:
/// advances every stack and runs its serving directive (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)]
pub(crate) fn drive_directives(
    time: Res<Time>,
    clock: Option<Res<GameClock>>,
    store: Option<ResMut<AiDirectives>>,
    exec_settings: Option<Res<AiExecSettings>>,
    travel: Option<Res<TravelSettings>>,
    vocab: Option<Res<WanderVocab>>,
    meshes: Option<Res<NavMeshes>>,
    mut queries: Option<ResMut<NavQueries>>,
    runs: Option<ResMut<AiRuns>>,
    content: Option<Res<WalkerContent>>,
    mut links: GoToLinks,
    mut leaders: Leaders,
    mut commands: Commands,
    (mut logged, mut mesh_revision): (Local<BTreeSet<&'static str>>, Local<MeshRevision>),
    mut actors: Query<(
        (
            (Entity, &AiActor, AiBody, &ActorSpace, &mut DirectiveDrive, Option<&mut AiPackageExtras>, Has<Dormant>),
            (Has<AiLogicalBody>, Has<Scripted>, Has<LentBody>),
            (Has<AiCombat>, Option<&NpcEngage>, Option<&AiFlight>, Has<AiWalks>, Option<&mut NavBody>),
        ),
        (
            (Option<&Reaction>, &mut WalkerBody, Option<&sf_ai_bevy::body::AiHurry>),
            Option<&mut Walker>,
            Option<&mut NavCorridor>,
            &mut MoveIntent,
            Option<&mut Avoider>,
            Option<&Character>,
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
    let ops = vocab.as_ref().map_or_else(|| mw_ai::wander_library().operators, |v| v.0.operators);
    let dt = time.delta_secs().min(0.1);
    let mut events = Vec::new();
    let mut ran = Vec::new();
    let policy = Renewing::default();
    let (views, view_rules) = links.views();
    let follow_tuning = leaders.tuning();
    let first_followers = follow::firsts(actors.iter().filter(|((_, (logical, ..), _), _)| !logical).filter_map(|(((_, actor, _, _, drive, ..), ..), _)| {
        let d = store.get(actor.0)?.serving()?;
        let DirectiveKind::Follow(who) = d.spec.kind else { return None };
        Some((who, drive.since(d.id), actor.0))
    }));
    for (
        ((entity, actor, whose, space, mut drive, mut extras, dormant), (logical, scripted, lent), (fighting, engage, flight, walks, nav_body)),
        ((reaction, mut body, hurry), mut walker, mut nav, mut intent, mut avoider, character),
    ) in &mut actors
    {
        if logical {
            // AI10c2: tier 0 in fact; the tier-0 step advances its stack (`crate::logical`), never twice.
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
        let served = Served::of(stack);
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
            .and_then(|r| r.walk_speed)
            .or_else(|| walker.as_ref().map(|w| w.driver.walk_speed))
            .or_else(|| nav.as_ref().map(|n| n.follower.speed))
            .map(|s| s * hurry.map_or(1.0, |h| h.0));
        if let Some((_, left)) = &mut drive.unrouted {
            *left -= dt;
        }
        // MA8g1: what the actor opens locks with, looked up the first time a door asks this tick.
        let opener_cell = OnceCell::new();
        let opener = || opener_cell.get_or_init(|| content.as_deref().zip(character).and_then(|(c, ch)| Opener::of(&c.db, ch))).as_ref();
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
                    let opens = content.as_deref().zip(character).is_none_or(|(c, ch)| record_opens_doors(c, ch));
                    let leg = if opens { cross_leg(&mut drive, *id, speed, travel.retry_s, &|s| links.first_leg(&loc, goal, s, opener())) } else { None };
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
                });
            }
            let g = drive.goto.as_mut().expect("set above");
            if !g.running {
                // A cross-worldspace leg is (re-)routed only while no walk runs (`cross_leg`).
                g.leg = leg;
            }
            if let Some(w) = walker.as_deref_mut() {
                // The paused wander's held stand must not overwrite this walk.
                w.release_held_intent();
            }
            if !fighter && body.taken(Part::Walk, Channel::Pose).is_some() {
                // A reaction drives, a greeting holds the actor still or an activity is on its way
                // out; the walk restarts from wherever it hands back.
                g.running = false;
                g.near_s = 0.0;
                continue;
            }
            let nav = nav.as_deref_mut().expect("a walkable go_to has a corridor");
            if let Some((_, DirectiveKind::Escort { who, to })) = &serving {
                let me = (&Location::new(space.0.clone(), pos), 0.5 * params.height);
                drive.waits = leaders.escort_waits(me, (*who, to), links.active.as_ref().and_then(|a| a.0.as_ref()), drive.waits);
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
            let door = |id: LinkId| links.door(id, opener());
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
                    // AI12e2: the host (`crate::link_cross`) moves the body to `cross.arrive`.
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
                w.release_held_intent();
            }
            let nav = nav.as_deref_mut().expect("follows() asks for a corridor");
            // Its own walking speed: the corridor's is the follow's from here on.
            let own = reaction.is_some_and(|r| r.walk_speed.is_some()) || walker.is_some();
            let f = drive.follow.get_or_insert_with(|| Following::new(id, speed.unwrap_or(nav.follower.speed)));
            if let Some(walk) = speed.filter(|_| own) {
                f.set_walk(walk);
            }
            if !fighter && body.taken(Part::Walk, Channel::Pose).is_some() {
                f.pause();
                continue;
            }
            let at = Location::new(space.0.clone(), pos);
            let leader = leaders.find(who, links.active.as_ref().and_then(|a| a.0.as_ref()));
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
            let end = match extras.as_deref().and_then(|e| e.get(id)) {
                Some(PackageExtra::FollowUntil(end)) => Some(end),
                _ => leaders.end(actor.0, id),
            };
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
                glide_m: crate::door_pass::brake_m(params, loco),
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
                let kept = stack.serving().and_then(|d| post::kept(d, extras.as_deref(), &space.0));
                drive.home_at_first_serve(*id, kept, (pos, yaw), owned)
            } else {
                None
            };
            let routine = Routine { id: *id, kind, home, extras: extras.as_deref(), yaw };
            if let Some(wander) = serve_routine(&routine, walker.as_deref_mut(), &mut drive.stats, &mut logged)
                && let Some((home, facing)) = home.filter(|_| !scripted)
            {
                // MA2d4: a StayNear on an actor spawned without a wander gets the walker `attach`
                // would have given it (the same speed and idle gate).
                let speed = content
                    .as_deref()
                    .zip(character)
                    .and_then(|(c, ch)| record_walk_speed(c, ch))
                    .or_else(|| reaction.and_then(|r| r.walk_speed))
                    .or_else(|| nav.as_ref().map(|n| n.follower.speed));
                if let Some(speed) = speed {
                    let at = Location::new(space.0.clone(), home);
                    let idle_mult = content.as_ref().map(|c| c.idle_mult);
                    commands.entity(entity).try_insert(new_walker(entity, wander, (&at, facing), speed, idle_mult, vocab.as_deref()));
                    drive.stats.walkers_given += 1;
                } else if logged.insert("stay_near (no walk speed)") {
                    debug!("directives: a stay_near on an actor with no walk speed; it stands");
                }
            }
        }
    }
    if let Some(mut runs) = runs {
        record_runs(&mut runs, &ran, &events);
    }
    for e in &events {
        debug!("directive {:?} of actor {:?} ended ({:?})", e.id, e.actor, e.end);
    }
}

/// A served directive the routine runs under.
struct Routine<'a> {
    id: DirectiveId,
    kind: &'a DirectiveKind,
    /// A `StayNear`'s home and the yaw there (none while a reaction owns the actor before its first serve).
    home: Option<(WorldPos, f32)>,
    extras: Option<&'a AiPackageExtras>,
    yaw: f32,
}

/// The routine under a served directive that does not drive the actor itself: a `StayNear`
/// points the wander at its home and radius, or returns the wander to build a walker from when
/// the actor has none; other kinds have no executor yet (module docs).
fn serve_routine(
    r: &Routine<'_>,
    walker: Option<&mut Walker>,
    stats: &mut DirectiveDriveStats,
    logged: &mut BTreeSet<&'static str>,
) -> Option<Wander> {
    match r.kind {
        // AI14: a `UseNear` runs its fallback wander here (the slot use is its own host's), and so does a `Do` (LF-3).
        DirectiveKind::StayNear { .. } | DirectiveKind::UseNear { .. } | DirectiveKind::Do(_) => {
            let (_, radius) = r.kind.stay_near()?;
            let home = r.home?;
            let package = match r.extras.and_then(|e| e.get(r.id)) {
                Some(PackageExtra::Wander(wander) | PackageExtra::Post(wander)) => Some(*wander),
                _ => None,
            };
            if let Some(w) = walker {
                if retarget(w, home, radius, package.map(|p| p.idle_chances), r.yaw) {
                    stats.wander_retargets += 1;
                }
            } else {
                // The stack's `Limit` counts the duration; the walker keeps none.
                let wander = package.unwrap_or(Wander {
                    distance: radius,
                    duration_hours: 0.0,
                    game_hour: 0,
                    idle_chances: [0; 8],
                    repeat: false,
                });
                return Some(Wander { distance: radius, ..wander });
            }
        }
        _ if logged.insert(r.kind.name()) => {
            debug!("directives: no executor for {} yet; the routine keeps the actor", r.kind.name());
        }
        _ => {}
    }
    None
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
    ops: sf_ai::MoveOperatorIds,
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
        // OpenMW `isWithinMaxRange`: not walked, the package stays (a schedule walk is exempt).
        g.running = false;
        stand(nav, intent, ctx.yaw, queries);
        return GoToStep::Standing;
    }
    // OpenMW's end condition: close enough for long enough (the corridor may never arrive in a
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

/// Points the wander at `home` / `radius` (and the idle table, when the directive has one); true
/// if anything changed (the paused step ends and the wander re-chooses).
fn retarget(walker: &mut Walker, (home, facing): (WorldPos, f32), radius: f32, idles: Option<[u8; 8]>, yaw: f32) -> bool {
    let planner = &mut walker.driver.planner;
    let idles = idles.unwrap_or(planner.wander.idle_chances);
    #[allow(clippy::float_cmp)] // the same package's value: equal unless it is another directive
    let same = planner.home == home && planner.wander.distance == radius && planner.wander.idle_chances == idles
        // A body that came in on its post, turned: only there does the yaw matter.
        && (!planner.keeps_post() || planner.facing == Some(facing));
    if same {
        return false;
    }
    planner.home = home;
    planner.facing = Some(facing);
    planner.wander.distance = radius;
    planner.wander.idle_chances = idles;
    resume_wander(Some(walker), yaw);
    true
}

/// A paused wander re-chooses from where the actor stands (a turn to the current yaw ends its
/// paused step at once), as after a reaction.
fn resume_wander(walker: Option<&mut Walker>, yaw: f32) {
    if let Some(w) = walker {
        w.driver.face(FaceTarget::Yaw(yaw), 0.0);
    }
}
