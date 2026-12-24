//! The game's free time (slice `AI27d2a`, `superfargoth/docs/specs/ai-freetime.md` sections 2-3):
//! the shelter seam over the worldspace graph and the edge system that applies the ambient keys
//! under Morrowind's stack rules.
//!
//! - **[`GameShelter`]**, the game's `ShelterEnv`: outdoors is the exterior worldspace
//!   ([`AmbientShelters::exterior`]); the public interior is the nearest of
//!   [`AmbientShelters::public`] (`mw_ai::AmbientIndex`) by route time (`WorldRoute::cost_s` at
//!   the actor's walk speed, the live door states, no lock opened: refused doors stay shut, `AI12c`)
//!   within `ai.shelter.public_max_s`; the target is the door front inside
//!   ([`crate::send_to::cell_entry`]), so the walk crosses the load door as any `GoTo` does.
//!   Candidates are only interiors with a door out into the actor's worldspace whose outside front
//!   lies within the walk's reach in a straight line (a route is never shorter): an interior behind
//!   another interior is not offered. Home waits for `MA8`'s anchors.
//! - **Covered spots** (`AI27d2b`, [`CoverProbe`]): `covered` casts one upward ray from the top of
//!   the actor's head ([`roof_query`]: a hit within `ai.shelter.roof_max_h_m` of its feet is a
//!   roof); `covered_spot` samples [`ring_offsets`] around it (`ai.shelter.cover_rays` points on
//!   rings `cover_step_m` apart out to `cover_search_m`), snaps each to the actor's navmesh,
//!   drops those within `cover_spacing_m` of an earlier candidate or of a spot another shelterer
//!   holds (its `Ambient` `StayNear` home), and casts the same upward ray at each, nearest first,
//!   in one batched `GroundProbe::probe`: the nearest roofed point wins. Nearest is by straight
//!   distance (a path cost per candidate would be one A* each; the `GoTo` plans the walk). Rays come
//!   from the tick's budget (`ai.perception.max_rays_per_tick` less the last light cast), written to
//!   `AiRays::host_cast` so sight takes the rest; an actor the budget cut short is retried next tick
//!   ([`AiAmbientTick::retry`]) and its search resumes past the points already cast
//!   ([`CoverSearches`]). The probe is the walkers' ground (physics, or `MwGround` with `--off
//!   physics`: the active worldspace only). Tiers 1-2 only (`TierZeroShelter` hides both).
//! - **Lamps** ([`crate::lamp_round::GameLamps`], `AI27e`): the interaction shell's registered
//!   lights, out when unlit; the lamplighter's host walks and relights them. [`NoLamps`] only
//!   while no free-time rules are inserted.
//! - **[`apply_ambient`]**, `FixedUpdate` in [`AiAmbientSystems::Edges`] (after the schedule edges,
//!   before the script pushes and the directive drive, so a shelter pair is walked in its tick):
//!   [`AiAmbientTick::apply`] at the game clock through [`Renewing`] (`MorrowindPolicy`: an
//!   `Ambient` push cancels nothing and sits above the routine and any schedule window, `AI27d1`),
//!   with each tier 1-2 body's position. Ends feed [`AiRuns`] and renewed repeats move their
//!   extras, as the schedule edges do. The tier-0 step and the skip take the same seams
//!   ([`crate::logical`]).
//!
//! Nothing happens until the game inserts `sf_ai_bevy::AiAmbient` and [`AmbientShelters`]
//! (`AI27d3`, from the record content) and writes the keys.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use bevy_ecs::prelude::*;
use bevy_log::debug;
use bevy_math::Vec3;
use sf_ai::{DirectiveKind, DirectiveSource, LampEnv, ShelterEnv};
use sf_ai_bevy::{AiActor, AiAmbient, AiAmbientSystems, AiAmbientTick, AiDirectives, AiPerceptionSettings, AiRays, AmbientSeams};
use sf_controller::{GroundHit, GroundProbe, ProbeQuery};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{AgentClassId, DEFAULT_EXTENT, DoorState, NavBackend, QueryFilter, RouteRules, TraverseTimes, WorldGraph};
use sf_nav_bevy::{NavCorridor, NavMeshes};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::{LinkId, Location, PlacementId, WorldspaceId};

