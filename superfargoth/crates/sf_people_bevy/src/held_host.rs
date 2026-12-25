//! The host side of object use on an animated body (superfargoth `interaction-object-use.md` "Runtime",
//! `interaction-carry.md` "One link, two presentations"; `IN9` NPC holds, `IN9b` seat lead-ins): what the shell's
//! runtime (`sf_interaction_bevy::object_use`) needs from a drawn character and what it gives back. NPCs hold
//! props in their hands through it; the player's carry is the physics spring in both views (owner 2026-12-03),
//! so the player's body hosts only its seat lead-ins (pull out, push in).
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
//!   events are the marks. No clip: the runtime warns once and attaches at once (never a silent fallback), unless a
//!   [`StandIn`] runs the use: its timeline is the clock and no clip plays ([`crate::stand_in`]).
//! - **Hands** ([`walker_hands`], walkers; the player body's feed is the player's own feed): each hand's
//!   `UseHands` target into the graph's `hand_l`/`hand_r` IK slots and `hand_ik_*` weights, turned into character
//!   space with the frame drawn now when the target is fixed in the world (a grip on a resting or tracked prop, a
//!   put-down's destination: `UseHands::fixed`), else with the frame the bones were sampled in. A target past
//!   `interact.use.body_reach_share` of the arm (from the rest pose's shoulder, so the bent trunk never feeds back
//!   into its own gate) raises `hand_body_*` toward 1 at the arm's length: the graph's full-body IK bends the trunk
//!   before the arm's two-bone IK lands the hand (interaction-object-use.md "Reach and place").
//!   **The clip leads a carrying hand** ([`ClipHand`]): its target is the clip's hand now, moved by what separates the
//!   clip's hand at its grasp (or `release`) from the real grip, so the correction grows and fades over the clip's own
//!   motion and is nothing where the body stands as the clip asks (`npc_hold`, "Stand pose"). Between reaches the clip
//!   has the hand alone.
//! - **Follow-through** ([`HeldHost::following`]): a put-down ends at its `release`; its clip plays on to its end (the
//!   hand opens and draws back), the walker standing (`npc_hold::follow_through`), its hand and pose still kept
//!   ([`crate::performer`]).
//! - **Fingers** ([`finger_overrides`]): each hand's pose name and weight from `UseHands`, resolved on the
//!   body's skeleton through the `sf.anim.hand_pose` records into `PoseOverride` joints (the post-pose finger
//!   step, `sf_anim_bevy::pose_override`).
//!
//! **Systems** ([`HeldHostPlugin`], one for every host: NPC walkers, the player's body). A host writes its
//! body's [`HeldDrawn`] (animator, drawn frame, scale) each frame in [`HeldHostSystems::Drawn`]; the link (the
//! game's interaction crate) inserts the use's inputs with a [`HeldHost`]. Then:
//! - [`ends`] (`Update`, after the carry step, before the link): a use's end lets go (marking [`Releasing`]) or,
//!   stopped on a walker that still holds, hands the prop back to the link for its next use (OU5). A `Placed`
//!   end (a put-down with a destination) lets go and sets the body exactly on the destination, at rest
//!   (`npc_hold::place_released`, the one put-down path with `LetGo { at }`).
//! - [`sample`] (`Update`, before the runtime's step), only while a use runs on the body: the bones of the last
//!   drawn pose into `HolderBones`, the use clip's marks and playhead into `UseClock`, both bound to the run on
//!   its first sample (`ActiveUse::awaits_host`; BG-219). The playhead is the host's clock from the use's start
//!   (looping the clip's loop section), so the clip and the marks never disagree. A one-shot clip (no loop
//!   section) with no `release` mark is stopped at its end (a drink, a pick-up: OU5), warned when it has no marks at
//!   all (BG-213: a bake without the marks left
//!   the pull-out running forever, the body stuck reaching for the chair).
//! - [`drive_clip`] (`PostUpdate`, Probe): the use clip on the graph's upper-body montage slot (or the full
//!   body, per the use's `layer`), driven by that playhead.
//! - [`place`] (`PostUpdate`, after Evaluate and the hosts' `Drawn`): the prop on this frame's hand bone (or its
//!   resting or tracked pose) into `HeldAttach`, which the physics carry rides kinematically, blended over
//!   `interact.carry.present_blend_s` from where the prop was drawn when it went onto the hand; the grips' finger
//!   poses into the animator's `PoseOverride`.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::prelude::*;
use bevy_transform::prelude::*;
use sf_anim_bevy::{AnimSystems, Animator, JointOverride, PoseOverride};
use sf_anim_graph::join::JoinSpec;
use sf_anim_graph::slot::SlotId;
use sf_anim_graph::{MontageClip, RootMotionMode, SlotRequest};
use sf_interaction_bevy::sf_interaction::object_use::UseLayer;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::sf_interaction::data::{ClipSettle, ObjectFacts};
use sf_interaction_bevy::sf_interaction::object_use::Bounds;
use sf_interaction_bevy::{
    ActiveUse, CARRY_USE, HeldProp, InteractionData, InteractionSettings, ObjectUseData, ObjectUseSystems, ObjectUser, StartUse, StopUse,
    UseClock, UseEnded, UseOutcome, UseWarning,
};
use sf_physics_bevy::sf_physics::{BodyId, PhysicsWorld};
use sf_physics_bevy::{CarryInput, HeldAttach, Holder, ItemBase, ItemPivot, PhysicsSystems};
use sf_records::RecordId;
use sf_controller::CharacterFrame;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::object_use::{LEFT, RIGHT};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_anim::{SocketTrack, sample_socket_track};
use sf_anim::Trs;
use sf_interaction_bevy::sf_interaction::object_use::{GripHand, HandFrame, Hands, ObjectUse, ObjectUseTable, PropMotion};
use sf_interaction_bevy::sf_interaction::use_run::{MARK_ATTACH, MARK_RELEASE, ReachBody, UseTimeline, contact_mark};
use sf_interaction_bevy::{HandPoseMiss, HolderBody, HolderBones, PropPlacement, UseHands, UseProp, hand_pose_rotations, use_timeline};

