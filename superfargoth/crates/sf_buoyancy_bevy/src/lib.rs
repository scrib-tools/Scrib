//! Floaters: pontoon buoyancy and water drag on `sf_physics` bodies (task BY-4, spec
//! `docs/specs/buoyancy.md` "The floaters system").
//!
//! - [`BuoyancyPlugin<W>`] runs [`BuoyancySystems::Apply`] in `FixedUpdate` before
//!   `PhysicsSystems::Step`: for every [`Floater`] of the active worldspace it samples the host's
//!   water ([`FloatWater`]) once per pontoon, computes each pontoon's impulse
//!   (`sf_water::buoyancy`) and applies it with `PhysicsWorld::push_at` (no wake, no disturb), then
//!   damps the body's spin by its submerged share. The host orders its water step before `Apply`,
//!   so every pontoon of a tick sees one water time.
//! - **Sleep rule.** A body a force reached is `floated`; while the water at any of its pontoons
//!   moves faster than `buoyancy.wake_water_speed_mps` (and for `buoyancy.wake_hold_s` after) the
//!   system `wake`s it every tick, so rapier never sleeps it at a swell crest. On calm water it
//!   sleeps like any body. A floated body sinking faster than `buoyancy.wake_sink_speed_mps` is
//!   woken too (BY-7b): a body just denser than water sinks slower than rapier's sleep threshold
//!   and would otherwise fall asleep mid-water; on the bed its speed drops and it sleeps.
//!   A body that never floated and is asleep (a placed item, even under
//!   water) is left alone until something wakes it.
//! - **Budget.** At most `buoyancy.pontoons_max` pontoon samples per tick, ranked by distance to
//!   `PhysicsFocus` among bodies in water only (a dry body costs one probe at its centre of mass
//!   and is never frozen). Past the budget a body is put to sleep and gets no forces; a frozen one
//!   wakes only when the samples ranked before it fit in `1 - buoyancy.budget_hysteresis` of it.
//! - [`EnteredWater`] (BY-8): a message per body whose submerged fraction rises from 0, for splash
//!   sound and VFX (presentation only).
//! - [`TUNABLES`]: this crate's `buoyancy.*` system tunables and the maths' (`sf_water::buoyancy`),
//!   bound live into [`BuoyancySettings`].

use std::marker::PhantomData;

use bevy_app::{App, FixedUpdate, Plugin};
use bevy_ecs::prelude::*;
use sf_coords::WorldPos;
use sf_physics::{BodyId, Pontoon, PontoonParams, PhysicsWorld};
use sf_physics_bevy::{Physics, PhysicsFocus, PhysicsSettings, PhysicsStats, PhysicsSystems};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_water::WaterQuery;
use sf_water::buoyancy::{self as maths, BuoyancyParams};
use sf_world::WorldspaceId;

mod tick;
#[cfg(test)]
mod tests;

// --- Tunables ---------------------------------------------------------------------------------

