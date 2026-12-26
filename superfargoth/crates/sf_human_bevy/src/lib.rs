//! The adjustable human in a scene (`docs/specs/parametric-human.md`, "In a scene"). [`Human`] on an entity says who stands there: a
//! model of [`HumanLibrary`], weights of its shapes by name, weights of its live expressions,
//! what it wears (`docs/specs/human-dress.md`).
//!
//! - **Built off the frame**, one build at a time for each person; the newest wish is next, so a slider that is dragged shows each
//!   person that got finished and ends with the last.
//! - **A change** keeps the joints' entities and moves them. The new meshes and a new asset of inverse binds (the renderer keeps a
//!   skin's matrices by that asset) come in together with them, once they had time to reach the graphics card.
//! - **Render layers:** Bevy hands none to children, so every mesh takes those of the person's entity, now and when they change.
//! - **On a stage** (`sf_character_bevy::OnStage` on the person's entity): that crate copies the meshes under whatever stands there. Its
//!   look comes before the poses, so it is asked once more behind a new figure: the copies change in the frame it is shown.
//! - **Expressions** only write the meshes' morph weights: nothing is built.
//! - **Moved by a game's clips** (`docs/specs/human-rig.md`): [`HumanMover`] beside the [`Animator`] and its bones. The fit to the skeleton
//!   is part of the same build, and mesh, binds, scale and proportions change in one frame, one in which the bones are written.
//!
//! Off by default ([`sf_human::HUMAN_ENABLED`]). Off, or without a [`Human`], no system runs.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy_app::{App, Plugin, PostUpdate};
use bevy_asset::{AssetServer, Assets, Handle};
use bevy_camera::visibility::{DynamicSkinnedMeshBounds, RenderLayers, Visibility, VisibilitySystems};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_log::{debug, warn};
use bevy_math::Vec3;
use bevy_mesh::morph::MeshMorphWeights;
use bevy_mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_material::AlphaMode;
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_tasks::{AsyncComputeTaskPool, Task};
use bevy_transform::TransformSystems;
use bevy_transform::components::Transform;
use futures_lite::future;
use sf_anim_bevy::{AnimSystems, Animator, BodyProportions, BodyTwists, SkeletonBinding, spawn_twists};
use sf_character::RigMap;
use sf_character_bevy::{OnStage, SETTLE_FRAMES, StageCopySystems, sync_stage_copies};
use sf_human::races::RaceMember;
use sf_human::{HUMAN, HUMAN_ENABLED, HumanModel, HumanShape, SurfaceLook};
use sf_skin_bevy::{BodyPart, SkinSystems};
use sf_tunables_bevy::TunablesAppExt;

mod library;
mod make;

#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod moving_tests;
#[cfg(test)]
mod stage_look_tests;
#[cfg(test)]
mod tests;

pub use library::{HumanLibrary, MADE_UP};
pub use sf_human;

use make::{Bones, Hung, Made, MadePart, Wish, make};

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
    /// Someone of a people of the library, with its build and skin; `shape` comes on top. A change makes the person anew.
    pub member: Option<RaceMember>,
    /// Whose face, skin colour and painted marks it has: a head by the name of its file in the library ([`HumanLibrary::face`]). `shape` wins where both
    /// name a weight. A change makes the person anew.
    pub head: Option<String>,
}

impl Default for Human {
    /// The made-up human as it is.
    fn default() -> Self {
        Self { model: MADE_UP.to_owned(), shape: HumanShape::default(), expressions: HumanShape::default(), worn: Vec::new(), member: None, head: None }
    }
}

/// The person is moved by the [`Animator`] of the same entity, on the bones [`spawn_rig`](sf_anim_bevy::spawn_rig) made for it: which joint
/// of that skeleton is which bone, its T-pose filled in ([`RigMap::auto_align`]). Until the figure fits it, and without one of the three,
/// the person stands on joints of its own.
///
/// The scale of the entity is then the person's, and [`BodyProportions`] and [`BodyTwists`] are put on it; all are taken back with this.
#[derive(Component, Clone, Debug)]
pub struct HumanMover(pub Arc<RigMap>);