use crate::stand_in::StandIn;

/// The skeleton family of the pack's humanoid bodies (`sf.anim.hand_frame` record id in the base mod's
/// `object_use.ron`): a data name.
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
        Some(self.to_character_at(&frame, f))
    }

    /// A use-space target in the character space of `frame` (a target fixed in the world: the frame drawn now).
    #[must_use]
    pub fn to_character_at(&self, frame: &CharacterFrame, f: &Frame) -> (Vec3, Quat) {
        let local = frame.to_local(self.origin.offset(f.translation));
        (local, (frame.rotation().inverse() * f.rotation).normalize())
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
    out.1 = Some(HolderBody { rotation: frame.rotation(), scale });
    space.sampled = Some((frame, scale));
    true
}

/// The world pose of a prop in use this frame: on the hand bone's current pose for `InHand`, else its
/// use-space pose.
#[must_use]
pub fn prop_pose(prop: &UseProp, animator: &Animator, hands: &HandFrame, frame: &CharacterFrame, scale: Vec3, space: &UseSpace) -> WorldTransform {
    if let PropPlacement::InHand { side, offset } = prop.placement
        && let Some(pose) = in_hand_pose((side, offset), animator, hands, frame, scale)
    {
        return pose;
    }
    // Where it was on the body its bones were sampled on, on the body drawn now: with the hands that reach for it.
    if let (PropPlacement::OnBody, Some((at, turn))) = (prop.placement, space.to_character(&prop.world)) {
        return WorldTransform { pos: frame.to_world(at), rotation: (frame.rotation() * turn).normalize(), scale: Vec3::ONE };
    }
    space.to_world(&prop.world)
}

/// The world pose of a prop at `offset` in the hand on `side`, from that hand bone's current pose.
fn in_hand_pose((side, offset): (usize, Frame), animator: &Animator, hands: &HandFrame, frame: &CharacterFrame, scale: Vec3) -> Option<WorldTransform> {
    let hand = animator.asset.skeleton.find(&hands.bones[side]).and_then(|j| joint_world(animator, j, frame, scale))?;
    let rotation = (hand.rotation * offset.rotation).normalize();
    Some(WorldTransform { pos: hand.pos.offset(hand.rotation * offset.translation), rotation, scale: Vec3::ONE })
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

/// Registers the host systems once (module docs, "Systems"); the interaction shell's resources gate them.
pub struct HeldHostPlugin;

impl bevy_app::Plugin for HeldHostPlugin {
    fn build(&self, app: &mut bevy_app::App) {
        use bevy_app::{PostUpdate, Update};
        app.configure_sets(PostUpdate, HeldHostSystems::Drawn.after(AnimSystems::Evaluate).before(AnimSystems::Apply))
            .add_systems(Update, sample.before(ObjectUseSystems::Step).run_if(shell))
            .add_systems(Update, ends.after(PhysicsSystems::Carry).before(ObjectUseSystems::Step).run_if(shell))
            .add_systems(PostUpdate, drive_clip.in_set(AnimSystems::Probe).run_if(shell))
            .add_systems(
                PostUpdate,
                place.after(HeldHostSystems::Drawn).before(AnimSystems::Apply).before(PhysicsSystems::HeldPoses).run_if(shell),
            );
    }
}

/// Adds [`HeldHostPlugin`] unless a host added it already.
pub fn add(app: &mut bevy_app::App) {
    if !app.is_plugin_added::<HeldHostPlugin>() {
        app.add_plugins(HeldHostPlugin);
    }
}

/// Where hosts write [`HeldDrawn`] (`PostUpdate`, after Evaluate).
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeldHostSystems {
    Drawn,
}

/// Run condition: the interaction shell's object-use resources exist.
fn shell(data: Option<Res<ObjectUseData>>, settings: Option<Res<InteractionSettings>>) -> bool {
    data.is_some() && settings.is_some()
}

/// The holder's drawn body this frame (written by its host in [`HeldHostSystems::Drawn`]).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct HeldDrawn {
    pub animator: Entity,
    pub frame: CharacterFrame,
    pub scale: Vec3,
}

/// The per-body state of the host (inserted by the link with the use's other inputs).
#[derive(Component, Default)]
pub struct HeldHost {
    /// The use the clock runs for.
    use_id: Option<RecordId>,
    clip: Option<UseClip>,
    /// The stand-in's timeline when a [`StandIn`] runs the use in place of a clip ([`crate::stand_in`]).
    stand_in: Option<Arc<UseTimeline>>,
    layer: UseLayer,
    /// Seconds since the use started.
    now: f32,
    /// A one-shot clip with no `release` mark was stopped at its end (once per use).
    stopped_at_end: bool,
    /// The use ended at its `release` and its clip plays on (module docs, "Follow-through").
    following: bool,
    /// The montage slot the clip plays in, and the clip.
    playing: Option<(SlotId, u16)>,
    /// Which of its joins settle (its use's record).
    settle: ClipSettle,
    /// The prop rides the hand pose ([`HeldAttach`] is `Some`).
    attached: bool,
    /// Present blend: where the prop was drawn when it went onto the hand, and seconds since.
    blend: Option<(WorldTransform, f32)>,
    /// The hand the prop is in and its offset there, until the use's `release`.
    in_hand: Option<(usize, Frame)>,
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

