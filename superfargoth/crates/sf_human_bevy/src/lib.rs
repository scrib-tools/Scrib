//! The adjustable human in a scene (`docs/specs/parametric-human.md`, "In a scene"). [`Human`] on an entity says who stands there: a
//! model of [`HumanLibrary`], weights of its shapes by name, weights of its live expressions,
//! what it wears (`docs/specs/human-dress.md`).
//!
//! - **Built off the frame**, one build at a time for each person; the newest wish is next, so a slider that is dragged shows each
//!   person that got finished and ends with the last.
//! - **A change** keeps the joints' entities and moves them. The new meshes and a new asset of inverse binds (the renderer keeps a
//!   skin's matrices by that asset) come in together with them, once they had time to reach the graphics card.
//! - **Render layers:** Bevy hands none to children, so every mesh takes those of the person's entity, now and when they change.
//! - **On a stage** (`sf_character_bevy::OnStage` on the person's entity): that crate's plugin copies the meshes under whatever stands
//!   there, so nothing is made here. A new figure comes before the copies are looked over: they change in the frame it is shown.
//! - **Expressions** only write the meshes' morph weights: nothing is built.
//!
//! Off by default ([`sf_human::HUMAN_ENABLED`]). Off, or without a [`Human`], no system runs.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{Assets, Handle};
use bevy_camera::visibility::{DynamicSkinnedMeshBounds, RenderLayers, Visibility};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_log::{debug, warn};
use bevy_math::Vec3;
use bevy_mesh::morph::MeshMorphWeights;
use bevy_mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_tasks::{AsyncComputeTaskPool, Task};
use bevy_transform::TransformSystems;
use bevy_transform::components::Transform;
use futures_lite::future;
use sf_character_bevy::{SETTLE_FRAMES, StageCopySystems};
use sf_human::{HUMAN, HUMAN_ENABLED, HumanModel, HumanShape, SurfaceLook};
use sf_tunables_bevy::TunablesAppExt;

mod library;
mod make;

#[cfg(test)]
mod tests;

pub use library::{HumanLibrary, MADE_UP};
pub use sf_human;

use make::{Made, Wish, make};

/// A person at this entity: feet on it, facing its +Z.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Transform, Visibility, HumanBody)]
pub struct Human {
    /// A model of [`HumanLibrary`].
    pub model: String,
    /// Who it is: weights of the model's shapes and mixes. A change makes the person anew.
    pub shape: HumanShape,
    /// What the face does: weights of the live expressions of the library's look. A change costs nothing to build.
    pub expressions: HumanShape,
    /// What is worn: garments of the library by name, in any order. A change makes the person anew.
    pub worn: Vec<String>,
}

impl Default for Human {
    /// The made-up human as it is.
    fn default() -> Self {
        Self { model: MADE_UP.to_owned(), shape: HumanShape::default(), expressions: HumanShape::default(), worn: Vec::new() }
    }
}

/// What stands in the scene for a [`Human`]. Marked changed when a new figure is shown.
#[derive(Component, Default)]
pub struct HumanBody {
    root: Option<Entity>,
    joints: Vec<Entity>,
    parts: Vec<Part>,
    shown: Option<(Wish, Arc<HumanModel>)>,
    /// The wish the last build was started for.
    asked: Option<Wish>,
    task: Option<Task<Result<Made, String>>>,
    ready: Option<Ready>,
    /// The person or the library changed since the last look.
    stale: bool,
}

struct Part {
    entity: Entity,
    live: Vec<String>,
}

/// Uploaded, waiting for its frame.
struct Ready {
    wish: Wish,
    model: Arc<HumanModel>,
    joints: Vec<Vec3>,
    /// Mesh, material, live expressions.
    parts: Vec<(Handle<Mesh>, Handle<StandardMaterial>, Vec<String>)>,
    bindposes: Handle<SkinnedMeshInverseBindposes>,
    from: u32,
}

impl HumanBody {
    /// The child that carries joints and meshes; none until the first figure is there.
    #[must_use]
    pub fn root(&self) -> Option<Entity> {
        self.root
    }

    /// The model that is shown: the made-up one when the wished one is missing.
    #[must_use]
    pub fn model(&self) -> Option<&Arc<HumanModel>> {
        self.shown.as_ref().map(|(_, model)| model)
    }

    /// The weights of the figure that is shown.
    #[must_use]
    pub fn shape(&self) -> Option<&HumanShape> {
        self.shown.as_ref().map(|(wish, _)| &wish.shape)
    }

    /// In the order of the model's joints.
    #[must_use]
    pub fn joints(&self) -> &[Entity] {
        &self.joints
    }

    pub fn meshes(&self) -> impl Iterator<Item = Entity> + '_ {
        self.parts.iter().map(|p| p.entity)
    }

    /// The expressions that can move now.
    pub fn live(&self) -> impl Iterator<Item = &str> {
        self.parts.iter().flat_map(|p| p.live.iter().map(String::as_str))
    }
}

