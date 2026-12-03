//! The player's third-person held prop (IN35; superfargoth `interaction-carry.md` "One link, two presentations",
//! `interaction-object-use.md` "Runtime"): the host of the object-use runtime on the player's drawn body. The
//! link itself (grab → `HeldProp`, which use runs, camera switches, ends) is `mw_interaction_bevy::held`; this
//! module feeds the runtime and draws what it says, through `mw_walkers_bevy::held_host` (shared with NPCs).
//!
//! - [`sample`] (`Update`, before the runtime's step): the hand and body-point bones of the last drawn pose
//!   into `HolderBones`, the use clip's marks and playhead into `UseClock`. The playhead is this host's clock
//!   from the use's start (looping the clip's loop section), so the clip and the marks never disagree.
//! - [`drive_clip`] (`PostUpdate`, Probe): the use clip plays in the graph's upper-body montage slot (or the
//!   full body, per the use's `layer`), driven by that playhead; none when the graph has no clip of the family
//!   (the runtime warns once; the prop attaches at once).
//! - [`place`] (`PostUpdate`, after Evaluate): the prop on this frame's hand bone (or its resting or tracked
//!   pose) into `HeldAttach`, which the physics carry rides kinematically, blended over
//!   `interact.carry.present_blend_s` from where the prop was drawn when it went onto the hand (the camera
//!   switch from first person, a grab off a table); the grips' finger poses into the animator's `PoseOverride`
//!   (the post-pose finger step). Hand IK targets go through [`crate::grip`].

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::Vec3;
use bevy_time::prelude::*;
use bevy_transform::prelude::*;
use sf_action_bevy::ActionBody;
use sf_anim::RootMotionMode;
use sf_anim_bevy::{Animator, JointOverride, PoseOverride};
use sf_anim_graph::slot::SlotId;
use sf_anim_graph::{MontageClip, SlotRequest};
use sf_controller::CharacterFrame;
use sf_controller_bevy::Mover;
use sf_coords::WorldTransform;
use sf_interaction_bevy::sf_interaction::object_use::UseLayer;
use sf_interaction_bevy::{ActiveUse, HolderBones, InteractionSettings, ObjectUseData, ObjectUser, UseClock, UseHands, UseProp};
use sf_physics_bevy::{HeldAttach, ItemPivot};
use sf_records::RecordId;

use mw_game_core::player::PlayerBody;
use mw_walkers_bevy::held_host::{FingerCache, UseClip, blend_pose, finger_overrides, prop_pose, sample_bones, use_clip};

use crate::avatar::PlayerFeed;

pub use mw_walkers_bevy::held_host::{HUMANOID_FAMILY, UseSpace};

/// Registers the host (the interaction shell's resources gate it: an app without the shell has no uses).
pub(crate) fn add(app: &mut bevy_app::App) {
    use sf_anim_bevy::AnimSystems;
    app.add_systems(bevy_app::Update, sample.before(sf_interaction_bevy::ObjectUseSystems::Step).run_if(shell))
        .add_systems(bevy_app::PostUpdate, drive_clip.after(crate::grip::feed).in_set(AnimSystems::Probe).run_if(shell))
        .add_systems(
            bevy_app::PostUpdate,
            place
                .after(AnimSystems::Evaluate)
                .before(AnimSystems::Apply)
                .before(sf_physics_bevy::PhysicsSystems::HeldPoses)
                .run_if(shell),
        );
}

/// Run condition: the interaction shell's object-use resources exist.
fn shell(data: Option<Res<ObjectUseData>>, settings: Option<Res<InteractionSettings>>) -> bool {
    data.is_some() && settings.is_some()
}

