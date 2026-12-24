//! Corridor following on the fixed tick (`docs/specs/nav.md`, NV8): [`NavCorridorPlugin`] steps
//! each mover's [`PathCorridor`] in `FixedUpdate` inside [`ControllerSystems::Drive`] (after
//! [`NavSystems::Publish`] and before [`NavSystems::Queries`]), feeds string-pulled corners into
//! [`PathFollower`], writes [`MoveIntent`], and requests a replan when the corridor is trimmed or
//! drifts beyond local repair.

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use sf_controller::{LocomotionIntent, MoverParams, PathFollower, PathMode};
use sf_controller_bevy::{ControllerSettings, ControllerSystems, Dormant, Held, MoveIntent, Mover};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{
    AgentClassId, CorridorConfig, CorridorLink, Goal, LinkCosts, LinkFailRules, LinkFails, NavError,
    NavRing, NearTile, PathCorridor, PathPriority, PathQuery, PathStatus, PolyFlags, QueryFilter, RequestId, TileState, TraverseKind,
};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{Location, WorldspaceId};

use crate::residency::BakedNavRing;
use crate::{NavDebugPaths, NavMeshes, NavQueries, NavSystems};

/// `ai.nav.corridor.max_corners`: [`CorridorConfig::max_corners`]. `DetourCrowd`'s `DT_CROWDAGENT_MAX_CORNERS`
/// is 4.
pub const CORRIDOR_MAX_CORNERS: Def<u32> = def!(count "ai.nav.corridor.max_corners" = 4)
    .range(1, 64)
    .unit(Unit::Count)
    .help("String-pulled steering corners computed per corridor step at most")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.corridor.lookahead_polys`: [`CorridorConfig::lookahead_polys`]. `DetourCrowd`'s
/// `CHECK_LOOKAHEAD` is 10 polygons.
pub const CORRIDOR_LOOKAHEAD_POLYS: Def<u32> = def!(count "ai.nav.corridor.lookahead_polys" = 10)
    .range(1, 256)
    .unit(Unit::Count)
    .help("Corridor polygons ahead of the walker checked for validity each fixed tick")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.corridor.optimize_range_m`: [`CorridorConfig::optimize_range_m`]. `DetourCrowd`'s default
/// `pathOptimizationRange` is `30 * radius` (~18 m for a 0.6 m diameter humanoid).
pub const CORRIDOR_OPTIMIZE_RANGE_M: Def<f32> = def!(float "ai.nav.corridor.optimize_range_m" = 18.0)
    .range(1.0, 128.0)
    .unit(Unit::Meters)
    .help("Maximum XZ raycast distance used to shortcut visible corridor doglegs")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.corridor.topology_period_s`: [`CorridorConfig::topology_period_s`]. `DetourCrowd`'s
/// `OPT_TIME_THR` is 0.5 s.
pub const CORRIDOR_TOPOLOGY_PERIOD_S: Def<f32> = def!(float "ai.nav.corridor.topology_period_s" = 0.5)
    .range(0.05, 10.0)
    .unit(Unit::Seconds)
    .help("Period between bounded local searches that shortcut topological corridor detours")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.corridor.repair_drift_m`: [`CorridorConfig::repair_drift_m`]. Planar XZ drift threshold
/// between the constrained corridor position and the mover before snapping and repairing locally.
pub const CORRIDOR_REPAIR_DRIFT_M: Def<f32> = def!(float "ai.nav.corridor.repair_drift_m" = 0.75)
    .range(0.1, 10.0)
    .unit(Unit::Meters)
    .help("Planar XZ drift between mover and corridor above which a local repair search runs")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.corridor.repair_nodes`: [`CorridorConfig::repair_nodes`]. `DetourCrowd`'s local sliced
/// search cap (`updateSlicedFindPath` iterations).
pub const CORRIDOR_REPAIR_NODES: Def<u32> = def!(count "ai.nav.corridor.repair_nodes" = 32)
    .range(1, 512)
    .unit(Unit::Count)
    .help("Maximum node expansions for local corridor repair and topology optimization")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.corridor.far_retry_s`: [`NavCorridorSettings::far_retry_s`]. A player on the move brings tiles in all the time, so
/// this is what everybody without a way costs then: one search each per this time. Not measured.
pub const CORRIDOR_FAR_RETRY_S: Def<f32> = def!(float "ai.nav.corridor.far_retry_s" = 10.0)
    .range(1.0, 600.0)
    .unit(Unit::Seconds)
    .help("A walker without a full path asks again at most this often when navmesh tiles changed elsewhere")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.corridor.wait_queue_m`: [`NavCorridorSettings::wait_queue_m`]. Three people with one goal, 1.5 m apart, avoidance on:
/// the second stood 2.4 m behind the first (`people_behind_the_first_at_a_tile_being_built_wait_too`).
pub const CORRIDOR_WAIT_QUEUE_M: Def<f32> = def!(float "ai.nav.corridor.wait_queue_m" = 4.0)
    .range(0.0, 50.0)
    .unit(Unit::Meters)
    .help("Who is held up this near the end of a way that leads on over a navmesh tile being built waits for the tile, as in a queue")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.reach_m`: how near its start (XZ) a body has reached a link.
