//! [`CanopyPlugin`]: fills the terrain's far forest layer (big-world-rendering.md "T2 in the terrain").
//!
//! One system a frame ([`CanopySystems::Update`]): the cover clipmap (`sf_bigworld::CoverClipmap`) follows the camera,
//! worker threads measure the tiles it asks for from the [`CanopyForest`]'s own trees, nearest first, and what changed
//! goes to the cover texture as partial writes. The shader parameters are rewritten every frame. Switched off, nothing
//! runs and what was measured is kept.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_camera::{Camera, MainPassResolutionOverride, Projection};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_render::camera::ExtractedCamera;
use bevy_render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor, TextureViewDimension,
};
use bevy_render::sync_world::MainEntity;
use bevy_render::{Render, RenderApp, RenderSystems};
use bevy_shader::load_shader_library;
use bevy_tasks::{AsyncComputeTaskPool, Task, block_on};
use bevy_transform::TransformSystems;
use bevy_transform::components::GlobalTransform;
use sf_bigworld::{
    CanopyCell, CanopyPyramid, CanopySpecies, CanopyTile, ClipSettings, CoverClipmap, CrownTexture, InstanceSource,
    ViewScale, tunables,
};
use sf_terrain_bevy::{
    CanopyLayer, ClipmapWrites, TerrainCamera, TerrainOrigin, TerrainSystems, TextureWrite, f16_bits,
};
use sf_tunables_bevy::TunablesAppExt;

use crate::slots::canopy_slots;

/// The forest to draw: the game inserts it, with the same source its near trees come from. Replacing it measures
/// everything again.
#[derive(Resource, Clone)]
pub struct CanopyForest {
    pub source: Arc<dyn InstanceSource>,
    /// By [`sf_bigworld::Instance::species`]. An instance of a species outside the list is not drawn.
    pub species: Vec<CanopySpecies>,
}

impl CanopyForest {
    /// The species' mean crown width in metres; `None` where no species has one, so there is nothing to draw.
    fn crown_m(&self) -> Option<f32> {
        let crowns = || self.species.iter().map(|s| s.dims.crown_m).filter(|c| c.is_finite() && *c > 0.0);
        #[allow(clippy::cast_precision_loss, reason = "a few species")]
        let count = crowns().count() as f32;
        (count > 0.0).then(|| crowns().sum::<f32>() / count)
    }
}

/// `bigworld.density_scale`: who makes a tree source reads it, and makes the source anew when it changes.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct ForestDensity(pub f32);

impl Default for ForestDensity {
    fn default() -> Self {
        Self(tunables::DENSITY_SCALE.default_value())
    }
}

/// The far forest's settings, each field one tunable of `sf_bigworld::tunables` (the field names are theirs).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct CanopySettings {
    pub enabled: bool,
    pub tile_m: f32,
    pub texel_m: f32,
    pub texels: u32,
    pub radius_m: f32,
    /// `bigworld.aggregate.switch_px`: crown size at which the single trees start to leave.
    pub switch_px: f32,
    /// `bigworld.aggregate.end_px`: crown size at which the last of them has left.
    pub end_px: f32,
    pub blend_texels: f32,
    pub tiles_per_frame: u32,
    pub tiles_in_flight: u32,
    pub lift: f32,
    pub shade: f32,
    pub shade_floor: f32,
    pub hotspot_deg: f32,
    pub roughness: f32,
    pub tint: f32,
}

impl Default for CanopySettings {
    fn default() -> Self {
        Self {
            enabled: tunables::CANOPY_ENABLED.default_value(),
            tile_m: tunables::TILE_M.default_value(),
            texel_m: tunables::CANOPY_TEXEL_M.default_value(),
            texels: tunables::CANOPY_TEXELS.default_value(),
            radius_m: tunables::CANOPY_RADIUS_M.default_value(),
            switch_px: tunables::AGGREGATE_SWITCH_PX.default_value(),
            end_px: tunables::AGGREGATE_END_PX.default_value(),
            blend_texels: tunables::CANOPY_BLEND_TEXELS.default_value(),
            tiles_per_frame: tunables::CANOPY_TILES_PER_FRAME.default_value(),
            tiles_in_flight: tunables::CANOPY_TILES_IN_FLIGHT.default_value(),
            lift: tunables::CANOPY_LIFT.default_value(),
            shade: tunables::CANOPY_SHADE.default_value(),
            shade_floor: tunables::CANOPY_SHADE_FLOOR.default_value(),
            hotspot_deg: tunables::CANOPY_HOTSPOT_DEG.default_value(),
            roughness: tunables::CANOPY_ROUGHNESS.default_value(),
            tint: tunables::CANOPY_TINT.default_value(),
        }
    }
}

