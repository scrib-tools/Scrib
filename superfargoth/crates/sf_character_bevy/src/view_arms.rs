//! First-person arms (`docs/specs/first-person-eye.md` FR2): a second pair of arms, an entity of
//! its own, for the character the local camera looks out of. It is dressed from that character's
//! recipe (its first-person skeleton and parts: race skin, gloves, sleeves) and holds copies of
//! its held items, rebuilt as it changes. The character itself is not touched: it keeps its own
//! arms for its shadow and every other camera ([`crate::RoleLayers::first_person_arms`]).
//!
//! **Presentation only.** The arms are no [`Character`], no `CharacterBody` and no `Animator`, so
//! nothing gives them stats, a voice, hurt shapes or footsteps, and a carried light is not lit
//! twice.
//!
//! **Pose.** Every frame the character's drawn joints are carried over by name
//! ([`ViewArmsSystems`], after `AnimSystems::Apply`): what the bones say after every blend, hand
//! target and ragdoll. Joints only the first-person skeleton has (more fingers) keep their rest.
//! The host turns them a little behind the look with [`ArmsTrail`], and has them take their own clips instead, placed from the
//! eye, with [`ArmsClips`] (written before [`ViewArmsSystems`]).

use std::sync::Arc;

use bevy_asset::{AssetServer, Assets};
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{NoAutoAabb, NoFrustumCulling, RenderLayers, Visibility};
use bevy_ecs::prelude::*;
use bevy_light::NotShadowCaster;
use bevy_math::{Affine3A, Quat, Vec3};
use bevy_mesh::Mesh3d;
use bevy_mesh::morph::MeshMorphWeights;
use bevy_mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy_mesh::Mesh;
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_time::Time;
use bevy_tasks::{AsyncComputeTaskPool, Task};
use bevy_transform::components::Transform;
use futures_lite::future;
use sf_anim::Skeleton;
use sf_anim_bevy::{AnimAsset, AnimJoint, Animator, SkeletonBinding, spawn_rig};
use sf_character::View;
use sf_model_bevy::NoRayTracing;
use sf_view_bevy::{OTHER_VIEWS_LAYER, OWN_VIEW_LAYER};

use crate::arms_clips::{ArmsClips, ArmsPoser};
use crate::held::HeldProps;
use crate::view_model::{ViewCopyMaterial, ViewModelMaterials};
use crate::{Built, Character, CharacterBody, CharacterSettings, CharacterStats, Characters, Frame, OutfitAssets, OutfitCache, OutfitCacheKey, Shared, SmoothBodies, outfit_assets};

/// The arms of `of`, drawn on `layers` alone. Spawn it beside the character (same parent); it
/// takes the character's place, dresses itself and follows. Shown or hidden by its `Visibility`,
/// which is the host's. Despawning it ends it: the character never knew.
#[derive(Component, Clone, Debug)]
#[require(Transform, Visibility, ArmsTrail, ArmsClips)]
pub struct ViewArms {
    pub of: Entity,
    /// The layer only the camera of these eyes carries.
    pub layers: RenderLayers,
}

/// What the arms do over the character's pose: the subtrees of `roots` (joints of the character's
/// skeleton: the first of each arm) turned about their own origin and moved, in the character's
/// model space.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct ArmsTrail {
    pub turn: Quat,
    pub offset: Vec3,
    pub roots: Vec<usize>,
}

/// On dressed arms: their rig and what they show. Present once their first outfit is settled, so
/// the host leaves the character's own arms to its eyes until then.
#[derive(Component)]
pub struct ArmsBody {
    pub animation: Arc<AnimAsset>,
    pub binding: SkeletonBinding,
    pub key: OutfitCacheKey,
    pub outfit: Arc<OutfitAssets>,
    /// The arm meshes (children of the arms).
    pub meshes: Vec<Entity>,
    /// The held items' copies.
    pub props: Vec<ArmsProp>,
    /// The character's body the joints were matched with, and its joint per arms joint.
    matched: Option<(Entity, Vec<Option<usize>>)>,
    /// Their own graph ([`ArmsClips`]).
    motion: ArmsPoser,
}

/// On arms that can be shown: dressed, their uploads settled.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct ArmsReady;

/// The layers a camera carries while a character on `world` is seen through its own eyes by one
/// camera (`eyes`: is it this one; `None`: nobody looks out of it): its arms for the eyes, the parts the
/// eyes do not see for every other camera of that world.
#[must_use]
pub fn camera_layers(now: &RenderLayers, world: &RenderLayers, eyes: Option<bool>) -> RenderLayers {
    let bare = now.clone().without(OWN_VIEW_LAYER).without(OTHER_VIEWS_LAYER);
    match eyes {
        Some(true) => bare.with(OWN_VIEW_LAYER),
        Some(false) if bare.intersects(world) => bare.with(OTHER_VIEWS_LAYER),
        _ => bare,
    }
}