pub const LINK_REACH_M: Def<f32> = def!(float "ai.nav.link.reach_m" = 0.4)
    .range(0.05, 5.0)
    .unit(Unit::Meters)
    .help("A walker this near a link's start, seen from above, has reached it")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.cost_vault_m`: what a vault costs a path on top of its length ([`LinkCosts`]).
pub const LINK_COST_VAULT_M: Def<f32> = def!(float "ai.nav.link.cost_vault_m" = 4.0)
    .range(0.0, 1000.0)
    .unit(Unit::Meters)
    .help("Walking this much further around is as good as one vault")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.cost_mantle_m`: what a mantle costs a path on top of its length ([`LinkCosts`]).
pub const LINK_COST_MANTLE_M: Def<f32> = def!(float "ai.nav.link.cost_mantle_m" = 8.0)
    .range(0.0, 1000.0)
    .unit(Unit::Meters)
    .help("Walking this much further around is as good as one mantle")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.cost_drop_m`: what a drop costs a path on top of its length ([`LinkCosts`]).
pub const LINK_COST_DROP_M: Def<f32> = def!(float "ai.nav.link.cost_drop_m" = 4.0)
    .range(0.0, 1000.0)
    .unit(Unit::Meters)
    .help("Walking this much further around is as good as one drop")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.cost_jump_m`: what a jump costs a path on top of its length ([`LinkCosts`]).
pub const LINK_COST_JUMP_M: Def<f32> = def!(float "ai.nav.link.cost_jump_m" = 8.0)
    .range(0.0, 1000.0)
    .unit(Unit::Meters)
    .help("Walking this much further around is as good as one jump")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.fail_cost_m`: [`LinkFailRules::cost_m`].
pub const LINK_FAIL_COST_M: Def<f32> = def!(float "ai.nav.link.fail_cost_m" = 50.0)
    .range(0.0, 1000.0)
    .unit(Unit::Meters)
    .help("Extra walk meters a link costs an actor for each time it failed there")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.fail_decay_s`: [`LinkFailRules::decay_s`].
pub const LINK_FAIL_DECAY_S: Def<f32> = def!(float "ai.nav.link.fail_decay_s" = 60.0)
    .range(5.0, 600.0)
    .unit(Unit::Seconds)
    .help("An actor forgets its failures at a link this long after the last one")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// `ai.nav.link.max_fails`: [`LinkFailRules::max_fails`].
pub const LINK_MAX_FAILS: Def<u32> = def!(count "ai.nav.link.max_fails" = 2)
    .range(1, 10)
    .unit(Unit::Count)
    .help("Failures at a link that bar an actor from it until it forgets them")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &CORRIDOR_MAX_CORNERS,
    &CORRIDOR_LOOKAHEAD_POLYS,
    &CORRIDOR_OPTIMIZE_RANGE_M,
    &CORRIDOR_TOPOLOGY_PERIOD_S,
    &CORRIDOR_REPAIR_DRIFT_M,
    &CORRIDOR_REPAIR_NODES,
    &CORRIDOR_FAR_RETRY_S,
    &CORRIDOR_WAIT_QUEUE_M,
    &LINK_REACH_M,
    &LINK_COST_VAULT_M,
    &LINK_COST_MANTLE_M,
    &LINK_COST_DROP_M,
    &LINK_COST_JUMP_M,
    &LINK_FAIL_COST_M,
    &LINK_FAIL_DECAY_S,
    &LINK_MAX_FAILS,
];

/// Corridor maintenance settings (bound live from [`TUNABLES`]).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct NavCorridorSettings {
    pub config: CorridorConfig,
    /// How long between two paths asked for because the mesh changed elsewhere than near the last answer's end, seconds.
    pub far_retry_s: f32,
    /// How near the end of a short way somebody counts as standing at the tile being built there: others may stand in between.
    pub wait_queue_m: f32,
    /// How near its start a link is reached, meters.
    pub link_reach_m: f32,
    /// Extra walk meters by kind of link, on top of the walker's own ([`NavCorridor::filter`]).
    pub link_costs: LinkCosts,
    pub link_fails: LinkFailRules,
}