/// Gameplay metadata shared by the system tunables (host-authoritative, dev scope, live).
const fn gp<T: sf_tunables::Type>(d: Def<T>) -> Def<T> {
    d.scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

/// `buoyancy.enabled`: the master switch (the A/B arm; off = no forces, things sink as before).
pub const ENABLED: Def<bool> = gp(def!(bool "buoyancy.enabled" = true)
    .help("Buoyancy: things float and drift in water (off: no water forces, everything sinks)")
    .source(Source::Guess));

/// `buoyancy.pontoon.single_below_m`: [`PontoonParams::single_below`].
pub const SINGLE_BELOW_M: Def<f32> = gp(def!(float "buoyancy.pontoon.single_below_m" = 0.5)
    .range(0.05, 2.0)
    .unit(Unit::Meters)
    .help("Buoyancy: a body shorter than this gets one pontoon; grid cells split while longer")
    .source(Source::Guess));

/// `buoyancy.pontoon.max_count`: [`PontoonParams::max_count`].
pub const MAX_COUNT: Def<u32> = gp(def!(count "buoyancy.pontoon.max_count" = 8)
    .range(1, 8)
    .unit(Unit::Count)
    .help("Buoyancy: most pontoons per body")
    .source(Source::Industry("UE5 Water BuoyancyComponent samples use 4-8 pontoons")));

/// `buoyancy.wake_water_speed_mps`: [`BuoyancySettings::wake_water_speed_mps`].
pub const WAKE_WATER_SPEED_MPS: Def<f32> = gp(def!(float "buoyancy.wake_water_speed_mps" = 0.05)
    .range(0.0, 1.0)
    .unit(Unit::None)
    .help("Buoyancy: water faster than this (m/s) at a pontoon keeps a floated body awake")
    .source(Source::Guess));

/// `buoyancy.wake_hold_s`: [`BuoyancySettings::wake_hold_s`].
pub const WAKE_HOLD_S: Def<f32> = gp(def!(float "buoyancy.wake_hold_s" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Buoyancy: a floated body stays awake this long after its water last moved fast (slow swell crests)")
    .source(Source::Guess));

/// `buoyancy.wake_sink_speed_mps`: [`BuoyancySettings::wake_sink_speed_mps`].
pub const WAKE_SINK_SPEED_MPS: Def<f32> = gp(def!(float "buoyancy.wake_sink_speed_mps" = 0.005)
    .range(0.0, 0.5)
    .unit(Unit::None)
    .help("Buoyancy: a floated body sinking faster than this (m/s) stays awake (slow sinkers never sleep mid-water)")
    .source(Source::Guess));

/// `buoyancy.pontoons_max`: [`BuoyancySettings::pontoons_max`].
pub const PONTOONS_MAX: Def<u32> = gp(def!(count "buoyancy.pontoons_max" = 256)
    .range(0, 2048)
    .unit(Unit::Count)
    .help("Buoyancy: pontoon samples per tick at most; past it the farthest floaters in water freeze")
    .source(Source::Guess));

/// `buoyancy.budget_hysteresis`: [`BuoyancySettings::budget_hysteresis`].
pub const BUDGET_HYSTERESIS: Def<f32> = gp(def!(float "buoyancy.budget_hysteresis" = 0.1)
    .range(0.0, 0.5)
    .unit(Unit::Ratio)
    .help("Buoyancy: a frozen floater wakes only when the samples ranked before it fit in (1 - this) of the budget")
    .source(Source::Guess));

/// The `buoyancy.*` tunables: the maths' (`sf_water::buoyancy::TUNABLES`) and the system's.
pub const TUNABLES: &[&dyn AnyDef] = &[
    &maths::WATER_DENSITY,
    &maths::HEAVE_DAMPING_RATIO,
    &maths::LINEAR_DRAG_PER_S,
    &maths::QUADRATIC_CD,
    &maths::ANGULAR_DRAG_PER_S,
    &maths::MIN_RADIUS_M,
    &ENABLED,
    &SINGLE_BELOW_M,
    &MAX_COUNT,
    &WAKE_WATER_SPEED_MPS,
    &WAKE_HOLD_S,
    &WAKE_SINK_SPEED_MPS,
    &PONTOONS_MAX,
    &BUDGET_HYSTERESIS,
];

// --- Settings, components ---------------------------------------------------------------------

/// The floaters' settings, bound from [`TUNABLES`] (each field's unit and range in its `Def`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct BuoyancySettings {
    /// `buoyancy.enabled`.
    pub enabled: bool,
    /// The maths (`buoyancy.water_density`, `heave_damping_ratio`, `drag.*`, `pontoon.min_radius_m`).
    pub maths: BuoyancyParams,
    /// `buoyancy.pontoon.single_below_m`, meters.
    pub single_below_m: f32,
    /// `buoyancy.pontoon.max_count`.
    pub max_count: u32,
    /// `buoyancy.wake_water_speed_mps`, m/s.
    pub wake_water_speed_mps: f32,
    /// `buoyancy.wake_hold_s`, seconds.
    pub wake_hold_s: f32,
    /// `buoyancy.wake_sink_speed_mps`, m/s.
    pub wake_sink_speed_mps: f32,
    /// `buoyancy.pontoons_max`, samples per tick.
    pub pontoons_max: u32,
    /// `buoyancy.budget_hysteresis`, ratio.
    pub budget_hysteresis: f32,
}

impl Default for BuoyancySettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            maths: BuoyancyParams::default(),
            single_below_m: SINGLE_BELOW_M.default_value(),
            max_count: MAX_COUNT.default_value(),
            wake_water_speed_mps: WAKE_WATER_SPEED_MPS.default_value(),
            wake_hold_s: WAKE_HOLD_S.default_value(),
            wake_sink_speed_mps: WAKE_SINK_SPEED_MPS.default_value(),
            pontoons_max: PONTOONS_MAX.default_value(),
            budget_hysteresis: BUDGET_HYSTERESIS.default_value(),
        }
    }
}