/// The per-body state of the host (inserted by the link with the use's other inputs).
#[derive(Component, Default)]
pub struct HeldHost {
    /// The use the clock runs for.
    use_id: Option<RecordId>,
    clip: Option<UseClip>,
    layer: UseLayer,
    /// Seconds since the use started.
    now: f32,
    /// The montage slot the clip plays in.
    playing: Option<SlotId>,
    /// The prop rides the hand pose ([`HeldAttach`] is `Some`).
    attached: bool,
    /// Present blend: where the prop was drawn when it went onto the hand, and seconds since.
    blend: Option<(WorldTransform, f32)>,
    fingers: FingerCache,
    overrides: Vec<JointOverride>,
    /// The animator's skeleton and the table generation the finger cache was resolved on (a rebind or a
    /// record reload resolves again).
    resolved_on: (usize, u64),
}

impl HeldHost {
    /// Whether the use clip is playing (tests).
    #[must_use]
    pub fn playing(&self) -> bool {
        self.playing.is_some()
    }
}

/// The body's drawn frame and scale (the avatar's feet and yaw; its animator's scale).
fn drawn(body: &ActionBody, t: &Transform, animator_t: Option<&Transform>) -> (CharacterFrame, Vec3) {
    (CharacterFrame::new(body.frame_origin.offset(t.translation), Mover::yaw_of(t.rotation)), animator_t.map_or(Vec3::ONE, |t| t.scale))
}

type SampleBody<'a> = (
    &'a ActionBody,
    &'a Transform,
    &'a PlayerFeed,
    &'a ObjectUser,
    &'a mut UseSpace,
    &'a mut HolderBones,
    &'a mut UseClock,
    &'a mut HeldHost,
    Option<&'a ActiveUse>,
);

/// Bones and clock in (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn sample(
    time: Res<Time>,
    data: Res<ObjectUseData>,
    mut bodies: Query<SampleBody, With<PlayerBody>>,
    animators: Query<(&Animator, Option<&Transform>)>,
) {
    let table = data.table().clone();
    for (body, t, feed, user, mut space, mut bones, mut clock, mut host, active) in &mut bodies {
        let Some((a, at)) = feed.animator.and_then(|e| animators.get(e).ok()) else { continue };
        let (frame, scale) = drawn(body, t, at);
        if let Some(hands) = table.frames.get(&user.skeleton) {
            sample_bones(a, hands, frame, scale, &mut space, &mut bones);
        }
        let Some(active) = active else {
            if host.use_id.take().is_some() {
                host.clip = None;
                host.now = 0.0;
                *clock = UseClock::default();
            }
            continue;
        };
        if host.use_id.as_ref() == Some(&active.use_id) {
            host.now += time.delta_secs();
        } else {
            let u = table.get(&active.use_id);
            host.use_id = Some(active.use_id.clone());
            host.clip = u.and_then(|u| use_clip(a, &u.clips.0));
            host.layer = u.map_or(UseLayer::Upper, |u| u.layer);
            host.now = 0.0;
            clock.timeline = host.clip.as_ref().map(|c| c.timeline.clone());
        }
        clock.now = host.clip.as_ref().map_or(host.now, |c| c.time(host.now));
    }
}

/// The use clip on the body's montage slot, driven by the host's playhead (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn drive_clip(
    settings: Res<InteractionSettings>,
    mut bodies: Query<(&PlayerFeed, &mut HeldHost, Has<ActiveUse>), With<PlayerBody>>,
    mut animators: Query<&mut Animator>,
) {
    let blend = settings.0.use_grip_blend_s;
    for (feed, mut host, active) in &mut bodies {
        let Some(mut a) = feed.animator.and_then(|e| animators.get_mut(e).ok()) else { continue };
        let asset = a.asset.clone();
        let wanted = host.clip.as_ref().filter(|_| active).map(|c| (c.clip, c.time(host.now)));
        match (wanted, host.playing) {
            (Some((clip, at)), None) => {
                let name = match host.layer {
                    UseLayer::Upper => mw_graphs::build::slots::UPPER,
                    UseLayer::Full => mw_graphs::build::slots::FULL,
                };
                let Some(slot) = asset.graph.slot(name) else {
                    warn_once!("held prop: the graph has no {name} montage slot");
                    continue;
                };
                let req = SlotRequest { root_motion: RootMotionMode::Progress, blend_in: blend, blend_out: blend, priority: 1, ..SlotRequest::new(MontageClip::Bound(clip)) };
                match a.instance.play_slot(&asset.binding(), slot, req) {
                    Ok(_) => {
                        a.instance.set_slot_progress(slot, at);
                        host.playing = Some(slot);
                    }
                    Err(e) => warn!("held prop: the use clip did not start ({e})"),
                }
            }
            (Some((_, at)), Some(slot)) => a.instance.set_slot_progress(slot, at),
            (None, Some(slot)) => {
                a.instance.stop_slot(&asset.binding(), slot, blend);
                host.playing = None;
            }
            (None, None) => {}
        }
    }
}

