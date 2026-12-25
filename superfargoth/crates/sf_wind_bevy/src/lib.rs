//! The wind field for Bevy (weather.md "Wind"): the thin plugin over
//! [`sf_wind`].
//!
//! - [`WindField`] holds the live [`WindState`] (weather writes
//!   `state.wind`, gameplay adds sources) and, after [`WindSystems::Advance`]
//!   in `PostUpdate`, this frame's [`WindFrame`] (the CPU twin: cloth,
//!   particles, audio) and last frame's.
//! - [`WindOrigin`]: the app writes the floating origin (absolute position of
//!   the origin-relative frame) before `PostUpdate`; without a floating
//!   origin leave it at zero.
//! - [`WindShelterVolume`]: an entity's box in which the weather's wind is
//!   weaker, for every consumer at once.
//! - [`WindBuffer`]: one storage buffer (a Bevy [`ShaderBuffer`] asset, so
//!   materials bind it with `#[storage(n, read_only)]`) holding
//!   `WindData { params, prev_params, sources[32], prev_sources[32],
//!   shelters[16], prev_shelters[16] }` (4 832 bytes, rewritten in place each frame).
//! - WESL: `sf_wind::field` (the pure field, [`sf_wind::WESL`]) and
//!   `sf_wind_bevy::wind` (the binding + `wind_sample`, `wind_sample_prev`).
//!   The consumer sets the slot with [`wind_shader_defs`].
//!
//! Motion vectors: the buffer carries last frame's field **re-expressed
//! around this frame's origin** (the previous [`WindState`] and last
//! frame's shelters, framed at the current origin), so prepass shaders call `wind_sample_prev` with the same
//! origin-relative position. Bevy keeps previous-frame data for skinning and
//! morph weights the same way (a second copy, not a second sample time).

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{uuid_handle, Assets, Handle, RenderAssetUsages};
use bevy_ecs::prelude::*;
use bevy_math::{EulerRot, Vec3};
use bevy_platform::time::Instant;
use bevy_render::storage::ShaderBuffer;
use bevy_shader::{load_shader_library, Shader, ShaderDefVal};
use bevy_time::Time;
use bevy_transform::components::{GlobalTransform, Transform};
use bevy_transform::TransformSystems;
use sf_coords::WorldPos;
use sf_wind::{nearest_shelters, Wind, WindFrame, WindSettings, WindShelter, WindState, MAX_SHELTERS, MAX_SOURCES};

pub use sf_wind;

/// The pure field module, imported as `sf_wind::field`.
pub const FIELD_SHADER: Handle<Shader> = uuid_handle!("19a298c1-f3e3-47fc-a309-bf3a061065f1");

/// `vec4`s per frame block: params (7) + sources (3 each) + shelters (3 each).
const PARAMS_VEC4S: usize = 7;
const SOURCE_VEC4S: usize = 3;
const SHELTER_VEC4S: usize = 3;
/// `vec4`s in `WindData` (current + previous frame).
pub const DATA_VEC4S: usize = 2 * (PARAMS_VEC4S + SOURCE_VEC4S * MAX_SOURCES + SHELTER_VEC4S * MAX_SHELTERS);
/// Size of [`WindBuffer`] in bytes.
pub const DATA_BYTES: usize = DATA_VEC4S * 16;

/// The WESL modules alone. For a consumer whose shaders import them: a shader waits for all it imports, also for what its
/// defs leave out, and an app may have no [`WindPlugin`]. Add it unless it is there already, as [`WindPlugin`] does.
#[derive(Clone, Copy, Debug, Default)]
pub struct WindShadersPlugin;

impl Plugin for WindShadersPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            // `embedded://<package>/<module>.wesl` → module path `sf_wind::field`.
            shaders
                .insert(&FIELD_SHADER, Shader::from_wesl(sf_wind::WESL, "embedded://sf_wind/field.wesl"))
                .expect("uuid handles always insert");
            load_shader_library!(app, "wind.wesl");
        }
    }
}

/// Adds [`WindField`], [`WindOrigin`], [`WindStats`] and the advance system;
/// with rendering (`Assets<Shader>` / `Assets<ShaderBuffer>` present, so add
/// it after `DefaultPlugins`) also the WESL modules and [`WindBuffer`].
#[derive(Clone, Debug, Default)]
pub struct WindPlugin {
    pub wind: Wind,
    pub settings: WindSettings,
}