use crate::actor_index::ActorIndex;
use crate::directive_drive::DirectiveDrive;
use crate::directives::{AiPackageExtras, Renewing};
use crate::logical::{Tier0World, follow_renewed, walk_speed_of};
use crate::reaction::Reaction;
use crate::script_ai::{AiRuns, Served, record_runs};
use crate::walkers::{ActorSpace, GroundOnPhysics, MwGround, Walker};

/// `ai.shelter.public_max_s`: [`ShelterSettings::public_max_s`].
pub const PUBLIC_MAX_S: Def<f32> = def!(float "ai.shelter.public_max_s" = 60.0)
    .range(10.0, 600.0)
    .unit(Unit::Seconds)
    .help("Longest walk to a public interior (tavern, temple, guild) worth taking for cover from a storm")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

const fn cover_def(d: Def<f32>) -> Def<f32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

const fn cover_count(d: Def<u32>) -> Def<u32> {
    d.source(Source::Guess).scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

/// `ai.shelter.cover_search_m`: [`CoverSettings::search_m`].
pub const COVER_SEARCH_M: Def<f32> = cover_def(def!(float "ai.shelter.cover_search_m" = 20.0)
    .range(4.0, 60.0)
    .unit(Unit::Meters)
    .help("How far around an actor caught in a storm the covered-spot search looks (an awning, an arch, a bridge)"));
/// `ai.shelter.cover_step_m`: [`CoverSettings::step_m`].
pub const COVER_STEP_M: Def<f32> = cover_def(def!(float "ai.shelter.cover_step_m" = 4.0)
    .range(1.0, 10.0)
    .unit(Unit::Meters)
    .help("Spacing of the covered-spot search's sample rings"));
/// `ai.shelter.cover_rays`: [`CoverSettings::rays`].
pub const COVER_RAYS: Def<u32> = cover_count(def!(count "ai.shelter.cover_rays" = 24)
    .range(4, 64)
    .unit(Unit::Count)
    .help("Upward rays per covered-spot search (one per sampled navmesh point), per actor"));
/// `ai.shelter.roof_max_h_m`: [`CoverSettings::roof_max_h_m`].
pub const ROOF_MAX_H_M: Def<f32> = cover_def(def!(float "ai.shelter.roof_max_h_m" = 6.0)
    .range(2.0, 20.0)
    .unit(Unit::Meters)
    .help("Geometry this high over the ground or lower counts as a roof that keeps the storm off"));
/// `ai.shelter.cover_spacing_m`: [`CoverSettings::spacing_m`].
pub const COVER_SPACING_M: Def<f32> = cover_def(def!(float "ai.shelter.cover_spacing_m" = 0.8)
    .range(0.4, 3.0)
    .unit(Unit::Meters)
    .help("Closest two shelterers' covered spots may be"));

/// The shelter tunables (the game catalog lists them).
pub const SHELTER_TUNABLES: &[&dyn AnyDef] = &[&PUBLIC_MAX_S, &COVER_SEARCH_M, &COVER_STEP_M, &COVER_RAYS, &ROOF_MAX_H_M, &COVER_SPACING_M];

/// The covered-spot search (module docs), bound from the `ai.shelter.cover_*` tunables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverSettings {
    pub search_m: f32,
    pub step_m: f32,
    pub rays: u32,
    pub roof_max_h_m: f32,
    pub spacing_m: f32,
}

impl Default for CoverSettings {
    fn default() -> Self {
        Self {
            search_m: COVER_SEARCH_M.default_value(),
            step_m: COVER_STEP_M.default_value(),
            rays: COVER_RAYS.default_value(),
            roof_max_h_m: ROOF_MAX_H_M.default_value(),
            spacing_m: COVER_SPACING_M.default_value(),
        }
    }
}

/// The game's shelter search, bound from [`PUBLIC_MAX_S`] and the cover tunables.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShelterSettings {
    pub public_max_s: f32,
    pub cover: CoverSettings,
}

impl Default for ShelterSettings {
    fn default() -> Self {
        Self { public_max_s: PUBLIC_MAX_S.default_value(), cover: CoverSettings::default() }
    }
}

