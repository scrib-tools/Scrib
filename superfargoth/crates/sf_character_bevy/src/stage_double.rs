//! The stage's double: a staged character that moves on its own, whatever its body in the world does (a menu's living
//! idle while the game is paused).
//!
//! With [`StageDouble`] beside [`OnStage`] on the root, the stage's copies follow a second rig: the same skeleton and
//! graph with an `Animator`, a cloth and a pose of its own (`sf_anim_bevy` `AnimPreview`: no events, no root motion). The
//! body in the world, its shadow and what hangs on its bones never move for it, so there is nothing to put back when the
//! stage goes. What the character wears and holds is not built twice: each copy shares its part's mesh and material, and
//! every entity between a joint and a part (a held thing, its own joints) has a twin that repeats its place. With a
//! [`StageReadiness`] a held thing's twin is at its mount of that readiness instead.
//!
//! The host drives the double's graph parameters through [`StageDouble::body`].

use std::collections::HashMap;
use std::sync::Arc;

use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use bevy_mesh::skinning::SkinnedMesh;
use bevy_transform::components::Transform;
use sf_anim_bevy::{AnimAsset, AnimLod, AnimPreview, AnimTier, Animator, SkeletonBinding, spawn_rig};

use crate::cloth::{ClothJoint, ClothPending, rest_transform};
use crate::{CharacterBody, HeldProps, OnStage, OutfitAssets, StageReadiness};

/// On a character's root, beside [`OnStage`]: the copies follow a double of the body. Goes with [`OnStage`]; taken off
/// alone, the copies follow the body in the world again.
#[derive(Component, Default)]
pub struct StageDouble(pub(crate) Option<Double>);

impl StageDouble {
    /// The double's body: its `Animator` and `SkeletonBinding`, in the place of [`CharacterBody::body`]. `None` until the
    /// character has a body.
    #[must_use]
    pub fn body(&self) -> Option<Entity> {
        self.0.as_ref().map(|d| d.body)
    }
}

/// A twin that repeats the place of an entity on the world's body.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct Twin;

pub(crate) struct Double {
    body: Entity,
    /// The character's root and the body it doubles.
    root: Entity,
    of: Entity,
    animation: Arc<AnimAsset>,
    /// The outfit whose cloth it has.
    outfit: Option<Arc<OutfitAssets>>,
    cloth: Vec<Entity>,
    /// Entities of the world's body to the double's: joints, cloth, then the parts and what is between.
    twins: HashMap<Entity, Entity>,
    /// The sources in `twins` whose twin has [`Twin`].
    followed: Vec<Entity>,
    /// The held things that the stage's own readiness shows, and their mounts then (on the world's joints).
    mounts: HashMap<Entity, (Entity, Transform)>,
}

pub(crate) type Parents<'w, 's> = Query<'w, 's, &'static ChildOf>;
pub(crate) type Places<'w, 's> = Query<'w, 's, &'static Transform, Without<Twin>>;

impl Double {
    /// What `source` hangs on and where, as the stage shows it.
    fn place(&self, source: Entity, parents: &Parents, places: &Places) -> Option<(Entity, Transform)> {
        let there = || Some((parents.get(source).ok()?.parent(), *places.get(source).ok()?));
        self.mounts.get(&source).copied().or_else(there)
    }

    /// The twin of `source`, made on first use with its parents' up to a joint. `None` for what is not on the character.
    fn twin(&mut self, commands: &mut Commands, source: Entity, parents: &Parents, places: &Places) -> Option<Entity> {
        if source == self.of {
            return Some(self.body);
        }
        if source == self.root {
            return Some(self.root);
        }
        if let Some(&twin) = self.twins.get(&source) {
            return Some(twin);
        }
        let (parent, place) = self.place(source, parents, places)?;
        let parent = self.twin(commands, parent, parents, places)?;
        let twin = commands.spawn((Name::new("stage twin"), Twin, place, Visibility::Inherited, ChildOf(parent))).id();
        self.adopt(source, twin);
        Some(twin)
    }

    fn adopt(&mut self, source: Entity, twin: Entity) {
        self.twins.insert(source, twin);
        self.followed.push(source);
    }

    /// The copy standing for `part`, if it has one.
    pub(crate) fn copy(&self, part: Entity) -> Option<Entity> {
        self.twins.get(&part).copied()
    }

    /// Moves a new copy of `part` from its part to the double.
    pub(crate) fn take(&mut self, commands: &mut Commands, part: Entity, copy: Entity, skin: Option<&SkinnedMesh>, parents: &Parents, places: &Places) {
        let place = places.get(part).copied().unwrap_or_default();
        let parent = parents.get(part).ok().and_then(|p| self.twin(commands, p.parent(), parents, places)).unwrap_or(self.body);
        commands.entity(copy).insert((Twin, place, ChildOf(parent)));
        self.adopt(part, copy);
        if let Some(skin) = skin {
            self.dress(commands, copy, skin, parents, places);
        }
    }

    /// `skin` on the double's joints.
    pub(crate) fn dress(&mut self, commands: &mut Commands, copy: Entity, skin: &SkinnedMesh, parents: &Parents, places: &Places) {
        let joints = skin.joints.iter().map(|&j| self.twin(commands, j, parents, places).unwrap_or(j)).collect();
        commands.entity(copy).try_insert(SkinnedMesh { inverse_bindposes: skin.inverse_bindposes.clone(), joints });
    }