/// What stands in the scene for a [`Human`]. Marked changed when a new figure is shown.
#[derive(Component, Default)]
pub struct HumanBody {
    root: Option<Entity>,
    joints: Vec<Entity>,
    /// Joints beside the skeleton that share a limb's twist.
    twists: Vec<Entity>,
    /// It hangs on the bones of a skeleton.
    hung: bool,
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
    hung: Option<Hung>,
    joints: Vec<Vec3>,
    parts: Vec<ReadyPart>,
    bindposes: Handle<SkinnedMeshInverseBindposes>,
    from: u32,
}

struct ReadyPart {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
    /// How it answers to light.
    light: Option<String>,
    live: Vec<String>,
}

impl HumanBody {
    /// The child that carries the meshes, and the joints of a person who stands; none until the first figure is there.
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

    /// Of which people the figure is that is shown, and who of them.
    #[must_use]
    pub fn member(&self) -> Option<&RaceMember> {
        self.shown.as_ref()?.0.member.as_ref()
    }

    /// Whether a game's clips move it ([`HumanMover`]).
    #[must_use]
    pub fn moved(&self) -> bool {
        self.hung
    }

    /// What moves the meshes, in the order of the model's joints; bones of the skeleton for a person who is moved, in the order of the
    /// model's finer joints when it has some.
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

/// Makes the material of a garment's picture. A game sets its own mapping of models' materials, so that clothes find their pictures as
/// everything else does; the default loads the path as it stands.
#[derive(Resource, Clone)]
pub struct HumanMaterials(pub Arc<MaterialMaker>);

/// [`HumanMaterials`]' mapping.
pub type MaterialMaker = dyn Fn(&sf_model::Material, &AssetServer) -> StandardMaterial + Send + Sync;

impl Default for HumanMaterials {
    fn default() -> Self {
        Self(Arc::new(|m, assets| {
            let [r, g, b, a] = m.base_color;
            StandardMaterial {
                base_color: Color::linear_rgba(r, g, b, a),
                base_color_texture: m.base_color_texture.as_ref().map(|p| assets.load(p.clone())),
                alpha_mode: match m.alpha {
                    sf_model::AlphaMode::Opaque => AlphaMode::Opaque,
                    sf_model::AlphaMode::Mask(cutoff) => AlphaMode::Mask(cutoff),
                    sf_model::AlphaMode::Blend => AlphaMode::Blend,
                },
                double_sided: m.double_sided,
                cull_mode: if m.double_sided { None } else { StandardMaterial::default().cull_mode },
                ..StandardMaterial::default()
            }
        }))
    }
}

/// A surface's name; the bits of its colour where that is a person's own; the number of its picture.
type SurfaceKey = (String, Option<[u32; 3]>, Option<usize>);

/// One material for each surface and for each picture of a garment, for all people, and one more for each colour of skin.
#[derive(Resource, Default)]
struct SurfaceMaterials(HashMap<SurfaceKey, Surface>);

struct Surface {
    look: SurfaceLook,
    painted: Option<sf_model::Material>,
    handle: Handle<StandardMaterial>,
}

impl SurfaceMaterials {
    fn get(&mut self, part: &MadePart, materials: &mut Assets<StandardMaterial>, mapping: &HumanMaterials, assets: &AssetServer) -> Handle<StandardMaterial> {
        let look = &part.look;
        let painted = part.painted.as_ref().map(|(_, m)| m);
        let new = || {
            let [r, g, b] = look.color;
            let made = painted.map_or_else(|| StandardMaterial { base_color: Color::linear_rgb(r, g, b), ..StandardMaterial::default() }, |m| (mapping.0)(m, assets));
            StandardMaterial { perceptual_roughness: look.roughness, ..made }
        };
        let key = (part.surface.clone(), part.own.then(|| look.color.map(f32::to_bits)), part.painted.as_ref().map(|(i, _)| *i));
        if let Some(known) = self.0.get_mut(&key) {
            if (&known.look != look || known.painted.as_ref() != painted)
                && let Some(mut material) = materials.get_mut(&known.handle)
            {
                *material = new();
                known.look.clone_from(look);
                known.painted = painted.cloned();
            }
            return known.handle.clone();
        }
        // The colours of people who are gone go too.
        self.0.retain(|(_, own, _), known| own.is_none() || matches!(&known.handle, Handle::Strong(held) if Arc::strong_count(held) > 1));
        let handle = materials.add(new());
        self.0.insert(key, Surface { look: look.clone(), painted: painted.cloned(), handle: handle.clone() });
        handle
    }
}

/// When new figures come into the scene, in `PostUpdate`.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct HumanSystems;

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
            .init_resource::<HumanMaterials>()
            .add_observer(leave)
            .add_systems(
                PostUpdate,
                (
                    (build, (express, layer)).chain().run_if(|s: Res<HumanSettings>| s.enabled).run_if(any_with_component::<Human>),
                    clear.run_if(|s: Res<HumanSettings>| s.is_changed() && !s.enabled),
                )
                    // A new figure is shown between a clip's pose and the bones that are written from it.
                    .after(AnimSystems::Evaluate)
                    .before(AnimSystems::Apply)
                    // A new mesh has its skin in the frame it is shown.
                    .before(SkinSystems)
                    .in_set(HumanSystems)
                    .before(TransformSystems::Propagate),
            )
            // The stage's own look came before this frame's poses, so before a new figure: else it would draw one frame of nobody.
            .add_systems(
                PostUpdate,
                sync_stage_copies
                    .run_if(|new: Query<(), (With<OnStage>, Changed<HumanBody>)>| !new.is_empty())
                    .after(HumanSystems)
                    .after(StageCopySystems)
                    .before(SkinSystems)
                    .before(VisibilitySystems::VisibilityPropagate)
                    .before(TransformSystems::Propagate),
            );
    }
}