impl BuoyancySettings {
    /// How bodies are split into pontoons ([`PhysicsWorld::pontoons`]).
    #[must_use]
    pub fn pontoon_params(&self) -> PontoonParams {
        PontoonParams { min_radius: self.maths.min_radius_m, single_below: self.single_below_m, max_count: self.max_count }
    }
}

/// The host's water: the game owns the water resource, the plugin only reads its query.
pub trait FloatWater: Resource {
    fn query(&self) -> &dyn WaterQuery;
}

/// One floating body of a [`Floater`]: its pontoons (body frame) and density.
#[derive(Clone, Debug)]
#[allow(clippy::struct_excessive_bools)] // independent facts, no states of one thing
pub struct FloatBody {
    pub id: BodyId,
    pub pontoons: Vec<Pontoon>,
    /// The body's density, kg/m3; `None` = simulated mass over pontoon volume. Hosts give one:
    /// simulated masses are clamped (`PhysicsParams::mass_range`).
    pub density: Option<f32>,
    /// It is a hull with dry rooms of its own: they keep no water off it ([`WaterQuery::sample_round_hull`]).
    pub hull: bool,
    /// Its drag ahead (its own -z) and across, over a drifting box's; `None`: a box.
    pub glide: Option<(f32, f32)>,
    /// A force reached it awake (the sleep rule keeps it awake while the water moves).
    floated: bool,
    /// Some pontoon was in the water last tick.
    wet: bool,
    /// Put to sleep by the budget.
    frozen: bool,
    /// Seconds the water-moving wake still holds.
    hold: f32,
    /// The tick (`tick::Scratch::tick`) and centre of mass of its last push: the next tick's drag
    /// uses the velocity it moved at over that step (`tick::float`).
    last: Option<(u64, WorldPos)>,
}

impl FloatBody {
    #[must_use]
    pub fn new(id: BodyId, pontoons: Vec<Pontoon>, density: Option<f32>) -> Self {
        Self { id, pontoons, density, hull: false, glide: None, floated: false, wet: false, frozen: false, hold: 0.0, last: None }
    }

    /// Its pontoons from the body's collider ([`PhysicsWorld::pontoons`]); `None` for a body that
    /// cannot float (not dynamic, mesh or heightfield collider, no volume).
    #[must_use]
    pub fn from_world(world: &PhysicsWorld, id: BodyId, params: &PontoonParams, density: Option<f32>) -> Option<Self> {
        world.pontoons(id, params).map(|p| Self::new(id, p, density))
    }

    /// A force has reached it.
    #[must_use]
    pub fn floated(&self) -> bool {
        self.floated
    }

    /// Frozen by the budget (asleep, no forces).
    #[must_use]
    pub fn frozen(&self) -> bool {
        self.frozen
    }

    /// Some pontoon was submerged last tick.
    #[must_use]
    pub fn wet(&self) -> bool {
        self.wet
    }
}

/// Bodies that float, in one worldspace (an item: one body; a ragdoll: its bones).
#[derive(Component, Clone, Debug)]
pub struct Floater {
    pub worldspace: WorldspaceId,
    pub bodies: Vec<FloatBody>,
}

/// The last tick's numbers (BY-9 measures with them).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BuoyancyStats {
    /// Floaters of the active worldspace.
    pub floaters: u32,
    /// Bodies in water (ranked by the budget), of which forced and frozen.
    pub in_water: u32,
    pub active: u32,
    pub frozen: u32,
    /// Pontoon samples, centre-of-mass probes of dry bodies, impulses applied.
    pub samples: u32,
    pub probes: u32,
    pub pushes: u32,
}

/// A floating body's submerged fraction rose from 0 this tick (task BY-8): for splash sound and VFX.
/// Presentation only; nothing in gameplay reads it. Written in `BuoyancySystems::Apply`, once per
/// entry: a body bobbing in the water stays wet and writes nothing more until it has been fully out.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct EnteredWater {
    /// The [`Floater`]'s entity.
    pub entity: Entity,
    pub body: BodyId,
    /// On the water surface, under the volume-weighted centre of the pontoons that went in.
    pub point: WorldPos,
    /// Downward speed relative to the water at entry, m/s (0 for a body sliding in sideways).
    pub speed: f32,
    /// Its own downward speed, m/s, whatever the water does: about 0 for a body at rest that a wave washes over.
    pub fall: f32,
    /// The body's mass, kg: its [`FloatBody::density`] times its pontoon volume, else the simulated
    /// mass (clamped by `PhysicsParams::mass_range`, so hosts give a density).
    pub mass: f32,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuoyancySystems {
    /// `FixedUpdate`, before `PhysicsSystems::Step`: the water forces of the tick.
    Apply,
}