/// Where cover is: the exterior worldspace (outdoors) and the public interiors (module docs).
/// The game inserts it with `sf_ai_bevy::AiAmbient`.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct AmbientShelters {
    pub exterior: WorldspaceId,
    pub public: BTreeSet<WorldspaceId>,
    /// Other worldspaces that count as outdoors (a test level's, the AI lab `AIL-2b1`); empty in the game.
    pub also_outdoors: BTreeSet<WorldspaceId>,
}

impl AmbientShelters {
    /// Morrowind's exterior and `public` (`mw_ai::AmbientIndex::public`).
    pub fn new(public: BTreeSet<WorldspaceId>) -> Self {
        Self { exterior: mw_world::ids::exterior(), public, also_outdoors: BTreeSet::new() }
    }

    /// Whether `ws` is outdoors: the exterior or one of [`Self::also_outdoors`].
    #[must_use]
    pub fn is_outdoors(&self, ws: &WorldspaceId) -> bool {
        *ws == self.exterior || self.also_outdoors.contains(ws)
    }
}

/// The nearest public interior from `from` at `speed_mps` (module docs): its worldspace, the door
/// front inside and the route's seconds; ties keep the lower worldspace id.
pub fn nearest_public(
    graph: &WorldGraph,
    public: &BTreeSet<WorldspaceId>,
    door: &dyn Fn(LinkId) -> DoorState,
    traverse: TraverseTimes,
    from: &Location,
    speed_mps: f32,
    max_s: f32,
) -> Option<(WorldspaceId, Location, f64)> {
    let speed = f64::from(speed_mps);
    if !(speed > 0.0 && speed.is_finite()) {
        return None;
    }
    let reach_m = f64::from(max_s) * speed;
    let unlock = |_: LinkId| false;
    let rules = RouteRules { speed_mps: speed, traverse, unlock: &unlock };
    let mut best: Option<(WorldspaceId, Location, f64)> = None;
    for ws in public {
        if *ws == from.worldspace {
            continue;
        }
        let near = graph
            .exits_from(ws)
            .any(|e| e.arrive.worldspace == from.worldspace && e.arrive.pos.delta(from.pos).length() <= reach_m);
        if !near {
            continue;
        }
        let Some(goal) = crate::send_to::cell_entry(graph, ws) else { continue };
        let Some(route) = graph.route(from, &goal, door, &rules) else { continue };
        if route.cost_s <= f64::from(max_s) && best.as_ref().is_none_or(|b| route.cost_s < b.2) {
            best = Some((ws.clone(), goal, route.cost_s));
        }
    }
    best
}

// --- Covered spots ----------------------------------------------------------------------------

/// The sample limit (`ai.shelter.cover_rays`' range top): one bit each in [`CoverSearches`].
// tunables: const (capacity: the bits of a u64 mask, the cover_rays range's top)
pub const MAX_COVER_SAMPLES: u32 = 64;