impl Default for NavCorridorSettings {
    fn default() -> Self {
        Self {
            config: CorridorConfig {
                // tunables: const (bound from CORRIDOR_MAX_CORNERS)
                max_corners: CORRIDOR_MAX_CORNERS.default_value() as usize,
                // tunables: const (bound from CORRIDOR_LOOKAHEAD_POLYS)
                lookahead_polys: CORRIDOR_LOOKAHEAD_POLYS.default_value() as usize,
                optimize_range_m: CORRIDOR_OPTIMIZE_RANGE_M.default_value(),
                topology_period_s: CORRIDOR_TOPOLOGY_PERIOD_S.default_value(),
                repair_drift_m: CORRIDOR_REPAIR_DRIFT_M.default_value(),
                repair_nodes: CORRIDOR_REPAIR_NODES.default_value(),
            },
            far_retry_s: CORRIDOR_FAR_RETRY_S.default_value(),
            wait_queue_m: CORRIDOR_WAIT_QUEUE_M.default_value(),
            link_reach_m: LINK_REACH_M.default_value(),
            link_costs: LinkCosts::default()
                .with_kind(TraverseKind::Vault, LINK_COST_VAULT_M.default_value())
                .with_kind(TraverseKind::Mantle, LINK_COST_MANTLE_M.default_value())
                .with_kind(TraverseKind::Drop, LINK_COST_DROP_M.default_value())
                .with_kind(TraverseKind::Jump, LINK_COST_JUMP_M.default_value()),
            link_fails: LinkFailRules {
                cost_m: LINK_FAIL_COST_M.default_value(),
                decay_s: LINK_FAIL_DECAY_S.default_value(),
                max_fails: LINK_MAX_FAILS.default_value(),
            },
        }
    }
}

/// The feet and limits of a body that walks its [`NavCorridor`] without a [`Mover`] (an action character's): whoever walks it
/// writes this before [`crate::NavSystems::Corridor`] each tick and takes it off when the walk ends. The [`MoveIntent`] is
/// written as for a mover, and whoever steers the body reads it there. Nobody carries it over a link, so its paths keep to
/// the ground ([`CorridorBody::crosses_links`]).
#[derive(Component, Clone, Copy, Debug)]
pub struct NavBody {
    pub position: WorldPos,
    pub params: MoverParams,
}

/// Why a body did not cross a link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkFailure {
    /// The move took too long, or never began.
    Timeout,
    /// Something stands in the way, or another body holds the ledge.
    Blocked,
    /// The body has no such move here.
    Envelope,
    /// The link went away with its tile or was switched off.
    Disabled,
    /// A blow, a fall or its owner stopped the move.
    Interrupted,
}

impl LinkFailure {
    /// Whether the actor should think twice about that link: not when the link itself is fine.
    pub fn counts(self) -> bool {
        matches!(self, Self::Timeout | Self::Blocked | Self::Envelope)
    }
}

/// How crossing a link ended ([`NavCorridor::answer_link`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LinkAnswer {
    /// The body stands at the link's far end.
    Done,
    /// The body stands somewhere on the ground.
    Failed(LinkFailure),
}

/// A link a corridor waits at while the body's own moves cross it.
#[derive(Clone, Debug, PartialEq)]
struct LinkWait {
    link: CorridorLink,
    lost: bool,
    answer: Option<LinkAnswer>,
}

/// What changed since a request whose answer named the tiles it ended near.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Change {
    #[default]
    Nothing,
    /// The mesh, elsewhere, and this is the corridor's tick to ask again for that: the only way round may lead over a far tile.
    Far,
    /// One of those tiles.
    Near,
}

/// What the last answer to a path request hung on.
#[derive(Clone, Debug, Default)]
struct LastAnswer {
    /// No path, and a tile near its start or under its goal is being built: "not yet".
    waiting: bool,
    /// The tiles it ended near, when it failed or fell short ([`sf_nav::PathReply::near_end`]): with them, a change of one of
    /// these re-arms at once, any other only now and then ([`Change::Far`]).
    near: Option<Vec<NearTile>>,
    changed: Change,
    /// They were compared with the ring since the answer.
    checked: bool,
    /// The body is at the end of the path it gave, or so near ([`NavCorridorSettings::wait_queue_m`]) that it may stand
    /// behind others there.
    near_end: bool,
}

impl LastAnswer {
    /// One of the tiles is being built.
    fn near_builds(&self) -> bool {
        self.near.iter().flatten().any(|n| n.state == Some(TileState::Building))
    }
}

