//! Object-terrain blending (terrain.md "Object-terrain blending"): the ground's own material resources on the
//! terrain camera's view (vendored `bevy_pbr` patch "TB", `bevy_pbr::TerrainBlendView`), so every mesh instance
//! flagged [`TerrainBlendReceiver`] shades as the ground where it meets it (`shaders/blend.wesl`). No material,
//! pipeline key per object, bin or batch changes: the view's key does, once, for every mesh it draws.
//!
//! Off (`terrain.blend.enabled`) removes the view component: the stock pipelines.

use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_pbr::{TerrainBlendBindings, TerrainBlendView};
use bevy_render::Extract;
use bevy_render::render_asset::RenderAssets;
use bevy_render::storage::GpuShaderBuffer;
use bevy_render::sync_world::RenderEntity;
use bevy_render::texture::GpuImage;
use sf_tunables::{Category, Def, Effect, FeatureSwitch, Lifetime, Scope, Source, Unit, def};

use crate::{TerrainCamera, TerrainMaterial, TerrainSettings, TerrainState};

pub use bevy_pbr::TerrainBlendReceiver;

/// The view-key bits a [`TerrainCamera`]'s view gets while the blend is on: what a look switch between the
/// exterior and another view changes (`ViewLooks`).
pub const TERRAIN_BLEND_VIEW_BITS: bevy_pbr::MeshPipelineKey = bevy_pbr::MeshPipelineKey::TERRAIN_BLEND;

/// Object-terrain blending, written to `P_BLEND` each frame (all but `enabled`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlendSettings {
    /// [`TERRAIN_BLEND_ENABLED`].
    pub enabled: bool,
    /// Height over the ground where the mesh is wholly itself again, meters ([`TERRAIN_BLEND_BAND_M`]).
    pub band_m: f32,
    /// Height over which its normal bends toward the ground's, meters ([`TERRAIN_BLEND_NORMAL_BAND_M`]).
    pub normal_band_m: f32,
    /// Amplitude of the edge noise, meters ([`TERRAIN_BLEND_NOISE_M`]).
    pub noise_m: f32,
    /// Size of the edge noise's cells, meters ([`TERRAIN_BLEND_NOISE_CELL_M`]).
    pub noise_cell_m: f32,
    /// Share of the maximum distance where the fade-out starts ([`TERRAIN_BLEND_FADE_START`]).
    pub fade_start: f32,
    /// No blend from this far from the camera, meters ([`TERRAIN_BLEND_MAX_DISTANCE_M`]).
    pub max_distance_m: f32,
}

impl Default for BlendSettings {
    fn default() -> Self {
        Self {
            enabled: TERRAIN_BLEND_ENABLED.default_value(),
            band_m: TERRAIN_BLEND_BAND_M.default_value(),
            normal_band_m: TERRAIN_BLEND_NORMAL_BAND_M.default_value(),
            noise_m: TERRAIN_BLEND_NOISE_M.default_value(),
            noise_cell_m: TERRAIN_BLEND_NOISE_CELL_M.default_value(),
            fade_start: TERRAIN_BLEND_FADE_START.default_value(),
            max_distance_m: TERRAIN_BLEND_MAX_DISTANCE_M.default_value(),
        }
    }
}

/// `terrain.blend.enabled`: [`BlendSettings::enabled`]. A change recompiles the view's mesh pipelines once.
pub const TERRAIN_BLEND_ENABLED: Def<bool> = def!(bool "terrain.blend.enabled" = true)
    .help("Objects blend into the ground where they meet it (off: hard seams, stock shaders)")
    .source(Source::Industry("UE Runtime Virtual Texture mesh blending; bad3p/TerrainBlending"))
    .scope(Scope::Player)
    .lifetime(Lifetime::Live);

/// The player's switch on [`TERRAIN_BLEND_ENABLED`] (owner 2026-12-15: easy to toggle in the game). The app registers it
/// with the tunable's binding.
pub const TERRAIN_BLEND: FeatureSwitch = FeatureSwitch::new(&TERRAIN_BLEND_ENABLED)
    .label("Objects blend into the ground")
    .category(Category::Effects)
    .effect(Effect::Skips)
    .at(file!(), line!());

