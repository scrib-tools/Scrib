//! The first-person arms' own clips (`docs/specs/first-person-eye.md` FR2): which of the two poses the arms take,
//! the character's drawn one or their own graph's, and the second placed from the eye.
//!
//! - **The graph** is the recipe's first-person one, on an [`Animator`] kept inside [`ArmsBody`](crate::ArmsBody), not a
//!   component: its events reach nobody. Its parameters are the character's of the same name, its stride the character's
//!   ([`GraphInstance::steer_event_phase`](sf_anim_graph::GraphInstance::steer_event_phase)).
//! - **Placed from the eye:** the clips are authored around a camera joint; that joint goes to the eye and turns with the
//!   view. Looking down, each arm slides onto the character's own shoulder ([`ArmsClips::close`]).
//! - **Stride pose:** the arms raised and swung with the stride, about their first joint.
//! - **One-off clips** ([`ArmsPlay`]: a draw, a swing) in a slot of the arms' graph, at the clip time the host says: the move's
//!   clock is the simulation's.
//! - **Two sources, one pose:** blended joint by joint from each arm's first joint on ([`mix`]), so a change never jumps.

use bevy_ecs::prelude::*;
use bevy_math::{Affine3A, Quat, Vec3};
use bevy_transform::components::Transform;
use sf_anim::{LocalPose, RootMotionMode, Skeleton};
use sf_anim_bevy::{AnimTier, Animator};
use sf_anim_graph::{MontageClip, SlotId, SlotRequest};

use crate::view_arms::ArmsTrail;

/// How far from a clip's end its playhead stays, seconds.
const LAST: f32 = 1e-3; // tunables: const (a rounding margin)

/// What the host wants of the arms' clips this frame.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct ArmsClips {
    /// The eye in the space of the arms' parent (looks along its -Z); `None`: nobody looks, the character's pose.
    pub eye: Option<(Vec3, Quat)>,
    /// The clips' pose; else the character's.
    pub on: bool,
    /// Seconds from one to the other.
    pub blend_s: f32,
    /// The joint of the arms' skeleton the clips have the eye at, and the eye from it (right, up, ahead, metres): the first the
    /// skeleton has. With none the arms keep the character's pose.
    pub camera: Vec<(String, Vec3)>,
    /// The arms, each by its first joint.
    pub chains: Vec<ArmChain>,
    /// The clips' place from the eye: right, up, ahead, metres.
    pub place: Vec3,
    /// How far the arms sit on the character's own shoulders, 0 to 1.
    pub close: f32,
    /// Parameters of the arms' graph that differ from the character's.
    pub params: Vec<(String, f32)>,
    /// The point event both graphs plant their feet with, and how fast the arms' stride catches up, steps per second.
    pub step: String,
    pub catch_up: f32,
    pub stride: StridePose,
    /// A clip over the gait's, its playhead the host's. `None`: the one playing blends out.
    pub play: Option<ArmsPlay>,
    /// Where a clip's hands are brought to ([`ArmsPlay::in_view`]).
    pub reach: ViewReach,
    /// Parameters of the character's graph, by the start of their name, the arms do not take.
    pub own_params: Vec<String>,
}

/// A box before the eye (right, up, ahead, metres) for hands a clip takes out of view: the arm bends to bring the hand to its
/// edge, the shoulder where it was and the hand turned as the clip has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewReach {
    /// The hands' joints, each two below its upper arm.
    pub hands: Vec<String>,
    pub low: Vec3,
    pub high: Vec3,
    /// How far past the box a hand still goes, so it never stops dead at the edge.
    pub soft: f32,
}

impl ViewReach {
    fn hold(&self, at: Vec3) -> Vec3 {
        let past = |d: f32| self.soft * (1.0 - (-d / self.soft.max(1e-4)).exp());
        Vec3::from_array(std::array::from_fn(|i| match (at[i], self.low[i], self.high[i]) {
            (x, low, _) if x < low => low - past(low - x),
            (x, _, high) if x > high => high + past(x - high),
            (x, ..) => x,
        }))
    }
}