/// Drives a [`Mover`] along a navmesh [`PathCorridor`] via [`PathFollower`] (`NV8`).
#[derive(Component, Clone, Debug)]
pub struct NavCorridor {
    pub actor: ActorKey,
    pub class: AgentClassId,
    pub filter: QueryFilter,
    pub priority: PathPriority,
    pub worldspace: WorldspaceId,
    pub goal: Option<Location>,
    pub corridor: Option<PathCorridor>,
    pub follower: PathFollower,
    pub pending: Option<RequestId>,
    pub arrived: bool,
    /// The last path request or corridor step failed. While set, no request is issued until a
    /// re-arm: a new goal ([`Self::set_goal`] clears it) or a [`NavMeshes`] change since the last
    /// request (one retry per change, like Detour's `DT_CROWDAGENT_TARGET_FAILED` sticking until a
    /// new target, plus UE's repath on navmesh update). A successful reply clears it. A request that found no path beside
    /// a tile still being built leaves it unset ([`Self::awaits_tiles`]).
    pub failed: Option<NavError>,
    /// [`NavMeshes`] changed since the last request was issued. Where nobody keeps count of tiles this re-arms one retry
    /// while [`Self::failed`] is set, and asks again at the end of a path that fell short.
    mesh_changed_since_request: bool,
    last: LastAnswer,
    waits: Option<LinkWait>,
    fails: LinkFails,
    /// The next path leads at least this far (m) from the goal, not to it ([`Self::set_away`]).
    away: Option<f32>,
    /// The body does not cross links ([`CorridorBody::crosses_links`]): no path is asked over one.
    grounded: bool,
}

impl NavCorridor {
    pub fn new(actor: ActorKey, class: AgentClassId, worldspace: WorldspaceId, speed: f32) -> Self {
        Self {
            actor,
            class,
            filter: QueryFilter::default(),
            priority: PathPriority::Normal,
            worldspace,
            goal: None,
            corridor: None,
            follower: PathFollower::new(Vec::new(), PathMode::Once, speed),
            pending: None,
            arrived: false,
            failed: None,
            mesh_changed_since_request: false,
            last: LastAnswer::default(),
            waits: None,
            fails: LinkFails::default(),
            away: None,
            grounded: false,
        }
    }

    #[must_use]
    pub fn with_filter(mut self, filter: QueryFilter) -> Self {
        self.filter = filter;
        self
    }

    #[must_use]
    pub fn with_priority(mut self, priority: PathPriority) -> Self {
        self.priority = priority;
        self
    }

    /// Sets a new goal location, resetting arrival/failure state and requesting a path on the next
    /// fixed tick.
    pub fn set_goal(&mut self, goal: Location) {
        self.worldspace = goal.worldspace.clone();
        self.goal = Some(goal);
        self.away = None;
        self.corridor = None;
        self.pending = None;
        self.arrived = false;
        self.forget_answer();
        self.follower.set_corridor_corners(&[], true);
    }

    /// Goes away from `from`: to the place at least `min_dist` meters off that is quickest to reach, or the farthest there
    /// is ([`Goal::Away`]). [`Self::goal`] is `from` until the path is in, then the path's end.
    pub fn set_away(&mut self, from: Location, min_dist: f32) {
        self.set_goal(from);
        self.away = Some(min_dist);
    }