/// The copy of one held item.
#[derive(Clone, Debug)]
pub struct ArmsProp {
    /// The character's own prop.
    pub source: Entity,
    /// Its copy, on the arms' joint of the same name.
    pub entity: Entity,
    /// The character's joint the prop is on, as last seen.
    on: Entity,
    /// (source, copy) of everything under the prop that is drawn or skins it.
    parts: Vec<(Entity, Entity)>,
}

/// The joints are written (`PostUpdate`, after `AnimSystems::Apply`, before transforms propagate).
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ViewArmsSystems;

#[derive(Component)]
pub(crate) struct ArmsBuild(Task<Result<Built, String>>);

/// Built, waiting for its uploads to settle; the old outfit stays until then.
#[derive(Component)]
pub(crate) struct ArmsPending(Option<(Built, Arc<OutfitAssets>)>);

fn spawn_arms_build(shared: &Arc<Shared>, spec: &Character, bodies: SmoothBodies, force: bool) -> ArmsBuild {
    let (shared, spec) = (Arc::clone(shared), spec.clone());
    ArmsBuild(AsyncComputeTaskPool::get().spawn(async move { shared.build(&spec, View::FirstPerson, bodies, false, force) }))
}

/// A build for new arms and for every change of their character (gear, race, weapon).
pub(crate) fn request_arms(
    mut commands: Commands,
    characters: Option<Res<Characters>>,
    settings: Res<CharacterSettings>,
    arms: Query<(Entity, Ref<ViewArms>)>,
    specs: Query<Ref<Character>>,
) {
    let Some(characters) = characters else { return };
    for (entity, arms) in &arms {
        let Ok(spec) = specs.get(arms.of) else { continue };
        if arms.is_changed() || spec.is_changed() {
            commands.entity(entity).try_remove::<ArmsPending>().try_insert(spawn_arms_build(&characters.shared, &spec, settings.bodies, false));
        }
    }
}

/// Whether arms are being built or wait for their uploads (a host keeps them dressed all the time).
pub(crate) fn arms_in_work(building: Query<(), With<ArmsBuild>>, settling: Query<(), With<ArmsPending>>) -> bool {
    !building.is_empty() || !settling.is_empty()
}

/// Finished builds uploaded, and settled ones put on.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // a system's parameters
pub(crate) fn finish_arms(
    mut commands: Commands,
    characters: Option<Res<Characters>>,
    settings: Res<CharacterSettings>,
    frame: Res<Frame>,
    server: Res<AssetServer>,
    view_model: Option<Res<ViewModelMaterials>>,
    (mut cache, mut stats): (ResMut<OutfitCache>, ResMut<CharacterStats>),
    (mut meshes, mut materials, mut inverse): (ResMut<Assets<Mesh>>, ResMut<Assets<StandardMaterial>>, ResMut<Assets<SkinnedMeshInverseBindposes>>),
    mut arms: Query<(Entity, &ViewArms, Option<&mut ArmsBuild>, Option<&mut ArmsPending>, Option<&mut ArmsBody>)>,
    specs: Query<&Character>,
) {
    let Some(characters) = characters else { return };
    let shared = &characters.shared;
    for (entity, view, build, pending, body) in &mut arms {
        if let Some(result) = build.and_then(|mut b| future::block_on(future::poll_once(&mut b.0))) {
            commands.entity(entity).try_remove::<ArmsBuild>();
            let assets = result.and_then(|built| {
                let assets = outfit_assets(&built, shared, &mut cache, &mut stats, &server, &mut meshes, &mut materials, &mut inverse, frame.0);
                assets.map(|a| (built, a)).map_err(|e| e.to_string())
            });
            match assets {
                Ok((built, Some(assets))) => {
                    stats.missing_parts += built.missing_parts;
                    commands.entity(entity).try_insert(ArmsPending(Some((built, assets))));
                }
                Ok((_, None)) => {
                    // Evicted between the task's look and now: assemble after all.
                    if let Ok(spec) = specs.get(view.of) {
                        commands.entity(entity).try_insert(spawn_arms_build(shared, spec, settings.bodies, true));
                    }
                }
                Err(e) => {
                    log::warn!("first-person arms: {e}; the character's own arms are shown");
                    stats.failed += 1;
                }
            }
            continue;
        }
        let Some(mut pending) = pending else { continue };
        if pending.0.as_ref().is_none_or(|(_, assets)| frame.0 < assets.ready_frame) {
            continue;
        }
        let Some((built, assets)) = pending.0.take() else { continue };
        commands.entity(entity).try_remove::<ArmsPending>();
        let layers = &view.layers;
        match body {
            Some(old) if old.key == built.key && Arc::ptr_eq(&old.outfit, &assets) => {}
            Some(mut old) if Arc::ptr_eq(&old.animation, &built.animation) => {
                for &m in &old.meshes {
                    commands.entity(m).try_despawn();
                }
                old.meshes = spawn_meshes(&mut commands, entity, &assets, &old.binding, &built.animation, layers, view_model.is_some(), &mut stats);
                old.key = built.key;
                old.outfit = assets;
            }
            old => {
                if let Some(old) = old {
                    for &e in old.meshes.iter().chain(&old.binding.joints) {
                        commands.entity(e).try_despawn();
                    }
                }
                let binding = spawn_rig(&mut commands, entity, &built.animation.skeleton);
                for &joint in &binding.joints {
                    // What a hand holds inherits whether the arms are shown.
                    commands.entity(joint).try_insert(Visibility::Inherited);
                }
                let meshes = spawn_meshes(&mut commands, entity, &assets, &binding, &built.animation, layers, view_model.is_some(), &mut stats);
                commands.entity(entity).try_insert((ArmsReady, ArmsBody {
                    motion: ArmsPoser::new(Animator::new(Arc::clone(&built.animation))),
                    animation: built.animation,
                    binding,
                    key: built.key,
                    outfit: assets,
                    meshes,
                    props: Vec::new(),
                    matched: None,
                }));
            }
        }
    }
}