/// `terrain.blend.band_m`: [`BlendSettings::band_m`].
pub const TERRAIN_BLEND_BAND_M: Def<f32> = def!(float "terrain.blend.band_m" = 0.3)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("Height over the ground across which an object's surface turns into the ground's")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.blend.normal_band_m`: [`BlendSettings::normal_band_m`].
pub const TERRAIN_BLEND_NORMAL_BAND_M: Def<f32> = def!(float "terrain.blend.normal_band_m" = 0.6)
    .range(0.0, 3.0)
    .unit(Unit::Meters)
    .help("Height over the ground across which an object's shading bends toward the ground's slope")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.blend.noise_m`: [`BlendSettings::noise_m`].
pub const TERRAIN_BLEND_NOISE_M: Def<f32> = def!(float "terrain.blend.noise_m" = 0.08)
    .range(0.0, 0.5)
    .unit(Unit::Meters)
    .help("How far the blend's edge wanders up and down")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.blend.noise_cell_m`: [`BlendSettings::noise_cell_m`], rounded to a whole power of two of cells per 1024 m.
pub const TERRAIN_BLEND_NOISE_CELL_M: Def<f32> = def!(float "terrain.blend.noise_cell_m" = 0.25)
    .range(0.0625, 4.0)
    .unit(Unit::Meters)
    .help("Size of the wander of the blend's edge along the ground (halves and doubles)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.blend.fade_start`: [`BlendSettings::fade_start`].
pub const TERRAIN_BLEND_FADE_START: Def<f32> = def!(float "terrain.blend.fade_start" = 0.8)
    .range(0.0, 0.95)
    .unit(Unit::Ratio)
    .help("Share of the maximum distance where the blend starts fading out")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// `terrain.blend.max_distance_m`: [`BlendSettings::max_distance_m`].
pub const TERRAIN_BLEND_MAX_DISTANCE_M: Def<f32> = def!(float "terrain.blend.max_distance_m" = 80.0)
    .range(0.0, 500.0)
    .unit(Unit::Meters)
    .help("Objects farther from the camera than this do not blend (faded out before it)")
    .source(Source::Guess)
    .lifetime(Lifetime::Live);

/// The `P_BLEND` slot: band, normal band, noise amplitude, maximum distance (m).
pub(crate) fn blend_params(settings: &TerrainSettings) -> [f32; 4] {
    let b = settings.blend;
    [b.band_m, b.normal_band_m, b.noise_m, b.max_distance_m].map(|v| v.max(0.0))
}

/// The `P_BLEND_EDGE` slot: noise cells over the 1024 m origin torus (a power of two, so the noise never jumps
/// when the origin moves) and the fade start.
pub(crate) fn blend_edge_params(settings: &TerrainSettings) -> [f32; 4] {
    let b = settings.blend;
    [(1024.0 / b.noise_cell_m.max(0.0625)).log2().round().max(0.0).exp2(), b.fade_start.clamp(0.0, 0.95), 0.0, 0.0]
}

/// What [`extract_view`] reads of the main world: the ground material while the blend is on.
#[derive(Resource, Clone)]
pub(crate) struct BlendSource(TerrainMaterial);

/// Keeps [`BlendSource`] on the active terrain's material, absent while the blend is off or there is no terrain. A terrain
/// replaced in place (a generated world's settings) is told by its own parameter buffer: `is_added` stays false for it.
pub(crate) fn sync_source(
    mut commands: Commands,
    settings: Res<TerrainSettings>,
    state: Option<Res<TerrainState>>,
    source: Option<Res<BlendSource>>,
) {
    let wanted = state.as_ref().filter(|_| settings.blend.enabled);
    match (wanted, source) {
        (None, Some(_)) => commands.remove_resource::<BlendSource>(),
        (Some(state), source) if source.as_ref().is_none_or(|s| s.0.params != state.ground.params) => {
            commands.insert_resource(BlendSource(state.ground.clone()));
        }
        _ => {}
    }
}

