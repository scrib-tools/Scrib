//! Joint rotations a host lays over the graph's pose, after Evaluate and before the bones are written: the
//! post-pose finger step of object use (interaction-object-use.md "Runtime", IN35). The graph has no finger
//! layer; a held prop's grip names a hand pose (`sf.anim.hand_pose` records), the host resolves it to local
//! joint rotations on this character's skeleton and blends them in by the grip's curl. Generic: any host may
//! override any joints this way (UE's `Transform (Modify) Bone` after the pose; Final IK's `FingerRig` weight).
//!
//! Only the local pose changes: [`sf_anim_graph::GraphOutput::model`] keeps the graph's pose for the overridden
//! joints and their children (finger joints are leaves of the hand; nothing reads their model pose), the drawn
//! bones take the override.

use bevy_ecs::prelude::*;
use bevy_math::Quat;
use sf_anim::LocalPose;

use crate::Animator;

/// One joint's local rotation target and weight (0: the graph's pose, 1: `rotation`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JointOverride {
    pub joint: u16,
    pub rotation: Quat,
    pub weight: f32,
}

/// The joints a host overrides on this [`Animator`] this frame (written before [`crate::AnimSystems::Apply`],
/// cleared by the host when it lets go).
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct PoseOverride {
    pub joints: Vec<JointOverride>,
}

/// Blends each posed character's overrides into its local pose (before `write_bones`).
pub(crate) fn apply_overrides(mut chars: Query<(&mut Animator, &PoseOverride)>) {
    for (mut animator, o) in &mut chars {
        if o.joints.is_empty() || !animator.output.posed {
            continue;
        }
        blend(&mut animator.output.pose, &o.joints);
    }
}

/// Each joint's local rotation slerped toward its target by its weight (clamped to 1); joints past the pose
/// and weights of 0 or less are skipped.
pub(crate) fn blend(pose: &mut LocalPose, joints: &[JointOverride]) {
    let len = pose.len();
    for j in joints {
        let i = usize::from(j.joint);
        if i >= len || j.weight <= 0.0 {
            continue;
        }
        let current = pose.get(i).rotation;
        pose.set_rotation(i, current.slerp(j.rotation, j.weight.min(1.0)).normalize());
    }
}