/// A clip in a slot of the arms' graph.
#[derive(Clone, Debug, PartialEq)]
pub struct ArmsPlay {
    pub slot: String,
    /// One of the graph's slot clips.
    pub clip: String,
    /// Another play than the last one: it blends in anew.
    pub id: u32,
    /// Clip seconds.
    pub at: f32,
    /// Seconds into it, and out of it when it ends.
    pub blend_in: f32,
    pub blend_out: f32,
    /// How far the hands are brought into [`ArmsClips::reach`], 0 to 1.
    pub in_view: f32,
}

/// One arm.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArmChain {
    pub root: String,
    /// The payload's end of the step it is swung ahead on (the other side's foot).
    pub ahead_on: String,
}

/// The arms over their clips while striding, radians.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StridePose {
    /// Hands up.
    pub raise: f32,
    /// Up and down with the stride, each way.
    pub swing: f32,
    /// Hands outward, each to its own side.
    pub apart: f32,
    /// Both arms as one (a weapon in two hands), not in turn.
    pub together: bool,
}

/// The arms' own graph and the state of the blend (in [`ArmsBody`](crate::ArmsBody)).
pub struct ArmsPoser {
    pub animator: Animator,
    /// 0 the character's pose, 1 the clips'.
    weight: f32,
    seen: bool,
    stride: StridePose,
    /// Swing per chain, kept while nothing strides.
    wave: Vec<f32>,
    /// The character's step at the last update.
    last: Option<(String, f32)>,
    playing: Option<Playing>,
    in_view: f32,
    clips: Vec<Transform>,
}

/// The [`ArmsPlay`] in the graph.
struct Playing {
    slot: SlotId,
    clip: u16,
    id: u32,
    blend_out: f32,
}

impl ArmsPoser {
    pub fn new(animator: Animator) -> Self {
        Self { animator, weight: 0.0, seen: false, stride: StridePose::default(), wave: Vec::new(), last: None, playing: None, in_view: 0.0, clips: Vec::new() }
    }

    /// 0 the character's pose, 1 the clips'.
    pub fn weight(&self) -> f32 {
        self.weight
    }

    /// One frame: the clips' clock, the weight, and the pose in `out` (the character's, with `trail`) blended to the clips'.
    /// `place` is the arms' transform in their parent.
    pub fn pose(&mut self, want: &ArmsClips, character: &Animator, trail: &ArmsTrail, place: &Transform, dt: f32, out: &mut [Transform]) {
        let skeleton = &self.animator.asset.skeleton;
        let camera = want.camera.iter().find_map(|(name, off)| Some((skeleton.find(name)?, *off)));
        let goal = if want.on && camera.is_some() { 1.0 } else { 0.0 };
        let Some(eye) = want.eye else {
            (self.weight, self.seen) = (goal, false);
            return;
        };
        self.play(want.play.as_ref());
        if !std::mem::replace(&mut self.seen, true) {
            // A view switch is a cut.
            self.weight = goal;
            self.animator.instance.reset_history();
        }
        let most = if want.blend_s > 0.0 { dt / want.blend_s } else { 1.0 };
        self.weight += (goal - self.weight).clamp(-most, most);
        self.update(want, character, dt);
        let Some(camera) = camera.filter(|_| self.weight > 0.0) else { return };
        let a = &self.animator;
        let skeleton = &a.asset.skeleton;
        let joint = |name: &str| skeleton.find(name);
        let chains: Vec<Option<usize>> = want.chains.iter().map(|c| joint(&c.root)).collect();
        let swings: Vec<f32> = (0..chains.len()).map(|i| self.stride.raise + self.stride.swing * self.wave.get(i).copied().unwrap_or(0.0)).collect();
        let view = in_arms(eye, place);
        clip_pose(&a.output.pose, skeleton, camera, &chains, (&swings, self.stride.apart), (want, self.in_view), view, trail, out, &mut self.clips);
        let w = self.weight;
        mix(skeleton, &chains, &self.clips, w * w * (3.0 - 2.0 * w), out);
    }