    /// Other rules for the ways it may take: a path found or asked for under the old ones is asked for again. One it
    /// waits at a link of is kept until the answer.
    pub fn set_filter(&mut self, filter: QueryFilter) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.pending = None;
        self.forget_answer();
        if self.waits.is_none() {
            self.corridor = None;
        }
    }

    /// Moves the goal (someone it walks after) and asks for a path there, walking on along the corridor it has until
    /// that path is in (as Detour's crowd does with a moved target). Without a corridor in the goal's worldspace, or
    /// while another path is still asked for, this is [`Self::set_goal`].
    pub fn move_goal(&mut self, goal: Location) {
        let walks_on = self.pending.is_none() && !self.arrived && self.worldspace == goal.worldspace;
        let Some(corridor) = self.corridor.as_mut().filter(|_| walks_on) else {
            self.set_goal(goal);
            return;
        };
        corridor.mark_needs_replan();
        self.goal = Some(goal);
        self.away = None;
        self.forget_answer();
    }

    /// Clears the active goal and stops following.
    pub fn clear_goal(&mut self) {
        self.goal = None;
        self.away = None;
        self.corridor = None;
        self.pending = None;
        self.arrived = false;
        self.forget_answer();
        self.follower.set_corridor_corners(&[], true);
    }

    pub fn is_arrived(&self) -> bool {
        self.arrived
    }

    pub fn corridor(&self) -> Option<&PathCorridor> {
        self.corridor.as_ref()
    }

    /// The link this corridor has reached. It stands still, steers nothing and asks no path until
    /// [`Self::answer_link`]: whoever crosses links owns the body meanwhile. A new goal waits too.
    pub fn at_link(&self) -> Option<&CorridorLink> {
        self.waits.as_ref().filter(|w| w.answer.is_none()).map(|w| &w.link)
    }

    /// The link of [`Self::at_link`] left the mesh (its tile dropped or rebuilt) or was disabled:
    /// don't start its move any more; one under way is finished.
    pub fn link_lost(&self) -> bool {
        self.waits.as_ref().is_some_and(|w| w.lost)
    }

    /// Ends the wait at a link, once the body stands on the ground again: the corridor goes on past
    /// it, or asks a new path from there.
    pub fn answer_link(&mut self, answer: LinkAnswer) {
        if let Some(w) = &mut self.waits {
            w.answer = Some(answer);
        }
    }

    /// How far from the goal (XZ, meters) the path under way ends, when there is none to the goal itself
    /// ([`PathStatus::Partial`]). Its walk ends there, neither [`Self::is_arrived`] nor [`Self::failed`].
    #[must_use]
    pub fn falls_short(&self) -> Option<f32> {
        let c = self.corridor.as_ref().filter(|c| c.status() == PathStatus::Partial)?;
        let off = c.target().pos.delta_f32(c.goal().pos);
        Some(off.x.hypot(off.z))
    }

    /// The last answer is no path, or one that falls short, only for now: beside its end, or under the goal, a tile is still
    /// being built ([`TileState::Building`]). The corridor asks again by itself once that tile is there or won't be, so
    /// whoever gives up on [`Self::failed`] or [`Self::falls_short`] waits instead. The wait ends with the builds: every one
    /// ends, also in a tile that failed.
    #[must_use]
    pub fn awaits_tiles(&self) -> bool {
        self.last.waiting || (self.last.near_builds() && self.falls_short().is_some())
    }

    /// Whether it stands where the way ends for now ([`Self::awaits_tiles`]): no way yet, or at the end of the short one,
    /// others perhaps before it.
    /// Somebody on the way there is no such case: what holds them up is not the missing tile.
    #[must_use]
    pub fn stands_for_tiles(&self) -> bool {
        self.last.waiting || (self.last.near_end && self.awaits_tiles())
    }

    /// Whether what the last answer hung on is another now, so a new request may answer better.
    fn rearmed(&self) -> bool {
        if self.last.near.is_some() { self.last.changed != Change::Nothing } else { self.mesh_changed_since_request }
    }

    /// No request in flight, and the last one found a path (or was re-armed since).
    fn may_request(&self) -> bool {
        self.pending.is_none() && ((self.failed.is_none() && !self.last.waiting) || self.rearmed())
    }

    /// The last answer counts no longer.
    fn forget_answer(&mut self) {
        self.failed = None;
        self.last = LastAnswer::default();
    }

    /// Takes in what changed since the last tick: the mesh, and the tiles the last answer ended near.
    fn note_changes(&mut self, seen: &Changes) {
        self.mesh_changed_since_request |= seen.mesh;
        if let (Some(near), Some(ring)) = (&self.last.near, seen.ring)
            && (seen.ring_changed || !self.last.checked)
        {
            self.last.checked = true;
            if near.iter().any(|n| ring.state(&n.key) != n.state) {
                self.last.changed = Change::Near;
            }
        }
        // Not kept for a later tick: two in one period would be the more likely the longer a walk to the path's end takes.
        if self.last.changed != Change::Near {
            let far = self.mesh_changed_since_request && far_turn(self.actor, seen.tick, seen.far_period);
            self.last.changed = if far { Change::Far } else { Change::Nothing };
        }
    }

    /// The actor's filter with what links cost it now.
    fn query_filter(&self, settings: &NavCorridorSettings) -> QueryFilter {
        let mut f = self.filter.clone();
        if self.grounded {
            f.exclude |= PolyFlags::LINK;
        }
        if f.uses_links() {
            for kind in TraverseKind::ALL {
                f.links.set_kind(kind, f.links.of_kind(kind) + settings.link_costs.of_kind(kind));
            }
            self.fails.add_to(&mut f.links, &settings.link_fails);
        }
        f
    }

    /// Whether the body crosses links from now on. One that no longer does leaves the link it waits at, and a way that may
    /// lead over one: it asks for another.
    fn set_grounded(&mut self, grounded: bool, queries: &mut NavQueries) {
        if self.grounded == grounded {
            return;
        }
        self.grounded = grounded;
        if grounded && self.filter.uses_links() {
            self.waits = None;
            self.corridor = None;
            self.forget_answer();
            self.take_back(queries);
        }
    }

    /// Cancels the request in flight. What it was asked for still counts: the last answer is compared anew.
    fn take_back(&mut self, queries: &mut NavQueries) {
        if let Some(id) = self.pending.take() {
            queries.cancel(id);
            self.last.checked = false;
            self.mesh_changed_since_request = true;
        }
    }

    /// Queues a path from `from` to the goal, replacing the actor's other requests.
    fn request_path(
        &mut self,
        queries: &mut NavQueries,
        from: Location,
        settings: &NavCorridorSettings,
    ) {
        let Some(goal) = self.goal.clone() else {
            return;
        };
        queries.cancel_actor(self.actor);
        let to = match self.away {
            Some(min_dist) => Goal::Away { from: goal, min_dist },
            None => Goal::Point(goal),
        };
        let q = PathQuery::new(self.class, from, to, self.query_filter(settings));
        self.pending = Some(queries.request(self.actor, q, self.priority));
        self.mesh_changed_since_request = false;
        self.last.changed = Change::Nothing;
    }
}