    /// Whether the clip is past a carried prop's `release` and not over.
    fn plays_on(&self, table: &ObjectUseTable) -> bool {
        let carried = self.use_id.as_ref().and_then(|id| table.get(id)).is_some_and(|u| matches!(u.prop_motion, PropMotion::FollowHand));
        carried
            && self.clip.as_ref().is_some_and(|c| {
                let released = c.timeline.time_of(MARK_RELEASE).is_some_and(|r| self.now >= r);
                c.loop_range.is_none() && released && self.now < c.timeline.duration
            })
    }

    /// Whether a put-down's clip plays on after its use ended (module docs, "Follow-through").
    #[must_use]
    pub fn following(&self) -> bool {
        self.following
    }

    /// The use whose clip plays on ([`Self::following`]).
    pub fn plays_on_for(&self) -> Option<&RecordId> {
        self.use_id.as_ref().filter(|_| self.following)
    }

    /// Ends a put-down's clip that plays on.
    pub fn cut_follow_through(&mut self) {
        if std::mem::take(&mut self.following) {
            self.clip = None;
        }
    }

    /// Whether the last use still has something of the body: the prop, a clip, or fingers that open. The component stays on
    /// the body after a use, so its presence says nothing.
    #[must_use]
    pub fn busy(&self) -> bool {
        self.attached || self.following || self.playing.is_some() || !self.overrides.is_empty()
    }

    /// Whether the prop rides the hand pose.
    #[must_use]
    pub fn attached(&self) -> bool {
        self.attached
    }
}

type SampleBody<'a> = (
    &'a HeldDrawn,
    &'a ObjectUser,
    &'a mut UseSpace,
    &'a mut HolderBones,
    &'a mut UseClock,
    &'a mut HeldHost,
    Option<&'a ActiveUse>,
);

/// Bones and clock in (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn sample(
    time: Res<Time>,
    data: Res<ObjectUseData>,
    mut bodies: Query<(Entity, SampleBody, Option<&StandIn>)>,
    animators: Query<&Animator>,
    mut stops: MessageWriter<StopUse>,
    mut rest: Local<RestArms>,
) {
    let table = data.table();
    for (holder, (drawn, user, mut space, mut bones, mut clock, mut host, active), stand_in) in &mut bodies {
        let Ok(a) = animators.get(drawn.animator) else { continue };
        // No run: nothing is sampled. A run's first step waits for its bones, and they come with its clock below
        // (BG-219: a body that had hosted before got bones the frame a lead-in asked for its use, from
        // `FixedUpdate`, before the run existed; the run then stepped at once on a clock with no clip).
        let Some(active) = active else {
            if host.plays_on(table) {
                host.now += time.delta_secs();
            }
            host.following = host.plays_on(table);
            if host.following {
                continue;
            }
            if host.use_id.take().is_some() {
                host.clip = None;
                host.stand_in = None;
                host.now = 0.0;
                *clock = UseClock::default();
            }
            continue;
        };
        if let Some(hands) = table.frames.get(&user.skeleton) {
            sample_bones(a, hands, drawn.frame, drawn.scale, &mut space, &mut bones);
        }
        // A run that still waits for its host is a new one, whatever the host ran last (the same use again, its
        // clock reset by the start): the clip and the playhead are bound to it.
        if host.use_id.as_ref() == Some(&active.use_id) && !active.awaits_host() {
            let rate = table.get(&active.use_id).filter(|u| !matches!(u.prop_motion, PropMotion::FollowHand)).map_or(1.0, |u| {
                let on = clock.timeline.as_deref().and_then(|t| Some((t.first_contact()?, t.time_of(MARK_RELEASE)?)));
                on.filter(|(from, to)| (*from..*to).contains(&host.now)).map_or(1.0, |_| u.track_rate)
            });
            host.now += time.delta_secs() * rate;
        } else {
            let u = table.get(&active.use_id);
            host.use_id = Some(active.use_id.clone());
            // A stand-in plays no clip: the body keeps its base's loop, the runtime reaches on its timeline.
            host.stand_in = stand_in.filter(|s| s.use_id == active.use_id).map(|s| Arc::clone(&s.timeline));
            host.clip = u.filter(|_| host.stand_in.is_none()).and_then(|u| use_clip(a, &u.clips.0));
            host.layer = u.map_or(UseLayer::Upper, |u| u.layer);
            host.now = 0.0;
            host.stopped_at_end = false;
            host.following = false;
            clock.grasp_dir = u.zip(table.frames.get(&user.skeleton)).and_then(|(u, hands)| {
                let side = carrying_side(u, user.right_handed);
                let hand = rest.grasp(a, hands, u, side)?;
                Some(drawn.frame.rotation() * hand.rotation * hands.palm[side].rotation * Vec3::NEG_Z)
            });
            clock.timeline = host.clip.as_ref().map(|c| c.timeline.clone()).or_else(|| host.stand_in.clone());
        }
        // From the sample that passes `release` on, so the clip is not stopped the frame the use ends.
        host.following = host.plays_on(table);
        clock.now = host.clip.as_ref().map_or(host.now, |c| c.time(host.now));
        if let Some(t) = host.stand_in.clone() {
            // Like a one-shot clip with no `release`: over at its end (a put-back's ends at its `release`).
            if t.time_of(MARK_RELEASE).is_none() && host.now >= t.duration && !host.stopped_at_end {
                host.stopped_at_end = true;
                stops.write(StopUse { holder });
            }
            clock.now = host.now.min(t.duration);
        }
        if let Some(c) = host.clip.as_ref().filter(|c| c.loop_range.is_none() && c.timeline.time_of(MARK_RELEASE).is_none())
            && host.now >= c.timeline.duration
            && !host.stopped_at_end
        {
            // A one-shot use that keeps the prop (a drink, a pick-up) ends here by design; a clip with no marks at
            // all is a stale bake (BG-213).
            if c.timeline.time_of(MARK_ATTACH).is_none() {
                warn!("object use {}: its clip has no marks; stopped at the clip's end (re-bake?)", active.use_id.as_str());
            }
            host.stopped_at_end = true;
            stops.write(StopUse { holder });
        }
    }
}