/// What every mesh of the arms carries: seen by one camera, casting and traced as nothing (the
/// character's own arms do), never culled by bounds its projection does not draw.
fn only_seen(layers: &RenderLayers) -> impl Bundle {
    (layers.clone(), NotShadowCaster, NoRayTracing, NoFrustumCulling)
}

#[allow(clippy::too_many_arguments)]
fn spawn_meshes(
    commands: &mut Commands,
    arms: Entity,
    outfit: &OutfitAssets,
    binding: &SkeletonBinding,
    animation: &AnimAsset,
    layers: &RenderLayers,
    view_model: bool,
    stats: &mut CharacterStats,
) -> Vec<Entity> {
    let joints: Vec<Entity> = outfit
        .joints
        .iter()
        .map(|name| {
            binding.find(&animation.skeleton, name).unwrap_or_else(|| {
                stats.missing_joints += 1;
                binding.joints[0]
            })
        })
        .collect();
    let spawn = |m: &crate::OutfitMesh| {
        let mut e = commands.spawn((
            Mesh3d(m.mesh.clone()),
            SkinnedMesh { inverse_bindposes: outfit.inverse_bindposes.clone(), joints: joints.clone() },
            (outfit.conservative_aabb(), NoAutoAabb),
            Transform::IDENTITY,
            Visibility::Inherited,
            only_seen(layers),
            ChildOf(arms),
        ));
        insert_material(&mut e, &m.material, view_model);
        if !m.morph_weights.is_empty() {
            e.insert(MeshMorphWeights::Value { weights: m.morph_weights.clone() });
        }
        e.id()
    };
    outfit.meshes.iter().map(spawn).collect()
}

/// With `ViewModelPlugin` the material the view model's is derived from, else the stock one.
fn insert_material(e: &mut EntityCommands<'_>, material: &bevy_asset::Handle<StandardMaterial>, view_model: bool) {
    if view_model {
        e.try_insert(ViewCopyMaterial(material.clone()));
    } else {
        e.try_insert(MeshMaterial3d(material.clone()));
    }
}

/// What a held item's copy is made from.
type Piece<'a> = (Option<&'a Mesh3d>, Option<&'a MeshMaterial3d<StandardMaterial>>, Option<&'a SkinnedMesh>, Option<&'a Aabb>, Has<crate::HeldLightSlot>, &'a Transform);

