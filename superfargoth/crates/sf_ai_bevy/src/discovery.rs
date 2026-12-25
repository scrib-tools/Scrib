//! Concern discovery and noticing on the host (`AI21`; world-reactions.md "Pipeline" 4-5, ai.md "Tiers and
//! budget"): each simulated actor finds the board's concerns at its own tier's precision ([`sf_ai::discover`]),
//! [`sf_ai::notice`] chooses what it does about them, and a heavy rung that wins the drive arbiter pushes a
//! `Reaction` investigation on its stack.
//!
//! - **The game's system** calls [`AiDiscovery::step`] once per fixed tick in [`AiDiscoverySystems`] (after the
//!   board's raises, [`crate::AiConcernSystems`]) with its own [`StackPolicy`] and event sink, as it calls
//!   [`crate::AiScheduleTick::apply`]: the push is the game's stack rules.
//! - **Tier 2** (and actors without an [`AiTier`]): at each decision, the concerns its rays reached since the
//!   last one are noticed, then the nearest `ai.discover.max_checks` concerns are queued on the shared
//!   [`AiRays`] queue (`RayKind::Concern`, ≤ 2 rays each); their results come back in a later tick's
//!   [`AiRays::results`] and are kept per actor until its next decision.
//! - **Tier 1**: at each (≈1 Hz) decision, the concerns of its room (`ai.discover.room_radius_m`, and the
//!   [`AiRoom`] the host gives, when both are known). No ray.
//! - **Tier 0**: the actors the last tier-0 step stepped ([`AiLogical::take_edges`]) and that stand at their
//!   place (no route): every concern within `ai.discover.place_radius_m`, in one step; a pushed investigation
//!   wakes the state ([`AiLogical::wake`]). At most `ai.discover.edges_per_tick` edges are served per tick, oldest
//!   first; the rest wait in [`AiEdgeBacklog`] for the next ticks (BG-143: 512 edges in one step cost 2.3 ms, a
//!   hitch when a city changes shift on the hour). A waiting actor is served from its state at that tick: one that
//!   left (a route) or was promoted is dropped, one with two edges waiting is served once.
//! - **Choose**: [`sf_ai::notice`] over the found concerns with the loaded [`AiConcernRules`], the host's
//!   [`AiRelations`] and the actor's [`sf_ai::NoticeMemory`] (kept per actor in [`AiNoticers`] whatever its tier, so
//!   the rate limit carries across tier changes). A heavy rung fills the `Notice` drive's inputs and runs
//!   [`sf_ai::arbitrate`] over [`AiDrives`] (actors with a directive stack only); when the `notice` drive wins,
//!   [`sf_ai::push_investigation`]. Every notice is written as an [`AiNoticed`] message (the Glance and Bark
//!   overlays' consumers read it: the look-at, `AI30`'s bark cue).
//!
//! Not here: who owns what beyond [`sf_ai::Concern::owner`] (the game's [`AiRelations`]), Confront/Report
//! (`AI22`), actor-state concerns (`AI28b`). Nothing is saved: the memory and pending sightings are
//! per-tick state, the investigation is on the saved stack.

use std::any::Any;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use glam::Vec3;
use sf_ai::{
    ActorKey, AllocConfig, ArbiterState, CombatInputs, Concern, ConcernId, ConcernRelation, DirectiveDone, DirectiveId, DiscoverConfig, DriveId,
    DriveLoadReport, Drives, GameTime, Inputs, NoticeInputs, NoticeMemory, Noticed, OwnerOrStranger, RelationOf,
    StackPolicy, Tier, arbitrate, concern_ray, concern_seen, notice, push_investigation, room_pass, schedule_edge, sight_checks,
};
use sf_controller_bevy::{Dormant, Mover};
use sf_ids::GameInstant;
use sf_records::RecordDb;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;

use crate::alloc::{AiAllocSettings, AiAllocStats, AiTier};
use crate::concerns::{AiConcernBoard, AiConcernFeeds, AiConcernRules, AiConcernSystems, AiNoticeConfig};
use crate::logical::AiLogical;
use crate::perception::AiObserver;
use crate::sight::{AiPerceptClock, AiRays};
use crate::{AiActor, AiDirectives};