type PlaceBody<'a> = (
    &'a ActionBody,
    &'a Transform,
    &'a PlayerFeed,
    &'a ObjectUser,
    &'a UseSpace,
    Option<&'a ActiveUse>,
    Option<&'a UseHands>,
    &'a mut HeldAttach,
    &'a mut HeldHost,
);

/// The prop onto the hand and the fingers onto the grip (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn place(
    mut commands: Commands,
    time: Res<Time>,
    data: Res<ObjectUseData>,
    settings: Res<InteractionSettings>,
    mut bodies: Query<PlaceBody, With<PlayerBody>>,
    props: Query<&UseProp>,
    pivots: Query<(&ItemPivot, &Transform)>,
    animators: Query<(&Animator, Option<&Transform>)>,
    mut overrides: Query<&mut PoseOverride>,
) {
    let table = data.table().clone();
    let blend_s = settings.0.carry_present_blend_s;
    let dt = time.delta_secs();
    for (body, t, feed, user, space, active, hands, mut attach, mut host) in &mut bodies {
        let Some(animator_e) = feed.animator else { continue };
        let Ok((a, at)) = animators.get(animator_e) else { continue };
        let (frame, scale) = drawn(body, t, at);
        let family = table.frames.get(&user.skeleton);
        let target = active
            .zip(family)
            .and_then(|(active, hands)| props.get(active.prop).ok().map(|p| (active.prop, prop_pose(p, a, hands, &frame, scale, space))));
        match target {
            Some((prop, pose)) => {
                if !host.attached {
                    host.attached = true;
                    let drawn_prop = pivots.get(prop).ok().map(|(p, pt)| WorldTransform { pos: p.origin.offset(pt.translation), rotation: pt.rotation, scale: Vec3::ONE });
                    host.blend = drawn_prop.map(|from| (from, 0.0));
                }
                let mut shown = pose;
                if let Some((from, t)) = host.blend.as_mut() {
                    *t += dt;
                    let s = if blend_s <= 0.0 { 1.0 } else { *t / blend_s };
                    shown = blend_pose(from, &pose, s);
                    if s >= 1.0 {
                        host.blend = None;
                    }
                }
                attach.set_if_neq(HeldAttach(Some(shown)));
            }
            None if host.attached => {
                host.attached = false;
                host.blend = None;
                attach.set_if_neq(HeldAttach(None));
            }
            None => {}
        }
        // Fingers: each grip's pose at its weight, after the graph's pose.
        let resolved_on = (std::sync::Arc::as_ptr(&a.asset.skeleton).addr(), data.generation());
        if host.resolved_on != resolved_on {
            host.resolved_on = resolved_on;
            host.fingers.clear();
        }
        let host = &mut *host;
        match (active, hands) {
            (Some(_), Some(hands)) => {
                for (pose, miss) in finger_overrides(&table, &user.skeleton, hands, a, &mut host.fingers, &mut host.overrides) {
                    warn!("held prop: hand pose {pose:?} not laid on the fingers ({miss:?})");
                }
            }
            _ => host.overrides.clear(),
        }
        match overrides.get_mut(animator_e) {
            Ok(mut o) => {
                if o.joints != host.overrides {
                    o.joints.clone_from(&host.overrides);
                }
            }
            Err(_) if !host.overrides.is_empty() => {
                commands.entity(animator_e).insert(PoseOverride { joints: host.overrides.clone() });
            }
            Err(_) => {}
        }
    }
}