type Person = (Entity, Ref<'static, Human>, &'static mut HumanBody, Option<&'static RenderLayers>, Option<Mover>);
type Mover = (&'static HumanMover, &'static Animator, &'static SkeletonBinding);

#[allow(clippy::too_many_arguments)]
fn build(
    mut commands: Commands,
    library: Res<HumanLibrary>,
    mut people: Query<Person>,
    mut places: Query<&mut Transform, Without<Human>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    (mut surfaces, make_material, assets): (ResMut<SurfaceMaterials>, Res<HumanMaterials>, Res<AssetServer>),
    mut stats: ResMut<HumanStats>,
    mut frame: Local<u32>,
    mut told: Local<HashSet<String>>,
) {
    *frame = frame.wrapping_add(1);
    for (entity, human, mut body, layers, mover) in &mut people {
        let b = body.bypass_change_detection();
        let on = mover.map(|(map, animator, bones)| Bones { skeleton: Arc::clone(&animator.asset.skeleton), map: Arc::clone(&map.0), first: bones.joints.first().copied() });
        // Made for bones that are no longer there.
        b.ready.take_if(|r| r.wish.on != on);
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
                    let parts = made.parts.into_iter().map(|p| ReadyPart {
                        material: surfaces.get(&p, &mut materials, &make_material, &assets),
                        mesh: meshes.add(p.mesh),
                        light: p.look.light,
                        live: p.live,
                    }).collect();
                    // The first figure has none to take the place of.
                    let wait = if b.root.is_some() { SETTLE_FRAMES } else { 0 };
                    let bindposes = bindposes.add(made.bindposes);
                    b.ready = Some(Ready { wish: made.wish, model: made.model, hung: made.hung, joints: made.joints, parts, bindposes, from: frame.wrapping_add(wait) });
                }
                Err(e) => warn!("human {:?}: {e}", human.model),
            }
        }
        // On a frame that writes no bones the new binds would meet the old lengths.
        let written = mover.is_some_and(|(_, animator, _)| animator.posed());
        if let Some(ready) = b.ready.take_if(|r| *frame >= r.from && (written || r.hung.is_none())) {
            show(&mut commands, (entity, &human, layers), b, ready, mover, &mut places);
            body.set_changed();
        }
        let b = body.bypass_change_detection();
        b.stale |= human.is_changed() || library.is_changed() || b.asked.as_ref().is_some_and(|w| w.on != on);
        if b.stale && b.task.is_none() {
            b.stale = false;
            let wish = Wish { model: human.model.clone(), shape: human.shape.clone(), worn: human.worn.clone(), member: human.member.clone(), head: human.head.clone(), on, version: library.version };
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
    mover: Option<(&HumanMover, &Animator, &SkeletonBinding)>,
    places: &mut Query<&mut Transform, Without<Human>>,
) {
    let Ready { wish, model, hung, joints, parts, bindposes, .. } = ready;
    let same = |a: &HumanModel, b: &HumanModel| a.joints.len() == b.joints.len() && a.joints.iter().zip(&b.joints).all(|(a, b)| a.name == b.name && a.parent == b.parent);
    let hung = hung.zip(mover);
    let keep = body.hung == hung.is_some() && (body.hung || body.shown.as_ref().is_some_and(|(_, old)| same(old, &model)));
    if let Some(root) = body.root
        && !keep
    {
        commands.entity(root).try_despawn();
        body.root = None;
        body.parts.clear();
    }
    if body.hung && hung.is_none() {
        let_go(commands, entity, body);
    }
    let root = if let Some((hung, (_, animator, bones))) = hung {
        let root = body.root.unwrap_or_else(|| commands.spawn((Name::new("human"), Transform::IDENTITY, Visibility::default(), ChildOf(entity))).id());
        body.root = Some(root);
        hang(commands, entity, body, hung, (animator, bones));
        root
    } else if let Some(root) = body.root {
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
    for ReadyPart { mesh, material, light, live } in parts {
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
        if let Some(light) = light {
            e.insert(BodyPart(light));
        }
        if !live.is_empty() {
            e.insert(MeshMorphWeights::Value { weights: weights(human, &live).collect() });
        }
        body.parts.push(Part { entity: e.id(), live });
    }
    body.shown = Some((wish, model));
}

/// The person on the bones, in the size and with the lengths of its own.
fn hang(commands: &mut Commands, entity: Entity, body: &mut HumanBody, hung: Hung, (animator, bones): (&Animator, &SkeletonBinding)) {
    let Hung { scale, proportions, palette, twists } = hung;
    for old in body.twists.drain(..) {
        commands.entity(old).try_despawn();
    }
    if twists.is_empty() {
        commands.entity(entity).try_remove::<BodyTwists>();
    } else {
        body.twists = spawn_twists(commands, entity, bones, &twists);
    }
    let joint = |name: &String| {
        let twist = twists.iter().position(|(n, _)| n == name).map(|at| body.twists[at]);
        // The rig names only joints of this skeleton.
        twist.or_else(|| bones.find(&animator.asset.skeleton, name)).unwrap_or(entity)
    };
    body.joints = palette.iter().map(joint).collect();
    body.hung = true;
    commands.entity(entity).try_insert(BodyProportions(proportions));
    size(commands, entity, scale);
}

/// The skeleton is the game's alone again.
fn let_go(commands: &mut Commands, entity: Entity, body: &mut HumanBody) {
    for old in body.twists.drain(..) {
        commands.entity(old).try_despawn();
    }
    body.hung = false;
    commands.entity(entity).try_remove::<(BodyProportions, BodyTwists)>();
    size(commands, entity, 1.0);
}

fn size(commands: &mut Commands, entity: Entity, scale: f32) {
    commands.queue(move |world: &mut World| {
        if let Some(mut place) = world.get_mut::<Transform>(entity) {
            place.scale = Vec3::splat(scale);
        }
    });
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
fn clear(mut commands: Commands, mut people: Query<(Entity, &mut HumanBody)>) {
    for (entity, mut body) in &mut people {
        if body.hung {
            let_go(&mut commands, entity, &mut body);
        }
        if let Some(root) = body.root {
            commands.entity(root).try_despawn();
        }
        *body = HumanBody { stale: true, ..HumanBody::default() };
    }
}

/// The person is taken off an entity that stays.
fn leave(gone: On<Remove<Human>>, mut commands: Commands, mut bodies: Query<&mut HumanBody>) {
    if let Ok(mut body) = bodies.get_mut(gone.entity) {
        if body.hung {
            let_go(&mut commands, gone.entity, &mut body);
        }
        if let Some(root) = body.root {
            commands.entity(root).try_despawn();
        }
    }
    commands.entity(gone.entity).try_remove::<HumanBody>();
}