/// Whether `tick` is `actor`'s in a period of `period` ticks: one in each, spread over the actors.
fn far_turn(actor: ActorKey, tick: u64, period: u64) -> bool {
    // tunables: const (2^64 over the golden ratio: spreads keys that differ in their low bits only)
    const SPREAD: u64 = 0x9E37_79B9_7F4A_7C15;
    #[allow(clippy::cast_possible_truncation, reason = "both halves are mixed in")]
    let key = (actor.0 ^ (actor.0 >> 64)) as u64;
    let slot = (key.wrapping_mul(SPREAD) >> 32) % period.max(1);
    tick % period.max(1) == slot
}

/// What a tick finds changed around every corridor.
struct Changes<'a> {
    tick: u64,
    /// [`NavCorridorSettings::far_retry_s`] in ticks.
    far_period: u64,
    mesh: bool,
    ring: Option<&'a NavRing>,
    ring_changed: bool,
}

/// Steps [`NavCorridor`] components in `FixedUpdate` inside [`ControllerSystems::Drive`].
pub struct NavCorridorPlugin;

impl Plugin for NavCorridorPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(NavCorridorSettings::default())
            .configure_sets(
                FixedUpdate,
                NavSystems::Corridor
                    .in_set(ControllerSystems::Drive)
                    .after(NavSystems::Publish)
                    .before(NavSystems::Queries),
            )
            .add_systems(FixedUpdate, drive_corridors.in_set(NavSystems::Corridor));
        let _corners = app
            .add_tunable(&CORRIDOR_MAX_CORNERS)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.config.max_corners = v as usize);
        let _lookahead = app
            .add_tunable(&CORRIDOR_LOOKAHEAD_POLYS)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.config.lookahead_polys = v as usize);
        let _opt_range = app
            .add_tunable(&CORRIDOR_OPTIMIZE_RANGE_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.config.optimize_range_m = v);
        let _topo = app
            .add_tunable(&CORRIDOR_TOPOLOGY_PERIOD_S)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.config.topology_period_s = v);
        let _drift = app
            .add_tunable(&CORRIDOR_REPAIR_DRIFT_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.config.repair_drift_m = v);
        let _nodes = app
            .add_tunable(&CORRIDOR_REPAIR_NODES)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.config.repair_nodes = v);
        let _far = app
            .add_tunable(&CORRIDOR_FAR_RETRY_S)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.far_retry_s = v);
        let _queue = app
            .add_tunable(&CORRIDOR_WAIT_QUEUE_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.wait_queue_m = v);
        let _reach = app
            .add_tunable(&LINK_REACH_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.link_reach_m = v);
        let _fail_cost = app
            .add_tunable(&LINK_FAIL_COST_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.link_fails.cost_m = v);
        let _fail_decay = app
            .add_tunable(&LINK_FAIL_DECAY_S)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.link_fails.decay_s = v);
        let _max_fails = app
            .add_tunable(&LINK_MAX_FAILS)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.link_fails.max_fails = v);
        let _vault = app
            .add_tunable(&LINK_COST_VAULT_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.link_costs.set_kind(TraverseKind::Vault, v));
        let _mantle = app
            .add_tunable(&LINK_COST_MANTLE_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.link_costs.set_kind(TraverseKind::Mantle, v));
        let _drop = app
            .add_tunable(&LINK_COST_DROP_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.link_costs.set_kind(TraverseKind::Drop, v));
        let _jump = app
            .add_tunable(&LINK_COST_JUMP_M)
            .bind_resource(|s: &mut NavCorridorSettings, v| s.link_costs.set_kind(TraverseKind::Jump, v));
    }
}