/// The use clip on the body's montage slot, driven by the host's playhead (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn drive_clip(settings: Res<InteractionSettings>, data: Res<ObjectUseData>, mut bodies: Query<(&HeldDrawn, &mut HeldHost, Has<ActiveUse>)>, mut animators: Query<&mut Animator>) {
    let blend = settings.0.use_clip_blend_s;
    for (drawn, mut host, active) in &mut bodies {
        let Ok(mut a) = animators.get_mut(drawn.animator) else { continue };
        let asset = a.asset.clone();
        let wanted = host.clip.as_ref().filter(|_| active || host.following).map(|c| (c.clip, c.time(host.now)));
        match (wanted, host.playing) {
            (Some((clip, at)), playing) if playing.is_none_or(|(_, on)| on != clip) => {
                let name = match host.layer {
                    UseLayer::Upper => crate::names::slots::UPPER,
                    UseLayer::Full => crate::names::slots::FULL,
                };
                let Some(slot) = asset.graph.slot(name) else {
                    warn_once!("held prop: the graph has no {name} montage slot");
                    continue;
                };
                let settle = host.use_id.as_ref().and_then(|id| data.get(id)).map(|u| u.settle).unwrap_or_default();
                let req = SlotRequest {
                    root_motion: RootMotionMode::Progress,
                    blend_in: blend,
                    blend_out: blend,
                    settle_in: settle.enter,
                    settle_out: settle.leave,
                    priority: 1,
                    ..SlotRequest::new(MontageClip::Bound(clip))
                };
                match a.instance.play_slot(&asset.binding(), slot, req) {
                    Ok(_) => {
                        a.instance.set_slot_progress(slot, at);
                        host.playing = Some((slot, clip));
                        host.settle = settle;
                    }
                    Err(e) => warn!("held prop: the use clip did not start ({e})"),
                }
            }
            (Some((_, at)), Some((slot, _))) => a.instance.set_slot_progress(slot, at),
            (None, Some((slot, _))) => {
                a.instance.stop_slot(&asset.binding(), slot, JoinSpec::new(blend, host.settle.leave));
                host.playing = None;
            }
            (_, None) => {}
        }
    }
}

type PlaceBody<'a> = (
    &'a HeldDrawn,
    &'a ObjectUser,
    &'a UseSpace,
    Option<&'a ActiveUse>,
    Option<&'a UseHands>,
    &'a mut HeldAttach,
    &'a mut HeldHost,
    (Has<HeldProp>, Has<Releasing>),
);