/// What the player and the budget set (bound from the tunables by the plugin).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HumanSettings {
    pub enabled: bool,
}

impl Default for HumanSettings {
    fn default() -> Self {
        Self { enabled: HUMAN_ENABLED.default_value() }
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct HumanStats {
    /// Figures built since the start.
    pub made: u64,
    /// How long the last one took on its task, without reading its model's file.
    pub last_ms: f32,
}

/// One material for each surface, for all people.
#[derive(Resource, Default)]
struct SurfaceMaterials(HashMap<String, (SurfaceLook, Handle<StandardMaterial>)>);

impl SurfaceMaterials {
    fn get(&mut self, name: &str, look: SurfaceLook, materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
        let [r, g, b] = look.color;
        let (color, roughness) = (Color::linear_rgb(r, g, b), look.roughness);
        if let Some((known, handle)) = self.0.get_mut(name) {
            if *known != look
                && let Some(mut material) = materials.get_mut(&*handle)
            {
                material.base_color = color;
                material.perceptual_roughness = roughness;
                *known = look;
            }
            return handle.clone();
        }
        let handle = materials.add(StandardMaterial { base_color: color, perceptual_roughness: roughness, ..StandardMaterial::default() });
        self.0.insert(name.to_owned(), (look, handle.clone()));
        handle
    }
}

/// Shows every [`Human`]. After `TunablesPlugin` and the renderer's plugins.
pub struct HumanPlugin;

impl Plugin for HumanPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HumanSettings>();
        let _enabled = app.add_tunable(&HUMAN_ENABLED).bind_resource(|s: &mut HumanSettings, v| s.enabled = v);
        app.add_feature_switch(&HUMAN)
            .init_resource::<HumanLibrary>()
            .init_resource::<HumanStats>()
            .init_resource::<SurfaceMaterials>()
            .add_observer(leave)
            .add_systems(
                PostUpdate,
                (
                    (build, (express, layer)).chain().run_if(|s: Res<HumanSettings>| s.enabled).run_if(any_with_component::<Human>),
                    clear.run_if(|s: Res<HumanSettings>| s.is_changed() && !s.enabled),
                )
                    .before(TransformSystems::Propagate)
                    // Else a stage would draw one frame of nobody at each new figure.
                    .before(StageCopySystems),
            );
    }
}

#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    library: Res<HumanLibrary>,
    mut people: Query<(Entity, Ref<Human>, &mut HumanBody, Option<&RenderLayers>)>,
    mut places: Query<&mut Transform, Without<Human>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut surfaces: ResMut<SurfaceMaterials>,
    mut stats: ResMut<HumanStats>,
    mut frame: Local<u32>,
    mut told: Local<HashSet<String>>,
) {
    *frame = frame.wrapping_add(1);
    for (entity, human, mut body, layers) in &mut people {
        let b = body.bypass_change_detection();
        // A figure that waits for its frame is shown before the next is taken: a dragged slider would else show none.
        if b.ready.is_none()
            && let Some(result) = b.task.as_mut().and_then(|t| future::block_on(future::poll_once(t)))
        {
            b.task = None;
            match result {
                Ok(made) => {
                    stats.made += 1;
                    stats.last_ms = made.ms;
                    debug!("human {:?}: built in {:.1} ms", made.model.name, made.ms);
                    for line in made.told {
                        if told.insert(line.clone()) {
                            warn!("{line}");
                        }
                    }
                    let parts = made.parts.into_iter().map(|p| (meshes.add(p.mesh), surfaces.get(&p.surface, p.look, &mut materials), p.live)).collect();
                    // The first figure has none to take the place of.
                    let wait = if b.root.is_some() { SETTLE_FRAMES } else { 0 };
                    let bindposes = bindposes.add(made.bindposes);
                    b.ready = Some(Ready { wish: made.wish, model: made.model, joints: made.joints, parts, bindposes, from: frame.wrapping_add(wait) });
                }
                Err(e) => warn!("human {:?}: {e}", human.model),
            }
        }
        if let Some(ready) = b.ready.take_if(|r| *frame >= r.from) {
            show(&mut commands, (entity, &human, layers), b, ready, &mut places);
            body.set_changed();
        }
        let b = body.bypass_change_detection();
        b.stale |= human.is_changed() || library.is_changed();
        if b.stale && b.task.is_none() {
            b.stale = false;
            let wish = Wish { model: human.model.clone(), shape: human.shape.clone(), worn: human.worn.clone(), version: library.version };
            if b.asked.as_ref() != Some(&wish) {
                b.asked = Some(wish.clone());
                let library = library.clone();
                b.task = Some(AsyncComputeTaskPool::get().spawn(async move { make(&library, wish) }));
            }
        }
    }
}