    /// Starts, moves on or ends the clip over the gait's.
    fn play(&mut self, want: Option<&ArmsPlay>) {
        let asset = std::sync::Arc::clone(&self.animator.asset);
        let found = want.and_then(|p| Some((p, asset.graph.slot(&p.slot)?, asset.graph.slot_clip(&p.clip)?)));
        let instance = &mut self.animator.instance;
        let same = |now: &Playing| found.is_some_and(|(p, slot, clip)| (now.slot, now.clip, now.id) == (slot, clip, p.id));
        if let Some(old) = self.playing.take_if(|now| !same(now))
            && found.is_none_or(|(_, slot, _)| slot != old.slot)
        {
            instance.stop_slot(&asset.binding(), old.slot, old.blend_out);
        }
        let Some((p, slot, clip)) = found else { return };
        if self.playing.is_none() {
            let request = SlotRequest { root_motion: RootMotionMode::Progress, blend_in: p.blend_in, blend_out: p.blend_out, ..SlotRequest::new(MontageClip::Bound(clip)) };
            if let Err(e) = instance.play_slot(&asset.binding(), slot, request) {
                log::warn!("first-person arms: {} did not start ({e})", p.clip);
            }
            self.playing = Some(Playing { slot, clip, id: p.id, blend_out: p.blend_out });
        }
        // Never on its last moment, where the graph ends it: it ends when the host says so.
        let length = asset.clips.get(usize::from(clip)).map_or(0.0, |c| c.duration);
        instance.set_slot_progress(slot, p.at.clamp(0.0, (length - LAST).max(0.0)));
    }

    fn update(&mut self, want: &ArmsClips, character: &Animator, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let a = &mut self.animator;
        for def in character.asset.graph.params.iter().filter(|d| !want.own_params.iter().any(|own| d.name.starts_with(own))) {
            if let (Some(from), Some(to)) = (character.param(&def.name), a.param(&def.name)) {
                a.instance.params.set_vec2(to, character.instance.params.get(from).into());
            }
        }
        for (name, value) in &want.params {
            a.set_float(name, *value);
        }
        let (d, c) = (&mut a.drive, &character.drive);
        (d.velocity, d.acceleration, d.turn_rate, d.settles) = (c.velocity, c.acceleration, c.turn_rate, c.settles);
        let step = |a: &Animator| a.instance.event_phase(&a.asset.graph, &a.asset.clips, &want.step).map(|p| (p.payload.to_owned(), p.phase));
        // To where the character's stride was before this frame: the update then adds the frame to both.
        if let Some((foot, phase)) = std::mem::replace(&mut self.last, step(character))
            && let Some(chain) = want.chains.iter().find(|c| foot.ends_with(&c.ahead_on))
        {
            let asset = std::sync::Arc::clone(&a.asset);
            a.instance.steer_event_phase(&asset.graph, &asset.clips, &want.step, &chain.ahead_on, phase, want.catch_up * dt);
        }
        a.update(dt, AnimTier::A0);
        // The swing goes by the arms' own stride, which has no jump where the character's changes clips.
        let now = step(a);
        self.wave.resize(want.chains.len(), 0.0);
        if let Some((foot, phase)) = &now {
            for (wave, chain) in self.wave.iter_mut().zip(&want.chains) {
                let by = if want.stride.together { &want.chains[0] } else { chain };
                let ahead = foot.ends_with(&by.ahead_on);
                let wave_now = (phase * std::f32::consts::PI).cos();
                *wave = if ahead { wave_now } else { -wave_now };
            }
        }
        let goal = if now.is_some() { want.stride } else { StridePose::default() };
        let share = 1.0 - (-3.0 * dt / want.blend_s.max(1e-3)).exp();
        // The host's own ease, but for a clip cut short.
        let most = if want.blend_s > 0.0 { 2.0 * dt / want.blend_s } else { 1.0 };
        self.in_view += (want.play.as_ref().map_or(0.0, |p| p.in_view) - self.in_view).clamp(-most, most);
        self.stride.raise += (goal.raise - self.stride.raise) * share;
        self.stride.swing += (goal.swing - self.stride.swing) * share;
        self.stride.apart += (goal.apart - self.stride.apart) * share;
        self.stride.together = goal.together;
    }
}

