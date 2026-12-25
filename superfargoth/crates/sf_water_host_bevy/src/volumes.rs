//! A level's `volumes` and `dry` (`docs/specs/water-volumes.md`): water in closed shapes at any height and dry rooms under water,
//! handed to the level's water, and the surface of each volume drawn on its own mesh. One more pool is one more line in the file.

use std::sync::Arc;

use bevy_app::{App, PostUpdate, Update};
use bevy_asset::{Assets, RenderAssetUsages};
use bevy_camera::visibility::{RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use bevy_math::{DVec3, Quat, Vec3};
use bevy_mesh::{Mesh, PrimitiveTopology};
use bevy_transform::components::Transform;
use sf_level::{Level, LevelVolume, VolumeForm};
use sf_tunables_bevy::TunablesAppExt;
use sf_water::volume::{VOLUME_REACH_M, VOLUMES};
use sf_water::{DryVolumes, LevelPoint, Placement, RecordId, Volume, VolumeError, VolumeShape, WaterBody, WaterKind, WaterLevels, WaterShape, WaterWorld, WaveTerms, WorldspaceWater};
use sf_water_bevy::mesh::ATTRIBUTE_WATER_FLOW;
use sf_water_bevy::{WaterMeshSurface, WaterSystems};
use sf_world::WorldspaceId;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};

use crate::{Water, WaterHostSystems, WaterLook, WaterOrigin};

/// Sides of the ring a `Pipe` is made of.
const PIPE_SIDES: u32 = 24; // tunables: const (maths: 1 % off a circle)
/// Side of the squares a slope's mirror plane is gathered from, metres.
const LEVEL_SQUARE_M: f32 = 2.0; // tunables: const (maths: finer than a mirror image slips)

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
struct Settings {
    on: bool,
    reach: f32,
}

/// The level's shapes, ready.
#[derive(Resource)]
struct LevelVolumes {
    worldspace: WorldspaceId,
    look: WaterLook,
    wet: Vec<(WaterBody, Volume, Vec3)>,
    dry: DryVolumes,
    /// What the water was last told.
    told: Option<Settings>,
}

/// The surface of a volume, at its place in the world.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct VolumeSurface(pub DVec3);

/// Whether `level` has water in shapes: with it, and without a `water` or a `sea`, there is something to swim in.
#[must_use]
pub fn any(level: &Level) -> bool {
    !level.volumes.is_empty() || !level.dry.is_empty()
}

/// Binds the volumes' tunables, so that the console knows them where no level has any; a second call does nothing.
pub fn bind(app: &mut App) {
    if app.world().contains_resource::<Settings>() {
        return;
    }
    app.insert_resource(Settings { on: VOLUMES.default_value(), reach: VOLUME_REACH_M.default_value() });
    let _on = app.add_tunable(&VOLUMES).bind_resource(|s: &mut Settings, v| s.on = v);
    let _reach = app.add_tunable(&VOLUME_REACH_M).bind_resource(|s: &mut Settings, v| s.reach = v);
}

/// Hands the volumes and dry rooms of `level` to its water, now and should it come anew; nothing for a level without. A shape that
/// does not close is left out and named in the log. Needs [`crate::add`].
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId, look: WaterLook) {
    if !any(level) {
        return;
    }
    let shape = |v: &LevelVolume| volume(v).inspect_err(|e| warn!("water: volume {:?} is left out: {e}", v.name)).ok();
    let id = |v: &LevelVolume| RecordId::new(&format!("{}#{}", worldspace.as_str(), v.name));
    let wet: Vec<_> = level.volumes.iter().filter_map(|v| Some((body(id(v), worldspace, v), shape(v)?, v.current))).collect();
    let (mut dry, mut rooms) = (DryVolumes::default(), 0);
    for v in &level.dry {
        if let Some(volume) = shape(v) {
            dry.put(id(v), volume);
            rooms += 1;
        }
    }
    info!("level: {} water volumes, {rooms} dry rooms", wet.len());
    bind(app);
    app.insert_resource(LevelVolumes { worldspace: worldspace.clone(), look, wet, dry, told: None })
        .add_systems(Update, (hand_over, draw))
        .add_systems(PostUpdate, place.in_set(WaterHostSystems::Frame).before(WaterSystems::Drive));
}

fn body(id: RecordId, worldspace: &WorldspaceId, v: &LevelVolume) -> WaterBody {
    WaterBody {
        id,
        worldspace: worldspace.clone(),
        kind: if v.current == Vec3::ZERO { WaterKind::Pool } else { WaterKind::River },
        shape: WaterShape::Bounds,
        level: 0.0,
        priority: v.priority,
        optics: None,
        waves: WaveTerms::FLAT,
        flow: None,
    }
}

/// `v` as the water takes it.
pub fn volume(v: &LevelVolume) -> Result<Volume, VolumeError> {
    let mut at = v.at;
    let rotation = Quat::from_rotation_y(v.yaw.to_radians()) * Quat::from_rotation_x(v.pitch.to_radians());
    let shape = match &v.shape {
        VolumeForm::Box { size } => {
            at += rotation * (Vec3::Y * 0.5 * size.y);
            VolumeShape::cuboid(*size * 0.5)
        }
        VolumeForm::Slope { width, run, rise, depth } => {
            let (x, z) = (0.5 * width, 0.5 * run);
            let top = [Vec3::new(-x, *rise, -z), Vec3::new(x, *rise, -z), Vec3::new(x, 0.0, z), Vec3::new(-x, 0.0, z)];
            VolumeShape::sheet(&top, &[[0, 2, 1], [0, 3, 2]], *depth)?
        }
        VolumeForm::Pipe { radius, length } => pipe(*radius, 0.5 * length)?,
        VolumeForm::Mesh { points, triangles, depth: Some(depth) } => VolumeShape::sheet(points, triangles, *depth)?,
        VolumeForm::Mesh { points, triangles, depth: None } => VolumeShape::closed(points, triangles)?,
    };
    Ok(Volume::new(Arc::new(shape), Placement { rotation, ..Placement::at(at.as_dvec3()) }))
}

