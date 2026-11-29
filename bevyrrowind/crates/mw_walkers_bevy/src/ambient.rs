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
//!   another interior is not offered. Home waits for `MA8`'s anchors; covered spots outdoors (the
//!   upward rays) are `AI27d2b`, so `covered` reads `false` and `covered_spot` `None` for now.
//! - **[`NoLamps`]**: no lamp is known until the lamplighter's host (`AI27e`); a round gets no
//!   directive.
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

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use bevy_log::debug;
use sf_ai::{LampEnv, ShelterEnv};
use sf_ai_bevy::{AiActor, AiAmbientSystems, AiAmbientTick, AmbientSeams};
use sf_controller_bevy::Mover;
use sf_ids::ActorKey;
use sf_nav::{DoorState, RouteRules, TraverseTimes, WorldGraph};
use sf_nav_bevy::NavCorridor;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_world::{LinkId, Location, PlacementId, WorldspaceId};

use crate::directive_drive::DirectiveDrive;
use crate::directives::{AiPackageExtras, Renewing};
use crate::logical::{Tier0World, find, follow_renewed, key_index, walk_speed_of};
use crate::reaction::Reaction;
use crate::script_ai::{AiRuns, Served, record_runs};
use crate::walkers::{ActorSpace, Walker};

/// `ai.shelter.public_max_s`: [`ShelterSettings::public_max_s`].
pub const PUBLIC_MAX_S: Def<f32> = def!(float "ai.shelter.public_max_s" = 60.0)
    .range(10.0, 600.0)
    .unit(Unit::Seconds)
    .help("Longest walk to a public interior (tavern, temple, guild) worth taking for cover from a storm")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The game's shelter search, bound from [`PUBLIC_MAX_S`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ShelterSettings {
    pub public_max_s: f32,
}

impl Default for ShelterSettings {
    fn default() -> Self {
        Self { public_max_s: PUBLIC_MAX_S.default_value() }
    }
}

/// Where cover is: the exterior worldspace (outdoors) and the public interiors (module docs).
/// The game inserts it with `sf_ai_bevy::AiAmbient`.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct AmbientShelters {
    pub exterior: WorldspaceId,
    pub public: BTreeSet<WorldspaceId>,
}

impl AmbientShelters {
    /// Morrowind's exterior and `public` (`mw_ai::AmbientIndex::public`).
    pub fn new(public: BTreeSet<WorldspaceId>) -> Self {
        Self { exterior: mw_world::ids::exterior(), public }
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

/// The game's `ShelterEnv` (module docs).
pub struct GameShelter<'a> {
    pub shelters: Option<&'a AmbientShelters>,
    pub graph: Option<&'a WorldGraph>,
    pub door: &'a dyn Fn(LinkId) -> DoorState,
    pub traverse: TraverseTimes,
    /// The actor's walk speed (`None`: no public interior is offered).
    pub speed: &'a dyn Fn(ActorKey) -> Option<f32>,
    pub settings: ShelterSettings,
}

impl<'a> GameShelter<'a> {
    /// No exterior, no graph: nothing is outdoors, nothing offered.
    pub fn unknown(door: &'a dyn Fn(LinkId) -> DoorState, speed: &'a dyn Fn(ActorKey) -> Option<f32>) -> Self {
        Self { shelters: None, graph: None, door, traverse: TraverseTimes::default(), speed, settings: ShelterSettings::default() }
    }
}

impl ShelterEnv for GameShelter<'_> {
    fn outdoors(&self, _actor: ActorKey, at: &Location) -> bool {
        self.shelters.is_some_and(|s| at.worldspace == s.exterior)
    }

    fn public_interior(&self, actor: ActorKey, at: &Location) -> Option<Location> {
        let (shelters, graph) = (self.shelters?, self.graph?);
        let speed = (self.speed)(actor)?;
        nearest_public(graph, &shelters.public, self.door, self.traverse, at, speed, self.settings.public_max_s).map(|(_, at, _)| at)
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
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)]
pub(crate) fn apply_ambient(
    world: Tier0World,
    mut tick: AiAmbientTick,
    shelters: (Option<Res<AmbientShelters>>, Option<Res<ShelterSettings>>),
    runs: Option<ResMut<AiRuns>>,
    mut served: Local<Vec<(ActorKey, Served)>>,
    bodies: Query<(Entity, &AiActor, &Mover, &ActorSpace, Option<&Reaction>, Option<&Walker>, Option<&NavCorridor>)>,
    mut actors: Query<(&AiActor, Option<&mut DirectiveDrive>, Option<&mut AiPackageExtras>)>,
) {
    if !tick.has_ambient() {
        // Clears the edge memory (rules removed); nothing to pick.
        let none = GameShelter::unknown(&|_| DoorState::Closed, &|_| None);
        tick.apply(world.now(), AmbientSeams { shelter: &none, lamps: &NoLamps }, &|_| None, &mw_ai::MorrowindPolicy, &mut Vec::new());
        return;
    }
    let index = key_index(bodies.iter().map(|(e, a, ..)| (a.0, e)));
    let lookup = |k: ActorKey| find(&index, k).and_then(|e| bodies.get(e).ok());
    let speed = |k: ActorKey| lookup(k).and_then(|(_, _, _, _, r, w, n)| walk_speed_of(r, w, n));
    let pos_of = |k: ActorKey| lookup(k).map(|(_, _, m, s, ..)| Location::new(s.0.clone(), m.loco.position));
    let door = |id: LinkId| world.door(id);
    let shelter = GameShelter {
        shelters: shelters.0.as_deref(),
        graph: world.graph(),
        door: &door,
        traverse: world.traverse(),
        speed: &speed,
        settings: shelters.1.as_deref().copied().unwrap_or_default(),
    };
    let seams = AmbientSeams { shelter: &shelter, lamps: &NoLamps };
    served.clear();
    if runs.is_some() {
        served.extend(tick.directives().iter().map(|s| (s.actor(), Served::of(s))));
    }
    let policy = Renewing::default();
    let mut events = Vec::new();
    let stats = tick.apply(world.now(), seams, &pos_of, &policy, &mut events);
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
    app.init_resource::<ShelterSettings>();
    let _ = app.add_tunable(&PUBLIC_MAX_S).bind_resource(|s: &mut ShelterSettings, v| s.public_max_s = v);
    app.add_systems(
        bevy_app::FixedUpdate,
        apply_ambient
            .in_set(AiAmbientSystems::Edges)
            .before(crate::script_ai::apply_script_pushes)
            .before(crate::directive_drive::drive_directives)
            .run_if(resource_exists::<sf_sky_bevy::GameClock>),
    );
}