/// The eye, given in the space the arms stand in at `place`, in the arms' model space: its position, and the turn from a
/// model that looks along +Z (as clips are authored) to its look.
fn in_arms((at, look): (Vec3, Quat), place: &Transform) -> (Vec3, Quat) {
    let at = place.compute_affine().inverse().transform_point3(at);
    (at, (place.rotation.inverse() * look * Quat::from_rotation_y(std::f32::consts::PI)).normalize())
}

/// The first joint (its index in `chains`) of the arm joint `j` is on or below.
fn chain_of(skeleton: &Skeleton, chains: &[Option<usize>], j: usize) -> Option<usize> {
    let mut at = Some(j);
    while let Some(j) = at {
        if let Some(i) = chains.iter().position(|c| *c == Some(j)) {
            return Some(i);
        }
        at = skeleton.parent(j);
    }
    None
}

/// A clip's pose with its camera joint at the eye, turned with the view; per arm the swing (radians up, about its first
/// joint) and `apart` (radians outward), the slide onto the shoulder of `drawn` (the character's pose, local, `trail` in it) and `trail`. Local transforms.
#[allow(clippy::too_many_arguments)]
fn clip_pose(
    pose: &LocalPose,
    skeleton: &Skeleton,
    (camera, from_camera): (usize, Vec3),
    chains: &[Option<usize>],
    (swings, apart): (&[f32], f32),
    (want, in_view): (&ArmsClips, f32),
    (eye, view): (Vec3, Quat),
    trail: &ArmsTrail,
    drawn: &[Transform],
    out: &mut Vec<Transform>,
) {
    let mut model: Vec<Affine3A> = Vec::with_capacity(skeleton.len());
    let mut shoulders: Vec<Affine3A> = Vec::with_capacity(skeleton.len());
    for j in 0..skeleton.len() {
        let above = |of: &[Affine3A]| skeleton.parent(j).map_or(Affine3A::IDENTITY, |p| of[p]);
        model.push(above(&model) * pose.get(j).to_affine());
        shoulders.push(above(&shoulders) * drawn.get(j).map_or(Affine3A::IDENTITY, Transform::compute_affine));
    }
    // A model that looks along +Z has its right at -X.
    let place = want.place - from_camera;
    let place = Vec3::new(-place.x, place.y, place.z) - Vec3::from(model[camera].translation);
    let to_eye = Affine3A::from_rotation_translation(view, eye) * Affine3A::from_translation(place);
    for m in &mut model {
        *m = to_eye * *m;
    }
    let (right, up) = (view * Vec3::NEG_X, view * Vec3::Y);
    let moved: Vec<Affine3A> = chains
        .iter()
        .zip(swings)
        .map(|(root, swing)| {
            let Some(root) = *root else { return Affine3A::IDENTITY };
            let pivot = Vec3::from(model[root].translation);
            // About up, a turn to the right is negative.
            let outward = Quat::from_axis_angle(up, -apart * (pivot - eye).dot(right).signum());
            let slide = (Vec3::from(shoulders[root].translation) - trail.offset - pivot) * want.close;
            Affine3A::from_rotation_translation(trail.turn * outward * Quat::from_axis_angle(right, *swing), pivot + slide + trail.offset) * Affine3A::from_translation(-pivot)
        })
        .collect();
    for (j, m) in model.iter_mut().enumerate() {
        if let Some(i) = chain_of(skeleton, chains, j) {
            *m = moved[i] * *m;
        }
    }
    if in_view > 1e-3 {
        for hand in want.reach.hands.iter().filter_map(|name| skeleton.find(name)) {
            bring(&mut model, skeleton, hand, &want.reach, in_view, (eye, view));
        }
    }
    out.clear();
    out.extend((0..skeleton.len()).map(|j| Transform::from_matrix(skeleton.parent(j).map_or(model[j], |p| model[p].inverse() * model[j]).into())));
}