/// The prop onto the hand and the fingers onto the grip (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn place(
    mut commands: Commands,
    time: Res<Time>,
    data: Res<ObjectUseData>,
    settings: Res<InteractionSettings>,
    mut bodies: Query<PlaceBody>,
    props: Query<&UseProp>,
    pivots: Query<(&ItemPivot, &Transform)>,
    animators: Query<&Animator>,
    mut overrides: Query<&mut PoseOverride>,
) {
    let table = data.table();
    let blend_s = settings.0.carry_present_blend_s;
    let dt = time.delta_secs();
    for (drawn, user, space, active, hands, mut attach, mut host, (holding, releasing)) in &mut bodies {
        let Ok(a) = animators.get(drawn.animator) else { continue };
        let family = table.frames.get(&user.skeleton);
        let target = active
            .zip(family)
            .and_then(|(active, hands)| props.get(active.prop).ok().map(|p| (active.prop, prop_pose(p, a, hands, &drawn.frame, drawn.scale, space))));
        if host.clip.as_ref().is_some_and(|c| c.timeline.time_of(MARK_RELEASE).is_some_and(|r| host.now >= r)) {
            host.in_hand = None;
        } else if let Some(p) = active.and_then(|active| props.get(active.prop).ok()) {
            host.in_hand = match p.placement {
                PropPlacement::InHand { side, offset } => Some((side, offset)),
                _ => None,
            };
        }
        match target {
            Some((prop, pose)) => {
                if !host.attached {
                    host.attached = true;
                    let drawn_prop = pivots
                        .get(prop)
                        .ok()
                        .map(|(p, pt)| WorldTransform { pos: p.origin.offset(pt.translation), rotation: pt.rotation, scale: Vec3::ONE });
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
            // Between two held uses (OU5: the link starts the next one a frame later) the prop stays in the hand, which
            // may be moving (an align's last step), or where the last use left it: never a frame on the spring.
            None if holding && !releasing => {
                if let Some(pose) = host.in_hand.zip(family).and_then(|(at, hands)| in_hand_pose(at, a, hands, &drawn.frame, drawn.scale)) {
                    attach.set_if_neq(HeldAttach(Some(pose)));
                }
            }
            None if host.attached => {
                host.attached = false;
                host.blend = None;
                host.in_hand = None;
                attach.set_if_neq(HeldAttach(None));
            }
            None => {}
        }
        // Fingers: each grip's pose at its weight, after the graph's pose.
        let resolved_on = (Arc::as_ptr(&a.asset.skeleton).addr(), data.generation());
        if host.resolved_on != resolved_on {
            host.resolved_on = resolved_on;
            host.fingers.clear();
        }
        let host = &mut *host;
        if let Some(hands) = active.and(hands) {
            for (pose, miss) in finger_overrides(table, &user.skeleton, hands, a, &mut host.fingers, &mut host.overrides) {
                warn!("held prop: hand pose {pose:?} not laid on the fingers ({miss:?})");
            }
        } else {
            // The grip opens as the hand lets go.
            let keep = 0.5_f32.powf(dt / settings.0.use_let_go_halflife_s.max(1e-3));
            host.overrides.iter_mut().for_each(|o| o.weight *= keep);
            host.overrides.retain(|o| o.weight > 1e-2);
        }
        match overrides.get_mut(drawn.animator) {
            Ok(mut o) => {
                if o.joints != host.overrides {
                    o.joints.clone_from(&host.overrides);
                }
            }
            Err(_) if !host.overrides.is_empty() => {
                commands.entity(drawn.animator).insert(PoseOverride { joints: host.overrides.clone() });
            }
            Err(_) => {}
        }
    }
}

/// The bodies this host draws from their mover: an NPC of the game's AI, and one whose moves a script plays.
type OnMover = Or<(With<crate::Person>, With<crate::Scripted>)>;

/// The walkers' host: an NPC's drawn body (its mover's drawn root and body scale) for [`HeldDrawn`], on every
/// walker the link gave a [`HeldHost`] (IN9).
#[allow(clippy::type_complexity)]
pub fn walker_drawn(
    mut commands: Commands,
    mut bodies: Query<(Entity, &sf_controller_bevy::Mover, Option<&mut HeldDrawn>), (OnMover, With<HeldHost>)>,
) {
    for (e, mover, drawn) in &mut bodies {
        let Some(animator) = mover.animator else { continue };
        let now = HeldDrawn { animator, frame: mover.drawn_frame(), scale: mover.body_scale };
        match drawn {
            Some(mut d) => {
                d.set_if_neq(now);
            }
            None => {
                commands.entity(e).insert(now);
            }
        }
    }
}

/// When `u`'s clip has its carrying hand on the prop's place in the world: a put-down's `release`, else an `attach`
/// after the start. `None`: a prop already in the hand (a carry, a drink), one that moves on a track, or a clip that
/// reaches with the other hand (clips are right-handed unless marked `contact.left`): it can lead only the hand it moves.
#[must_use]
pub fn grasp_mark(u: &ObjectUse, timeline: &UseTimeline, side: usize) -> Option<f32> {
    if side == LEFT && timeline.time_of(contact_mark(true)).is_none() {
        return None;
    }
    let at = timeline.time_of(MARK_RELEASE).or_else(|| timeline.time_of(MARK_ATTACH)).filter(|t| *t > 0.0)?;
    matches!(u.prop_motion, PropMotion::FollowHand).then_some(at)
}

/// The clip's carrying hand (character space, unscaled): now, and at its grasp ([`grasp_mark`]).
#[derive(Clone, Copy)]
struct ClipHand {
    side: usize,
    now: Trs,
    grasp: Trs,
}

/// `target` as it was with the clip's hand at `then`, with the clip's hand at `now`.
fn led_by(now: &Trs, then: &Trs, (at, turn): (Vec3, Quat)) -> (Vec3, Quat) {
    (now.translation + at - then.translation, (turn * then.rotation.inverse() * now.rotation).normalize())
}

/// Each hand's last target (character space, unscaled), the clip's hand then (a hand its clip leads) and the weight
/// the target still has.
type LettingGo = [Option<(Vec3, Quat, Option<Trs>, sf_anim::spring::Spring<f32>)>; 2];

/// The walkers' grip feed (module docs, "Hands"): every walker the link gave a [`HeldHost`], each frame before
/// the graph evaluates. The `hand_*` slots and weights are this feed's on walkers (cleared without a use).
///
/// The carrying hand's own `keep` turn is not fed: the runtime derives it from that hand's drawn (post-IK) bone, so
/// fed back it holds the hand where the last frame drew it, or flips on and off as the rule is met and unmet
/// (BG-245). Its world-fixed targets (the reach, the put-down) are fed, led by its clip ([`ClipHand`]), and the
/// other hand's grip on the carried prop.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn walker_hands(
    (settings, data, time): (Res<InteractionSettings>, Option<Res<ObjectUseData>>, Res<Time>),
    bodies: Query<
        (Entity, &sf_controller_bevy::Mover, Option<&UseHands>, Option<&UseSpace>, Option<&ActiveUse>, &HeldHost),
        OnMover,
    >,
    props: Query<&UseProp>,
    mut animators: Query<&mut Animator>,
    mut rest: Local<RestArms>,
    mut letting_go: Local<bevy_ecs::entity::EntityHashMap<LettingGo>>,
) {
    use crate::names::{ik, params};
    letting_go.retain(|e, _| bodies.contains(*e));
    let (halflife, dt) = (settings.0.use_let_go_halflife_s, time.delta_secs());
    let share = settings.0.use_body_reach_share;
    for (entity, mover, hands, space, active, host) in &bodies {
        let Some(mut a) = mover.animator.and_then(|e| animators.get_mut(e).ok()) else { continue };
        let a = &mut *a;
        let arms = rest.of(a);
        let (frame, inv) = (mover.drawn_frame(), mover.body_scale.recip());
        let carrying = active.and_then(|u| props.get(u.prop).ok()).and_then(|p| match p.placement {
            PropPlacement::InHand { side, .. } => Some(side),
            _ => None,
        });
        let clip = data.as_deref().zip(host.clip.as_ref()).and_then(|(d, c)| {
            let (table, id) = (d.table(), host.use_id.as_ref()?);
            let (u, hands) = (table.get(id)?, table.frames.get(HUMANOID_FAMILY)?);
            let side = carrying_side(u, true);
            let at = grasp_mark(u, &c.timeline, side)?;
            let track = rest.track(a, hands, c.clip, side)?;
            Some(ClipHand { side, now: track.sample(c.time(host.now)), grasp: track.sample(at) })
        });
        let sides = [(LEFT, ik::HAND_L, params::HAND_IK_L, params::HAND_BODY_L), (RIGHT, ik::HAND_R, params::HAND_IK_R, params::HAND_BODY_R)];
        for (i, slot, weight, trunk) in sides {
            let led = clip.filter(|c| c.side == i);
            let target = hands.zip(space).filter(|_| active.is_some()).and_then(|(h, s)| {
                // The carrying hand: what is fixed in the world, never the part that derives from where it was drawn.
                let (t, w) = if carrying == Some(i) { h.reach[i] } else { h.ik[i] }.filter(|(_, w)| *w > 0.0)?;
                let (local, rotation) = if h.fixed[i] { s.to_character_at(&frame, &t) } else { s.to_character(&t)? };
                let (at, turn) = led.map_or((local * inv, rotation), |c| led_by(&c.now, &c.grasp, (local * inv, rotation)));
                Some((at, turn, w))
            });
            // A target that ends (the prop put down, the chair let go) lets the hand go from where it was, along its clip.
            let last = &mut letting_go.entry(entity).or_default()[i];
            let target = if let Some((p, r, w)) = target {
                *last = Some((p, r, led.map(|c| c.now), sf_anim::spring::Spring { value: w, velocity: 0.0, halflife }));
                Some((p, r, w))
            } else {
                let left = last.as_mut().map(|(p, r, then, w)| {
                    let (at, turn) = led.zip(*then).map_or((*p, *r), |(c, then)| led_by(&c.now, &then, (*p, *r)));
                    (at, turn, w.update(0.0, dt))
                });
                if left.is_none_or(|(.., w)| w < 1e-3) {
                    *last = None;
                }
                left.filter(|(.., w)| *w >= 1e-3)
            };
            if let Some(k) = a.asset.graph.ik_target(slot)
                && let Some(t) = a.drive.ik_targets.get_mut(k)
            {
                *t = target.map(|(position, rotation, _)| sf_anim_graph::IkTarget { position, rotation: Some(rotation) });
            }
            // A clip that reaches bends the trunk itself: only what it leaves to reach bends it further.
            let left = led.map_or(1.0, |c| target.zip(arms[i]).map_or(0.0, |((p, ..), (_, arm))| (p.distance(c.now.translation) / (arm * (1.0 - share)).max(1e-3)).min(1.0)));
            let body = target.map_or(0.0, |(p, _, w)| w * left * past_reach(arms[i], p, share));
            a.set_float(weight, target.map_or(0.0, |(.., w)| w));
            a.set_float(trunk, body);
        }
    }
}

/// How far past `share` of its arm's length `target` (character space, unscaled) lies from the shoulder of `arm`
/// (a [`rest_arms`] entry), 0-1 (1 at the arm's full length and beyond). The shoulder and the arm are the rest
/// pose's, so a trunk the full-body IK bent never lowers its own gate.
#[must_use]
pub fn past_reach(arm: Option<(Vec3, f32)>, target: Vec3, share: f32) -> f32 {
    let Some((shoulder, length)) = arm else { return 0.0 };
    ((shoulder.distance(target) / length - share) / (1.0 - share).max(1e-3)).clamp(0.0, 1.0)
}

/// A body's two arms ([`rest_arms`]), indexed `LEFT` / `RIGHT`: the shoulder (character space, unscaled) and the
/// arm's length.
pub type Arms = [Option<(Vec3, f32)>; 2];

/// The arms the graph's hand IK drives (its `LimbIk` ops on the `hand_l` / `hand_r` slots), indexed `LEFT` /
/// `RIGHT`: each one's upper arm joint in the skeleton's rest pose (character space, unscaled) and its length (upper
/// arm plus forearm), or `None` (no such op, a degenerate arm). Allocates the rest pose: systems read it through
/// [`RestArms`].
#[must_use]
pub fn rest_arms(a: &Animator) -> Arms {
    use crate::names::ik;
    let rest = a.asset.skeleton.rest_model();
    let p = |j: u16| rest.get(usize::from(j)).map(|m| Vec3::from(m.translation));
    let arm = |slot: &str| {
        let k = a.asset.graph.ik_target(slot)?;
        let limb = a.asset.graph.ops.iter().find_map(|e| match &e.op {
            sf_anim_graph::Op::LimbIk { limb, target, .. } if usize::from(*target) == k => Some(limb.solved()),
            _ => None,
        })?;
        let &[upper, lower, hand] = limb else { return None };
        let (upper, lower, hand) = (p(upper)?, p(lower)?, p(hand)?);
        let length = upper.distance(lower) + lower.distance(hand);
        (length > 1e-4).then_some((upper, length))
    };
    let mut out = [None; 2];
    out[LEFT] = arm(ik::HAND_L);
    out[RIGHT] = arm(ik::HAND_R);
    out
}

/// [`rest_arms`] once per animation asset (its skeleton and graph; a system's `Local`, as the player's own feed
/// keeps its palm axes): the rest pose is allocated the first time a body of that asset asks, never per frame. Keyed
/// by the asset's address; each entry keeps a `Weak` of it, so the address is never reused while the entry lives,
/// and entries whose asset is gone are dropped when a new one is added.
#[derive(Default)]
pub struct RestArms(HashMap<usize, AssetArms>);

/// An asset's entry of [`RestArms`]: its arms, and its hands through the use clips asked for (clip, side).
struct AssetArms {
    asset: std::sync::Weak<sf_anim_bevy::AnimAsset>,
    arms: Arms,
    tracks: HashMap<(u16, usize), Arc<SocketTrack>>,
}

/// Frames per second of a kept hand track: the clips' own.
// tunables: const (the source clips' frame rate)
const TRACK_HZ: f32 = 30.0;

impl RestArms {
    /// The arms of `a`'s skeleton and graph ([`rest_arms`]).
    pub fn of(&mut self, a: &Animator) -> Arms {
        let key = Arc::as_ptr(&a.asset).addr();
        if let Some(e) = self.0.get(&key) {
            return e.arms;
        }
        self.0.retain(|_, e| e.asset.strong_count() > 0);
        let arms = rest_arms(a);
        self.0.insert(key, AssetArms { asset: Arc::downgrade(&a.asset), arms, tracks: HashMap::new() });
        arms
    }

    /// The hand bone `side` of `hands` through clip `clip` of `a` (character space, unscaled), sampled once.
    fn track(&mut self, a: &Animator, hands: &HandFrame, clip: u16, side: usize) -> Option<Arc<SocketTrack>> {
        self.of(a);
        let entry = self.0.get_mut(&Arc::as_ptr(&a.asset).addr())?;
        if let Some(t) = entry.tracks.get(&(clip, side)) {
            return Some(t.clone());
        }
        let (bone, c) = (a.asset.skeleton.find(&hands.bones[side])?, a.asset.clips.get(usize::from(clip))?);
        let track = Arc::new(sample_socket_track(&a.asset.skeleton, c, bone, TRACK_HZ));
        entry.tracks.insert((clip, side), track.clone());
        Some(track)
    }

    /// Where `u`'s clip has the carrying hand bone `side` when it takes the prop or sets it down ([`grasp_mark`];
    /// character space, unscaled). `None`: no clip, or one that reaches for nothing.
    pub fn grasp(&mut self, a: &Animator, hands: &HandFrame, u: &ObjectUse, side: usize) -> Option<Trs> {
        let clip = use_clip(a, &u.clips.0)?;
        let at = grasp_mark(u, &clip.timeline, side)?;
        Some(self.track(a, hands, clip.clip, side)?.sample(at))
    }
}

/// A body's reach for its stand pose ("Stand pose"): `arm` (a [`rest_arms`] entry: the skeleton's rest pose, never
/// the drawn one, so the answer is the same whether the body is drawn, at which animation frame and at which anim
/// LOD) scaled by the body's `scale`, and the trunk's give `trunk` (m at scale 1, `interact.use.trunk_reach_m`,
/// scaled too).
#[must_use]
pub fn reach_of(arm: (Vec3, f32), scale: Vec3, trunk: f32) -> ReachBody {
    let (shoulder, length) = arm;
    ReachBody { shoulder: shoulder * scale, arm: length * scale.y, trunk: trunk * scale.y }
}

/// [`reach_of`] the right (`right`) or left arm of `a`'s graph, for one-off callers (it allocates the rest pose;
/// systems use [`RestArms`]).
#[must_use]
pub fn reach_body(a: &Animator, right: bool, scale: Vec3, trunk: f32) -> Option<ReachBody> {
    Some(reach_of(rest_arms(a)[if right { RIGHT } else { LEFT }]?, scale, trunk))
}

/// The hand that carries `u`'s prop: the one-hand use's hand, else the holder's dominant one. The runtime's rule
/// (`sf_interaction_bevy::object_use`'s carrier, private there; a left-handed use proves they agree:
/// `held_real_tests`).
#[must_use]
pub fn carrying_side(u: &ObjectUse, right_handed: bool) -> usize {
    match u.hands {
        Hands::Left => LEFT,
        Hands::Right => RIGHT,
        Hands::Either | Hands::Both => {
            if right_handed {
                RIGHT
            } else {
                LEFT
            }
        }
    }
}

/// `u`'s grip for the hand on `side`.
pub fn grip_of(u: &ObjectUse, side: usize) -> Option<&sf_interaction_bevy::sf_interaction::object_use::UseGrip> {
    u.grips.iter().find(|g| match g.hand {
        GripHand::Main => true,
        GripHand::Left => side == LEFT,
        GripHand::Right => side == RIGHT,
    })
}

/// Where on a prop of `bounds` (its local frame, the class frame) the hand on `side` takes `u`'s grip: the grip's
/// point (a keypoint, a bounds expression; the palm swings about it to face the holder), the bounds' centre when the
/// use has no grip for that hand.
#[must_use]
pub fn grip_point(table: &ObjectUseTable, u: &ObjectUse, side: usize, bounds: &Bounds) -> Vec3 {
    grip_of(u, side).zip(table.class(&u.class)).map_or_else(|| bounds.centre(), |(g, class)| class.point(&g.at, bounds))
}

/// A holder link's presentation state (present from the grab to the let-go; a carried body that is no item
/// placement has it without a [`HeldProp`]: spring only).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldPresent {
    /// A carry use was asked for (its `ActiveUse` appears after the runtime's next step).
    pub use_started: bool,
}