impl CanopySettings {
    /// The clipmap's shape.
    #[must_use]
    pub fn clip(&self) -> ClipSettings {
        ClipSettings::new(self.tile_m, self.texel_m, self.texels, self.radius_m)
    }

    /// Distances at which trees with crowns `crown_m` wide start to leave and at which the last one has left, metres.
    /// The second is always past the first, also with the two sizes set the wrong way round.
    #[must_use]
    pub fn change_over_m(&self, crown_m: f32, view: ViewScale) -> (f32, f32) {
        let start = view.distance(crown_m, self.switch_px).clamp(0.0, 1e9);
        (start, view.distance(crown_m, self.end_px).clamp(1.01 * start + 1.0, 2e9))
    }
}

/// What the far forest is doing, for overlays and tests.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CanopyStats {
    /// World tiles waiting to be measured.
    pub waiting: usize,
    /// World tiles being measured.
    pub in_flight: usize,
    /// Everything around the camera is measured and on its way to the GPU.
    pub complete: bool,
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CanopySystems {
    /// Fills the [`CanopyLayer`], in `PostUpdate` before the terrain reads it.
    Update,
}

/// See the module docs. Needs `sf_terrain_bevy::TerrainPlugin`; draws nothing until a [`CanopyForest`] exists and
/// `bigworld.canopy.enabled` is on.
#[derive(Default)]
pub struct CanopyPlugin;

impl Plugin for CanopyPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "shaders/canopy_math.wesl");
        load_shader_library!(app, "shaders/canopy.wesl");
        register(app);
        let heights = MainPassHeights::default();
        app.init_resource::<CanopySettings>()
            .init_resource::<ForestDensity>()
            .init_resource::<CanopyStats>()
            .init_resource::<CanopyLayer>()
            .init_resource::<TerrainOrigin>()
            .init_resource::<ClipmapWrites>()
            .insert_resource(heights.clone())
            .add_systems(
                PostUpdate,
                update
                    .in_set(CanopySystems::Update)
                    .after(TransformSystems::Propagate)
                    .after(TerrainSystems::Origin)
                    .before(TerrainSystems::Update),
            );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .insert_resource(heights)
                .add_systems(Render, report_heights.in_set(RenderSystems::PrepareResources));
        }
    }
}

/// Every `bigworld.*` tunable is registered; the ones the far forest reads are copied into [`CanopySettings`].
fn register(app: &mut App) {
    use CanopySettings as S;
    app.register_tunables(tunables::TUNABLES);
    let _ = app.add_tunable(&tunables::DENSITY_SCALE).bind_resource(|s: &mut ForestDensity, v| s.0 = v);
    let _ = app.add_tunable(&tunables::CANOPY_ENABLED).bind_resource(|s: &mut S, v| s.enabled = v);
    let _ = app.add_tunable(&tunables::CANOPY_TEXELS).bind_resource(|s: &mut S, v| s.texels = v);
    let _ = app.add_tunable(&tunables::CANOPY_TILES_PER_FRAME).bind_resource(|s: &mut S, v| s.tiles_per_frame = v);
    let _ = app.add_tunable(&tunables::CANOPY_TILES_IN_FLIGHT).bind_resource(|s: &mut S, v| s.tiles_in_flight = v);
    let _ = app.add_tunable(&tunables::TILE_M).bind_resource(|s: &mut S, v| s.tile_m = v);
    let _ = app.add_tunable(&tunables::CANOPY_TEXEL_M).bind_resource(|s: &mut S, v| s.texel_m = v);
    let _ = app.add_tunable(&tunables::CANOPY_RADIUS_M).bind_resource(|s: &mut S, v| s.radius_m = v);
    let _ = app.add_tunable(&tunables::AGGREGATE_SWITCH_PX).bind_resource(|s: &mut S, v| s.switch_px = v);
    let _ = app.add_tunable(&tunables::AGGREGATE_END_PX).bind_resource(|s: &mut S, v| s.end_px = v);
    let _ = app.add_tunable(&tunables::CANOPY_BLEND_TEXELS).bind_resource(|s: &mut S, v| s.blend_texels = v);
    let _ = app.add_tunable(&tunables::CANOPY_LIFT).bind_resource(|s: &mut S, v| s.lift = v);
    let _ = app.add_tunable(&tunables::CANOPY_SHADE).bind_resource(|s: &mut S, v| s.shade = v);
    let _ = app.add_tunable(&tunables::CANOPY_SHADE_FLOOR).bind_resource(|s: &mut S, v| s.shade_floor = v);
    let _ = app.add_tunable(&tunables::CANOPY_HOTSPOT_DEG).bind_resource(|s: &mut S, v| s.hotspot_deg = v);
    let _ = app.add_tunable(&tunables::CANOPY_ROUGHNESS).bind_resource(|s: &mut S, v| s.roughness = v);
    let _ = app.add_tunable(&tunables::CANOPY_TINT).bind_resource(|s: &mut S, v| s.tint = v);
}

