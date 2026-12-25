//! A person of other proportions on a shared skeleton (`docs/specs/human-rig.md`): the graph poses the skeleton the clips are made
//! for, and before the bones are written its pose becomes this person's ([`sf_anim::Proportions`]). Costs nothing without one.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_transform::components::Transform;
use sf_anim::{Proportions, TwistShare};

use crate::{Animator, SkeletonBinding};

/// On the entity with the [`Animator`]. The entity's scale carries the person's size as a whole. Made for one skeleton: the host changes
/// both together.
#[derive(Component, Clone, Debug)]
pub struct BodyProportions(pub Arc<Proportions>);

/// After the hosts' overrides, before `write_bones`; the output's model pose becomes the person's too, for grips, eyes and volumes.
pub(crate) fn apply_proportions(mut chars: Query<(&mut Animator, &BodyProportions)>) {
    chars.par_iter_mut().for_each(|(mut animator, body)| {
        if !animator.posed {
            return;
        }
        let Animator { asset, output, .. } = &mut *animator;
        body.0.apply(&asset.skeleton, &mut output.pose, &mut output.model);
    });
}

/// Joints beside the skeleton that take a share of a limb's twist, on the entity with the [`Animator`]: [`spawn_twists`] puts it there.
/// Costs nothing without one.
#[derive(Component, Clone, Debug)]
pub struct BodyTwists {
    joints: Vec<(TwistShare, Entity)>,
}

impl BodyTwists {
    /// In the order they were given to [`spawn_twists`].
    pub fn entities(&self) -> impl Iterator<Item = Entity> + '_ {
        self.joints.iter().map(|(_, e)| *e)
    }
}

/// Spawns an entity for each of `joints` under the bone it follows and returns them in that order, for a skinned mesh's joints. They go
/// with the rig; who gives a body other ones despawns these first.
pub fn spawn_twists(commands: &mut Commands, character: Entity, rig: &SkeletonBinding, joints: &[(String, TwistShare)]) -> Vec<Entity> {
    let joints: Vec<(TwistShare, Entity)> = joints
        .iter()
        .map(|(name, share)| {
            let parent = rig.joints.get(share.parent).copied().unwrap_or(character);
            (*share, commands.spawn((Name::new(name.clone()), Transform::IDENTITY, ChildOf(parent))).id())
        })
        .collect();
    let entities = joints.iter().map(|(_, e)| *e).collect();
    commands.entity(character).try_insert(BodyTwists { joints });
    entities
}

/// After [`apply_proportions`]: reads the pose that is drawn.
pub(crate) fn write_twists(chars: Query<(&Animator, &BodyTwists)>, mut joints: Query<&mut Transform>) {
    for (animator, twists) in &chars {
        if !animator.posed {
            continue;
        }
        for (share, entity) in &twists.joints {
            let Ok(mut transform) = joints.get_mut(*entity) else { continue };
            let rotation = share.rotation(&animator.output.model);
            if transform.rotation != rotation {
                transform.rotation = rotation;
            }
        }
    }
}
