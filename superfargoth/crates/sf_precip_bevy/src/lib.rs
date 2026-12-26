//! Precipitation (weather.md "Precipitation"; as built: "WE3 as built
//! (part 2b)").
//!
//! Rain streaks and snow/ash flakes in three nested camera-centered boxes
//! (8, 24, 64 m). Each box is one draw of a fixed mesh of quads; a drop's
//! position is closed-form in the vertex shader (`p = wrap(seed · size +
//! offset, camera box)`), the offset being the velocity (fall + wind)
//! integrated on the CPU and wrapped. No simulation, no spawn/despawn, no
//! per-drop CPU work, so no particle crate (`bevy_hanabi` is not on Bevy
//! 0.20 yet; weather.md "Crates").
//!
//! The host (the weather plugin) writes [`Precip`]: up to two kinds at once
//! ([`PrecipSlot`], they crossfade by intensity), the wind, the brightness.
//! The draw follows whatever camera renders it (`view.world_position`).
//!
//! The kinds' colours are as they show at the sky's scheduled exposure, whatever the hour. They are drawn as
//! the luminance that shows so ([`nits`]), through the view's own exposure, so they follow the eye as it adapts
//! (exposure-tonemap.md).
//!
//! The occlusion map (`occlusion.rs`) kills drops with a caster upstream of
//! them along their travel (roofs, walls, hills); hosts switch
//! [`Precip::enabled`] off indoors. [`Precip::floor`] is a plane the drops
//! never show below (a host's water surface, which writes no depth).
//! `weather.precip.enabled` ([`PRECIP`]) turns the whole drawing off in a running game: neither system runs then,
//! nothing is drawn and the map is not redrawn. The weather itself goes on. Not
//! built: splashes, textures
//! (procedural shapes). The streaks fog themselves from [`TranslucentFog`] (render-order.md
//! rule 1, RO-3): dimmed by the transmittance to their distance plus the
//! in-scatter in front of them.

use bevy_app::{App, Plugin, Update};
use bevy_asset::{Asset, Assets, Handle, RenderAssetUsages, embedded_asset};
use bevy_camera::visibility::{InheritedVisibility, NoFrustumCulling, Visibility};
use bevy_camera::{Camera, Exposure};
use bevy_ecs::prelude::*;
use bevy_light::{NotShadowCaster, PointLight};
use bevy_material::AlphaMode;
use bevy_math::{Vec2, Vec3, Vec4};
use bevy_mesh::{Indices, Mesh, Mesh3d, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology, VertexFormat};
use bevy_pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin, MeshMaterial3d};
use bevy_reflect::TypePath;
use sf_render_order_bevy::{DrawBand, Lamp, RenderOrderPlugin, TranslucentFog, TranslucentMedium, strongest};
use bevy_render::render_resource::{AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError};
use bevy_shader::ShaderRef;
use bevy_time::Time;
use bevy_transform::components::GlobalTransform;
use sf_sky_bevy::{CurrentSky, SkySystems};
use sf_tunables::{AnyDef, Cost, Def, Effect, FeatureSwitch, Group, Source, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_view_bevy::{GameView, Offscreen};

mod occlusion;
pub use occlusion::{NoPrecipOcclusion, PrecipOcclusion, PrecipOcclusionConfig, PrecipOcclusionStats};

#[cfg(test)]
mod shader_tests;
#[cfg(test)]
mod tests;

pub const PRECIP_SHADER: &str = "embedded://sf_precip_bevy/shaders/precip.wesl";

/// Per drop vertex: (rank, size t, phase, 0).
pub const ATTRIBUTE_DROP: MeshVertexAttribute = MeshVertexAttribute::new("Precip_Drop", 988_540_930, VertexFormat::Float32x4);

/// The nested boxes: (edge m, drops at intensity 1).
pub const LAYERS: [(f32, u32); 3] = [(8.0, 3000), (24.0, 6000), (64.0, 8000)];

/// Kinds drawn at once (a crossfade needs two).
pub const SLOTS: usize = 2;

/// Streak length, seconds of travel (a motion-blur look).
pub const STREAK_S: f32 = 0.035;

/// `weather.precip.enabled`: what falls is drawn.
pub const PRECIP_ENABLED: Def<bool> = def!(bool "weather.precip.enabled" = true)
    .help("Rain, snow, ash and dust in the air; off draws none and skips their occlusion map")
    .source(Source::Owner("2026-12-24"))
    .group(Group::Effects);

/// The feature switch on [`PRECIP_ENABLED`] (feature-switches.md, FS-L6).
pub const PRECIP: FeatureSwitch = FeatureSwitch::new(&PRECIP_ENABLED)
    .label("Rain, snow and ash in the air")
    .effect(Effect::Skips)
    .cost(&[Cost::Cpu("sf_precip_bevy::update_layers"), Cost::Cpu("sf_precip_bevy::occlusion::update")])
    .at(file!(), line!());

// spec: superfargoth/docs/specs/particles.md
/// `weather.precip.lamps`.
pub const PRECIP_LAMPS: Def<bool> = def!(bool "weather.precip.lamps" = false)
    .help("Rain, snow and ash in the air take the light of the lamps and torches near you, brightest with one behind them (off until the owner passed its look and its cost)")
    .source(Source::Guess)
    .group(Group::Effects);

/// This crate's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&PRECIP_ENABLED, &PRECIP_LAMPS];

/// [`PRECIP_ENABLED`] as the systems read it. [`Precip::enabled`] is the host's: is one outdoors.
#[derive(Resource, Clone, Copy, Debug)]
struct Drawn(bool);

impl Default for Drawn {
    fn default() -> Self {
        Self(PRECIP_ENABLED.default_value())
    }
}

/// [`PRECIP_LAMPS`] as the systems read it.
#[derive(Resource, Clone, Copy, Debug, Default)]
struct ByLamps(bool);

/// Looks for the lamps near the eye, while something falls. Lamps and eye both as they were drawn last.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn find_lamps(
    on: Res<ByLamps>,
    precip: Res<Precip>,
    eyes: Query<(&Camera, &GlobalTransform), GameView>,
    lights: Query<(&PointLight, &GlobalTransform, Option<&InheritedVisibility>), Without<Offscreen>>,
    mut lamps: ResMut<PrecipLamps>,
) {
    let falls = on.0 && precip.enabled && precip.slots.iter().flatten().any(|s| s.intensity > 0.0);
    let eye = eyes.iter().filter(|_| falls).max_by_key(|(camera, _)| camera.is_active).map(|(_, at)| at.translation());
    let found = eye.map_or_else(PrecipLamps::default, |eye| {
        let shown = lights.iter().filter(|(.., shown)| shown.is_none_or(|v| v.get()));
        PrecipLamps::of(&shown.filter_map(|(light, at, _)| Lamp::of(light, at.translation() - eye)).collect::<Vec<_>>())
    });
    lamps.set_if_neq(found);
}