/// Height in pixels each camera's main pass really draws at, reported by the render world: an upscaler's render
/// resolution (`MainPassResolutionOverride`) exists only there. Only cameras that have one are listed.
#[derive(Resource, Clone, Default)]
struct MainPassHeights(Arc<Mutex<HashMap<Entity, u32>>>);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn report_heights(
    views: Query<(&MainEntity, &MainPassResolutionOverride), With<ExtractedCamera>>,
    report: Res<MainPassHeights>,
) {
    let mut heights = report.0.lock().unwrap_or_else(PoisonError::into_inner);
    heights.clear();
    heights.extend(views.iter().map(|(main, size)| (main.id(), size.0.y)));
}

/// The clipmap with its textures and the tiles being measured, for one forest and one shape.
struct Filling {
    clip: CoverClipmap,
    species: Arc<[CanopySpecies]>,
    crown_m: f32,
    cover: Handle<Image>,
    crowns: Handle<Image>,
    tasks: Vec<Task<CanopyPyramid>>,
}

impl Filling {
    fn new(forest: &CanopyForest, clip: ClipSettings, crowns: Handle<Image>, images: &mut Assets<Image>) -> Option<Self> {
        Some(Self {
            clip: CoverClipmap::new(clip),
            species: forest.species.clone().into(),
            crown_m: forest.crown_m()?,
            cover: images.add(cover_image(&clip)),
            crowns,
            tasks: Vec::new(),
        })
    }

    /// Takes up to `per_frame` measured tiles in and starts new ones up to `in_flight`.
    fn advance(&mut self, source: &Arc<dyn InstanceSource>, per_frame: u32, in_flight: u32) {
        let mut left = per_frame;
        let mut i = 0;
        while left > 0 && i < self.tasks.len() {
            if self.tasks[i].is_finished() {
                self.clip.apply(&block_on(self.tasks.swap_remove(i)));
                left -= 1;
            } else {
                i += 1;
            }
        }
        let shape = *self.clip.settings();
        while self.tasks.len() < in_flight as usize {
            let Some(key) = self.clip.next_tile() else { break };
            let (source, species) = (source.clone(), self.species.clone());
            self.tasks.push(AsyncComputeTaskPool::get().spawn(async move {
                let mut trees = Vec::new();
                CanopyTile::measure(&*source, &species, key, shape.tile_m, shape.cells_per_tile, &mut trees).pyramid()
            }));
        }
    }

    /// The cells that changed since the last call as texture writes, two array layers a level.
    fn upload(&mut self, writes: &mut Vec<TextureWrite>) {
        for rect in self.clip.take_dirty() {
            let count = (rect.size[0] * rect.size[1]) as usize * TEXEL_BYTES as usize;
            let mut data = [Vec::with_capacity(count), Vec::with_capacity(count)];
            for z in rect.min[1]..rect.min[1] + rect.size[1] {
                for x in rect.min[0]..rect.min[0] + rect.size[0] {
                    for (bytes, texel) in data.iter_mut().zip(cover_texels(self.clip.cell(rect.level, x, z))) {
                        bytes.extend(texel.into_iter().flat_map(|v| f16_bits(v).to_le_bytes()));
                    }
                }
            }
            for (part, data) in (0..).zip(data) {
                writes.push(TextureWrite {
                    image: self.cover.id(),
                    layer: 2 * rect.level + part,
                    origin: rect.min,
                    size: rect.size,
                    bytes_per_texel: TEXEL_BYTES,
                    data,
                });
            }
        }
    }
}

/// `Rgba16Float`.
// tunables: const (format)
const TEXEL_BYTES: u32 = 8;

/// What the cover texture's two layers hold of a cell (`shaders/canopy.wesl`): all zeros while it is not measured,
/// everything else times the cover, so filtering between cells weights right.
pub(crate) fn cover_texels(cell: Option<CanopyCell>) -> [[f32; 4]; 2] {
    cell.map_or([[0.0; 4]; 2], |c| {
        let [r, g, b] = c.albedo.map(|a| a * c.cover);
        [[c.cover, c.cover * c.height_m, c.cover * c.rho, 1.0], [r, g, b, 0.0]]
    })
}

