//! The Bevy host of a world's water (`docs/specs/water.md`): the CPU query and its clock ([`Water`]), the drawn pool of the
//! active worldspace ([`Pools`]), and what the renderer asks for each frame.
//!
//! - [`add`]: felt, without a renderer: the query for swimmers and floaters, and the pool's surface entity.
//! - [`add_step`]: the fixed step, for water that moves with time (waves). A still pool needs none.
//! - [`add_sea`], [`add_shore`]: the one sea, its wind and its shore ([`level`]: as a level file says it).
//! - [`standing::add`]: what stands in a level's water, and its land as the bed.
//! - [`add_drawn`]: seen: `sf_water_bevy`, its tunables, the camera, its medium, the ground cover and the sky's light.
//!
//! **What the game hands in:** its water ([`add_interiors`] makes the pools of worldspaces with a level), a look and an extent for each
//! pool, its camera's component, [`HomeWorldspace`] if it means a place while none is active, a [`Sea`] if it has one, and
//! [`WaterOrigin`] if its render origin moves.

use std::collections::{BTreeMap, HashMap};

use bevy_app::{App, FixedUpdate, PostUpdate, Update};
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_log::info;
use bevy_math::{IVec3, Vec2};
use bevy_time::{Fixed, Time, Virtual};
use bevy_transform::components::Transform;
use sf_buoyancy_bevy::FloatWater;
use sf_swim_bevy::SwimWater;
use sf_water::{WaterQuery, WaterSource, WaterWorld, WorldspaceWater};
use sf_water_bevy::water_map::WaterCoverInput;
use sf_water_bevy::{OceanSurface, WaterCamera, WaterFrame, WaterMediums, WaterPlugin, WaterSurface, WaterSystems};
use sf_world::{Worldspace, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};

pub mod level;
mod light;
mod sea;
pub mod standing;
#[cfg(test)]
mod tests;
pub mod tunables;
pub mod volumes;
#[cfg(test)]
mod volumes_tests;

pub use light::{add_light_transmittance, sky_light_transmittance};
pub use sea::{Sea, ShoreOptics, add_sea, add_shore, sea_parts};
pub use sf_swim_bevy::HomeWorldspace;
pub use sf_water_bevy::WaterLook;

/// The CPU water query and its clock.
#[derive(Resource)]
pub struct Water {
    pub world: WaterWorld,
    pub time: f64,
}

impl SwimWater for Water {
    fn query(&self) -> &dyn WaterQuery {
        &self.world
    }
}

impl FloatWater for Water {
    fn query(&self) -> &dyn WaterQuery {
        &self.world
    }
}

/// Where the one sea is. Without it there is none.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct SeaPlace {
    pub worldspace: WorldspaceId,
    /// World Y of the rest surface, metres.
    pub level: f32,
}

/// The floating origin's grid cell; there only in a game whose origin moves, written before [`WaterHostSystems::Frame`].
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WaterOrigin(pub IVec3);

/// The still water drawn in one worldspace.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pool {
    /// World Y of the surface, metres.
    pub level: f32,
    pub look: WaterLook,
    /// World XZ rectangle (min, max); `None`: everywhere.
    pub bounds: Option<[Vec2; 2]>,
}

/// The pools by worldspace, and the one that is drawn.
#[derive(Resource, Debug, Default)]
pub struct Pools {
    pools: HashMap<WorldspaceId, Pool>,
    /// The pool entity of the active worldspace.
    current: Option<(WorldspaceId, Entity)>,
}