pub const SIGHT_RADIUS_M: Def<f32> = def!(float "ai.discover.sight_radius_m" = 15.0)
    .range(1.0, 60.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How far a full-detail NPC sees a concern (a dark lamp, an open door) when its ray is clear (AI21, tier 2)");
pub const ROOM_RADIUS_M: Def<f32> = def!(float "ai.discover.room_radius_m" = 8.0)
    .range(1.0, 40.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How near a reduced-detail NPC must be to a concern to notice it without a ray, its 'room' (AI21, tier 1)");
pub const PLACE_RADIUS_M: Def<f32> = def!(float "ai.discover.place_radius_m" = 12.0)
    .range(1.0, 60.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("How far from the place it arrives at an off-screen NPC finds that place's concerns at once (AI21, tier 0)");
pub const MAX_CHECKS: Def<u32> = def!(count "ai.discover.max_checks" = 4)
    .range(1, 16)
    .unit(Unit::Count)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Concerns a full-detail NPC tests per decision, nearest first, each by at most 2 rays (AI21 ray budget)");
pub const RAY_LOW_M: Def<f32> = def!(float "ai.discover.ray_low_m" = 0.3)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Height above a concern's point of its first sight ray's end (AI21)");
pub const RAY_HIGH_M: Def<f32> = def!(float "ai.discover.ray_high_m" = 1.2)
    .range(0.0, 3.0)
    .unit(Unit::Meters)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Height of the fallback ray's end, cast only when the first is blocked (over a counter or a low wall; AI21)");

pub const EDGES_PER_TICK: Def<u32> = def!(count "ai.discover.edges_per_tick" = 64)
    .range(1, 1024)
    .unit(Unit::Count)
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live)
    .help("Off-screen NPCs arriving at their place whose concerns are checked per tick; the rest wait (BG-143; Guess: ~0.3 ms at AIM2's 4.4 us/edge)");

/// The discovery tunables (`ai.discover.*`), bound by [`crate::AiConcernPlugin`].
pub const DISCOVER_TUNABLES: &[&dyn AnyDef] =
    &[&SIGHT_RADIUS_M, &ROOM_RADIUS_M, &PLACE_RADIUS_M, &MAX_CHECKS, &RAY_LOW_M, &RAY_HIGH_M, &EDGES_PER_TICK];

/// Discovery tunables from the store.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct AiDiscoverConfig(pub DiscoverConfig);

/// A relation hook the host can find again by type ([`AiRelations::hook_mut`]).
pub trait RelationHook: RelationOf + Any + Send + Sync {}

impl<T: RelationOf + Any + Send + Sync> RelationHook for T {}

/// The host's relation hook (module docs): [`OwnerOrStranger`] until the game inserts its own.
#[derive(Resource)]
pub struct AiRelations(pub Box<dyn RelationHook>);

impl Default for AiRelations {
    fn default() -> Self {
        Self(Box::new(OwnerOrStranger))
    }
}

impl AiRelations {
    /// The installed hook as `T` (`AI21c`: the game updates its snapshot in place), `None` when another
    /// hook is installed.
    pub fn hook_mut<T: RelationHook>(&mut self) -> Option<&mut T> {
        (&mut *self.0 as &mut dyn Any).downcast_mut::<T>()
    }

    /// The installed hook as `T`, `None` when another hook is installed.
    #[must_use]
    pub fn hook<T: RelationHook>(&self) -> Option<&T> {
        (&*self.0 as &dyn Any).downcast_ref::<T>()
    }
}

/// `&dyn RelationOf` as a sized hook.
struct Relations<'a>(&'a dyn RelationHook);

impl RelationOf for Relations<'_> {
    fn relation(&self, observer: ActorKey, concern: &Concern) -> ConcernRelation {
        self.0.relation(observer, concern)
    }

    fn temperament(&self, observer: ActorKey) -> Option<sf_ai::TemperamentId> {
        self.0.temperament(observer)
    }
}

/// The drive records the arbiter runs (`sf.ai.drive`, `sf.ai.consideration`) and the `Notice` inputs.
#[derive(Resource, Clone, Debug)]
pub struct AiDrives {
    /// `None`: no drive records (the shipped file broken), so nothing is investigated.
    pub drives: Option<Drives>,
    pub inputs: NoticeInputs,
    /// The combat and flee drives' inputs (`AI15b`).
    pub combat_inputs: CombatInputs,
    notice: Option<DriveId>,
    combat: Option<DriveId>,
}

impl AiDrives {
    /// Builds the drives of `db` over the `Notice` inputs.
    ///
    /// # Errors
    /// Unknown names or bad values in the records.
    pub fn build(db: &RecordDb) -> Result<Self, DriveLoadReport> {
        let mut vocab = Inputs::new();
        let inputs = NoticeInputs::register(&mut vocab);
        let combat_inputs = CombatInputs::register(&mut vocab);
        let drives = Drives::build(db, &vocab)?;
        let notice = drives.drive_id(sf_ai::NOTICE_DRIVE);
        let combat = drives.drive_id(sf_ai::COMBAT_DRIVE);
        Ok(Self { drives: Some(drives), inputs, combat_inputs, notice, combat })
    }