/// The sample offsets (XZ, y 0) of a covered-spot search, at most [`MAX_COVER_SAMPLES`] (module
/// docs): `cfg.rays` points split over the rings `step_m, 2 step_m, ..` up to `search_m` in
/// proportion to each ring's radius (the cumulative share, floored, so the total is exactly
/// `rays`), at fixed angles, each even ring turned half a step. Deterministic.
pub fn ring_offsets(cfg: &CoverSettings) -> Vec<Vec3> {
    let rays = cfg.rays.min(MAX_COVER_SAMPLES);
    if rays == 0 || !(cfg.step_m > 0.0 && cfg.search_m >= cfg.step_m) {
        return Vec::new();
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a small positive ring count")]
    let rings = ((cfg.search_m / cfg.step_m).floor() as u32).clamp(1, rays);
    let total = u64::from(rings) * u64::from(rings + 1) / 2;
    let cum = |i: u32| u64::from(rays) * (u64::from(i) * u64::from(i + 1) / 2) / total;
    let mut out = Vec::with_capacity(rays as usize);
    for i in 1..=rings {
        let count = cum(i) - cum(i - 1);
        #[expect(clippy::cast_precision_loss, reason = "small counts")]
        let (r, step) = (cfg.step_m * i as f32, std::f32::consts::TAU / count.max(1) as f32);
        let turn = if i % 2 == 0 { 0.5 } else { 0.0 };
        for j in 0..count {
            #[expect(clippy::cast_precision_loss, reason = "small counts")]
            let a = (j as f32 + turn) * step;
            out.push(Vec3::new(r * a.cos(), 0.0, r * a.sin()));
        }
    }
    out
}

/// The roof ray over a point of ground (module docs): from the top of a body `height_m` tall
/// standing at `ground`, straight up to `roof_max_h_m` over the ground; `None` when the body is
/// that tall already (or a height is not finite).
pub fn roof_query(ground: WorldPos, height_m: f32, roof_max_h_m: f32) -> Option<ProbeQuery> {
    let reach = roof_max_h_m - height_m;
    (height_m.is_finite() && height_m >= 0.0 && reach > 0.0 && reach.is_finite())
        .then(|| ProbeQuery::ray(ground.offset(Vec3::Y * height_m), Vec3::Y, reach))
}

/// The samples of each actor's covered-spot search already cast without a roof (bit `i` =
/// [`ring_offsets`] index `i`), kept while the actor is retried. Derived, not saved.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct CoverSearches(pub BTreeMap<ActorKey, u64>);

/// What a covered-spot search needs of the actor: its height and its navmesh class and filter.
#[derive(Clone, Debug, PartialEq)]
pub struct CoverBody {
    pub height_m: f32,
    pub class: AgentClassId,
    pub filter: QueryFilter,
}

/// One tick of cover rays.
#[derive(Default)]
struct CoverTick {
    /// Rays this tick may cast.
    budget: u32,
    cast: u32,
    /// Spots shelterers hold (this tick's takers appended).
    taken: Vec<Location>,
    retry: Vec<ActorKey>,
    searches: BTreeMap<ActorKey, u64>,
    queries: Vec<ProbeQuery>,
    hits: Vec<Option<GroundHit>>,
}

impl CoverTick {
    /// Casts `queries` in one batch into `hits`.
    fn cast(&mut self, probe: &dyn GroundProbe) {
        self.hits.clear();
        self.hits.resize(self.queries.len(), None);
        if !self.queries.is_empty() {
            probe.probe(&self.queries, &mut self.hits);
        }
        self.cast += u32::try_from(self.queries.len()).unwrap_or(u32::MAX);
    }
}

/// The covered-spot rays of one tick (module docs).
pub struct CoverProbe<'a> {
    pub probe: &'a dyn GroundProbe,
    pub nav: &'a dyn NavBackend,
    pub body: &'a dyn Fn(ActorKey) -> Option<CoverBody>,
    pub cfg: CoverSettings,
    offsets: Vec<Vec3>,
    tick: RefCell<CoverTick>,
}

impl<'a> CoverProbe<'a> {
    /// `budget` rays this tick; `taken` the spots shelterers hold; `searches` the searches the
    /// budget cut short ([`CoverSearches`], given back by [`Self::finish`]).
    pub fn new(
        probe: &'a dyn GroundProbe,
        nav: &'a dyn NavBackend,
        body: &'a dyn Fn(ActorKey) -> Option<CoverBody>,
        cfg: CoverSettings,
        budget: u32,
        taken: Vec<Location>,
        searches: BTreeMap<ActorKey, u64>,
    ) -> Self {
        let tick = CoverTick { budget, taken, searches, ..CoverTick::default() };
        Self { probe, nav, body, cfg, offsets: ring_offsets(&cfg), tick: RefCell::new(tick) }
    }

    /// The rays cast, the actors to retry next tick and their searches (the others' dropped).
    pub fn finish(self) -> (u32, Vec<ActorKey>, BTreeMap<ActorKey, u64>) {
        let mut t = self.tick.into_inner();
        let retry = std::mem::take(&mut t.retry);
        t.searches.retain(|k, _| retry.contains(k));
        (t.cast, retry, t.searches)
    }

    /// Whether `at` is under a roof for `actor` (one ray); `None`: no ray left this tick (the
    /// actor is retried).
    fn covered(&self, actor: ActorKey, at: &Location) -> Option<bool> {
        let Some(q) = (self.body)(actor).and_then(|b| roof_query(at.pos, b.height_m, self.cfg.roof_max_h_m)) else {
            return Some(false);
        };
        let mut t = self.tick.borrow_mut();
        if t.cast >= t.budget {
            t.retry.push(actor);
            return None;
        }
        t.queries.clear();
        t.queries.push(q);
        t.cast(self.probe);
        Some(t.hits[0].is_some())
    }