    fn strike(&self, commands: &mut Commands) {
        commands.entity(self.body).try_despawn();
        for twin in self.followed.iter().filter_map(|s| self.twins.get(s)) {
            commands.entity(*twin).try_despawn();
        }
    }
}

/// A [`StageDouble`] that goes takes its body and the copies on it along.
pub(crate) fn strike_double(gone: On<Remove<StageDouble>>, mut commands: Commands, doubles: Query<&StageDouble>) {
    if let Ok(StageDouble(Some(double))) = doubles.get(gone.entity) {
        double.strike(&mut commands);
    }
}

type Doubled<'a> = (Entity, &'a CharacterBody, &'a mut StageDouble, Option<&'a StageReadiness>, Option<&'a HeldProps>);

/// Every staged character that wants a double has one of its present body, with its present cloth.
pub(crate) fn build_doubles(
    mut commands: Commands,
    mut roots: Query<Doubled, With<OnStage>>,
    bodies: Query<(&Animator, &SkeletonBinding, &Transform), Without<AnimPreview>>,
    cloth: Query<&ClothJoint>,
) {
    for (root, dressed, mut double, readiness, props) in &mut roots {
        let Ok((animator, binding, place)) = bodies.get(dressed.body) else { continue };
        let current = |d: &Double| d.of == dressed.body && Arc::ptr_eq(&d.animation, &animator.asset);
        if !double.0.as_ref().is_some_and(current) {
            if let Some(old) = double.0.take() {
                old.strike(&mut commands);
            }
            double.0 = Some(spawn_double(&mut commands, root, dressed.body, animator, binding, place));
        }
        let Some(d) = &mut double.bypass_change_detection().0 else { continue };
        d.mounts.clear();
        if let (Some(readiness), Some(props)) = (readiness, props) {
            d.mounts.extend(props.props.iter().filter_map(|p| Some((p.entity, p.at(readiness.0)?))));
        }
        if d.outfit.as_ref().is_some_and(|o| Arc::ptr_eq(o, &dressed.outfit)) {
            continue;
        }
        for joint in d.cloth.drain(..) {
            commands.entity(joint).try_despawn();
        }
        for &source in &dressed.cloth_joints {
            let Ok(joint) = cloth.get(source) else { continue };
            let at = dressed.outfit.cloth.get(usize::from(joint.cloth)).map(|b| rest_transform(b, usize::from(joint.particle))).unwrap_or_default();
            let twin = commands.spawn((ClothJoint { body: d.body, ..*joint }, at, ChildOf(d.body))).id();
            d.twins.insert(source, twin);
            d.cloth.push(twin);
        }
        commands.entity(d.body).try_insert(ClothPending(dressed.outfit.cloth.clone()));
        d.outfit = Some(Arc::clone(&dressed.outfit));
    }
}

fn spawn_double(commands: &mut Commands, root: Entity, of: Entity, world: &Animator, binding: &SkeletonBinding, place: &Transform) -> Double {
    // Its size, not its place: a body in the world can lean, sink or lie.
    let body = commands.spawn((Name::new("stage double"), AnimPreview, Transform::from_scale(place.scale), Visibility::Inherited, ChildOf(root))).id();
    let animation = Arc::clone(&world.asset);
    let rig = spawn_rig(commands, body, &animation.skeleton);
    for &joint in &rig.joints {
        commands.entity(joint).try_insert(Visibility::Inherited);
    }
    let mut lod = AnimLod::new(animation.rest_height() * place.scale.y);
    lod.forced = Some(AnimTier::A0);
    commands.entity(body).try_insert((Animator::new(Arc::clone(&animation)), lod));
    let twins = binding.joints.iter().copied().zip(rig.joints.iter().copied()).collect();
    Double { body, root, of, animation, outfit: None, cloth: Vec::new(), twins, followed: Vec::new(), mounts: HashMap::new() }
}

/// The twins repeat their sources' places and parents; those of things that are gone go.
pub(crate) fn follow_sources(
    mut commands: Commands,
    mut roots: Query<&mut StageDouble>,
    parents: Parents,
    places: Places,
    mut twins: Query<(&mut Transform, &ChildOf), With<Twin>>,
) {
    for mut double in &mut roots {
        let Some(d) = &mut double.bypass_change_detection().0 else { continue };
        for source in std::mem::take(&mut d.followed) {
            let Some(&twin) = d.twins.get(&source) else { continue };
            // A mount outlives its thing by the frame it goes in.
            let Some((on, place)) = d.place(source, &parents, &places).filter(|_| places.contains(source)) else {
                commands.entity(twin).try_despawn();
                d.twins.remove(&source);
                continue;
            };
            d.followed.push(source);
            // Made this frame: it has its place already.
            let Ok((mut at, parent)) = twins.get_mut(twin) else { continue };
            at.set_if_neq(place);
            let now = d.twin(&mut commands, on, &parents, &places);
            if let Some(now) = now.filter(|&p| p != parent.parent()) {
                commands.entity(twin).try_insert(ChildOf(now));
            }
        }
    }
}