/// The holder's use let go of the prop (released or dropped): the carrier lets go on the next carry step, and
/// the link starts no use on it meanwhile (removed with the link).
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Releasing;

/// The facts of an item for the data layers (as the game's facts for a placement).
#[must_use]
pub fn item_facts(base: &ItemBase) -> ObjectFacts {
    ObjectFacts { record: base.base.id.clone(), model: base.model.clone(), class: TagId::of(&base.base.kind.to_ascii_lowercase()) }
}

/// The link of a holder to the item `prop`: its class (the data layers' binding) and its carry use's gates.
#[must_use]
pub fn held_prop(prop: Entity, base: Option<&ItemBase>, defs: Option<&InteractionData>, table: &ObjectUseTable) -> HeldProp {
    let class = base.zip(defs).and_then(|(b, d)| d.prop_class(&item_facts(b)).cloned());
    class_prop(prop, class, table)
}

/// The link of a holder to `prop` of `class` (an item's binding, a furniture piece's listing): its carry use's gates.
#[must_use]
pub fn class_prop(prop: Entity, class: Option<RecordId>, table: &ObjectUseTable) -> HeldProp {
    let gates = class.as_ref().and_then(|c| table.use_of(c, CARRY_USE)).map(|u| u.gates).unwrap_or_default();
    HeldProp { prop, class, gates }
}