    /// The candidates around `at` (sample index, navmesh point), nearest first to the millimetre,
    /// ties by index:
    /// each sample snapped to the actor's navmesh, minus those within `spacing_m` of an earlier
    /// candidate or of a held spot.
    fn candidates(&self, body: &CoverBody, at: &Location, taken: &[Location]) -> Vec<(usize, Location)> {
        let spacing = f64::from(self.cfg.spacing_m);
        let near = |a: &Location, b: &Location| a.worldspace == b.worldspace && a.pos.delta(b.pos).length() < spacing;
        let mut out: Vec<(usize, Location, f64)> = Vec::with_capacity(self.offsets.len());
        for (i, off) in self.offsets.iter().enumerate() {
            let sample = Location::new(at.worldspace.clone(), at.pos.offset(*off));
            let Some(p) = self.nav.nearest(&sample, body.class, DEFAULT_EXTENT, &body.filter) else { continue };
            if taken.iter().chain(out.iter().map(|c| &c.1)).any(|t| near(t, &p.loc)) {
                continue;
            }
            // Millimetres, so points on one ring tie exactly and keep their sample order.
            // tunables: const (a unit: m to mm for an exact tie, not a trade-off)
            let d = (at.pos.delta(p.loc.pos).length() * 1000.0).round();
            out.push((i, p.loc, d));
        }
        out.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        out.into_iter().map(|(i, l, _)| (i, l)).collect()
    }

    /// The nearest roofed candidate nobody holds (module docs); `None` with the actor queued for
    /// a retry when the budget ran out before every candidate was cast.
    fn spot(&self, actor: ActorKey, at: &Location) -> Option<Location> {
        let body = (self.body)(actor)?;
        let mut t = self.tick.borrow_mut();
        let done = t.searches.get(&actor).copied().unwrap_or(0);
        let mut left = self.candidates(&body, at, &t.taken);
        left.retain(|(i, _)| done & (1u64 << i) == 0);
        left.retain(|(_, l)| roof_query(l.pos, body.height_m, self.cfg.roof_max_h_m).is_some());
        let n = left.len().min(t.budget.saturating_sub(t.cast) as usize);
        t.queries.clear();
        for (_, l) in &left[..n] {
            t.queries.extend(roof_query(l.pos, body.height_m, self.cfg.roof_max_h_m));
        }
        t.cast(self.probe);
        if let Some(k) = t.hits.iter().position(Option::is_some) {
            let spot = left[k].1.clone();
            t.taken.push(spot.clone());
            t.searches.remove(&actor);
            return Some(spot);
        }
        if n < left.len() {
            let mask = left[..n].iter().fold(done, |m, (i, _)| m | (1u64 << i));
            t.searches.insert(actor, mask);
            t.retry.push(actor);
        } else {
            t.searches.remove(&actor);
        }
        None
    }
}

/// The spots shelterers hold: every `Ambient` `StayNear` home. None in weather that sends nobody for cover: a covered spot is
/// searched for only while the keys shelter ([`sf_ai::FreeTime::pick`]).
pub(crate) fn held_spots(ambient: Option<&AiAmbient>, directives: &AiDirectives) -> Vec<Location> {
    if !ambient.and_then(AiAmbient::keys).is_some_and(|k| k.sheltering()) {
        return Vec::new();
    }
    directives
        .iter()
        .flat_map(|s| s.iter())
        .filter(|d| d.spec.source == DirectiveSource::Ambient)
        .filter_map(|d| match &d.spec.kind {
            DirectiveKind::StayNear { home, .. } => Some(home.clone()),
            _ => None,
        })
        .collect()
}

/// The game's `ShelterEnv` (module docs).
pub struct GameShelter<'a> {
    pub shelters: Option<&'a AmbientShelters>,
    pub graph: Option<&'a WorldGraph>,
    pub door: &'a dyn Fn(LinkId) -> DoorState,
    pub traverse: TraverseTimes,
    /// The actor's walk speed (`None`: no public interior is offered).
    pub speed: &'a dyn Fn(ActorKey) -> Option<f32>,
    pub settings: ShelterSettings,
    /// The cover rays (`None`: no probe or navmesh: never covered, no covered spot).
    pub cover: Option<&'a CoverProbe<'a>>,
}