/// Run condition: what falls is drawn.
#[allow(clippy::needless_pass_by_value)]
fn drawn(on: Res<Drawn>) -> bool {
    on.0
}

/// How a kind draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PrecipShape {
    /// Stretched along the velocity (rain).
    #[default]
    Streak,
    /// Soft discs that flutter (snow, ash, dust).
    Flake,
}

/// One precipitation kind being drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrecipSlot {
    pub shape: PrecipShape,
    /// Fraction of the drops shown, `[0, 1]`.
    pub intensity: f32,
    /// m/s.
    pub fall_speed: f32,
    /// Drop width range, meters.
    pub size: [f32; 2],
    /// Linear rgb on screen at the sky's scheduled exposure, and opacity, before [`Precip::brightness`].
    pub color: Vec4,
    /// Flutter amplitude, meters (flakes).
    pub flutter: f32,
    /// Share of the wind the drops move with, `[0, 1]`.
    pub wind_follow: f32,
}

impl Default for PrecipSlot {
    fn default() -> Self {
        Self {
            shape: PrecipShape::Streak,
            intensity: 0.0,
            fall_speed: 7.0,
            size: [0.002, 0.004],
            color: Vec4::new(0.55, 0.6, 0.65, 0.3),
            flutter: 0.0,
            wind_follow: 1.0,
        }
    }
}

/// What falls (written by the host every frame or on change).
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Precip {
    /// Off indoors (no occlusion map yet) and for `--off precip`.
    pub enabled: bool,
    pub slots: [Option<PrecipSlot>; SLOTS],
    /// Horizontal wind, m/s (x, z).
    pub wind: Vec2,
    /// Light on the drops (sky ambient, day/night; lightning adds).
    pub brightness: f32,
    /// Precipitation floor: drops whose lower end is below this render-space
    /// height (y, the camera's space) are not drawn (a host's water surface).
    /// `None`: no floor.
    pub floor: Option<f32>,
}