/// The carry use of the held prop's class, if the table has one.
#[must_use]
pub fn carry_use(table: &ObjectUseTable, held: &HeldProp) -> Option<RecordId> {
    held.class.as_ref().and_then(|c| table.use_of(c, CARRY_USE)).map(|u| u.id.clone())
}

/// Starts `use_id` on `holder` for the carried `body` (in `world`): the use's inputs, anchored at the body's
/// pose, and the request; `place`: where a put-down sets the body (world, its pose at rest). False when the body
/// has no pose or bounds (nothing sent).
#[allow(clippy::too_many_arguments, clippy::default_trait_access)] // the tags' SmallVec is not a dependency here
pub fn start_use(
    commands: &mut Commands,
    starts: &mut MessageWriter<StartUse>,
    holder: Entity,
    held: &HeldProp,
    use_id: RecordId,
    world: &PhysicsWorld,
    body: BodyId,
    is_user: bool,
    place: Option<WorldTransform>,
) -> bool {
    let (Some(pose), Some((min, max))) = (world.pose(body), world.local_bounds(body)) else { return false };
    let space = UseSpace::new(pose.pos);
    let prop_world = Frame { translation: Vec3::ZERO, rotation: pose.rotation };
    let place = place.map(|p| space.from_world(&p));
    let mut c = commands.entity(holder);
    // Bones sampled in an earlier use space go: the run waits for the host's first sample in this one
    // (`interact.use.bones_wait_s`, BG-209: a run stepped on none ended at once with `NoBone`).
    c.insert((space, HolderBones::default(), UseClock::default(), HeldPresent { use_started: true }));
    c.insert_if_new((HeldHost::default(), HeldAttach(None)));
    if !is_user {
        c.insert(ObjectUser { skeleton: HUMANOID_FAMILY.into(), right_handed: true, tags: Default::default() });
    }
    starts.write(StartUse { holder, prop: held.prop, use_id, prop_world, bounds: Bounds { min, max }, place, travel: None });
    true
}

