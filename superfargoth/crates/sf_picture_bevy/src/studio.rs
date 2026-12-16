//! The studio: the camera, the lights, the one model in front of them, and the question whether it can be drawn yet.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_camera::visibility::NoFrustumCulling;
use bevy_camera::{Camera, Camera3d, ClearColorConfig, Exposure, Hdr, PerspectiveProjection, Projection, RenderTarget};
use bevy_color::Color;
use bevy_core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy_ecs::prelude::*;
use bevy_ecs::reflect::AppTypeRegistry;
use bevy_image::Image;
use bevy_light::{AmbientLight, DirectionalLight, NotShadowCaster, NotShadowReceiver};
use bevy_math::{Affine3A, EulerRot, Mat4, Quat, UVec2, Vec3};
use bevy_mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::SpecializedMaterialPipelineCache;
use bevy_platform::collections::HashMap;
use bevy_render::gpu_readback::{ReadbackComplete, ReadbackOnce};
use bevy_render::render_resource::{CachedPipelineState, Extent3d, PipelineCache, TextureDimension, TextureFormat, TextureUsages};
use bevy_render::sync_world::MainEntity;
use bevy_render::view::Msaa;
use bevy_transform::components::Transform;
use bevy_world_serialization::WorldAsset;
use sf_view_bevy::{Offscreen, offscreen_layers};

use crate::framing::frame;
use crate::model::{self, Part};
use crate::pixels::Pixels;
use crate::view::{Lamp, Shot};

/// Far from anything a world has, so no probe or volume of it reaches the studio. Near enough for exact positions:
/// a model has radius 1 here.
const STUDIO: Vec3 = Vec3::new(0.0, -4096.0, 0.0); // tunables: const (layout: a place no world uses)

/// After the game's cameras. Never below them: `sf_diag_bevy` takes the lowest for the main view.
const ORDER: isize = 100; // tunables: const (layout: camera order)

/// What the render world is asked and answers: can all these meshes be drawn in that camera's view? One question per
/// camera; off-screen cameras use it so that no picture shows half a model. Added by [`crate::PicturePlugin`].
#[derive(Resource, Clone, Default)]
pub struct DrawProbe(Arc<Mutex<HashMap<Entity, Question>>>);

#[derive(Default)]
struct Question {
    parts: Vec<Entity>,
    drawable: bool,
    left: PartsLeft,
}

/// Why a view cannot be drawn whole yet: how many of its parts wait, by cause. All 0 before the first answer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PartsLeft {
    /// The mesh or the material (its textures) is not on the GPU.
    pub uploading: usize,
    /// The pipeline is being compiled.
    pub compiling: usize,
}

impl DrawProbe {
    fn open(&self) -> MutexGuard<'_, HashMap<Entity, Question>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks about `parts` in `camera`'s view. The parts must not be culled there (`NoFrustumCulling`), or the answer
    /// stays no.
    pub fn ask(&self, camera: Entity, parts: Vec<Entity>) {
        self.open().insert(camera, Question { parts, ..Question::default() });
    }

    /// The last answer about `camera`: from the frame after the question on, as new as the last drawn frame.
    #[must_use]
    pub fn drawable(&self, camera: Entity) -> bool {
        self.open().get(&camera).is_some_and(|q| q.drawable)
    }

    /// What the last answer about `camera` still waited for.
    #[must_use]
    pub fn left(&self, camera: Entity) -> PartsLeft {
        self.open().get(&camera).map(|q| q.left).unwrap_or_default()
    }

    pub fn forget(&self, camera: Entity) {
        self.open().remove(&camera);
    }

    /// Answers every question in place of the GPU (headless tests).
    pub fn answer(&self, drawable: bool) {
        for q in self.open().values_mut() {
            q.drawable = drawable;
        }
    }
}

/// A part has a pipeline only once its mesh and its material, with all textures, are on the GPU; it is drawn once that
/// pipeline is compiled.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn probe(probe: Res<DrawProbe>, cache: Res<PipelineCache>, specialized: Option<Res<SpecializedMaterialPipelineCache>>) {
    let Some(specialized) = specialized else { return };
    for (camera, q) in probe.open().iter_mut() {
        let camera = MainEntity::from(*camera);
        let view = specialized.iter().find(|(view, _)| view.main_entity == camera).map(|(_, pipelines)| pipelines);
        q.left = PartsLeft::default();
        for part in &q.parts {
            match view.and_then(|pipelines| pipelines.get(&MainEntity::from(*part))) {
                None => q.left.uploading += 1,
                Some(id) if !matches!(cache.get_render_pipeline_state(*id), CachedPipelineState::Ok(_)) => {
                    q.left.compiling += 1;
                }
                Some(_) => {}
            }
        }
        q.drawable = view.is_some() && q.left == PartsLeft::default();
    }
}

/// Pixels the GPU has given back, by the entity that asked.
#[derive(Resource, Default)]
pub(crate) struct Inbox(pub Vec<(Entity, Vec<u8>)>);

/// The studio's entities. Despawned when there is no work.
#[derive(Debug)]
pub(crate) struct Studio {
    camera: Entity,
    lamps: [Entity; 3],
    /// The model in front of the camera: its parts, then its joints.
    model: Vec<Entity>,
    target: Handle<Image>,
}

fn bundle() -> impl Bundle {
    (Offscreen, offscreen_layers())
}