impl Default for Precip {
    fn default() -> Self {
        Self {
            enabled: true,
            slots: [None; SLOTS],
            wind: Vec2::ZERO,
            brightness: 1.0,
            floor: None,
        }
    }
}

/// `precip.wesl`'s `PrecipParams`.
#[derive(Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct PrecipParams {
    pub volume: Vec4,
    pub offset: Vec4,
    pub velocity: Vec4,
    pub look: Vec4,
    /// rgb: luminance, nits, w: opacity.
    pub color: Vec4,
    /// x: [`Precip::floor`], y: 1 when set (0: none).
    pub clip: Vec4,
}

/// The most lamps the drops look at.
const LAMPS: usize = 8; // tunables: const (format: the shader's lamps)

/// `precip.wesl`'s `PrecipLamps`: the lamps that light the eye's place most. All zero: none.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, ShaderType)]
pub struct PrecipLamps {
    /// Where from the eye, metres; its range.
    pub at: [Vec4; LAMPS],
    /// Colour times candela.
    pub candela: [Vec4; LAMPS],
    /// The kind's own colour, linear, set for each box; how many lamps there are.
    pub tint: Vec4,
}

impl PrecipLamps {
    #[expect(clippy::cast_precision_loss, reason = "at most eight")]
    fn of(lamps: &[Lamp]) -> Self {
        let mut of = Self::default();
        let near = strongest(lamps, Vec3::ZERO, LAMPS);
        of.tint.w = near.len() as f32;
        for (i, lamp) in near.into_iter().enumerate() {
            of.at[i] = lamp.at.extend(lamp.range_m);
            of.candela[i] = lamp.candela.extend(0.0);
        }
        of
    }
}

/// One nested box of one kind.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct PrecipMaterial {
    #[uniform(0)]
    pub params: PrecipParams,
    /// [`TranslucentFog::params`] (render-order.md rule 1; kept current by the plugin).
    #[uniform(1)]
    pub fog_params: Vec4,
    /// [`TranslucentFog::volume`].
    #[texture(2, dimension = "3d")]
    #[sampler(3)]
    pub fog_volume: Handle<bevy_image::Image>,
    /// [`PrecipOcclusion::clip_from_world`].
    #[uniform(4)]
    pub occ_clip: bevy_math::Mat4,
    /// [`PrecipOcclusion::params`].
    #[uniform(5)]
    pub occ_params: Vec4,
    /// [`PrecipOcclusion::image`] (top-down depth).
    #[texture(6, sample_type = "depth")]
    pub occ_map: Handle<bevy_image::Image>,
    /// [`TranslucentMedium::texels`]: the water's fog under water (water-translucents.md, WT-4a).
    #[texture(7, sample_type = "float", filterable = false)]
    pub fog_medium: Handle<bevy_image::Image>,
    /// The lamps near the eye, in the colour of this kind.
    #[uniform(8)]
    pub lamps: PrecipLamps,
}

impl Material for PrecipMaterial {
    fn vertex_shader() -> ShaderRef {
        PRECIP_SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        PRECIP_SHADER.into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
            ATTRIBUTE_DROP.at_shader_location(2),
        ])?];
        Ok(())
    }
}

/// One drawn box: its kind slot and layer, the wrapped integrated offset.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct PrecipLayer {
    pub slot: usize,
    pub layer: usize,
    pub offset: Vec3,
}

/// Drops shown this frame (all boxes and kinds).
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct PrecipStats {
    pub drops: u32,
}

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PrecipSystems;

pub struct PrecipPlugin;

impl Plugin for PrecipPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "shaders/precip.wesl");
        // Precipitation draws after every other translucent (water.md "Render order").
        if !app.is_plugin_added::<RenderOrderPlugin>() {
            app.add_plugins(RenderOrderPlugin);
        }
        add_switch(app);
        occlusion::build(app);
        app.add_plugins(MaterialPlugin::<PrecipMaterial>::default())
            .init_resource::<Precip>()
            .init_resource::<PrecipStats>()
            .init_resource::<PrecipLamps>()
            .add_systems(bevy_app::Startup, spawn_layers.after(occlusion::setup));
        add_update(app);
    }
}

fn add_switch(app: &mut App) {
    app.init_resource::<Drawn>().register_tunables(TUNABLES).add_feature_switch(&PRECIP);
    let _bound = app.add_tunable(&PRECIP_ENABLED).bind_resource(|on: &mut Drawn, v| on.0 = v);
    let _lamps = app.init_resource::<ByLamps>().add_tunable(&PRECIP_LAMPS).bind_resource(|on: &mut ByLamps, v| on.0 = v);
}