#[allow(
    clippy::needless_pass_by_value,
    clippy::too_many_arguments,
    clippy::type_complexity
)]
fn drive_corridors(
    time: Res<Time>,
    fixed_time: Option<Res<Time<Fixed>>>,
    ctrl: Option<Res<ControllerSettings>>,
    settings: Res<NavCorridorSettings>,
    meshes: Option<Res<NavMeshes>>,
    ring: Option<Res<BakedNavRing>>,
    mut queries: Option<ResMut<NavQueries>>,
    mut debug_paths: Option<ResMut<NavDebugPaths>>,
    mut movers: Query<(AnyOf<(&Mover, &NavBody)>, &mut MoveIntent, &mut NavCorridor, Has<Dormant>, Has<Held>)>,
    mut lent: Query<&mut NavCorridor, (Without<Mover>, Without<NavBody>)>,
) {
    let Some(meshes) = meshes else { return };
    let Some(ref mut queries) = queries else {
        return;
    };
    // Tile loads/drops mutate `NavMeshes` through `ResMut` (residency, runtime patches).
    let ring_changed = ring.as_ref().is_some_and(DetectChanges::is_changed);
    let step = fixed_time.map_or(1.0 / 60.0, |t| t.timestep().as_secs_f32());
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a few minutes of ticks at most")]
    let far_period = (settings.far_retry_s / step).ceil() as u64;
    let seen = Changes { tick: queries.tick(), far_period, mesh: meshes.is_changed(), ring: ring.as_ref().map(|r| r.ring()), ring_changed };
    let raw_dt = if time.delta_secs() > 0.0 { time.delta_secs() } else { step };
    let dt = ctrl.map_or(raw_dt, |c| raw_dt.min(c.max_dt));

    for (body, mut intent, mut nav, dormant, held) in &mut movers {
        let (position, params, crosses_links) = match body {
            (Some(m), _) => (m.loco.position, &m.params, true),
            (None, Some(b)) => (b.position, &b.params, false),
            (None, None) => unreachable!("`AnyOf` matches at least one"),
        };
        nav.note_changes(&seen);
        let body = CorridorBody {
            position,
            params,
            inactive: dormant || held,
            crosses_links,
        };
        let out =
            step_corridor(&body, &mut nav, dt, &settings, &*meshes.0, queries, debug_paths.as_deref_mut());
        if let Some(out) = out {
            intent.0 = out;
        }
    }
    // A body another owner moves: whether the mesh changed, and the link it crosses is still there.
    for mut nav in &mut lent {
        nav.note_changes(&seen);
        if nav.at_link().is_some() {
            settle_link(&mut nav, &*meshes.0, queries, &settings);
        }
    }
}

/// The body a corridor steers.
#[derive(Clone, Copy, Debug)]
pub struct CorridorBody<'a> {
    pub position: WorldPos,
    pub params: &'a MoverParams,
    /// Asleep or held by another owner: nothing is steered or asked.
    pub inactive: bool,
    /// Somebody takes this body over the links its filter lets it use ([`NavCorridor::at_link`]). If not, its paths keep to
    /// the ground, whatever the filter says.
    pub crosses_links: bool,
}

