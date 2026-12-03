//! The host side of object use on an animated body (superfargoth `interaction-object-use.md` "Runtime",
//! `interaction-carry.md` "One link, two presentations"; IN35 player, IN9 NPC): what the shell's runtime
//! (`sf_interaction_bevy::object_use`) needs from a drawn character and what it gives back.
//!
//! - **Use space.** The runtime's frames ([`HolderBones`], `StartUse::prop_world`, `UseProp::world`, the IK
//!   targets of `UseHands`) are `f32` frames relative to the holder's [`UseSpace::origin`], a world point fixed
//!   when the use starts (the prop's position), so precision never depends on where in the world it runs.
//! - **Bones** ([`sample_bones`]): the hand bones and the body-point bones of the skeleton family's
//!   `sf.anim.hand_frame`, from the animator's last model pose drawn at the body's frame. Sampled in `Update`,
//!   they are the last drawn frame's, so the IK targets the runtime derives are turned back into character space
//!   with that same frame ([`UseSpace::sampled`]): a target stays where it was **on the body**, and the body's
//!   own move between frames never drags the hand.
//! - **The prop in the hand** ([`prop_pose`]): an `InHand` prop rides this frame's hand bone (read after the
//!   graph evaluated, so the drawn prop and the drawn hand agree to the frame); a resting or tracked prop is
//!   placed at its use-space pose.
//! - **Clock** ([`use_clip`]): the use's clip family is a clip of the body's graph (`slot_clips`, by name); its
//!   events are the marks. No clip: the runtime warns once and attaches at once (never a silent fallback).
//! - **Fingers** ([`finger_overrides`]): each hand's pose name and weight from `UseHands`, resolved on the
//!   body's skeleton through the `sf.anim.hand_pose` records into `PoseOverride` joints (the post-pose finger
//!   step, `sf_anim_bevy::pose_override`).

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use sf_anim_bevy::{Animator, JointOverride};
use sf_controller::CharacterFrame;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::object_use::{LEFT, RIGHT};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::sf_interaction::object_use::{HandFrame, ObjectUseTable};
use sf_interaction_bevy::sf_interaction::use_run::UseTimeline;
use sf_interaction_bevy::{HandPoseMiss, HolderBones, PropPlacement, UseHands, UseProp, hand_pose_rotations, use_timeline};

/// The skeleton family of the pack's humanoid bodies (`sf.anim.hand_frame` record id in the base mod's
/// `object_use.ron`): a data name, as [`crate::slot_use::NPC_USER_TAG`].
pub const HUMANOID_FAMILY: &str = "humanoid";

/// Where a holder's use frames are anchored and the frame its bones were last sampled in (module docs).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct UseSpace {
    pub origin: WorldPos,
    /// The body's drawn frame and scale at the last [`sample_bones`].
    pub sampled: Option<(CharacterFrame, Vec3)>,
}

impl UseSpace {
    #[must_use]
    pub fn new(origin: WorldPos) -> Self {
        Self { origin, sampled: None }
    }

    /// A use-space frame in the world.
    #[must_use]
    pub fn to_world(&self, f: &Frame) -> WorldTransform {
        WorldTransform { pos: self.origin.offset(f.translation), rotation: f.rotation, scale: Vec3::ONE }
    }

    /// A world pose in use space.
    #[must_use]
    pub fn from_world(&self, w: &WorldTransform) -> Frame {
        Frame { translation: self.origin.delta(w.pos).as_vec3(), rotation: w.rotation }
    }

    /// A use-space IK target in the character space it was sampled in (metres, before the feed divides by the
    /// body's scale as for its other targets; rotation in model space).
    #[must_use]
    pub fn to_character(&self, f: &Frame) -> Option<(Vec3, Quat)> {
        let (frame, _) = self.sampled?;
        let local = frame.to_local(self.origin.offset(f.translation));
        Some((local, (frame.rotation().inverse() * f.rotation).normalize()))
    }
}

/// A joint of the animator's model pose drawn at `frame` (`scale`: the body's), in world.
#[must_use]
pub fn joint_world(animator: &Animator, joint: usize, frame: &CharacterFrame, scale: Vec3) -> Option<WorldTransform> {
    let model = &animator.output.model;
    if joint >= model.mats.len() {
        return None;
    }
    let rotation = (frame.rotation() * model.rotation(joint)).normalize();
    Some(WorldTransform { pos: frame.to_world(model.translation(joint) * scale), rotation, scale: Vec3::ONE })
}