#[allow(clippy::cast_precision_loss)]
fn pipe(radius: f32, half: f32) -> Result<VolumeShape, VolumeError> {
    let n = PIPE_SIDES;
    let ring = |z: f32| (0..n).map(move |i| (std::f32::consts::TAU * i as f32 / n as f32).sin_cos()).map(move |(s, c)| Vec3::new(radius * c, radius * s, z));
    let points: Vec<Vec3> = ring(-half).chain(ring(half)).collect();
    let sides = (0..n).map(|i| (i, (i + 1) % n)).flat_map(|(a, b)| [[a, b, b + n], [a, b + n, a + n]]);
    let caps = (1..n - 1).flat_map(|i| [[0, i, i + 1], [n, n + i + 1, n + i]]);
    VolumeShape::closed(&points, &sides.chain(caps).collect::<Vec<_>>())
}

/// Tells the water what there is, when that changed or the water came anew.
fn hand_over(mut volumes: ResMut<LevelVolumes>, settings: Res<Settings>, water: Option<ResMut<Water>>) {
    let Some(mut water) = water else { return };
    let gone = || volumes.wet.first().is_some_and(|(b, ..)| water.world.get(&volumes.worldspace).is_none_or(|w| w.body(&b.id).is_none()));
    if volumes.told == Some(*settings) && !(settings.on && gone()) {
        return;
    }
    tell(&mut water.world, &volumes, *settings);
    volumes.told = Some(*settings);
}

fn tell(world: &mut WaterWorld, volumes: &LevelVolumes, settings: Settings) {
    if world.get(&volumes.worldspace).is_none() {
        world.insert(volumes.worldspace.clone(), WorldspaceWater::new(Vec::new()));
    }
    let Some(water) = world.get_mut(&volumes.worldspace) else { return };
    water.set_volume_reach(settings.reach);
    for (body, volume, current) in &volumes.wet {
        if settings.on {
            water.add_volume(body.clone(), volume.clone(), *current);
        } else {
            water.remove_volume(&body.id);
        }
    }
    water.set_dry_spaces(settings.on.then(|| Arc::new(volumes.dry.clone()) as _));
}

/// The surfaces are there while the level's worldspace is the active one and volumes are on; without a renderer there are none.
fn draw(mut commands: Commands, volumes: Res<LevelVolumes>, settings: Res<Settings>, active: Res<ActiveWorldspace>, registry: Res<WorldspaceRegistry>, meshes: Option<ResMut<Assets<Mesh>>>, there: Query<Entity, With<VolumeSurface>>) {
    let world = registry.get(&volumes.worldspace).filter(|_| settings.on && active.0.as_ref() == Some(&volumes.worldspace));
    let Some(world) = world else {
        there.iter().for_each(|e| commands.entity(e).despawn());
        return;
    };
    let Some(mut meshes) = meshes.filter(|_| there.is_empty()) else { return };
    for (_, volume, current) in &volumes.wet {
        let Placement { translation, rotation, .. } = *volume.placement();
        let top = volume.top();
        let levels = WaterLevels::gather(top.iter().map(|t| LevelPoint { at: (t[0] + t[1] + t[2]) / 3.0, area: 0.5 * (t[1] - t[0]).cross(t[2] - t[0]).length() }), LEVEL_SQUARE_M);
        let heights = top.iter().flatten().map(|p| p.y);
        let falls = heights.clone().fold(f32::MIN, f32::max) - heights.fold(f32::MAX, f32::min) > LEVEL_M;
        let mesh = meshes.add(surface(&top, rotation * *current));
        let drawn = if falls { WaterMeshSurface::sloping(mesh, volumes.look, Arc::new(levels)) } else { WaterMeshSurface::still(mesh, volumes.look) };
        commands.spawn((VolumeSurface(translation), drawn, Transform::IDENTITY, Visibility::Visible, RenderLayers::layer(world.layer)));
    }
}

/// A surface whose corners differ by less than this is level, metres.
const LEVEL_M: f32 = 0.01; // tunables: const (maths: rounding of a turned shape)

fn surface(top: &[[Vec3; 3]], current: Vec3) -> Mesh {
    let normals: Vec<Vec3> = top.iter().flat_map(|t| [(t[1] - t[0]).cross(t[2] - t[0]).normalize_or(Vec3::Y); 3]).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(ATTRIBUTE_WATER_FLOW, vec![[current.x, current.z]; top.len() * 3])
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, top.iter().flatten().map(Vec3::to_array).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals.iter().map(Vec3::to_array).collect::<Vec<_>>())
}

/// In render space, round the floating origin.
#[allow(clippy::cast_possible_truncation)]
fn place(origin: Option<Res<WaterOrigin>>, mut surfaces: Query<(&VolumeSurface, &mut Transform)>) {
    let base = origin.map_or(DVec3::ZERO, |o| o.0.as_dvec3() * f64::from(sf_coords::GRID_CELL));
    for (at, mut transform) in &mut surfaces {
        let next = (at.0 - base).as_vec3();
        if transform.translation != next {
            transform.translation = next;
        }
    }
}