impl<'a> GameShelter<'a> {
    /// No exterior, no graph: nothing is outdoors, nothing offered.
    pub fn unknown(door: &'a dyn Fn(LinkId) -> DoorState, speed: &'a dyn Fn(ActorKey) -> Option<f32>) -> Self {
        Self {
            shelters: None,
            graph: None,
            door,
            traverse: TraverseTimes::default(),
            speed,
            settings: ShelterSettings::default(),
            cover: None,
        }
    }
}

impl ShelterEnv for GameShelter<'_> {
    fn outdoors(&self, _actor: ActorKey, at: &Location) -> bool {
        self.shelters.is_some_and(|s| s.is_outdoors(&at.worldspace))
    }

    /// Out of ray budget this tick: `true` (no pick now; the actor is retried next tick).
    fn covered(&self, actor: ActorKey, at: &Location) -> bool {
        self.cover.is_some_and(|c| c.covered(actor, at).unwrap_or(true))
    }

    fn public_interior(&self, actor: ActorKey, at: &Location) -> Option<Location> {
        let (shelters, graph) = (self.shelters?, self.graph?);
        let speed = (self.speed)(actor)?;
        nearest_public(graph, &shelters.public, self.door, self.traverse, at, speed, self.settings.public_max_s).map(|(_, at, _)| at)
    }

    fn covered_spot(&self, actor: ActorKey, at: &Location) -> Option<Location> {
        self.cover?.spot(actor, at)
    }
}

/// No lamp is known (module docs).
pub struct NoLamps;

impl LampEnv for NoLamps {
    fn lamp_at(&self, _: PlacementId) -> Option<Location> {
        None
    }

    fn lamp_out(&self, _: PlacementId) -> bool {
        false
    }
}