    /// The `notice` drive's id (`None`: the records have none, so nothing is investigated).
    #[must_use]
    pub fn notice(&self) -> Option<DriveId> {
        self.notice
    }

    /// The `combat` drive's id (`None`: the records have none, so nobody fights).
    #[must_use]
    pub fn combat(&self) -> Option<DriveId> {
        self.combat
    }
}

impl Default for AiDrives {
    /// The framework's drives ([`sf_ai::DEFAULT_DRIVES`]).
    fn default() -> Self {
        let mut db = RecordDb::new();
        let source = db.add_source("sf_ai", &[]);
        let built = sf_ai::register_drive_kinds(&mut db)
            .ok()
            .and_then(|()| sf_ai::apply_default_drives(&mut db, source).ok())
            .and_then(|_| Self::build(&db).ok());
        // The shipped file is parsed by sf_ai's tests: an empty set only if it were broken.
        built.unwrap_or_else(|| {
            let mut vocab = Inputs::new();
            let inputs = NoticeInputs::register(&mut vocab);
            Self { drives: None, inputs, combat_inputs: CombatInputs::register(&mut vocab), notice: None, combat: None }
        })
    }
}

/// Reads `db`'s drives into [`AiDrives`]; on refused records logs them (target `sf_ai`) and keeps the drives it
/// had, and a db that defines no drive keeps them too (an app without the host's base records). Returns whether
/// it loaded. The host applies [`sf_ai::DEFAULT_DRIVES`] below its mods first.
pub fn load_drives(world: &mut World, db: &RecordDb) -> bool {
    match AiDrives::build(db) {
        Ok(d) if d.drives.as_ref().is_none_or(Drives::is_empty) => false,
        Ok(d) => {
            world.insert_resource(d);
            true
        }
        Err(report) => {
            log::error!(target: "sf_ai", "drives refused: {report:?}");
            false
        }
    }
}

/// The room a tier-1 actor is in, as the host keys rooms (the concerns' `room`); absent: radius only.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiRoom(pub u64);

/// One actor's noticing state (module docs).
#[derive(Clone, Debug, Default)]
struct Noticer {
    /// Concerns its rays reached since its last decision.
    seen: Vec<ConcernId>,
    memory: NoticeMemory,
    arbiter: ArbiterState,
}

/// Every actor's noticing state, by key (module docs). Not saved.
#[derive(Resource, Clone, Debug, Default)]
pub struct AiNoticers {
    actors: BTreeMap<ActorKey, Noticer>,
}

impl AiNoticers {
    /// Actors with noticing state.
    #[must_use]
    pub fn len(&self) -> usize {
        self.actors.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.actors.is_empty()
    }
}

/// Tier-0 schedule edges waiting for a tick with budget left (module docs), oldest first, each actor once. Not
/// saved: a load loses at most `len / edges_per_tick` ticks of arrivals' checks.
#[derive(Resource, Clone, Debug, Default)]
pub struct AiEdgeBacklog {
    queue: VecDeque<ActorKey>,
    queued: BTreeSet<ActorKey>,
}

impl AiEdgeBacklog {
    /// Edges waiting.
    #[must_use]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Queues `key`'s edge unless it already waits.
    fn push(&mut self, key: ActorKey) {
        if self.queued.insert(key) {
            self.queue.push_back(key);
        }
    }

    fn pop(&mut self) -> Option<ActorKey> {
        let key = self.queue.pop_front()?;
        self.queued.remove(&key);
        Some(key)
    }
}

/// An actor noticed a concern (module docs).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct AiNoticed {
    pub actor: ActorKey,
    /// Its body (`None` at tier 0).
    pub entity: Option<Entity>,
    pub tier: Tier,
    pub noticed: Noticed,
    /// The investigation pushed, when the `notice` drive won.
    pub investigation: Option<DirectiveId>,
}

/// One [`AiDiscovery::step`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DiscoverStats {
    /// Tier 1-2 decisions taken.
    pub decisions: u32,
    /// Tier-0 schedule edges at a place served this tick (at most `ai.discover.edges_per_tick`).
    pub edges: u32,
    /// Tier-0 edges left waiting for the next ticks ([`AiEdgeBacklog`]).
    pub edges_waiting: u32,
    /// Concern rays queued.
    pub rays_queued: u32,
    pub noticed: u32,
    pub investigations: u32,
}