/// The live wind and its frames.
#[derive(Resource, Clone, Debug)]
pub struct WindField {
    /// What weather and gameplay write.
    pub state: WindState,
    pub settings: WindSettings,
    frame: WindFrame,
    prev: WindFrame,
    /// `state` as it was rendered last frame.
    prev_state: WindState,
    /// Every shelter in the scene. Not in `state`: that one is saved.
    shelters: Vec<WindShelter>,
    /// Those of `shelters` that `frame` carries, picked around `picked_at`.
    picked: Vec<WindShelter>,
    picked_at: Option<WorldPos>,
    /// `picked` as it was rendered last frame.
    prev_picked: Vec<WindShelter>,
}

impl WindField {
    pub fn new(wind: Wind, settings: WindSettings) -> Self {
        let state = WindState::new(wind);
        Self {
            frame: state.frame(&settings, WorldPos::default()),
            prev: state.frame(&settings, WorldPos::default()),
            prev_state: state.clone(),
            state,
            settings,
            shelters: Vec::new(),
            picked: Vec::new(),
            picked_at: None,
            prev_picked: Vec::new(),
        }
    }

    /// Every shelter in the scene, also those too many for one frame.
    pub fn shelters(&self) -> &[WindShelter] {
        &self.shelters
    }

    /// Replaces the shelters, from the next [`Self::step`] on. The plugin
    /// does this whenever a [`WindShelterVolume`] changes, so call it only in
    /// an app without such entities.
    pub fn set_shelters(&mut self, shelters: impl IntoIterator<Item = WindShelter>) {
        self.shelters.clear();
        self.shelters.extend(shelters);
        self.picked_at = None;
    }

    /// This frame's field around [`WindOrigin`] (valid after
    /// [`WindSystems::Advance`]).
    pub fn frame(&self) -> &WindFrame {
        &self.frame
    }

    /// Last frame's field, around this frame's origin.
    pub fn prev_frame(&self) -> &WindFrame {
        &self.prev
    }

    /// Velocity (m/s) at an origin-relative position, `above_ground` meters
    /// over the ground (CPU twin of `wind_sample`).
    pub fn sample(&self, rel: Vec3, above_ground: f32) -> Vec3 {
        self.frame.sample(rel, above_ground)
    }

    /// One frame: advance the state by `dt`, frame it (and last frame's
    /// state) around `origin`.
    pub fn step(&mut self, dt: f32, origin: WorldPos) {
        self.state.advance(dt, &self.settings);
        self.prev_picked.clone_from(&self.picked);
        if self.picked_at != Some(origin) {
            self.picked = nearest_shelters(&self.shelters, origin);
            self.picked_at = Some(origin);
        }
        self.frame = self.state.frame(&self.settings, origin).with_shelters(&self.picked, origin);
        // Last frame's pick, not a new one: what was on screen.
        self.prev = self.prev_state.frame(&self.settings, origin).with_shelters(&self.prev_picked, origin);
        self.prev_state.clone_from(&self.state);
    }

    /// `WindData` as uploaded: `vec4`s, current then previous.
    pub fn pack(&self, out: &mut [[f32; 4]; DATA_VEC4S]) {
        // Params of both frames first (WGSL field order), then both source arrays, then
        // both shelter arrays.
        out[..PARAMS_VEC4S].copy_from_slice(&self.frame.params.to_array());
        out[PARAMS_VEC4S..2 * PARAMS_VEC4S].copy_from_slice(&self.prev.params.to_array());
        let sources = 2 * PARAMS_VEC4S;
        for (base, frame) in [(sources, &self.frame), (sources + SOURCE_VEC4S * MAX_SOURCES, &self.prev)] {
            let block = &mut out[base..base + SOURCE_VEC4S * MAX_SOURCES];
            block.fill([0.0; 4]);
            for (slot, s) in block.as_chunks_mut::<SOURCE_VEC4S>().0.iter_mut().zip(&frame.sources) {
                *slot = s.to_array();
            }
        }
        let shelters = sources + 2 * SOURCE_VEC4S * MAX_SOURCES;
        for (base, frame) in [(shelters, &self.frame), (shelters + SHELTER_VEC4S * MAX_SHELTERS, &self.prev)] {
            let block = &mut out[base..base + SHELTER_VEC4S * MAX_SHELTERS];
            block.fill([0.0; 4]);
            for (slot, s) in block.as_chunks_mut::<SHELTER_VEC4S>().0.iter_mut().zip(&frame.shelters) {
                *slot = s.to_array();
            }
        }
    }
}