/// Steps one corridor by a tick: what its body should do, `None` to leave the body's intent alone.
/// [`NavCorridorPlugin`] runs it for every [`Mover`] and [`NavBody`]; the owner of another kind of body calls it.
pub fn step_corridor(
    body: &CorridorBody,
    nav: &mut NavCorridor,
    dt: f32,
    settings: &NavCorridorSettings,
    backend: &dyn sf_nav::NavBackend,
    queries: &mut NavQueries,
    debug_paths: Option<&mut NavDebugPaths>,
) -> Option<LocomotionIntent> {
    const IDLE: Option<LocomotionIntent> = Some(LocomotionIntent::IDLE);
    nav.fails.tick(dt);
    nav.set_grounded(!body.crosses_links, queries);
    if !settle_link(nav, backend, queries, settings) {
        return if body.inactive { None } else { IDLE };
    }
    if body.inactive {
        nav.take_back(queries);
        return None;
    }
    if nav.goal.is_none() {
        nav.take_back(queries);
        nav.corridor = None;
        return IDLE;
    }

    if !poll_pending_reply(body.params, nav, queries, settings, debug_paths) {
        return IDLE;
    }

    let from = Location::new(nav.worldspace.clone(), body.position);
    let needs_initial_or_replan = nav
        .corridor
        .as_ref()
        .is_none_or(PathCorridor::needs_replan);
    if !nav.arrived && needs_initial_or_replan && nav.may_request() {
        nav.request_path(queries, from.clone(), settings);
    }
    let (may_replan, rearmed) = (nav.may_request(), nav.rearmed());
    let build_ended = nav.last.changed == Change::Near && nav.awaits_tiles();

    let Some(c) = &mut nav.corridor else {
        return IDLE;
    };
    match c.step(backend, from.clone(), dt, &settings.config) {
        Ok(_) => {}
        Err(NavError::MeshChanged) => {
            c.mark_needs_replan();
        }
        Err(e) => {
            nav.forget_answer();
            nav.failed = Some(e);
            nav.corridor = None;
            return IDLE;
        }
    }

    // The corridor's own steering stops at a link: the body comes to rest at its start, and waits
    // there for whoever crosses links.
    let at_link = c.link_ahead().map(|l| l.from.pos);
    if let Some(at) = at_link {
        let off = body.position.delta_f32(at);
        if off.x.hypot(off.z) <= settings.link_reach_m
            && let Some(link) = c.pass_link()
        {
            nav.waits = Some(LinkWait { link, lost: false, answer: None });
            return IDLE;
        }
    }

    // At the end of a path that fell short, a tile that came in there may lead on. The body may have run past that end. A
    // build that ended there is asked about at once, wherever the body is: it may never get to the end.
    let end = c.target().pos.delta_f32(body.position);
    let at_end = c.corners().is_empty() || end.x.hypot(end.z) <= nav.follower.arrival_radius;
    nav.last.near_end = at_end || end.x.hypot(end.z) <= settings.wait_queue_m;
    let may_lead_on = c.status() == PathStatus::Partial && (build_ended || (at_end && rearmed));
    let needs_replan = c.needs_replan() || may_lead_on;
    let stop_at_end = c.stop_at_end() || at_link.is_some();
    let mut corners: Vec<WorldPos> = c.corners().iter().map(|l| l.pos).collect();
    if corners.is_empty() && stop_at_end {
        corners.push(c.target().pos);
    }
    // Gated like the request above: a failed replan keeps following the valid prefix without
    // re-requesting every tick (request spam into the NV6 service) until a re-arm.
    if needs_replan && may_replan {
        nav.request_path(queries, from, settings);
    }
    nav.follower.set_corridor_corners(&corners, stop_at_end);
    let out = nav.follower.update(body.position, dt);
    if out.finished && stop_at_end && at_link.is_none() {
        nav.arrived = true;
        nav.corridor = None;
        nav.take_back(queries);
        return IDLE;
    }
    Some(out.intent)
}

/// Whether the corridor steers: `false` while it waits at a link. An answer ends the wait.
fn settle_link(
    nav: &mut NavCorridor,
    backend: &dyn sf_nav::NavBackend,
    queries: &mut NavQueries,
    settings: &NavCorridorSettings,
) -> bool {
    let Some(w) = &mut nav.waits else {
        return true;
    };
    let Some(answer) = w.answer else {
        w.lost |= !backend.is_valid_poly(w.link.poly, &nav.filter);
        // A path asked for before the link was reached starts on the wrong side of it.
        nav.take_back(queries);
        return false;
    };
    let link = w.link.id;
    nav.waits = None;
    if let LinkAnswer::Failed(why) = answer {
        if why.counts() {
            nav.fails.fail(link, &settings.link_fails);
        }
        nav.corridor = None;
        // The way failed, not the goal: one more try, whatever a request said before.
        nav.forget_answer();
    }
    true
}

/// `false`: no path to follow this tick.
fn poll_pending_reply(
    params: &MoverParams,
    nav: &mut NavCorridor,
    queries: &mut NavQueries,
    settings: &NavCorridorSettings,
    debug_paths: Option<&mut NavDebugPaths>,
) -> bool {
    let Some(id) = nav.pending else {
        return true;
    };
    let Some(reply) = queries.take(id) else {
        return true;
    };
    nav.pending = None;
    nav.last = LastAnswer { near: reply.near_end, ..LastAnswer::default() };
    match reply.result {
        Ok(mut path) => {
            if nav.away.take().is_some() && let Some(end) = path.waypoints.last() {
                // Its end is the goal from here on, so it leads there: the walk arrives, however near that is.
                nav.goal = Some(end.clone());
                path.status = PathStatus::Complete;
            }
            if let Some(goal) = nav.goal.clone() {
                let mut c = nav
                    .corridor
                    .take()
                    .unwrap_or_else(|| PathCorridor::new(nav.class, nav.filter.clone()));
                c.set_filter(nav.query_filter(settings));
                match c.load(goal, &path) {
                    Ok(()) => {
                        nav.corridor = Some(c);
                        nav.failed = None;
                        nav.follower = nav.follower.clone().for_mover(params);
                        if let Some(dbg) = debug_paths {
                            dbg.record(nav.actor.0.to_string(), &path);
                        }
                    }
                    Err(e) => {
                        nav.failed = Some(e);
                        return false;
                    }
                }
            }
            true
        }
        Err(NavError::MeshChanged) => true,
        Err(e) => {
            nav.last.waiting = nav.last.near_builds();
            nav.failed = (!nav.last.waiting).then_some(e);
            false
        }
    }
}