impl Studio {
    pub(crate) fn open(world: &mut World) -> Self {
        let camera = world.spawn(bundle()).id();
        let lamps = [(); 3].map(|()| world.spawn(bundle()).id());
        Self { camera, lamps, model: Vec::new(), target: Handle::default() }
    }

    pub(crate) fn close(mut self, world: &mut World) {
        self.clear(world);
        for entity in [self.camera].into_iter().chain(self.lamps) {
            world.despawn(entity);
        }
    }

    /// Every part of the model in front of the camera can be drawn.
    pub(crate) fn drawable(&self, world: &World) -> bool {
        world.resource::<DrawProbe>().drawable(self.camera)
    }

    /// Takes the model away.
    pub(crate) fn clear(&mut self, world: &mut World) {
        world.resource::<DrawProbe>().forget(self.camera);
        for entity in self.model.drain(..) {
            world.despawn(entity);
        }
        self.target = Handle::default();
        // Nothing to see: it draws nothing until the next model comes.
        if let Some(mut camera) = world.get_mut::<Camera>(self.camera) {
            camera.is_active = false;
        }
    }

    /// Sets `scene` in front of the camera, with a new image to draw into. An error says why it cannot be drawn.
    pub(crate) fn set(&mut self, world: &mut World, scene: &Handle<WorldAsset>, shot: &Shot) -> Result<(), &'static str> {
        let registry = world.resource::<AppTypeRegistry>().clone();
        let registry = registry.read();
        world.resource_scope::<Assets<WorldAsset>, _>(|world, scenes| {
            let scene = &scenes.get(scene).ok_or("its scene is gone")?.world;
            let parts = model::parts(scene, &registry);
            let binds = world.get_resource::<Assets<SkinnedMeshInverseBindposes>>();
            let corners = model::corners(&parts, world.resource::<Assets<Mesh>>(), binds)?;
            let framing = frame(&corners, shot).ok_or("it has nothing to see")?;
            let placed = Affine3A::from_translation(STUDIO) * framing.model;
            let mut drawn = Vec::with_capacity(parts.len());
            for part in &parts {
                let entity = self.spawn(world, part, placed);
                model::copy_material(scene, part.source, world, entity, &registry);
                drawn.push(entity);
            }
            self.model.extend(&drawn);
            world.resource::<DrawProbe>().ask(self.camera, drawn);
            self.target = world.resource_mut::<Assets<Image>>().add(target(shot.drawn()));
            let lens = PerspectiveProjection {
                fov: shot.fov_deg.to_radians(),
                near: framing.near,
                far: framing.far,
                ..PerspectiveProjection::default()
            };
            world.entity_mut(self.camera).insert((
                Camera3d::default(),
                Camera { order: ORDER, clear_color: ClearColorConfig::Custom(Color::NONE), ..Camera::default() },
                RenderTarget::Image(self.target.clone().into()),
                Projection::Perspective(lens),
                Transform::from_translation(STUDIO),
                // As the game's camera, so its compiled pipelines serve here too.
                (Hdr, Msaa::Off),
                (Tonemapping::KhronosPbrNeutral, DebandDither::Disabled, Exposure { ev100: shot.lights.ev100 }),
                AmbientLight { brightness: shot.lights.ambient_nits, ..AmbientLight::default() },
            ));
            for (entity, lamp) in self.lamps.into_iter().zip([shot.lights.key, shot.lights.fill, shot.lights.rim]) {
                world.entity_mut(entity).insert(light(lamp));
            }
            Ok(())
        })
    }

    fn spawn(&mut self, world: &mut World, part: &Part, placed: Affine3A) -> Entity {
        let at = |place: Affine3A| Transform::from_matrix(Mat4::from(placed * place));
        let shadows = (NotShadowCaster, NotShadowReceiver);
        let entity = world.spawn((bundle(), Mesh3d(part.mesh.clone()), at(part.place), shadows, NoFrustumCulling)).id();
        if let Some(skin) = &part.skin {
            let joints: Vec<Entity> = skin.joints.iter().map(|joint| world.spawn((Offscreen, at(*joint))).id()).collect();
            self.model.extend(&joints);
            world.entity_mut(entity).insert(SkinnedMesh { inverse_bindposes: skin.inverse_bindposes.clone(), joints });
        }
        entity
    }

    /// Asks the GPU for the picture; it arrives in the [`Inbox`] some frames later under the returned entity.
    pub(crate) fn take(&self, world: &mut World) -> Entity {
        world
            .spawn((Offscreen, ReadbackOnce::texture(self.target.clone())))
            .observe(|read: On<ReadbackComplete>, mut inbox: ResMut<Inbox>| inbox.0.push((read.entity, read.data.clone())))
            .id()
    }
}

fn light(lamp: Lamp) -> impl Bundle {
    let from = Quat::from_euler(EulerRot::YXZ, lamp.yaw_deg.to_radians(), -lamp.pitch_deg.to_radians(), 0.0) * Vec3::Z;
    (
        DirectionalLight { illuminance: lamp.lux, shadow_maps_enabled: false, ..DirectionalLight::default() },
        Transform::default().looking_to(-from, Vec3::Y),
    )
}

fn target(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    image
}

/// The finished picture as an image (the GPU's only: nothing reads it back here).
pub(crate) fn image(pixels: Pixels) -> Image {
    let size = Extent3d { width: pixels.size.x, height: pixels.size.y, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, pixels.rgba, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}
