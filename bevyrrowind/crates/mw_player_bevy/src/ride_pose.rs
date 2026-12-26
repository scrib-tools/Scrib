//! How the player's body sits on a mount (superfargoth `mounts.md`, "The rider sits"): the clip its kind names (`sits`), looped
//! in the graph's `full` slot, the hips on the saddle, the hands on the reins, the feet in the stirrups.
//!
//! - The body that moves stays where the ride put it, its feet a standing leg under the saddle, so the camera does not change.
//!   Only the drawn body is lifted, until the hips of its last pose are at the saddle: any sitting clip fits, whatever its seat.
//! - The hands go through [`crate::grip`], which has the arms; the feet's targets are written here. They ease in and out over
//!   `mounts.sit_blend_s`. A graph without the feet's targets leaves the legs in the clip.
//! - A move that plays in the slot (a hit) wins; only our own montage is stopped. No such clip: it stands, logged once.

use std::collections::BTreeSet;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_math::prelude::*;
use bevy_time::prelude::*;
use bevy_transform::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_graphs::names::{ik, params, slots};
use sf_action_bevy::ActionBody;
use sf_anim::RootMotionMode;
use sf_anim_bevy::Animator;
use sf_anim_graph::slot::LOOP_FOREVER;
use sf_anim_graph::{IkTarget, MontageClip, MontageId, Op, SlotId, SlotRequest};
use sf_mount_bevy::sf_mount::saddle::{Holds, holds};
use sf_mount_bevy::{Mount, MountSettings, RidePhase, Riding};

use crate::avatar::PlayerFeed;

const FEET: [(&str, &str); 2] = [(ik::FOOT_L, params::FOOT_IK_L), (ik::FOOT_R, params::FOOT_IK_R)];

/// Clips no body had, logged once each.
#[derive(Resource, Default, Debug)]
pub(crate) struct NoSeat(BTreeSet<String>);

/// How the player's body sits now.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct RidePose {
    playing: Option<(SlotId, MontageId)>,
    /// How far it is in the saddle, 0..1.
    share: f32,
    /// What it holds, until it has let go.
    holds: Option<Holds>,
    /// The drawn body over the one that moves, m.
    lift: Vec3,
}

impl RidePose {
    /// Where hand `i` (left, right) holds the reins, in the drawn body's space before its scale, and how firmly.
    pub(crate) fn hand(&self, i: usize) -> Option<(Vec3, f32)> {
        self.holds.filter(|_| self.share > 0.0).map(|h| (h.hands[i] - self.lift, self.share))
    }
}

/// The middle between the tops of the legs in the last pose, before the body's scale.
fn hips(a: &Animator) -> Option<Vec3> {
    let top = |slot: &str| {
        let k = a.asset.graph.ik_target(slot)?;
        let limb = a.asset.graph.ops.iter().find_map(|e| match &e.op {
            Op::LimbIk { limb, target, .. } if usize::from(*target) == k => limb.solved().first(),
            _ => None,
        })?;
        Some(a.output.model.translation(usize::from(*limb)))
    };
    let (left, right) = (top(ik::FOOT_L)?, top(ik::FOOT_R)?);
    a.output.posed.then_some(0.5 * (left + right))
}

type Bodies<'a> = (&'a mut PlayerFeed, &'a mut RidePose, &'a ActionBody, Option<&'a Riding>);

/// Starts, holds and ends the sitting (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn run(
    (time, settings): (Res<Time>, Option<Res<MountSettings>>),
    mounts: Query<&Mount>,
    mut missing: ResMut<NoSeat>,
    mut bodies: Query<Bodies, With<PlayerBody>>,
    mut animators: Query<(&mut Animator, &mut Transform), Without<PlayerBody>>,
) {
    let Some(settings) = settings else { return };
    for (mut feed, mut pose, body, riding) in &mut bodies {
        if riding.is_none() && pose.holds.is_none() {
            continue;
        }
        let Some((mut a, mut drawn)) = feed.animator.and_then(|e| animators.get_mut(e).ok()) else { continue };
        let a = &mut *a;
        let asset = a.asset.clone();
        if pose.playing.is_some_and(|(slot, id)| a.instance.montage(slot).is_none_or(|m| m.id != id)) {
            pose.playing = None;
        }
        // Getting off it stands up on the way down.
        let kind = riding.filter(|r| !matches!(r.phase, RidePhase::Off { .. })).and_then(|r| mounts.get(r.mount).ok()).map(|m| &m.kind).filter(|k| !k.sits.is_empty());
        let clip = kind.and_then(|k| {
            let clip = asset.graph.slot_clip(&k.sits);
            if clip.is_none() && missing.0.insert(k.sits.clone()) {
                bevy_log::warn!("mount \"{}\": the player's body has no clip \"{}\" (animation/sources.ron, then a bake): it stands in the saddle", k.name, k.sits);
            }
            clip
        });
        if let Some((k, clip)) = kind.zip(clip) {
            pose.holds = Some(holds(k, settings.hips * body.params.height, settings.hands_apart_m));
            if pose.playing.is_none()
                && let Some(slot) = asset.graph.slot(slots::FULL).filter(|s| a.instance.montage(*s).is_none())
            {
                let blend = settings.sit_blend_s;
                let req = SlotRequest { root_motion: RootMotionMode::Ignore, loops: LOOP_FOREVER, blend_in: blend, blend_out: blend, ..SlotRequest::new(MontageClip::Bound(clip)) };
                match a.instance.play_slot(&asset.binding(), slot, req) {
                    Ok(id) => pose.playing = Some((slot, id)),
                    Err(e) => bevy_log::warn_once!("mount: {} did not start ({e})", k.sits),
                }
            }
        } else if let Some((slot, _)) = pose.playing.take() {
            a.instance.stop_slot(&asset.binding(), slot, settings.sit_blend_s);
        }
        let step = if settings.sit_blend_s > 0.0 { time.delta_secs() / settings.sit_blend_s } else { 1.0 };
        pose.share = (pose.share + if pose.playing.is_some() { step } else { -step }).clamp(0.0, 1.0);
        if pose.share <= 0.0 && pose.playing.is_none() {
            pose.holds = None;
        }
        let scale = drawn.scale;
        pose.lift = pose.holds.zip(hips(a)).map_or(Vec3::ZERO, |(h, hips)| (h.hips - hips * scale) * pose.share);
        drawn.translation = pose.lift;
        feed.riding = pose.playing.is_some();
        for (i, (slot, weight)) in FEET.into_iter().enumerate() {
            let at = pose.holds.map(|h| (h.feet[i] - pose.lift) * scale.recip());
            if let Some(target) = asset.graph.ik_target(slot).and_then(|k| a.drive.ik_targets.get_mut(k)) {
                *target = at.map(|position| IkTarget { position, rotation: None });
            }
            a.set_float(weight, if at.is_some() { pose.share } else { 0.0 });
        }
    }
}

pub(crate) fn add(app: &mut App) {
    app.init_resource::<NoSeat>().register_required_components::<PlayerBody, RidePose>().add_systems(
        PostUpdate,
        run.after(crate::avatar::feed::<sf_physics_bevy::Physics>).before(crate::grip::feed).in_set(sf_anim_bevy::AnimSystems::Probe),
    );
}

#[cfg(test)]
#[path = "tests_ride_pose.rs"]
mod tests;