impl Pools {
    #[must_use]
    pub fn new(pools: HashMap<WorldspaceId, Pool>) -> Self {
        Self { pools, current: None }
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WaterHostSystems {
    /// `PostUpdate`: the renderer's frame inputs, before [`WaterSystems::Drive`].
    Frame,
    /// `FixedUpdate`: [`step`]. The game orders it before its physics.
    Step,
}

/// The water that is felt, and the surface entity of the active worldspace's pool. Needs no renderer.
pub fn add(app: &mut App, world: WaterWorld, pools: Pools) {
    volumes::bind(app);
    app.insert_resource(Water { world, time: 0.0 })
        .insert_resource(pools)
        .init_resource::<WaterFrame>()
        .configure_sets(PostUpdate, WaterHostSystems::Frame.before(WaterSystems::Drive))
        .add_systems(Update, show_pool)
        .add_systems(PostUpdate, sync.in_set(WaterHostSystems::Frame));
}

/// Water that moves with time follows the fixed clock ([`step`]).
pub fn add_step(app: &mut App) {
    app.add_systems(FixedUpdate, step.in_set(WaterHostSystems::Step));
}

/// The water that is seen, by the cameras with a `C`. Needs [`add`] and the render plugins; before the sky's lights are spawned.
pub fn add_drawn<C: Component>(app: &mut App) {
    tunables::bind(app);
    app.add_plugins(WaterPlugin)
        .add_systems(Update, mark_camera::<C>)
        .add_systems(PostUpdate, (feed_cover.in_set(WaterHostSystems::Frame), medium.in_set(WaterSystems::Medium)));
    add_light_transmittance(app);
}

/// The query's state for this physics step (water.md "The water query": same 60 Hz step).
pub fn step(time: Res<Time<Fixed>>, mut water: ResMut<Water>) {
    let t = time.elapsed_secs_f64();
    water.time = t;
    water.world.step(t);
}

/// Each water camera's medium (above / split / under) from the CPU query of the active worldspace,
/// in the state of the last physics step; in a flooded interior its still pool (IP-1).
pub fn medium(water: Res<Water>, active: Res<ActiveWorldspace>, home: Option<Res<HomeWorldspace>>, origin: Option<Res<WaterOrigin>>, mut media: WaterMediums) {
    let ws = active.0.as_ref().or(home.as_ref().map(|h| &h.0));
    media.update(origin.map_or(IVec3::ZERO, |o| o.0), |p| water.world.sample(ws?, p));
}

/// IP-1: every interior with a water level (`HAS_WATER` + `WHGT`) answers the CPU query, one still
/// pool per worldspace as `source` makes it (water.md "Water bodies at any height": a `Bounds` pool,
/// no waves, no bed), so the medium, swimming and the floaters read it like the sea. Returns the
/// levels (world Y, metres) the drawn pools ([`pools`]) sit at.
pub fn add_interiors(
    world: &mut WaterWorld,
    source: &impl WaterSource,
    worldspaces: &BTreeMap<WorldspaceId, Worldspace>,
    exterior: &WorldspaceId,
) -> HashMap<WorldspaceId, f32> {
    let mut levels = HashMap::new();
    for (id, ws) in worldspaces.iter().filter(|(id, ws)| !ws.has_terrain && *id != exterior) {
        let Some(level) = ws.sea_level else { continue };
        let mut bodies = Vec::new();
        source.bodies(id, ws, &mut bodies);
        if bodies.is_empty() {
            continue;
        }
        world.insert(id.clone(), WorldspaceWater::new(bodies));
        levels.insert(id.clone(), level);
    }
    levels
}

/// The active worldspace's still water (water-adapter.md "Interiors"): a pool at its level in its render layers, replaced on every
/// worldspace change. The level follows the floating origin in [`sync`].
fn show_pool(mut commands: Commands, active: Res<ActiveWorldspace>, registry: Res<WorldspaceRegistry>, mut pools: ResMut<Pools>) {
    let want = active.0.as_ref().filter(|ws| pools.pools.contains_key(*ws));
    if pools.current.as_ref().map(|(ws, _)| ws) == want {
        return;
    }
    if let Some((_, e)) = pools.current.take() {
        commands.entity(e).despawn();
    }
    let Some(ws) = want.cloned() else { return };
    let Some(entry) = registry.get(&ws) else { return };
    let Pool { level, look, bounds } = pools.pools[&ws];
    let surface = WaterSurface { bounds, ..WaterSurface::pool(level, look) };
    let e = commands.spawn((surface, Transform::IDENTITY, Visibility::Visible, RenderLayers::layer(entry.layer))).id();
    info!("water: still pool in {} at {level:.2} m", ws.as_str());
    pools.current = Some((ws, e));
}

/// Leaving the world (menus.md "App phases", F2a): the sea's surface and the pool go (they are
/// free-standing, on the old registry's layers); the next world spawns its own.
pub fn despawn_world(world: &mut World) {
    let surfaces: Vec<Entity> = world.query_filtered::<Entity, Or<(With<OceanSurface>, With<WaterSurface>)>>().iter(world).collect();
    for e in surfaces {
        world.despawn(e);
    }
    if let Some(mut pools) = world.get_resource_mut::<Pools>() {
        pools.current = None;
    }
}

fn mark_camera<C: Component>(mut commands: Commands, cameras: Query<Entity, (With<C>, Without<WaterCamera>)>) {
    for e in &cameras {
        commands.entity(e).insert(WaterCamera);
    }
}

/// Hands the water of the active worldspace to the GPU grids that lie on it (`sf_water_bevy::water_map`: carried foam, ripples)
/// whenever the place, its water or its ground changed; otherwise one comparison.
pub fn feed_cover(water: Res<Water>, active: Res<ActiveWorldspace>, home: Option<Res<HomeWorldspace>>, mut input: ResMut<WaterCoverInput>, mut last: Local<Option<WorldspaceId>>) {
    let Some(id) = active.0.clone().or_else(|| home.map(|h| h.0.clone())) else { return };
    let now = water.world.get(&id);
    let moved = last.as_ref() != Some(&id);
    if !moved && input.cover.is_some() == now.is_some() && now.is_none_or(|w| w.revision() == input.revision) {
        return;
    }
    let place = input.place + u64::from(moved);
    *input = WaterCoverInput { place, revision: now.map_or(0, WorldspaceWater::revision), cover: now.map(WorldspaceWater::cover) };
    *last = Some(id);
}

/// The renderer's frame inputs: the same clock as the query (virtual time; the fixed steps follow it), the floating origin's cell (as
/// the game set it this frame, so the waves' phase moves with the origin in the same frame), and the sea's and the pool's place in
/// render space.
fn sync(
    place: Option<Res<SeaPlace>>,
    time: Res<Time<Virtual>>,
    origin: Option<Res<WaterOrigin>>,
    active: Res<ActiveWorldspace>,
    pools: Res<Pools>,
    mut surfaces: Query<&mut WaterSurface>,
    mut frame: ResMut<WaterFrame>,
) {
    let cell = origin.map_or(IVec3::ZERO, |o| o.0);
    let at_sea = place.as_ref().is_some_and(|place| active.0.as_ref().is_none_or(|ws| *ws == place.worldspace));
    #[allow(clippy::cast_precision_loss)]
    let base = -cell.as_vec3() * sf_coords::GRID_CELL;
    let next = WaterFrame { enabled: at_sea, time: time.elapsed_secs_f64(), origin_cell: cell, level: base.y + place.map_or(0.0, |p| p.level) };
    if *frame != next {
        *frame = next;
    }
    if let Some((ws, e)) = &pools.current
        && let Ok(mut surface) = surfaces.get_mut(*e)
    {
        let pool = &pools.pools[ws];
        let (level, bounds) = (pool.level + base.y, pool.bounds.map(|b| b.map(|p| p + Vec2::new(base.x, base.z))));
        if (surface.level - level).abs() > f32::EPSILON || surface.bounds != bounds {
            (surface.level, surface.bounds) = (level, bounds);
        }
    }
}
