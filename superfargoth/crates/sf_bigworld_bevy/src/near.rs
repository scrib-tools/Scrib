//! [`NearTreesPlugin`]: the trees around the camera as meshes (big-world-rendering.md "Tiers", T0), from the same
//! [`CanopyForest`] as the far forest. A tree is one slot of its species' GPU instance batch, never an entity.
//!
//! The tiles around the camera are placed on worker threads ([`TreeTiles`]). When the camera has moved, the origin has
//! shifted, the view or a setting has changed or a tile has come or gone, the trees tall enough on screen are picked and
//! every batch's slots are written again. A species with a [`TreeModel`] draws one of its LOD levels, chosen per tree by the
//! rule of the game's other models ([`TreeLodScreen`]), every part of it a batch of its own; one without is a stand-in
//! ([`stand_in`]).
//!
//! While the wind moves them (`crate::wind`) every batch is drawn with a twin of its material; a switch makes the batches anew.

use std::sync::Arc;

use bevy_app::{App, Last, Plugin, PostUpdate};
use bevy_asset::{AssetEvent, AssetId, Assets, Handle, RenderAssetUsages};
use bevy_camera::Projection;
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_light::TransmittedShadowReceiver;
use bevy_math::{DVec3, Mat3, Quat, Vec3};
use bevy_mesh::{Indices, Mesh, PrimitiveTopology};
use bevy_pbr::gpu_instance_batch::{GpuBatchInstanceFade, GpuBatchedMesh3d, GpuInstanceBatchPlugin, instance_fade_tag};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_transform::TransformSystems;
use sf_bigworld::{CanopySpecies, Instance, RingSettings, StandInShape, TileKey, TreeFrame, ViewScale, stand_in, tunables};
use sf_coords::WorldPos;
use sf_diag_bevy::{DiagCounters, sf_diag::unit};
use sf_model::{LodScreen, lod_ranges};
use sf_terrain_bevy::{TerrainCamera, TerrainOrigin, TerrainSystems};
use sf_tunables_bevy::TunablesAppExt;
use sf_wind_bevy::WindBuffer;

use crate::CanopyForest;
use crate::models::{self, TreeLodScreen, TreeModel, TreeStand};
use crate::tiles::TreeTiles;
use crate::upload::{self, SLOT_BYTES, SlotUploads, SlotWrite, WriteTarget};
use crate::view::{self, MainPassHeights, ViewData};
use crate::wind::{self, TreeWind, TreeWindLook, TreeWindParams, TreeWindSettings, WindyTreeMaterial};

/// The near trees' settings, each field one tunable of `sf_bigworld::tunables`.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct NearTreesSettings {
    pub enabled: bool,
    pub tile_m: f32,
    pub hysteresis_tiles: u32,
    pub tiles_in_flight: u32,
    pub switch_px: f32,
    pub max_instances: u32,
    pub update_m: f32,
    pub roughness: f32,
    pub trunk_width: f32,
    pub trunk_albedo: [f32; 3],
    pub fade_out: bool,
    pub fade_band: f32,
}

impl Default for NearTreesSettings {
    fn default() -> Self {
        Self {
            enabled: tunables::MESH_ENABLED.default_value(),
            tile_m: tunables::TILE_M.default_value(),
            hysteresis_tiles: tunables::HYSTERESIS_TILES.default_value(),
            tiles_in_flight: tunables::TREES_IN_FLIGHT.default_value(),
            switch_px: tunables::MESH_SWITCH_PX.default_value(),
            max_instances: tunables::MESH_MAX_INSTANCES.default_value(),
            update_m: tunables::MESH_UPDATE_M.default_value(),
            roughness: tunables::CANOPY_ROUGHNESS.default_value(),
            trunk_width: tunables::STAND_IN_TRUNK_WIDTH.default_value(),
            trunk_albedo: tunables::STAND_IN_TRUNK_ALBEDO.default_value(),
            fade_out: tunables::MESH_FADE_OUT.default_value(),
            fade_band: tunables::FADE_BAND.default_value(),
        }
    }
}

impl NearTreesSettings {
    /// What a tree without a model looks like, near as in its impostor's pictures.
    pub(crate) const fn shape(&self) -> StandInShape {
        StandInShape { trunk_width: self.trunk_width, trunk_albedo: self.trunk_albedo }
    }
}