/// The character's held items on the arms' own joints: one copy per prop, moved with its mount,
/// in the prop's present material, hidden while the prop itself is.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // a system's parameters
pub(crate) fn sync_arms_props(
    mut commands: Commands,
    mut arms: Query<(&ViewArms, &mut ArmsBody)>,
    dressed: Query<(&CharacterBody, Option<&HeldProps>)>,
    bodies: Query<&Animator>,
    joints: Query<&AnimJoint>,
    children: Query<&Children>,
    pieces: Query<Piece<'_>>,
    copies: Query<(Option<&ViewCopyMaterial>, Option<&MeshMaterial3d<StandardMaterial>>)>,
    shown: Query<&Visibility>,
    view_model: Option<Res<ViewModelMaterials>>,
) {
    let view_model = view_model.is_some();
    for (view, mut body) in &mut arms {
        let Ok((character, held)) = dressed.get(view.of) else { continue };
        let Ok(animator) = bodies.get(character.body) else { continue };
        let props = held.map_or(&[][..], |h| h.props.as_slice());
        let mut old = std::mem::take(&mut body.bypass_change_detection().props);
        let mut next = Vec::with_capacity(props.len());
        for prop in props {
            let on = prop.parent();
            let joint = || {
                let name = animator.asset.skeleton.name(usize::from(joints.get(on).ok()?.joint));
                body.binding.find(&body.animation.skeleton, name)
            };
            let visible = shown.get(prop.entity).copied().unwrap_or_default();
            if let Some(i) = old.iter().position(|p| p.source == prop.entity) {
                let mut copy = old.swap_remove(i);
                if shown.get(copy.entity).is_ok_and(|v| *v != visible) {
                    commands.entity(copy.entity).try_insert(visible);
                }
                if copy.on != on
                    && let Some(joint) = joint()
                {
                    commands.entity(copy.entity).try_insert(ChildOf(joint));
                    copy.on = on;
                }
                for &(source, part) in &copy.parts {
                    // A host's own material on the prop (a lit torch's).
                    let Ok((_, Some(material), ..)) = pieces.get(source) else { continue };
                    let now = copies.get(part).ok().and_then(|(v, m)| if view_model { v.map(|v| &v.0) } else { m.map(|m| &m.0) });
                    if now.is_some_and(|now| now != &material.0) {
                        insert_material(&mut commands.entity(part), &material.0, view_model);
                    }
                }
                next.push(copy);
                continue;
            }
            let (Some(joint), Ok(root)) = (joint(), pieces.get(prop.entity)) else { continue };
            next.push(copy_prop(&mut commands, (prop.entity, *root.5, visible), on, joint, &view.layers, &children, &pieces, view_model));
        }
        for gone in old {
            commands.entity(gone.entity).try_despawn();
        }
        body.bypass_change_detection().props = next;
    }
}

/// A prop's own small joints and its meshes again, under `joint`. Its light slot is left out.
#[allow(clippy::too_many_arguments)]
fn copy_prop(
    commands: &mut Commands,
    (source, at, visible): (Entity, Transform, Visibility),
    on: Entity,
    joint: Entity,
    layers: &RenderLayers,
    children: &Query<&Children>,
    pieces: &Query<Piece<'_>>,
    view_model: bool,
) -> ArmsProp {
    let entity = commands.spawn((Name::new("held in view"), at, visible, ChildOf(joint))).id();
    let own: Vec<Entity> = children.get(source).map(|c| c.iter().collect()).unwrap_or_default();
    let mut parts: Vec<(Entity, Entity)> = Vec::new();
    for &piece in &own {
        // Meshes and joints; a light, and what a host hung on the prop, stay the character's.
        let Ok((mesh, _, _, _, light, at)) = pieces.get(piece) else { continue };
        let skins = || own.iter().filter_map(|&e| pieces.get(e).ok()?.2).any(|s| s.joints.contains(&piece));
        if light || (mesh.is_none() && !skins()) {
            continue;
        }
        parts.push((piece, commands.spawn((*at, Visibility::Inherited, ChildOf(entity))).id()));
    }
    for &(from, to) in &parts {
        let Ok((Some(mesh), material, skin, aabb, ..)) = pieces.get(from) else { continue };
        let mut e = commands.entity(to);
        e.try_insert((mesh.clone(), only_seen(layers)));
        if let Some(material) = material {
            insert_material(&mut e, &material.0, view_model);
        }
        if let Some(skin) = skin {
            let twin = |j: &Entity| parts.iter().find(|(s, _)| s == j).map_or(entity, |&(_, t)| t);
            e.try_insert((SkinnedMesh { inverse_bindposes: skin.inverse_bindposes.clone(), joints: skin.joints.iter().map(twin).collect() }, NoAutoAabb));
        }
        if let Some(aabb) = aabb {
            e.try_insert(*aabb);
        }
    }
    ArmsProp { source, entity, on, parts }
}