/// Puts a figure in the scene in one flush: joints to their places, the new meshes in, the old ones out.
fn show(
    commands: &mut Commands,
    (entity, human, layers): (Entity, &Human, Option<&RenderLayers>),
    body: &mut HumanBody,
    ready: Ready,
    places: &mut Query<&mut Transform, Without<Human>>,
) {
    let Ready { wish, model, joints, parts, bindposes, .. } = ready;
    let same = |a: &HumanModel, b: &HumanModel| a.joints.len() == b.joints.len() && a.joints.iter().zip(&b.joints).all(|(a, b)| a.name == b.name && a.parent == b.parent);
    if let Some(root) = body.root
        && !body.shown.as_ref().is_some_and(|(_, old)| same(old, &model))
    {
        commands.entity(root).try_despawn();
        body.root = None;
        body.parts.clear();
    }
    let root = if let Some(root) = body.root {
        for (&joint, &at) in body.joints.iter().zip(&joints) {
            if let Ok(mut place) = places.get_mut(joint) {
                place.translation = at;
            }
        }
        root
    } else {
        let root = commands.spawn((Name::new("human"), Transform::IDENTITY, Visibility::default(), ChildOf(entity))).id();
        body.joints.clear();
        for (joint, &at) in model.joints.iter().zip(&joints) {
            // Parents stand before their children (`HumanModel::check`).
            let parent = joint.parent.map_or(root, |p| body.joints[usize::from(p)]);
            body.joints.push(commands.spawn((Name::new(joint.name.clone()), Transform::from_translation(at), ChildOf(parent))).id());
        }
        body.root = Some(root);
        root
    };
    for old in body.parts.drain(..) {
        commands.entity(old.entity).try_despawn();
    }
    for (mesh, material, live) in parts {
        let mut e = commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            SkinnedMesh { inverse_bindposes: bindposes.clone(), joints: body.joints.clone() },
            // Right in any pose. Many people at once are the detail levels' work.
            DynamicSkinnedMeshBounds,
            Transform::IDENTITY,
            Visibility::default(),
            ChildOf(root),
        ));
        if let Some(layers) = layers {
            e.insert(layers.clone());
        }
        if !live.is_empty() {
            e.insert(MeshMorphWeights::Value { weights: weights(human, &live).collect() });
        }
        body.parts.push(Part { entity: e.id(), live });
    }
    body.shown = Some((wish, model));
}

fn weights<'a>(human: &'a Human, live: &'a [String]) -> impl Iterator<Item = f32> + 'a {
    live.iter().map(|name| human.expressions.get(name).filter(|w| w.is_finite()).unwrap_or(0.0))
}

/// The expressions into the morph weights of the meshes that carry them, only where one changed.
#[allow(clippy::type_complexity)]
fn express(people: Query<(&Human, &HumanBody), Or<(Changed<Human>, Changed<HumanBody>)>>, mut shown: Query<&mut MeshMorphWeights>, mut told: Local<HashSet<String>>) {
    for (human, body) in &people {
        for part in body.parts.iter().filter(|p| !p.live.is_empty()) {
            if let Ok(mut now) = shown.get_mut(part.entity)
                && !matches!(&*now, MeshMorphWeights::Value { weights: now } if now.iter().copied().eq(weights(human, &part.live)))
            {
                *now = MeshMorphWeights::Value { weights: weights(human, &part.live).collect() };
            }
        }
        if body.shown.is_some() {
            for (name, _) in &human.expressions.0 {
                if !body.live().any(|l| l == name) && told.insert(name.clone()) {
                    warn!("human {:?}: no live expression {name:?}", human.model);
                }
            }
        }
    }
}

/// The person's render layers changed or were taken off: its meshes follow.
fn layer(mut commands: Commands, changed: Query<(&HumanBody, &RenderLayers), Changed<RenderLayers>>, mut bare: RemovedComponents<RenderLayers>, bodies: Query<&HumanBody, Without<RenderLayers>>) {
    for (body, layers) in &changed {
        for mesh in body.meshes() {
            commands.entity(mesh).try_insert(layers.clone());
        }
    }
    for body in bare.read().filter_map(|e| bodies.get(e).ok()) {
        for mesh in body.meshes() {
            commands.entity(mesh).try_remove::<RenderLayers>();
        }
    }
}

/// Switched off: every figure goes, and what is being built is dropped. Switched on again, all are made anew.
fn clear(mut commands: Commands, mut people: Query<&mut HumanBody>) {
    for mut body in &mut people {
        if let Some(root) = body.root {
            commands.entity(root).try_despawn();
        }
        *body = HumanBody { stale: true, ..HumanBody::default() };
    }
}

/// The person is taken off an entity that stays.
fn leave(gone: On<Remove<Human>>, mut commands: Commands, bodies: Query<&HumanBody>) {
    if let Ok(body) = bodies.get(gone.entity)
        && let Some(root) = body.root
    {
        commands.entity(root).try_despawn();
    }
    commands.entity(gone.entity).try_remove::<HumanBody>();
}