/// A box around this entity in which the weather's wind is weaker: a tent, a
/// walled yard, a cabin. Every consumer of the field feels it, on the CPU and
/// the GPU; local wind sources blow on inside. It follows the entity's
/// position, scale and turn around the vertical (a tilt is ignored). At most
/// [`MAX_SHELTERS`] count at once, the nearest to [`WindOrigin`].
#[derive(Component, Clone, Copy, Debug, PartialEq)]
#[require(Transform)]
pub struct WindShelterVolume {
    /// Half the box's size (m at scale 1), centered on the entity.
    pub half_extents: Vec3,
    /// How much of the weather's wind is left everywhere inside, `[0, 1]`.
    pub factor: f32,
    /// Outside the box the wind comes back smoothly over this distance (m,
    /// not scaled).
    pub edge: f32,
}

impl WindShelterVolume {
    fn place(&self, at: &GlobalTransform, origin: WorldPos) -> WindShelter {
        let (scale, turn, translation) = at.to_scale_rotation_translation();
        WindShelter {
            center: origin.offset(translation),
            yaw: turn.to_euler(EulerRot::YXZ).0,
            half_extents: self.half_extents * scale.abs(),
            factor: self.factor,
            edge: self.edge,
        }
    }
}

/// The absolute position of the origin-relative frame (the floating
/// origin). Write it before `PostUpdate` in the frame the origin moves.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct WindOrigin(pub WorldPos);

/// The GPU copy of the field: bind as `var<storage, read>` (`#[storage(n,
/// read_only)]` in a material) and import `sf_wind_bevy::wind`.
#[derive(Resource, Clone, Debug)]
pub struct WindBuffer(pub Handle<ShaderBuffer>);

/// CPU cost of [`WindSystems::Advance`] (advance, frame both states, pack,
/// write the buffer asset), milliseconds.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct WindStats {
    pub last_ms: f32,
    /// Exponential mean (1/64 per frame).
    pub mean_ms: f32,
}

/// The plugin's systems.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WindSystems {
    /// `PostUpdate`, after the transforms: collect the
    /// [`WindShelterVolume`]s, step [`WindField`] and upload it.
    Advance,
}

/// `SF_WIND_GROUP` / `SF_WIND_BINDING` for a shader importing
/// `sf_wind_bevy::wind`: where the consumer binds [`WindBuffer`].
pub fn wind_shader_defs(group: u32, binding: u32) -> [ShaderDefVal; 2] {
    [
        ShaderDefVal::UInt("SF_WIND_GROUP".into(), group),
        ShaderDefVal::UInt("SF_WIND_BINDING".into(), binding),
    ]
}

impl Plugin for WindPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(WindField::new(self.wind, self.settings))
            .init_resource::<WindOrigin>()
            .init_resource::<WindStats>()
            .add_systems(PostUpdate, (collect_shelters, advance).chain().in_set(WindSystems::Advance).after(TransformSystems::Propagate));
        if !app.is_plugin_added::<WindShadersPlugin>() {
            app.add_plugins(WindShadersPlugin);
        }
        if let Some(mut buffers) = app.world_mut().get_resource_mut::<Assets<ShaderBuffer>>() {
            let mut buffer = ShaderBuffer::new(vec![[0.0_f32; 4]; DATA_VEC4S], RenderAssetUsages::default());
            buffer.label = "sf_wind".into();
            let handle = buffers.add(buffer);
            app.insert_resource(WindBuffer(handle));
        }
    }
}

/// The shelters of the scene into [`WindField`], only when one of them or the
/// origin changed (a box keeps its absolute place until then).
fn collect_shelters(
    origin: Res<WindOrigin>,
    volumes: Query<(Ref<WindShelterVolume>, Ref<GlobalTransform>)>,
    mut removed: RemovedComponents<WindShelterVolume>,
    mut field: ResMut<WindField>,
) {
    let gone = removed.read().count() > 0;
    if gone || volumes.iter().any(|(volume, at)| origin.is_changed() || volume.is_changed() || at.is_changed()) {
        field.set_shelters(volumes.iter().map(|(volume, at)| volume.place(&at, origin.0)));
    }
}

fn advance(
    time: Res<Time>,
    origin: Res<WindOrigin>,
    mut field: ResMut<WindField>,
    buffer: Option<Res<WindBuffer>>,
    buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    mut stats: ResMut<WindStats>,
) {
    let start = Instant::now();
    field.step(time.delta_secs(), origin.0);
    if let (Some(buffer), Some(mut buffers)) = (buffer, buffers) {
        let mut data = [[0.0_f32; 4]; DATA_VEC4S];
        field.pack(&mut data);
        if let Some(mut gpu) = buffers.get_mut(&buffer.0) {
            gpu.clear();
            gpu.extend_from_slice(&data);
        }
    }
    let ms = start.elapsed().as_secs_f32() * 1e3;
    stats.last_ms = ms;
    stats.mean_ms += (ms - stats.mean_ms) / 64.0;
}

#[cfg(test)]
mod tests;