/// The hand bones and body-point bones of `hands` (the family's hand frame) from the animator's last model
/// pose, in use space; records the frame in `space`. False (nothing written) before the first pose.
pub fn sample_bones(animator: &Animator, hands: &HandFrame, frame: CharacterFrame, scale: Vec3, space: &mut UseSpace, out: &mut HolderBones) -> bool {
    if !animator.posed() || animator.output.model.mats.is_empty() {
        return false;
    }
    let skeleton = &animator.asset.skeleton;
    let names = hands.bones.iter().chain(hands.points.values().map(|(bone, _)| bone));
    for name in names {
        let Some(w) = skeleton.find(name).and_then(|j| joint_world(animator, j, &frame, scale)) else { continue };
        out.0.insert(name.clone(), space.from_world(&w));
    }
    space.sampled = Some((frame, scale));
    true
}

/// The world pose of a prop in use this frame: on the hand bone's current pose for `InHand`, else its
/// use-space pose.
#[must_use]
pub fn prop_pose(prop: &UseProp, animator: &Animator, hands: &HandFrame, frame: &CharacterFrame, scale: Vec3, space: &UseSpace) -> WorldTransform {
    if let PropPlacement::InHand { side, offset } = prop.placement
        && let Some(hand) = animator.asset.skeleton.find(&hands.bones[side]).and_then(|j| joint_world(animator, j, frame, scale))
    {
        let rotation = (hand.rotation * offset.rotation).normalize();
        return WorldTransform { pos: hand.pos.offset(hand.rotation * offset.translation), rotation, scale: Vec3::ONE };
    }
    space.to_world(&prop.world)
}

/// A use clip of the body's graph: its clip slot, marks and loop.
#[derive(Clone, Debug, PartialEq)]
pub struct UseClip {
    pub clip: u16,
    pub timeline: Arc<UseTimeline>,
    /// The clip's looping section (a carry's hold loop), seconds.
    pub loop_range: Option<(f32, f32)>,
}

impl UseClip {
    /// The clip time `now` seconds after the use started: through to the end, then round the loop (a clip
    /// without one holds its last frame).
    #[must_use]
    pub fn time(&self, now: f32) -> f32 {
        let end = self.timeline.duration;
        match self.loop_range {
            Some((a, b)) if b - a > 1e-4 && now > b => a + (now - a).rem_euclid(b - a),
            _ => now.min((end - 1e-3).max(0.0)),
        }
    }
}

/// The graph's clip for clip family `family` (`use.carry.cup`), if it has one.
#[must_use]
pub fn use_clip(animator: &Animator, family: &str) -> Option<UseClip> {
    let clip = animator.asset.graph.slot_clip(family)?;
    let c = animator.asset.clips.get(usize::from(clip))?;
    Some(UseClip { clip, timeline: Arc::new(use_timeline(c.duration, &c.events)), loop_range: c.loop_range })
}

/// Per (pose, side): resolved joint targets, or why not (kept so a miss is logged once).
pub type FingerCache = HashMap<(String, usize), Result<Vec<(u16, Quat)>, HandPoseMiss>>;

/// The finger joints of both hands' poses in `hands` on the animator's skeleton, each at its pose weight;
/// misses (logged by the caller, once per cache entry) are returned the first time. The cache is per skeleton.
pub fn finger_overrides(
    table: &ObjectUseTable,
    family: &str,
    hands: &UseHands,
    animator: &Animator,
    cache: &mut FingerCache,
    out: &mut Vec<JointOverride>,
) -> Vec<(String, HandPoseMiss)> {
    out.clear();
    let mut misses = Vec::new();
    for side in [LEFT, RIGHT] {
        let Some((name, weight)) = &hands.pose[side] else { continue };
        let key = (name.clone(), side);
        let entry = cache.entry(key).or_insert_with(|| {
            let r = hand_pose_rotations(table, family, name, side, &animator.asset.skeleton);
            if let Err(e) = &r {
                misses.push((name.clone(), e.clone()));
            }
            r
        });
        if let Ok(joints) = entry {
            out.extend(joints.iter().map(|&(joint, rotation)| JointOverride { joint, rotation, weight: *weight }));
        }
    }
    misses
}

/// `a` toward `b` by `t` (0-1): position lerp, rotation slerp (the present blend).
#[must_use]
pub fn blend_pose(a: &WorldTransform, b: &WorldTransform, t: f32) -> WorldTransform {
    let t = t.clamp(0.0, 1.0);
    WorldTransform { pos: a.pos.offset(a.pos.delta(b.pos).as_vec3() * t), rotation: a.rotation.slerp(b.rotation, t).normalize(), scale: Vec3::ONE }
}