/// What the near trees are doing, for overlays, counters and tests.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NearTreesStats {
    /// Tiles held.
    pub tiles: usize,
    /// Trees in them.
    pub trees: usize,
    /// Trees drawn.
    pub drawn: usize,
    /// Triangles of those, each tree at its LOD level.
    pub triangles: usize,
    /// Trees near enough that `bigworld.mesh.max_instances` left out.
    pub overflow: usize,
    /// Bytes sent to the GPU this frame.
    pub upload_bytes: usize,
    /// Every tile around the camera is there.
    pub complete: bool,
}

/// How far the meshes stand, for the impostors: a card leaves its tree to the mesh only there.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct NearTreesReach {
    /// Metres from the camera within which every tree tall enough on screen is drawn as a mesh, but for how far the slots lag the
    /// camera. `f32::MAX` when none is missing, 0 without near trees.
    pub all_within_m: f32,
}

/// On every instance batch: one per part of each LOD level of each species. The game adds what its own systems want of a caster to it.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct NearTreeBatch;

/// See the module docs. Draws nothing until a [`CanopyForest`] exists and `bigworld.mesh.enabled` is on. Add it after
/// whoever else adds `GpuInstanceBatchPlugin`.
#[derive(Default)]
pub struct NearTreesPlugin;

impl Plugin for NearTreesPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<GpuInstanceBatchPlugin>() {
            app.add_plugins(GpuInstanceBatchPlugin);
        }
        register(app);
        view::add(app);
        wind::add(app);
        app.init_resource::<NearTreesSettings>()
            .init_resource::<NearTreesStats>()
            .init_resource::<NearTreesReach>()
            .init_resource::<TreeLodScreen>()
            .init_resource::<SlotUploads>()
            .init_resource::<TerrainOrigin>()
            .add_systems(PostUpdate, update.after(TransformSystems::Propagate).after(TerrainSystems::Origin))
            .add_systems(PostUpdate, crate::crowns::list)
            .add_systems(Last, publish_counters.run_if(resource_exists::<DiagCounters>));
    }

    fn finish(&self, app: &mut App) {
        upload::finish(app);
    }
}