// --- Plugin -----------------------------------------------------------------------------------

/// Floaters over the host's water `W` (module docs). Needs `sf_physics_bevy::PhysicsPlugin`.
pub struct BuoyancyPlugin<W: FloatWater>(PhantomData<W>);

impl<W: FloatWater> Default for BuoyancyPlugin<W> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

macro_rules! bind {
    ($app:ident, $def:expr, |$s:ident, $v:ident| $body:expr) => {
        let _ = $app.add_tunable(&$def).bind_resource(|$s: &mut BuoyancySettings, $v| $body);
    };
}

impl<W: FloatWater> Plugin for BuoyancyPlugin<W> {
    fn build(&self, app: &mut App) {
        app.init_resource::<BuoyancySettings>()
            .init_resource::<BuoyancyStats>()
            .add_message::<EnteredWater>()
            .configure_sets(FixedUpdate, BuoyancySystems::Apply.before(PhysicsSystems::Step))
            .add_systems(FixedUpdate, apply::<W>.in_set(BuoyancySystems::Apply));
        bind!(app, maths::WATER_DENSITY, |s, v| s.maths.water_density = v);
        bind!(app, maths::HEAVE_DAMPING_RATIO, |s, v| s.maths.heave_damping_ratio = v);
        bind!(app, maths::LINEAR_DRAG_PER_S, |s, v| s.maths.linear_drag_per_s = v);
        bind!(app, maths::QUADRATIC_CD, |s, v| s.maths.quadratic_cd = v);
        bind!(app, maths::ANGULAR_DRAG_PER_S, |s, v| s.maths.angular_drag_per_s = v);
        bind!(app, maths::MIN_RADIUS_M, |s, v| s.maths.min_radius_m = v);
        bind!(app, ENABLED, |s, v| s.enabled = v);
        bind!(app, SINGLE_BELOW_M, |s, v| s.single_below_m = v);
        bind!(app, MAX_COUNT, |s, v| s.max_count = v);
        bind!(app, WAKE_WATER_SPEED_MPS, |s, v| s.wake_water_speed_mps = v);
        bind!(app, WAKE_HOLD_S, |s, v| s.wake_hold_s = v);
        bind!(app, WAKE_SINK_SPEED_MPS, |s, v| s.wake_sink_speed_mps = v);
        bind!(app, PONTOONS_MAX, |s, v| s.pontoons_max = v);
        bind!(app, BUDGET_HYSTERESIS, |s, v| s.budget_hysteresis = v);
    }
}

/// The tick's water forces on the active world (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn apply<W: FloatWater>(
    mut physics: ResMut<Physics>,
    water: Option<Res<W>>,
    focus: Res<PhysicsFocus>,
    settings: Res<BuoyancySettings>,
    physics_settings: Res<PhysicsSettings>,
    physics_stats: Res<PhysicsStats>,
    mut floaters: Query<(Entity, &mut Floater)>,
    mut stats: ResMut<BuoyancyStats>,
    mut entered: MessageWriter<EnteredWater>,
    mut scratch: Local<tick::Scratch>,
) {
    *stats = BuoyancyStats::default();
    // The step drops this tick (time dilates): an impulse now would land twice in the next one.
    if !settings.enabled || physics_stats.steps >= physics_settings.max_steps_per_frame {
        return;
    }
    let Some(water) = water else { return };
    let Physics { worlds, .. } = &mut *physics;
    let Some(ws) = worlds.active().cloned() else { return };
    let Some(world) = worlds.active_world_mut() else { return };
    let (entities, mut list): (Vec<Entity>, Vec<Mut<Floater>>) = floaters.iter_mut().filter(|(_, f)| f.worldspace == ws).unzip();
    let cx = tick::Cx { water: water.query(), ws: &ws, settings: &settings, focus: focus.0 };
    *stats = tick::run(world, &cx, &mut list, &mut scratch);
    entered.write_batch(scratch.entries.iter().map(|e| EnteredWater {
        entity: entities[e.floater],
        body: e.body,
        point: e.point,
        speed: e.speed,
        fall: e.fall,
        mass: e.mass,
    }));
}