/// A let-go with the body's destination pose (exact, at rest), waiting for the release (the carrier lets go in
/// `PhysicsSystems::Carry`).
#[derive(Component, Clone, Copy, Debug)]
pub struct PendingPlace {
    pub body: BodyId,
    pub at: WorldTransform,
}

type EndBody<'a> = (&'a Holder, Has<crate::Person>, Has<Releasing>, Option<&'a UseSpace>);

/// A use that ended on its own lets go of the carried prop: dropped with the use's velocity (the hand's ×
/// `interact.use.drop_velocity_mul`), released at rest; `stow` is not built for carried props (dropped). A
/// stopped use leaves the carrier alone; on a walker that still holds, the link starts its next held use (OU5:
/// `npc_hold::UseHeld`, or the carry again after a one-shot use). Every holder's warnings are logged here.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn ends(
    mut commands: Commands,
    mut ended: MessageReader<UseEnded>,
    mut warnings: MessageReader<UseWarning>,
    bodies: Query<EndBody, With<HeldProp>>,
    mut carry: MessageWriter<CarryInput>,
) {
    for w in warnings.read() {
        warn!("object use {} on {:?}: {:?}", w.use_id.as_str(), w.holder, w.problem);
    }
    for end in ended.read() {
        let Ok((holder, walker, releasing, space)) = bodies.get(end.holder) else { continue };
        let velocity = match end.outcome {
            UseOutcome::Stopped => {
                if walker && !releasing && holder.carrier.held().is_some() {
                    commands.entity(end.holder).insert(HeldPresent { use_started: false });
                }
                continue;
            }
            UseOutcome::Dropped { velocity } => velocity,
            UseOutcome::Released => Vec3::ZERO,
            // Set exactly on the destination once let go (`npc_hold::place_released`).
            UseOutcome::Placed => {
                if let (Some(body), Some(space)) = (holder.carrier.held(), space) {
                    commands.entity(end.holder).insert(PendingPlace { body, at: space.to_world(&end.prop_world) });
                }
                Vec3::ZERO
            }
            UseOutcome::Stowed => {
                info!("held prop: stow is not built for carried props; dropped");
                Vec3::ZERO
            }
        };
        if holder.carrier.held().is_some() {
            carry.write(CarryInput::Release { holder: end.holder, velocity });
        }
        commands.entity(end.holder).insert((HeldPresent { use_started: false }, HeldAttach(None), Releasing));
    }
}