/// After the sky: its exposure of this frame, or one frame of a skipped night would show the day's rain.
fn add_update(app: &mut App) {
    let switched_off = resource_changed::<Drawn>.and_then(not(drawn));
    app.init_resource::<Drawn>().init_resource::<ByLamps>().init_resource::<PrecipLamps>().add_systems(Update, ((find_lamps, update_layers).chain().run_if(drawn), rest.run_if(switched_off)).in_set(PrecipSystems).after(SkySystems::Apply));
}

/// Switched off: the boxes are hidden, the map is empty and asked for no more. The systems that would do so do not run.
fn rest(mut layers: Query<&mut Visibility, With<PrecipLayer>>, mut stats: ResMut<PrecipStats>, frame: Option<ResMut<occlusion::Frame>>, map: Option<ResMut<PrecipOcclusion>>) {
    for mut visibility in &mut layers {
        *visibility = Visibility::Hidden;
    }
    stats.drops = 0;
    if let Some(mut frame) = frame {
        frame.0 = None;
    }
    if let Some(mut map) = map {
        map.params = Vec4::ZERO;
    }
}

/// A small integer hash (PCG-ish), to [0, 1).
fn unit(mut x: u32) -> f32 {
    x = x.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
    x = ((x >> ((x >> 28) + 4)) ^ x).wrapping_mul(277_803_737);
    x = (x >> 22) ^ x;
    #[expect(clippy::cast_precision_loss, reason = "24 bits of hash")]
    let f = (x >> 8) as f32 / 16_777_216.0;
    f
}

/// The drops of one box: four vertices each (seed, corner, rank/size/phase).
pub fn drop_mesh(count: u32, salt: u32) -> Mesh {
    const CORNERS: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let n = count as usize;
    let (mut seeds, mut corners, mut drops) = (Vec::with_capacity(n * 4), Vec::with_capacity(n * 4), Vec::with_capacity(n * 4));
    let mut indices = Vec::with_capacity(n * 6);
    for i in 0..count {
        let k = i.wrapping_mul(8).wrapping_add(salt.wrapping_mul(0x9E37_79B9));
        let seed = [unit(k), unit(k + 1), unit(k + 2)];
        // Rank spread evenly (i / count, shuffled by the hash) so the shown
        // fraction tracks the intensity closely.
        #[expect(clippy::cast_precision_loss, reason = "drop counts are small")]
        let rank = (i as f32 + unit(k + 3)) / count as f32;
        let drop = [rank, unit(k + 4), unit(k + 5), 0.0];
        for c in CORNERS {
            seeds.push(seed);
            corners.push(c);
            drops.push(drop);
        }
        let b = i * 4;
        indices.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, seeds);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, corners);
    mesh.insert_attribute(ATTRIBUTE_DROP, drops);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

/// The velocity of `slot`'s drops in `wind` (m/s).
pub fn velocity(slot: &PrecipSlot, wind: Vec2) -> Vec3 {
    let w = wind * slot.wind_follow;
    Vec3::new(w.x, -slot.fall_speed, w.y)
}

/// `offset` moved by `v` over `dt`, wrapped to `[0, size)`.
pub fn advance(offset: Vec3, v: Vec3, dt: f32, size: f32) -> Vec3 {
    (offset + v * dt).rem_euclid(Vec3::splat(size))
}

/// The luminance that shows as `color` through a camera at `ev100`.
pub fn nits(color: Vec3, ev100: f32) -> Vec3 {
    color / Exposure { ev100 }.exposure()
}

/// The shader parameters of `layer` for `slot`, its colour as it shows at `ev100`.
pub fn layer_params(slot: &PrecipSlot, layer: usize, precip: &Precip, ev100: f32, offset: Vec3, time: f32) -> PrecipParams {
    let (size, _) = LAYERS[layer];
    let inner = if layer == 0 { 0.0 } else { 0.5 * LAYERS[layer - 1].0 };
    let flake = slot.shape == PrecipShape::Flake;
    let v = velocity(slot, precip.wind);
    // Far boxes: thinner, more transparent (the fog makes the far curtain).
    let far = [1.0, 0.8, 0.55][layer];
    PrecipParams {
        volume: Vec4::new(size, inner, STREAK_S, if flake { 1.0 } else { 0.0 }),
        offset: offset.extend(time),
        velocity: v.extend(slot.flutter),
        look: Vec4::new(slot.size[0], slot.size[1], slot.intensity.clamp(0.0, 1.0), if flake { 1.5 } else { 1.0 }),
        color: nits(slot.color.truncate() * precip.brightness.max(0.0), ev100).extend(slot.color.w * far),
        clip: floor_clip(precip.floor),
    }
}