/// The cover texture, all "not measured".
fn cover_image(clip: &ClipSettings) -> Image {
    let size = Extent3d { width: clip.size, height: clip.size, depth_or_array_layers: 2 * clip.levels };
    let mut image =
        Image::new_fill(size, TextureDimension::D2, &[0; TEXEL_BYTES as usize], TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    image.texture_view_descriptor =
        Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..TextureViewDescriptor::default() });
    image
}

/// The crown texture with its own mips (their heights are ranked per mip, so they cannot be filtered on the GPU).
fn crown_image() -> Image {
    // tunables: const (fixture: which of the equally good patterns)
    const SEED: u64 = 1;
    let crowns = CrownTexture::new(SEED);
    let size = Extent3d { width: crowns.size, height: crowns.size, depth_or_array_layers: 1 };
    let mips = u32::try_from(crowns.mips.len()).expect("a few mips");
    let mut image = Image::new_uninit(size, TextureDimension::D2, TextureFormat::Rgba8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(crowns.mips.concat().concat());
    image.texture_descriptor.mip_level_count = mips;
    image.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST;
    image
}

/// The step the lift's start is given to the terrain in, metres: patch bounds are rebuilt when it changes, and the
/// field of view can change every frame.
// tunables: const (quantisation: always rounded to the safe side)
const START_STEP_M: f32 = 64.0;

type ViewData = (Entity, &'static Camera, &'static Projection, &'static GlobalTransform);

/// See the module docs.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn update(
    set: Res<CanopySettings>,
    forest: Option<Res<CanopyForest>>,
    cameras: Query<ViewData, With<TerrainCamera>>,
    (origin, heights): (Res<TerrainOrigin>, Res<MainPassHeights>),
    mut filling: Local<Option<Filling>>,
    mut crowns: Local<Option<Handle<Image>>>,
    mut images: ResMut<Assets<Image>>,
    mut writes: ResMut<ClipmapWrites>,
    mut layer: ResMut<CanopyLayer>,
    mut stats: ResMut<CanopyStats>,
) {
    if filling.is_some() && forest.as_ref().is_none_or(DetectChanges::is_changed) {
        *filling = None;
    }
    let camera = cameras.iter().next();
    let (true, Some(forest), Some((entity, camera, Projection::Perspective(lens), at))) = (set.enabled, forest, camera) else {
        // Off lets the ground's pipelines go back; without a forest nothing holds the textures either.
        if filling.is_none() {
            layer.set_if_neq(CanopyLayer::default());
        } else if layer.enabled {
            layer.enabled = false;
        }
        return;
    };
    let shape = set.clip();
    if filling.as_ref().is_none_or(|f| *f.clip.settings() != shape) {
        let crowns = crowns.get_or_insert_with(|| images.add(crown_image())).clone();
        *filling = Filling::new(&forest, shape, crowns, &mut images);
    }
    let Some(f) = filling.as_mut() else {
        layer.set_if_neq(CanopyLayer::default());
        return;
    };

    let eye = origin.0.offset(at.translation()).to_f64();
    f.clip.recenter(eye.x, eye.z);
    f.advance(&forest.source, set.tiles_per_frame, set.tiles_in_flight);
    f.upload(&mut writes.0);
    stats.set_if_neq(CanopyStats {
        waiting: f.clip.waiting(),
        in_flight: f.clip.measuring(),
        complete: f.clip.is_complete(),
    });

    let reported = heights.0.lock().unwrap_or_else(PoisonError::into_inner).get(&entity).copied();
    let Some(px) = reported.or_else(|| camera.physical_viewport_size().map(|s| s.y)).filter(|px| *px > 0) else { return };
    #[allow(clippy::cast_precision_loss, reason = "a screen height")]
    let view = ViewScale::new(px as f32, lens.fov);
    layer.set_if_neq(CanopyLayer {
        enabled: true,
        cover: Some(f.cover.clone()),
        crowns: Some(f.crowns.clone()),
        slots: canopy_slots(&shape, &set, f.crown_m, view, origin.0.to_f64()),
        max_lift_m: (f.clip.peak_lift_m() * set.lift).ceil(),
        start_m: (set.change_over_m(f.crown_m, view).0 / START_STEP_M).floor() * START_STEP_M,
    });
}