fn register(app: &mut App) {
    use NearTreesSettings as S;
    app.register_tunables(tunables::TUNABLES);
    let _ = app.add_tunable(&tunables::MESH_ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _ = app.add_tunable(&tunables::TILE_M).bind_resource(|s: &mut S, v| s.tile_m = v);
    let _ = app.add_tunable(&tunables::HYSTERESIS_TILES).bind_resource(|s: &mut S, v| s.hysteresis_tiles = v);
    let _ = app.add_tunable(&tunables::TREES_IN_FLIGHT).bind_resource(|s: &mut S, v| s.tiles_in_flight = v);
    let _ = app.add_tunable(&tunables::MESH_SWITCH_PX).bind_resource(|s: &mut S, v| s.switch_px = v);
    let _ = app.add_tunable(&tunables::MESH_MAX_INSTANCES).bind_resource(|s: &mut S, v| s.max_instances = v);
    let _ = app.add_tunable(&tunables::MESH_UPDATE_M).bind_resource(|s: &mut S, v| s.update_m = v);
    let _ = app.add_tunable(&tunables::CANOPY_ROUGHNESS).bind_resource(|s: &mut S, v| s.roughness = v);
    let _ = app.add_tunable(&tunables::STAND_IN_TRUNK_WIDTH).bind_resource(|s: &mut S, v| s.trunk_width = v);
    let _ = app.add_tunable(&tunables::STAND_IN_TRUNK_ALBEDO).bind_resource(|s: &mut S, v| s.trunk_albedo = v);
    let _ = app.add_tunable(&tunables::MESH_FADE_OUT).bind_resource(|s: &mut S, v| s.fade_out = v);
    let _ = app.add_tunable(&tunables::FADE_BAND).bind_resource(|s: &mut S, v| s.fade_band = v);
}

#[allow(clippy::cast_precision_loss, clippy::needless_pass_by_value)] // counts; system parameters
fn publish_counters(stats: Res<NearTreesStats>, counters: Res<DiagCounters>) {
    let set = |name: &str, u: &str, v: usize| counters.set_named(name, u, v as f64);
    set("bigworld/tiles/t0", unit::COUNT, stats.tiles);
    set("bigworld/instances/t0", unit::COUNT, stats.trees);
    set("bigworld/slots/t0", unit::COUNT, stats.drawn);
    set("bigworld/triangles/t0", unit::COUNT, stats.triangles);
    set("bigworld/overflow", unit::COUNT, stats.overflow);
    set("bigworld/upload_bytes", unit::BYTES, stats.upload_bytes);
}

/// Smallest batch, slots; it doubles as needed and never shrinks.
const FIRST_CAPACITY: u32 = 256;

struct Batch {
    /// One per part, all with the same slots.
    parts: Vec<Entity>,
    capacity: u32,
    /// Slots from the first that may hold a tree on the GPU.
    written: u32,
}

/// What the slots were written for.
#[derive(Clone, Copy, PartialEq)]
struct Written {
    eye: DVec3,
    origin: WorldPos,
    view: ViewScale,
    switch_px: f32,
    max_instances: u32,
    screen: LodScreen,
    /// `None`: a tree is whole until it is gone.
    fade: Option<Fade>,
}

/// How the trees leave as their impostors come in (`canopy_math::fade_in_level`, the same band).
#[derive(Clone, Copy, PartialEq)]
struct Fade {
    band: f32,
    /// How far the slots may lag the camera (m).
    lag_m: f32,
}

impl Written {
    fn holds(&self, now: &Self, update_m: f32) -> bool {
        Self { eye: now.eye, ..*self } == *now && self.eye.distance(now.eye) <= f64::from(update_m)
    }
}

pub(crate) struct Near {
    species: Vec<CanopySpecies>,
    max_scale: f32,
    shape: StandInShape,
    tile_m: f32,
    tiles: TreeTiles<Vec<Instance>>,
    models: Vec<Option<Arc<TreeModel>>>,
    looks: Vec<Look>,
    levels: Vec<Level>,
    /// While the wind moves them.
    wind: Option<TreeWindLook>,
    /// The stand-ins'.
    material: Handle<StandardMaterial>,
    written: Option<Written>,
    /// Metres to the nearest tree the last write left out for `max_instances`.
    cut_m: f32,
    /// Another forest took over: the old slots stay until its tiles are all there.
    refilling: bool,
}

/// How a species is drawn.
struct Look {
    stand: TreeStand,
    /// Its finest of [`Near::levels`]; the others follow.
    first: usize,
    /// Of each level, metres at scale 1.
    errors: Vec<f32>,
    /// Of its models.
    frame: TreeFrame,
}

struct Part {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    /// What draws it instead while the wind moves it.
    windy: Option<Handle<WindyTreeMaterial>>,
    /// Its material lets light through.
    leaf: bool,
}

/// One LOD level of a species.
struct Level {
    parts: Vec<Part>,
    triangles: u32,
    /// Of the trees that are whole, and of those on their way out ([`GpuBatchInstanceFade`]).
    batches: [Option<Batch>; 2],
}

fn looks(forest: &CanopyForest, shape: &StandInShape, material: &Handle<StandardMaterial>, meshes: &mut Assets<Mesh>) -> (Vec<Look>, Vec<Level>) {
    let (mut looks, mut levels) = (Vec::new(), Vec::new());
    for (i, species) in forest.species.iter().enumerate() {
        let first = levels.len();
        let model = forest.models.get(i).and_then(Option::as_ref).filter(|m| !m.lods.is_empty());
        let Some(model) = model else {
            let mesh = mesh_of(species, shape);
            #[allow(clippy::cast_possible_truncation, reason = "a few triangles")]
            let triangles = mesh.indices().map_or(0, |i| i.len() / 3) as u32;
            let frame = TreeFrame { lift_m: 0.0, height_m: species.dims.height_m };
            looks.push(Look { stand: TreeStand { lift_m: 0.0, scale: 1.0 }, first, errors: vec![0.0], frame });
            levels.push(Level { parts: vec![Part { mesh: meshes.add(mesh), material: material.clone(), windy: None, leaf: false }], triangles, batches: [None, None] });
            continue;
        };
        let frame = TreeFrame { lift_m: model.stand.lift_m, height_m: species.dims.height_m / model.stand.scale };
        looks.push(Look { stand: model.stand, first, errors: model.lods.iter().map(|l| l.error_m * model.stand.scale).collect(), frame });
        let part = |(mesh, material): &(Handle<Mesh>, Handle<StandardMaterial>)| Part { mesh: mesh.clone(), material: material.clone(), windy: None, leaf: model.leaves.contains(material) };
        levels.extend(model.lods.iter().map(|l| Level { parts: l.parts.iter().map(part).collect(), triangles: l.triangles, batches: [None, None] }));
    }
    (looks, levels)
}

impl Near {
    fn new(
        forest: &CanopyForest,
        set: &NearTreesSettings,
        screen: &LodScreen,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Self {
        let shape = set.shape();
        let material = materials.add(StandardMaterial { perceptual_roughness: set.roughness, ..StandardMaterial::default() });
        let (looks, levels) = looks(forest, &shape, &material, meshes);
        for (look, model) in looks.iter().zip(&forest.models).filter_map(|(l, m)| Some((l, m.as_ref()?))) {
            let ends = lod_ranges(&look.errors, screen, f32::INFINITY);
            let each: Vec<String> = model.lods.iter().zip(ends).map(|(l, r)| format!("{} to {:.0} m", l.triangles, r.end)).collect();
            log::info!("sf_bigworld_bevy: tree model {}: triangles by LOD level: {}", model.name, each.join(", "));
        }
        Self {
            species: forest.species.clone(),
            max_scale: forest.source.max_scale(),
            shape,
            tile_m: set.tile_m,
            tiles: TreeTiles::new(forest.source.clone(), Arc::new(|_, trees| trees)),
            models: forest.models.clone(),
            looks,
            levels,
            wind: None,
            material,
            written: None,
            cut_m: f32::MAX,
            refilling: false,
        }
    }

    /// Its batches go; the next write makes them anew.
    fn drop_batches(&mut self, commands: &mut Commands, uploads: &mut SlotUploads) {
        for part in self.levels.iter_mut().flat_map(|l| std::mem::take(&mut l.batches)).flatten().flat_map(|b| b.parts) {
            commands.entity(part).despawn();
            uploads.drop_target(WriteTarget::Batch(part));
        }
        self.written = None;
    }

    /// Every part's material for the wind `look`, or back to its own.
    fn blow(&mut self, look: Option<(TreeWindLook, &WindBuffer)>, bases: &Assets<StandardMaterial>, windy: &mut Assets<WindyTreeMaterial>) {
        self.wind = look.map(|(l, _)| l);
        let ends: Vec<usize> = self.looks.iter().skip(1).map(|l| l.first).chain([self.levels.len()]).collect();
        for (of, end) in self.looks.iter().zip(ends) {
            // One per material of a species: its levels share them.
            let mut made: Vec<(Handle<StandardMaterial>, Handle<WindyTreeMaterial>)> = Vec::new();
            for part in self.levels[of.first..end].iter_mut().flat_map(|l| &mut l.parts) {
                part.windy = look.map(|(look, buffer)| {
                    if let Some((_, twin)) = made.iter().find(|(base, _)| *base == part.material) {
                        return twin.clone();
                    }
                    // A material that is still loading keeps the tree still until `follow` hears of it.
                    let base = bases.get(&part.material).cloned().unwrap_or_default();
                    let extension = TreeWind { params: TreeWindParams::new(look, of.frame), wind: buffer.0.clone() };
                    let twin = windy.add(WindyTreeMaterial { base, extension });
                    made.push((part.material.clone(), twin.clone()));
                    twin
                });
            }
        }
    }

    /// The settings and the materials of the `edited` into the twins.
    fn follow(&mut self, look: TreeWindLook, edited: &[AssetId<StandardMaterial>], bases: &Assets<StandardMaterial>, windy: &mut Assets<WindyTreeMaterial>) {
        let all = self.wind.replace(look) != Some(look);
        for part in self.levels.iter().flat_map(|l| &l.parts) {
            let of = part.material.id();
            let base = bases.get(of).filter(|_| edited.contains(&of));
            if (all || base.is_some())
                && let Some(twin) = &part.windy
                && let Some(mut twin) = windy.get_mut(twin)
            {
                twin.extension.params.look = look;
                if let Some(base) = base {
                    twin.base = base.clone();
                }
            }
        }
    }
}

fn mesh_of(species: &CanopySpecies, shape: &StandInShape) -> Mesh {
    let m = stand_in(species, shape);
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, m.colors)
        .with_inserted_indices(Indices::U32(m.indices))
}

/// Each LOD level's trees that are tall enough on screen from `eye`, as slot bytes, the whole ones and those on their way out; how many `max_instances` left out, the
/// farthest ones, and how far away the nearest of those is (`f32::MAX`: none).
fn mesh_slots<'a>(
    tiles: impl Iterator<Item = (TileKey, &'a Vec<Instance>)>,
    tile_m: f32,
    (species, looks, levels): (&[CanopySpecies], &[Look], usize),
    Written { eye, origin, view, switch_px, max_instances, screen, fade }: Written,
) -> (Vec<[Vec<u8>; 2]>, usize, f32) {
    let reaches: Vec<f32> = species
        .iter()
        .map(|s| if s.dims.crown_m > 0.0 { view.distance(s.dims.height_m, switch_px) } else { 0.0 })
        .collect();
    let zero = origin.to_f64();
    let near_eye = (eye - zero).as_vec3();
    let mut picked: Vec<(f32, Vec3, &Instance)> = Vec::new();
    for (key, trees) in tiles {
        let [x, z] = key.min_corner(tile_m);
        let corner = DVec3::new(x, 0.0, z) - zero;
        for tree in trees {
            let Some(end) = reaches.get(usize::from(tree.species)) else { continue };
            let at = (corner + Vec3::from(tree.pos).as_dvec3()).as_vec3();
            let away = at.distance_squared(near_eye);
            let end = end * tree.scale;
            if tree.scale > 0.0 && away < end * end {
                picked.push((away, at, tree));
            }
        }
    }
    let most = max_instances as usize;
    let overflow = picked.len().saturating_sub(most);
    let mut cut_m = f32::MAX;
    if overflow > 0 {
        let (_, first_out, _) = picked.select_nth_unstable_by(most, |a, b| a.0.total_cmp(&b.0));
        cut_m = first_out.0.sqrt();
        picked.truncate(most);
    }
    let mut slots = vec![[Vec::new(), Vec::new()]; levels];
    // Where each level of each species ends, metres at scale 1.
    let ends: Vec<Vec<f32>> = looks.iter().map(|l| lod_ranges(&l.errors, &screen, f32::INFINITY).iter().map(|r| r.end).collect()).collect();
    for (away, at, tree) in picked {
        let kind = usize::from(tree.species);
        let (look, ends) = (&looks[kind], &ends[kind]);
        let level = ends.iter().position(|end| away.sqrt() < end * tree.scale).unwrap_or(ends.len() - 1);
        let up = Vec3::from(tree.up).try_normalize().unwrap_or(Vec3::Y);
        let turn = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(tree.yaw);
        let scale = tree.scale * look.stand.scale;
        let origin = at + up * (look.stand.lift_m * scale);
        // Gone where its impostor is whole, `lag_m` before its slot may go. The shader measures from the mesh's origin, the
        // impostor's from the foot.
        let leaves = fade.and_then(|f| {
            let gone = ((reaches[kind] * tree.scale).min(cut_m) - f.lag_m).max(0.0);
            let whole = gone * (1.0 - f.band);
            let lift = origin.distance(near_eye) - away.sqrt();
            (away.sqrt() > whole - f.lag_m).then(|| instance_fade_tag(whole + lift, gone + lift))
        });
        let into = &mut slots[look.first + level][usize::from(leaves.is_some())];
        upload::push_slot(into, Mat3::from_quat(turn) * scale, origin, leaves.unwrap_or(0));
    }
    (slots, overflow, cut_m)
}

#[allow(clippy::cast_possible_truncation, reason = "slots below max_instances, a u32")]
fn write_batches(near: &mut Near, slots: Vec<[Vec<u8>; 2]>, commands: &mut Commands, uploads: &mut Vec<SlotWrite>) -> usize {
    let mut sent = 0;
    let each = slots.into_iter().enumerate().flat_map(|(i, s)| s.into_iter().enumerate().map(move |(fades, bytes)| (i, fades, bytes)));
    for (i, fades, mut bytes) in each {
        let count = (bytes.len() / SLOT_BYTES) as u32;
        let have = near.levels[i].batches[fades].as_ref().map_or(0, |b| b.capacity);
        if count > have {
            let capacity = count.next_power_of_two().max(FIRST_CAPACITY);
            let level = &near.levels[i];
            let part = |(k, part): (usize, &Part)| {
                let mesh = GpuBatchedMesh3d { mesh: part.mesh.clone(), max_capacity: capacity, ranges: Vec::new() };
                if let Some(b) = &level.batches[fades] {
                    return commands.entity(b.parts[k]).insert(mesh).id();
                }
                let mut batch = commands.spawn((mesh, NearTreeBatch));
                match &part.windy {
                    Some(windy) => batch.insert(MeshMaterial3d(windy.clone())),
                    None => batch.insert(MeshMaterial3d(part.material.clone())),
                };
                if part.leaf {
                    // Else a leaf in another's shadow glows as if the sun were behind it.
                    batch.insert(TransmittedShadowReceiver);
                }
                if fades == 1 {
                    batch.insert(GpuBatchInstanceFade);
                }
                batch.id()
            };
            let parts = level.parts.iter().enumerate().map(part).collect();
            // Its new slots are cleared with this write.
            near.levels[i].batches[fades] = Some(Batch { parts, capacity, written: capacity });
        }
        let Some(batch) = &mut near.levels[i].batches[fades] else { continue };
        bytes.resize(batch.written.max(count) as usize * SLOT_BYTES, 0);
        batch.written = count;
        if !bytes.is_empty() {
            sent += bytes.len() * batch.parts.len();
            uploads.extend(batch.parts.iter().map(|e| SlotWrite { target: WriteTarget::Batch(*e), offset: 0, bytes: bytes.clone() }));
        }
    }
    sent
}

/// Absent in an app that draws nothing.
type DrawAssets<'w> = (ResMut<'w, Assets<Mesh>>, ResMut<'w, Assets<StandardMaterial>>);

/// What the wind needs. Without the field or something to draw it with the trees stand still.
#[derive(SystemParam)]
pub(crate) struct WindDraws<'w, 's> {
    set: Res<'w, TreeWindSettings>,
    buffer: Option<Res<'w, WindBuffer>>,
    windy: Option<ResMut<'w, Assets<WindyTreeMaterial>>>,
    edits: Option<Res<'w, Messages<AssetEvent<StandardMaterial>>>>,
    read: Local<'s, MessageCursor<AssetEvent<StandardMaterial>>>,
}

impl WindDraws<'_, '_> {
    /// The wind onto the trees' materials, or off them.
    fn onto(&mut self, near: &mut Near, view: ViewScale, bases: &Assets<StandardMaterial>, commands: &mut Commands, uploads: &mut SlotUploads) {
        let blows = self.set.enabled && self.buffer.is_some();
        let look = blows.then(|| TreeWindLook::of(&self.set, view));
        let Some(windy) = self.windy.as_mut() else { return };
        let heard: Vec<AssetId<StandardMaterial>> = self.edits.as_ref().map_or_else(Vec::new, |edits| {
            let of = |e: &AssetEvent<StandardMaterial>| match e {
                AssetEvent::Added { id } | AssetEvent::Modified { id } => Some(*id),
                _ => None,
            };
            self.read.read(edits).filter_map(of).collect()
        });
        match (look, near.wind) {
            (Some(look), Some(_)) => near.follow(look, &heard, bases, windy),
            (None, None) => {}
            (look, _) => {
                near.drop_batches(commands, uploads);
                near.blow(look.zip(self.buffer.as_deref()), bases, windy);
            }
        }
    }
}

/// See the module docs.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn update(
    mut commands: Commands,
    set: Res<NearTreesSettings>,
    forest: Option<Res<CanopyForest>>,
    cameras: Query<ViewData, With<TerrainCamera>>,
    (origin, heights, screen): (Res<TerrainOrigin>, Res<MainPassHeights>, Res<TreeLodScreen>),
    mut near: Local<Option<Near>>,
    assets: Option<DrawAssets>,
    mut uploads: ResMut<SlotUploads>,
    (mut stats, mut reach): (ResMut<NearTreesStats>, ResMut<NearTreesReach>),
    mut wind: WindDraws,
) {
    let shape = set.shape();
    let stale = |n: &Near| {
        let shown = |f: &Res<CanopyForest>| f.species == n.species && models::same(&f.models, &n.models);
        n.shape != shape || n.tile_m.to_bits() != set.tile_m.to_bits() || !set.enabled || !forest.as_ref().is_some_and(shown)
    };
    if let Some(mut old) = near.take_if(|n| stale(n)) {
        old.drop_batches(&mut commands, &mut uploads);
        *stats = NearTreesStats::default();
        *reach = NearTreesReach::default();
    }
    let (true, Some(forest), Some((mut meshes, mut materials))) = (set.enabled, forest, assets) else { return };
    let Some((entity, camera, Projection::Perspective(lens), at)) = cameras.iter().next() else { return };
    let Some(view) = heights.scale(entity, camera, lens) else { return };

    let n = near.get_or_insert_with(|| Near::new(&forest, &set, &screen.0, &mut meshes, &mut materials));
    if !n.tiles.are_from(&forest.source) {
        n.max_scale = forest.source.max_scale();
        n.tiles = TreeTiles::new(forest.source.clone(), Arc::new(|_, trees| trees));
        n.refilling = true;
    }
    if set.is_changed()
        && let Some(mut m) = materials.get_mut(&n.material)
    {
        m.perceptual_roughness = set.roughness;
    }
    wind.onto(n, view, &materials, &mut commands, &mut uploads);

    let now = Written {
        eye: origin.0.offset(at.translation()).to_f64(),
        origin: origin.0,
        view,
        switch_px: set.switch_px,
        max_instances: set.max_instances,
        screen: screen.0,
        fade: set.fade_out.then_some(Fade { band: set.fade_band, lag_m: set.update_m }),
    };
    let tallest = n.species.iter().map(|s| s.dims.height_m).fold(0.0, f32::max);
    let ring = RingSettings {
        tile_m: set.tile_m,
        radius_m: view.distance(tallest * n.max_scale, set.switch_px),
        hysteresis_tiles: set.hysteresis_tiles,
        bounds: None,
    };
    let changed = n.tiles.advance([now.eye.x, now.eye.z], &ring, set.tiles_in_flight, f64::INFINITY);
    let missing_m = n.tiles.missing_from([now.eye.x, now.eye.z], set.tile_m);
    let complete = missing_m.is_infinite();
    let same_place = n.written.is_some_and(|w| w.origin == now.origin);
    let wait = n.refilling && !complete && same_place;
    let mut next = NearTreesStats { complete, upload_bytes: 0, ..*stats };
    if !wait && (changed || n.refilling || n.written.is_none_or(|w| !w.holds(&now, set.update_m))) {
        n.refilling &= !complete;
        n.written = Some(now);
        let (slots, overflow, cut_m) = mesh_slots(n.tiles.ready(), n.tile_m, (&n.species, &n.looks, n.levels.len()), now);
        next.triangles = slots.iter().zip(&n.levels).map(|(s, l)| (s[0].len() + s[1].len()) / SLOT_BYTES * l.triangles as usize).sum();
        next.drawn = slots.iter().flatten().map(|s| s.len() / SLOT_BYTES).sum();
        next.overflow = overflow;
        n.cut_m = cut_m;
        next.tiles = n.tiles.ready().count();
        next.trees = n.tiles.ready().map(|(_, t)| t.len()).sum();
        next.upload_bytes = write_batches(n, slots, &mut commands, &mut uploads.0);
    }
    stats.set_if_neq(next);
    // Of another forest's trees nothing is known until its slots are the ones drawn.
    #[allow(clippy::cast_possible_truncation, reason = "metres")]
    let all_within_m = if n.refilling { 0.0 } else { n.cut_m.min(missing_m as f32) };
    reach.set_if_neq(NearTreesReach { all_within_m });
}