/// The joint of `body` each joint of `arms` takes its place from, by name (any case).
pub fn match_joints(body: &Skeleton, arms: &Skeleton) -> Vec<Option<usize>> {
    arms.names().iter().map(|name| body.find(name).or_else(|| body.names().iter().position(|n| n.eq_ignore_ascii_case(name)))).collect()
}

/// `drawn` (the body's joints in model space) on the arms' skeleton, as local transforms in `out`,
/// with `trail` on top. A joint the body lacks is at rest on what it hangs on.
pub fn carry_pose(drawn: &[Affine3A], arms: &Skeleton, matched: &[Option<usize>], trail: &ArmsTrail, out: &mut Vec<Transform>) {
    out.clear();
    // Model space with the trail in it, and the trail's own part for what hangs on it.
    let mut model: Vec<(Affine3A, Option<Affine3A>)> = Vec::with_capacity(arms.len());
    for (j, rest) in arms.rest().iter().enumerate() {
        let (above, mut moved) = arms.parent(j).and_then(|p| model.get(p)).copied().unwrap_or((Affine3A::IDENTITY, None));
        let source = matched.get(j).copied().flatten();
        let at = match source.and_then(|s| Some((s, *drawn.get(s)?))) {
            Some((s, m)) => {
                if moved.is_none() && trail.roots.contains(&s) {
                    let pivot = Vec3::from(m.translation);
                    moved = Some(Affine3A::from_translation(pivot + trail.offset) * Affine3A::from_quat(trail.turn) * Affine3A::from_translation(-pivot));
                }
                moved.map_or(m, |t| t * m)
            }
            None => above * rest.to_affine(),
        };
        model.push((at, moved));
        out.push(Transform::from_matrix((above.inverse() * at).into()));
    }
}

/// The character's drawn pose, or their own clips', on the arms ([`ViewArmsSystems`]).
#[allow(clippy::type_complexity)] // a system's parameters
pub(crate) fn pose_arms(
    time: Res<Time>,
    mut arms: Query<(Entity, &ViewArms, &ArmsTrail, &ArmsClips, &mut ArmsBody)>,
    dressed: Query<&CharacterBody>,
    bodies: Query<(&Animator, &SkeletonBinding)>,
    mut transforms: Query<&mut Transform>,
    mut shown: Query<&mut Visibility, Without<ViewArms>>,
    (mut from, mut to): (Local<Vec<Affine3A>>, Local<Vec<Transform>>),
) {
    for (entity, view, trail, clips, mut body) in &mut arms {
        let body = body.bypass_change_detection();
        let Ok(character) = dressed.get(view.of) else { continue };
        let Ok((animator, binding)) = bodies.get(character.body) else { continue };
        let skeleton = &animator.asset.skeleton;
        if body.matched.as_ref().is_none_or(|(b, _)| *b != character.body) {
            body.matched = Some((character.body, match_joints(skeleton, &body.animation.skeleton)));
        }
        let Some((_, map)) = &body.matched else { continue };
        // The character's place and its body's (race height, a lean, a fall).
        if let (Ok(at), Ok(within)) = (transforms.get(view.of).copied(), transforms.get(character.body).copied())
            && let Ok(mut t) = transforms.get_mut(entity)
        {
            t.set_if_neq(at.mul_transform(within));
        }
        from.clear();
        for (j, &joint) in binding.joints.iter().enumerate() {
            let local = transforms.get(joint).map_or(Affine3A::IDENTITY, Transform::compute_affine);
            let parent = skeleton.parent(j).and_then(|p| from.get(p)).copied().unwrap_or(Affine3A::IDENTITY);
            from.push(parent * local);
        }
        carry_pose(&from, &body.animation.skeleton, map, trail, &mut to);
        let place = transforms.get(entity).copied().unwrap_or_default();
        body.motion.pose(clips, animator, trail, &place, time.delta_secs(), &mut to);
        for (&joint, &local) in body.binding.joints.iter().zip(to.iter()) {
            if let Ok(mut t) = transforms.get_mut(joint) {
                t.set_if_neq(local);
            }
        }
        for prop in &body.props {
            for (source, copy) in std::iter::once(&(prop.source, prop.entity)).chain(&prop.parts) {
                if let Ok(at) = transforms.get(*source).copied()
                    && let Ok(mut t) = transforms.get_mut(*copy)
                {
                    t.set_if_neq(at);
                }
            }
            // Hidden with its prop (no mount at this readiness).
            if let Ok(now) = shown.get(prop.source).copied()
                && let Ok(mut v) = shown.get_mut(prop.entity)
            {
                v.set_if_neq(now);
            }
        }
    }
}