/// [`PrecipParams::clip`] for a floor (zero: none).
pub fn floor_clip(floor: Option<f32>) -> Vec4 {
    floor.map_or(Vec4::ZERO, |y| Vec4::new(y, 1.0, 0.0, 0.0))
}

#[allow(clippy::needless_pass_by_value)]
fn spawn_layers(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<PrecipMaterial>>, (fog, medium): (Res<TranslucentFog>, Res<TranslucentMedium>), occ: Res<PrecipOcclusion>) {
    for (layer, (_, count)) in LAYERS.iter().enumerate() {
        #[expect(clippy::cast_possible_truncation, reason = "three layers")]
        let mesh = meshes.add(drop_mesh(*count, layer as u32 + 1));
        for slot in 0..SLOTS {
            let material = materials.add(PrecipMaterial { params: PrecipParams::default(), fog_params: fog.params, fog_volume: fog.volume.clone(), occ_clip: occ.clip_from_world, occ_params: occ.params, occ_map: occ.image.clone(), fog_medium: medium.texels.clone(), lamps: PrecipLamps::default() });
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material),
                PrecipLayer { slot, layer, offset: Vec3::ZERO },
                Visibility::Hidden,
                NoFrustumCulling,
                NotShadowCaster,
                // Far box first, near box on top.
                DrawBand::Overlay { order: -i16::try_from(layer).unwrap_or(i16::MAX) },
                Name::new(format!("precip/{slot}/{layer}")),
            ));
        }
    }
}

/// Integrates each box's offset and writes its parameters; hides boxes of
/// empty slots.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
pub fn update_layers(
    time: Res<Time>,
    precip: Res<Precip>,
    mut stats: ResMut<PrecipStats>,
    mut layers: Query<(&mut PrecipLayer, &MeshMaterial3d<PrecipMaterial>, &mut Visibility)>,
    mut materials: ResMut<Assets<PrecipMaterial>>,
    fog: Res<TranslucentFog>,
    occ: Res<PrecipOcclusion>,
    sky: Option<Res<CurrentSky>>,
    lamps: Res<PrecipLamps>,
) {
    let ev100 = sky.map_or(Exposure::default().ev100, |s| s.0.ev100);
    let dt = time.delta_secs().min(0.25);
    // Wrapped so the flutter phase keeps f32 precision.
    #[expect(clippy::cast_possible_truncation, reason = "wrapped to an hour")]
    let t = (time.elapsed_secs_f64() % 3600.0) as f32;
    let mut drops = 0.0;
    for (mut l, handle, mut vis) in &mut layers {
        let slot = precip.slots[l.slot].filter(|s| precip.enabled && s.intensity > 0.0);
        let want = if slot.is_some() { Visibility::Inherited } else { Visibility::Hidden };
        if *vis != want {
            *vis = want;
        }
        let Some(slot) = slot else { continue };
        let (size, count) = LAYERS[l.layer];
        l.offset = advance(l.offset, velocity(&slot, precip.wind), dt, size);
        #[expect(clippy::cast_precision_loss, reason = "drop counts are small")]
        let shown = count as f32 * slot.intensity.clamp(0.0, 1.0);
        drops += shown;
        let params = layer_params(&slot, l.layer, &precip, ev100, l.offset, t);
        let lamps = PrecipLamps { tint: slot.color.truncate().extend(lamps.tint.w), ..*lamps };
        let id: &Handle<PrecipMaterial> = &handle.0;
        if materials.get(id).is_some_and(|m| m.params != params || m.fog_params != fog.params || m.fog_volume != fog.volume || m.occ_clip != occ.clip_from_world || m.occ_params != occ.params || m.occ_map != occ.image || m.lamps != lamps)
            && let Some(mut m) = materials.get_mut(id)
        {
            m.params = params;
            m.fog_params = fog.params;
            m.fog_volume.clone_from(&fog.volume);
            m.occ_clip = occ.clip_from_world;
            m.occ_params = occ.params;
            m.occ_map.clone_from(&occ.image);
            m.lamps = lamps;
        }
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a drop count")]
    let drops = drops as u32;
    stats.drops = drops;
}
