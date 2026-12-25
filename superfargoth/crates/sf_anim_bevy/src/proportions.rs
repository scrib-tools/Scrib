//! A person of other proportions on a shared skeleton (`docs/specs/human-rig.md`): the graph poses the skeleton the clips are made
//! for, and before the bones are written its pose becomes this person's ([`sf_anim::Proportions`]). Costs nothing without one.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use sf_anim::Proportions;

use crate::Animator;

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