/// The ground's GPU resources, once every one of them is there.
fn bindings(
    m: &TerrainMaterial,
    images: &RenderAssets<GpuImage>,
    buffers: &RenderAssets<GpuShaderBuffer>,
) -> Option<TerrainBlendBindings> {
    let image = |h: &bevy_asset::Handle<Image>| images.get(h);
    let view = |h| image(h).map(|g| g.texture_view.clone());
    Some(TerrainBlendBindings {
        params: buffers.get(&m.params)?.buffer.clone(),
        heights: view(&m.heights)?,
        layer_ids: view(&m.layer_ids)?,
        layer_weights: view(&m.layer_weights)?,
        macro_albedo: view(&m.macro_albedo)?,
        macro_sampler: image(&m.macro_albedo)?.sampler.clone(),
        albedo_height: view(&m.albedo_height)?,
        layer_sampler: image(&m.albedo_height)?.sampler.clone(),
        normal: view(&m.normal)?,
        normals: view(&m.normals)?,
        normal_sampler: image(&m.normals)?.sampler.clone(),
        ao_roughness: view(&m.ao_roughness)?,
    })
}

/// Gives the terrain cameras' views the ground's bindings; a view that is no terrain camera's any more, or has no
/// ground to read, loses them and with them the `TERRAIN_BLEND` shader def (interiors pay nothing).
pub(crate) fn extract_view(
    mut commands: Commands,
    cameras: Extract<Query<&RenderEntity, With<TerrainCamera>>>,
    source: Extract<Option<Res<BlendSource>>>,
    images: Res<RenderAssets<GpuImage>>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    mut marked: Local<Vec<Entity>>,
) {
    let bindings = source.as_deref().and_then(|s| bindings(&s.0, &images, &buffers));
    let now: Vec<Entity> = if bindings.is_some() { cameras.iter().map(|r| **r).collect() } else { Vec::new() };
    for e in marked.drain(..).filter(|e| !now.contains(e)) {
        if let Ok(mut c) = commands.get_entity(e) {
            c.try_remove::<TerrainBlendView>();
        }
    }
    if let Some(bindings) = bindings {
        for &e in &now {
            if let Ok(mut c) = commands.get_entity(e) {
                c.try_insert(TerrainBlendView(bindings.clone()));
            }
        }
    }
    *marked = now;
}

#[cfg(test)]
mod tests {
    use super::*;

    type Edit = fn(&mut BlendSettings);

    /// The objects follow the ground in use: a terrain replaced in place hands over its own resources, the switch removes them.
    #[test]
    fn the_source_follows_a_terrain_replaced_in_place() {
        let mut app = bevy_app::App::new();
        app.init_resource::<TerrainSettings>().init_resource::<bevy_asset::Assets<bevy_render::storage::ShaderBuffer>>();
        app.add_systems(bevy_app::Update, sync_source);
        let swap = |app: &mut bevy_app::App| {
            let params = app.world_mut().resource_mut::<bevy_asset::Assets<bevy_render::storage::ShaderBuffer>>().add(Vec::<u8>::new());
            let mut state = crate::tests::bare_state(true);
            state.ground.params = params.clone();
            app.insert_resource(state);
            app.update();
            params
        };
        let source = |app: &bevy_app::App| app.world().get_resource::<BlendSource>().map(|s| s.0.params.clone());
        let first = swap(&mut app);
        assert_eq!(source(&app), Some(first.clone()));
        let second = swap(&mut app);
        assert_ne!(first, second);
        assert_eq!(source(&app), Some(second), "the new ground, not the replaced one");
        app.world_mut().resource_mut::<TerrainSettings>().blend.enabled = false;
        app.update();
        assert_eq!(source(&app), None);
    }

    /// Each setting reaches its own place in the two slots and no other; the noise lattice stays a power of two.
    #[test]
    fn blend_settings_reach_their_params() {
        let slots = |edit: Edit| {
            let mut s = TerrainSettings::default();
            edit(&mut s.blend);
            [blend_params(&s), blend_edge_params(&s)].concat()
        };
        let base = slots(|_| ());
        let edits: [(Edit, usize, f32); 6] = [
            (|b| b.band_m = 1.5, 0, 1.5),
            (|b| b.normal_band_m = 2.5, 1, 2.5),
            (|b| b.noise_m = 0.4, 2, 0.4),
            (|b| b.max_distance_m = 300.0, 3, 300.0),
            (|b| b.noise_cell_m = 0.9, 4, 1024.0),
            (|b| b.fade_start = 0.5, 5, 0.5),
        ];
        for (edit, at, want) in edits {
            let mut expected = base.clone();
            expected[at] = want;
            assert_ne!(expected, base, "slot {at}");
            assert_eq!(slots(edit), expected, "slot {at}");
        }
    }
}