/// `FixedUpdate`, [`AiAmbientSystems::Edges`]: one tick of free-time edges under Morrowind's rules
/// (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity, clippy::too_many_arguments)]
pub(crate) fn apply_ambient(
    (world, index): (Tier0World, Res<ActorIndex>),
    (mut tick, ambient): (AiAmbientTick, Option<Res<AiAmbient>>),
    shelters: (Option<Res<AmbientShelters>>, Option<Res<ShelterSettings>>),
    ground: (Option<Res<MwGround>>, Option<Res<sf_physics_bevy::Physics>>, Option<Res<GroundOnPhysics>>, Option<Res<NavMeshes>>),
    rays: (Option<ResMut<AiRays>>, Option<Res<AiPerceptionSettings>>),
    mut searches: ResMut<CoverSearches>,
    lamps: (Option<Res<sf_interaction_bevy::Lights>>, Option<Res<sf_world_bevy::ActiveWorldspace>>),
    runs: Option<ResMut<AiRuns>>,
    mut served: Local<Vec<(ActorKey, Served)>>,
    bodies: Query<(Entity, &AiActor, &Mover, &ActorSpace, Option<&Reaction>, Option<&Walker>, Option<&NavCorridor>)>,
    mut actors: Query<(&AiActor, Option<&mut DirectiveDrive>, Option<&mut AiPackageExtras>)>,
) {
    let (mut ai_rays, perception) = rays;
    if !tick.has_ambient() {
        searches.0.clear();
        // Clears the edge memory (rules removed); nothing to pick.
        let none = GameShelter::unknown(&|_| DoorState::Closed, &|_| None);
        tick.apply(world.now(), AmbientSeams { shelter: &none, lamps: &NoLamps }, &|_| None, &mw_ai::MorrowindPolicy, &mut Vec::new());
        return;
    }
    let lookup = |k: ActorKey| index.find(k, |e| bodies.contains(e)).and_then(|e| bodies.get(e).ok());
    let speed = |k: ActorKey| lookup(k).and_then(|(_, _, _, _, r, w, n)| walk_speed_of(r, w, n));
    let pos_of = |k: ActorKey| lookup(k).map(|(_, _, m, s, ..)| Location::new(s.0.clone(), m.loco.position));
    let door = |id: LinkId| world.door(id);
    let settings = shelters.1.as_deref().copied().unwrap_or_default();
    // The walkers' ground (`walkers::Ground`): physics when the mover runs on it, else `MwGround`.
    let (mw, physics, on, meshes) = &ground;
    let probe: Option<&dyn GroundProbe> = match (physics, on) {
        (Some(p), Some(on)) if on.0 => Some(&**p),
        _ => mw.as_deref().map(|g| g as &dyn GroundProbe),
    };
    let body = |k: ActorKey| {
        lookup(k).and_then(|(_, _, m, _, _, _, n)| n.map(|nav| CoverBody { height_m: m.params.height, class: nav.class, filter: nav.filter.clone() }))
    };
    // This tick's rays: the budget less the last light cast (sight takes what is left).
    let max_rays = perception.as_deref().map_or(sf_ai_bevy::perception::MAX_RAYS_PER_TICK.default_value(), |p| p.budget.max_rays_per_tick);
    let budget = max_rays.saturating_sub(ai_rays.as_deref().map_or(0, |r| r.light_cast));
    let cover = probe.zip(meshes.as_deref()).map(|(probe, nav)| {
        let held = held_spots(ambient.as_deref(), tick.directives());
        CoverProbe::new(probe, &*nav.0, &body, settings.cover, budget, held, std::mem::take(&mut searches.0))
    });
    let shelter = GameShelter {
        shelters: shelters.0.as_deref(),
        graph: world.graph(),
        door: &door,
        traverse: world.traverse(),
        speed: &speed,
        settings,
        cover: cover.as_ref(),
    };
    let game_lamps = crate::lamp_round::GameLamps::new(lamps.0.as_deref(), lamps.1.as_deref());
    let seams = AmbientSeams { shelter: &shelter, lamps: &game_lamps };
    served.clear();
    let notes = runs.is_some();
    let policy = Renewing::default();
    let mut events = Vec::new();
    let stats = tick.apply_noting(world.now(), seams, &pos_of, &policy, &mut events, &mut |s| {
        // As it was before the tick: a second note of one actor comes after an edit.
        if notes && served.last().is_none_or(|(k, _)| *k != s.actor()) {
            served.push((s.actor(), Served::of(s)));
        }
    });
    if let Some(cover) = cover {
        let (cast, retry, kept) = cover.finish();
        if let Some(r) = ai_rays.as_deref_mut() {
            r.host_cast = cast;
        }
        for k in retry {
            tick.retry(k);
        }
        searches.0 = kept;
    }
    if stats.picked + stats.left + stats.woken > 0 {
        debug!("ambient edges: {} pick(s), {} left cover, {} tier-0 woken", stats.picked, stats.left, stats.woken);
    }
    if events.is_empty() {
        return;
    }
    if let Some(mut runs) = runs {
        served.retain(|(k, _)| events.iter().any(|e| e.actor == *k));
        record_runs(&mut runs, &served, &events);
    }
    follow_renewed(&policy.take(), &events, tick.directives(), &mut actors);
}

/// [`ShelterSettings`] + its tunable and [`apply_ambient`] in its set (`crate::logical::add`).
pub(crate) fn add(app: &mut bevy_app::App) {
    app.init_resource::<ShelterSettings>().init_resource::<CoverSearches>();
    let _ = app.add_tunable(&PUBLIC_MAX_S).bind_resource(|s: &mut ShelterSettings, v| s.public_max_s = v);
    let _ = app.add_tunable(&COVER_SEARCH_M).bind_resource(|s: &mut ShelterSettings, v| s.cover.search_m = v);
    let _ = app.add_tunable(&COVER_STEP_M).bind_resource(|s: &mut ShelterSettings, v| s.cover.step_m = v);
    let _ = app.add_tunable(&COVER_RAYS).bind_resource(|s: &mut ShelterSettings, v| s.cover.rays = v);
    let _ = app.add_tunable(&ROOF_MAX_H_M).bind_resource(|s: &mut ShelterSettings, v| s.cover.roof_max_h_m = v);
    let _ = app.add_tunable(&COVER_SPACING_M).bind_resource(|s: &mut ShelterSettings, v| s.cover.spacing_m = v);
    app.add_systems(
        bevy_app::FixedUpdate,
        apply_ambient
            .in_set(AiAmbientSystems::Edges)
            .before(crate::script_ai::apply_script_pushes)
            .before(sf_people_bevy::directive_drive::DirectiveSystems)
            .run_if(resource_exists::<sf_sky_bevy::GameClock>),
    );
}
