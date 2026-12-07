//! Procedural enter and exit of a pose slot (interaction.md "Using a slot", "Procedural enter"):
//! a slot whose enter or exit clip is missing is never refused for it. The step stands a
//! [`PoseBlendPath`] in for the missing clip's root track (the [`Posed`] slot source): the root
//! travels from the slot's stand pose (the shell's exit pose, [`crate::SeatSense::exit`]) onto the
//! slot frame over [`crate::SeatSense::blend_s`] seconds, smoothstep-eased, and back out the same
//! way. Presentation blends the loop pose in (and out) over the same time
//! ([`crate::WarpOutput::blend`]). A baked clip, when the host has one, still wins: only a slot with
//! no root track is stood in for.
//!
//! Canonical technique: motion correction spread over a transition so a few clips (here none)
//! cover every approach (Shroff, Game AI Pro 2 ch. 36), the same alignment UE's Motion Warping
//! applies to an enter montage, with the approach walking to the slot's entry point first
//! (UE Smart Objects, Bethesda furniture entry points).

use glam::Quat;
use serde::{Deserialize, Serialize};
use sf_anim::{RootPath, RootPose};

use crate::ids::SlotKey;
use crate::rule::{Owner, RuleSet, WarpTarget};
use crate::step::SeatSense;
use crate::windows::{SlotInfo, SlotSource};

/// The stand pose in the slot frame: where [`SeatSense::exit`] is seen from [`SeatSense::enter`]
/// (both are relative to the same feet, so this does not change as the body moves).
#[must_use]
pub fn stand_in_slot(seat: &SeatSense) -> RootPose {
    let (e, x) = (seat.enter, seat.exit);
    RootPose::new(Quat::from_rotation_y(-e.yaw) * (x.position - e.position), x.yaw - e.yaw)
}

/// A root track that eases (smoothstep) from the identity to `travel` over `duration` seconds:
/// the procedural stand-in for a pose slot's missing enter or exit clip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PoseBlendPath {
    /// The whole root travel, in the path's start frame.
    pub travel: RootPose,
    /// Seconds, > 0.
    pub duration: f32,
}

impl PoseBlendPath {
    /// The enter: from the stand pose onto the slot frame (`stand`'s inverse).
    #[must_use]
    pub fn enter(stand: RootPose, duration: f32) -> Self {
        let yaw = -stand.yaw;
        Self { travel: RootPose::new(-(Quat::from_rotation_y(yaw) * stand.position), yaw), duration }
    }

    /// The exit: from the slot frame onto the stand pose.
    #[must_use]
    pub fn exit(stand: RootPose, duration: f32) -> Self {
        Self { travel: stand, duration }
    }
}

impl RootPath for PoseBlendPath {
    fn duration(&self) -> f32 {
        self.duration
    }

    fn root_at(&self, t: f32) -> RootPose {
        let u = if self.duration > 1e-6 { (t / self.duration).clamp(0.0, 1.0) } else { 1.0 };
        let k = u * u * (3.0 - 2.0 * u);
        RootPose::new(self.travel.position * k, self.travel.yaw * k)
    }
}

/// What the host shows during a procedural part ([`crate::WarpOutput::blend`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoseBlend {
    /// The rule slot whose clip blends in over the part (the enter: the loop the move exits to);
    /// `None`: blend the slot's pose out to locomotion (the exit).
    pub show: Option<SlotKey>,
    /// The part's length, seconds: the blend time.
    pub secs: f32,
}

/// The slot keys of the pose warps (rules owned by `Warp` onto [`WarpTarget::Slot`] or
/// [`WarpTarget::SlotExit`]), with whether each is the enter; compiled once by the rule set.
pub(crate) fn pose_slots(rules: &RuleSet) -> Vec<(SlotKey, bool)> {
    let mut out = Vec::new();
    for r in rules.iter() {
        if let Owner::Warp { target: t @ (WarpTarget::Slot | WarpTarget::SlotExit), .. } = r.rule.owner {
            out.extend(r.slots.iter().map(|k| (*k, t == WarpTarget::Slot)));
        }
    }
    out
}

/// The step's slot source while a pose slot is sensed or held: `base`, with every pose warp slot
/// that has no root track answered by a [`PoseBlendPath`] of `blend_s` (module docs). No
/// allocation: the rule set holds the key list.
pub(crate) struct Posed<'a> {
    base: &'a dyn SlotSource,
    keys: &'a [(SlotKey, bool)],
    info: SlotInfo,
    enter: PoseBlendPath,
    exit: PoseBlendPath,
    on: bool,
}

impl<'a> Posed<'a> {
    /// `stand`: the stand pose in the slot frame and the blend seconds (none, or a blend of 0:
    /// `base` as it is).
    pub(crate) fn new(base: &'a dyn SlotSource, keys: &'a [(SlotKey, bool)], stand: Option<(RootPose, f32)>) -> Self {
        let (pose, secs) = stand.filter(|(_, s)| s.is_finite() && *s > 0.0).unwrap_or((RootPose::default(), 0.0));
        Self {
            base,
            keys,
            info: SlotInfo::once(secs),
            enter: PoseBlendPath::enter(pose, secs),
            exit: PoseBlendPath::exit(pose, secs),
            on: secs > 0.0,
        }
    }

    /// The stand-in for `key`, when it is a pose warp slot the base has no root track for.
    pub(crate) fn stand_in(&self, key: SlotKey) -> Option<&PoseBlendPath> {
        if !self.on || self.base.root(key).is_some() {
            return None;
        }
        let &(_, enter) = self.keys.iter().find(|(k, _)| *k == key)?;
        Some(if enter { &self.enter } else { &self.exit })
    }
}

impl SlotSource for Posed<'_> {
    fn slot(&self, key: SlotKey) -> Option<&SlotInfo> {
        if self.stand_in(key).is_some() { Some(&self.info) } else { self.base.slot(key) }
    }

    fn root(&self, key: SlotKey) -> Option<&dyn RootPath> {
        match self.stand_in(key) {
            Some(path) => Some(path),
            None => self.base.root(key),
        }
    }
}