/// Bends the arm of `hand` so that the hand comes `share` of the way into `reach`.
fn bring(model: &mut [Affine3A], skeleton: &Skeleton, hand: usize, reach: &ViewReach, share: f32, (eye, view): (Vec3, Quat)) {
    let Some((elbow, shoulder)) = skeleton.parent(hand).and_then(|e| Some((e, skeleton.parent(e)?))) else { return };
    let [a, b, c] = [shoulder, elbow, hand].map(|j| Vec3::from(model[j].translation));
    // Right, up, ahead of the eye: a model that looks along +Z has its right at -X.
    let flip = Vec3::new(-1.0, 1.0, 1.0);
    let held = eye + view * (reach.hold(view.inverse() * (c - eye) * flip) * flip);
    let target = c.lerp(held, share);
    // The elbow stays on its side, and goes down where the arm was straight.
    let pole = b - view * Vec3::Y * (b.distance(a) * share);
    let (root, mid) = sf_anim::ik::two_bone(a, b, c, target, pole, 0.99);
    let upper = Affine3A::from_translation(a) * Affine3A::from_quat(root) * Affine3A::from_translation(-a);
    let elbow_at = upper.transform_point3(b);
    let lower = Affine3A::from_translation(elbow_at) * Affine3A::from_quat(mid) * Affine3A::from_translation(-elbow_at) * upper;
    let rest = Affine3A::from_translation(lower.transform_point3(c) - c);
    for (j, m) in model.iter_mut().enumerate() {
        let on = std::iter::successors(Some(j), |j| skeleton.parent(*j)).find(|j| [hand, elbow, shoulder].contains(j));
        match on {
            Some(j) if j == hand => *m = rest * *m,
            Some(j) if j == elbow => *m = lower * *m,
            Some(_) => *m = upper * *m,
            None => {}
        }
    }
}

/// `to` taken by `weight` into `out` (both local): an arm's first joint and what is on no arm by its place in the model, the
/// joints below by their own turns, so a blend keeps the arm's length.
fn mix(skeleton: &Skeleton, chains: &[Option<usize>], to: &[Transform], weight: f32, out: &mut [Transform]) {
    let (mut from_model, mut to_model, mut model): (Vec<Affine3A>, Vec<Affine3A>, Vec<Affine3A>) = Default::default();
    for j in 0..skeleton.len().min(to.len()).min(out.len()) {
        let above = |of: &[Affine3A]| skeleton.parent(j).map_or(Affine3A::IDENTITY, |p| of[p]);
        let (a, b) = (above(&from_model) * out[j].compute_affine(), above(&to_model) * to[j].compute_affine());
        let below = !chains.contains(&Some(j)) && chain_of(skeleton, chains, j).is_some();
        let local = if below {
            blend(&out[j], &to[j], weight)
        } else {
            let at = blend(&Transform::from_matrix(a.into()), &Transform::from_matrix(b.into()), weight);
            Transform::from_matrix((above(&model).inverse() * at.compute_affine()).into())
        };
        model.push(above(&model) * local.compute_affine());
        from_model.push(a);
        to_model.push(b);
        out[j] = local;
    }
}

fn blend(a: &Transform, b: &Transform, t: f32) -> Transform {
    Transform { translation: a.translation.lerp(b.translation, t), rotation: a.rotation.slerp(b.rotation, t), scale: a.scale.lerp(b.scale, t) }
}