/// The discovery step on `FixedUpdate`, after [`AiConcernSystems`]: the game's system calling
/// [`AiDiscovery::step`] goes here.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AiDiscoverySystems;

type Bodies<'w, 's> =
    Query<'w, 's, (Entity, &'static AiActor, &'static AiObserver, &'static Mover, Option<&'static AiTier>, Option<&'static AiRoom>), Without<Dormant>>;

/// What the game's discovery system takes (module docs).
#[derive(SystemParam)]
pub struct AiDiscovery<'w, 's> {
    clock: Res<'w, AiPerceptClock>,
    cfg: Res<'w, AiDiscoverConfig>,
    notice_cfg: Res<'w, AiNoticeConfig>,
    rules: Res<'w, AiConcernRules>,
    feeds: Res<'w, AiConcernFeeds>,
    relations: Res<'w, AiRelations>,
    drives: Res<'w, AiDrives>,
    board: ResMut<'w, AiConcernBoard>,
    noticers: ResMut<'w, AiNoticers>,
    rays: ResMut<'w, AiRays>,
    logical: ResMut<'w, AiLogical>,
    backlog: ResMut<'w, AiEdgeBacklog>,
    directives: ResMut<'w, AiDirectives>,
    alloc: (Option<Res<'w, AiAllocStats>>, Option<Res<'w, AiAllocSettings>>),
    bodies: Bodies<'w, 's>,
    out: MessageWriter<'w, AiNoticed>,
}

/// An actor that decides this tick and what it found.
struct Decision {
    actor: ActorKey,
    entity: Option<Entity>,
    tier: Tier,
    found: Vec<ConcernId>,
}

impl AiDiscovery<'_, '_> {
    /// The stacks after [`Self::step`] (a host following renewed repeats reads them).
    pub fn directives(&self) -> &AiDirectives {
        &self.directives
    }

    /// One tick of discovery and noticing at game time `now` (module docs).
    pub fn step(&mut self, now: GameInstant, policy: &dyn StackPolicy, events: &mut Vec<DirectiveDone>) -> DiscoverStats {
        let mut stats = DiscoverStats::default();
        let clock = self.clock.clock();
        let cfg = self.cfg.0;
        let (alloc_tick, alloc_cfg) = (
            self.alloc.0.as_ref().map_or(clock.tick, |a| a.tick),
            self.alloc.1.as_ref().map_or_else(AllocConfig::default, |s| s.config),
        );

        // Rays that reached a concern wait for their owner's next decision.
        for id_owner in self.rays.results.iter().filter_map(|r| concern_seen(r).map(|id| (r.owner, id))) {
            let seen = &mut self.noticers.actors.entry(id_owner.0).or_default().seen;
            if !seen.contains(&id_owner.1) {
                seen.push(id_owner.1);
            }
        }

        let mut decisions = Vec::new();
        let space = self.board.active.clone();
        let full_period = alloc_cfg.decide_period_ticks(Tier::Full, clock.tick_s).unwrap_or(1);
        for (entity, actor, observer, mover, tier, room) in &self.bodies {
            let key = actor.0;
            if key.is_player() {
                continue;
            }
            let (t, due) = match tier {
                Some(at) => (at.tier, at.decides_at(alloc_tick, &alloc_cfg, clock.tick_s)),
                None => (Tier::Full, sf_ai::due(key, clock.tick, full_period)),
            };
            if !due || t == Tier::Logical {
                continue;
            }
            stats.decisions += 1;
            let feet = mover.loco.position;
            let noticer = self.noticers.actors.entry(key).or_default();
            let seen = std::mem::take(&mut noticer.seen);
            let found = if t == Tier::Full {
                let eye = feet.offset(Vec3::Y * observer.eye_m);
                for c in sight_checks(&self.board.board, &space, feet, &cfg) {
                    if self.rays.queue.push(concern_ray(key, c, eye, &cfg), clock.tick).is_ok() {
                        stats.rays_queued += 1;
                    }
                }
                seen
            } else {
                room_pass(&self.board.board, &space, feet, room.map(|r| r.0), &cfg).iter().map(|c| c.id).collect()
            };
            decisions.push(Decision { actor: key, entity: Some(entity), tier: t, found });
        }
        for key in self.logical.take_edges() {
            self.backlog.push(key);
        }
        while stats.edges < u32::from(cfg.edges_per_tick)
            && let Some(key) = self.backlog.pop()
        {
            // Read at serving time: promoted (gone) or walking on (a route) since the edge = nothing to serve.
            let Some(tier0) = self.logical.get(key) else { continue };
            if tier0.route.is_some() {
                continue;
            }
            stats.edges += 1;
            let found = schedule_edge(&self.board.board, &tier0.pos, &cfg).iter().map(|c| c.id).collect();
            decisions.push(Decision { actor: key, entity: None, tier: Tier::Logical, found });
        }
        stats.edges_waiting = u32::try_from(self.backlog.len()).unwrap_or(u32::MAX);

        let mut values = Vec::new();
        for d in decisions {
            if let Some(m) = self.notice(&d, now, policy, events, &mut values) {
                stats.noticed += 1;
                stats.investigations += u32::from(m.investigation.is_some());
                self.out.write(m);
            }
        }

        // Forget concerns that are gone, and actors with nothing left.
        let board = &self.board.board;
        self.noticers.actors.retain(|_, n| {
            n.memory.retain(|c| board.get(c).is_some());
            n.seen.retain(|&c| board.get(c).is_some());
            !(n.memory.is_empty() && n.seen.is_empty() && n.arbiter.running.is_none())
        });
        stats
    }

    /// One decision: notice, arbitrate a heavy rung, push the investigation.
    fn notice(
        &mut self,
        d: &Decision,
        now: GameInstant,
        policy: &dyn StackPolicy,
        events: &mut Vec<DirectiveDone>,
        values: &mut Vec<f32>,
    ) -> Option<AiNoticed> {
        let clock = self.clock.clock();
        let mine = self.noticers.actors.entry(d.actor).or_default();
        let found = d.found.iter().filter_map(|&id| self.board.board.get(id));
        let host = Relations(self.relations.0.as_ref());
        let noticed = notice(d.actor, found, &self.rules.0, &host, &mut mine.memory, clock, &self.notice_cfg.0)?;
        let mut investigation = None;
        if !noticed.act.is_overlay()
            && let Some(drives) = &self.drives.drives
            && let Some(stack) = self.directives.get_mut(d.actor)
        {
            self.drives.inputs.fill(values, stack.top().is_some(), Some(&noticed));
            let a = arbitrate(drives, values, &mine.arbiter, clock.tick, None);
            mine.arbiter = a.state;
            if a.drive.is_some() && a.drive == self.drives.notice {
                let name = self.feeds.table.name(noticed.kind).unwrap_or_default().to_owned();
                let at = GameTime::from_instant(now);
                investigation =
                    push_investigation(&noticed, &name, &mut self.board.board, stack, at, &self.notice_cfg.0, policy, events);
                if investigation.is_some() && d.tier == Tier::Logical {
                    let _ = self.logical.wake(d.actor);
                }
            }
        }
        Some(AiNoticed { actor: d.actor, entity: d.entity, tier: d.tier, noticed, investigation })
    }
}

/// Registers discovery (called by [`crate::AiConcernPlugin`]): resources, the message, the set, the tunables.
pub(crate) fn add(app: &mut App) {
    app.init_resource::<AiDiscoverConfig>()
        .init_resource::<AiRelations>()
        .init_resource::<AiDrives>()
        .init_resource::<AiNoticers>()
        .init_resource::<AiLogical>()
        .init_resource::<AiEdgeBacklog>()
        .init_resource::<AiDirectives>()
        .add_message::<AiNoticed>()
        .configure_sets(FixedUpdate, AiDiscoverySystems.in_set(crate::AiThinkSystems).after(AiConcernSystems));
    let _ = app.add_tunable(&SIGHT_RADIUS_M).bind_resource(|c: &mut AiDiscoverConfig, v| c.0.sight_radius_m = v);
    let _ = app.add_tunable(&ROOM_RADIUS_M).bind_resource(|c: &mut AiDiscoverConfig, v| c.0.room_radius_m = v);
    let _ = app.add_tunable(&PLACE_RADIUS_M).bind_resource(|c: &mut AiDiscoverConfig, v| c.0.place_radius_m = v);
    let _ = app
        .add_tunable(&MAX_CHECKS)
        .bind_resource(|c: &mut AiDiscoverConfig, v| c.0.max_checks = u16::try_from(v).unwrap_or(u16::MAX));
    let _ = app.add_tunable(&RAY_LOW_M).bind_resource(|c: &mut AiDiscoverConfig, v| c.0.ray_low_m = v);
    let _ = app.add_tunable(&RAY_HIGH_M).bind_resource(|c: &mut AiDiscoverConfig, v| c.0.ray_high_m = v);
    let _ = app
        .add_tunable(&EDGES_PER_TICK)
        .bind_resource(|c: &mut AiDiscoverConfig, v| c.0.edges_per_tick = u16::try_from(v).unwrap_or(u16::MAX));
}
