//! The body over its feet (locomotion.md "Hips, lean and spring"): how far the hips follow the feet
//! ([`OpSpec::FootPlacement`](crate::asset::OpSpec::FootPlacement) `keep_length`, `stretch`), and how the body leans as it
//! speeds up, brakes and turns ([`OpSpec::BodySway`](crate::asset::OpSpec::BodySway)).
//!
//! After Overgrowth (Apache-2.0, commit 245fe48):
//! - `Source/Objects/movementobject.cpp` `DoHipIK`: the hips go where each leg has the length its animation gives it, on
//!   average. Ours stays within what the planted legs reach and the graph's own limits, and only ever raises the hips from
//!   where the lowest foot would pull them.
//! - `Data/Scripts/aschar.as` `HandleAccelTilt`: the body tilts by its low-passed acceleration. Theirs turns the feet along and
//!   tilts with the speed too; ours leans over the feet, which stay where the clip and the ground have them, and eases into its
//!   limit instead of hitting it.

use std::f32::consts::LN_2;

use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use sf_anim::ik::rotate_joint;
use sf_anim::spring::damper;
use sf_anim::{LocalPose, ModelPose};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};

use crate::compiled::Op;
use crate::procedural::{ProceduralCx, ROOT, Spring, countered, gate_value, horizontal, legs_physics, reach, shift_probes, solve_leg, translate_joint};

/// `anim.body.hips`: [`BodyTuning::hips`]. On since the owner's check of 2026-12-08; walking uphill the body bobs a few mm
/// more per step with it (measured, locomotion.md "Hips, lean and spring").
pub const BODY_HIPS: Def<bool> = def!(bool "anim.body.hips" = true)
    .help("On uneven ground the hips go where the legs keep their animated length (off: down to the lowest foot)")
    .source(Source::Reference("Overgrowth 245fe48 DoHipIK; locomotion.md \"Hips, lean and spring\""))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.body.lean`: [`BodyTuning::lean`]. On since the owner's check of 2026-12-08; at a sprint start the hips jolt a little
/// more with it, and a few knees bend faster (measured, locomotion.md "Hips, lean and spring").
pub const BODY_LEAN: Def<bool> = def!(bool "anim.body.lean" = true)
    .help("The body leans into its starts, stops and turns, over the feet")
    .source(Source::Reference("Overgrowth 245fe48 HandleAccelTilt; locomotion.md \"Hips, lean and spring\""))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.body.lean_scale`: [`BodyTuning::lean_scale`].
pub const BODY_LEAN_SCALE: Def<f32> = def!(float "anim.body.lean_scale" = 1.0)
    .range(0.0, 2.0)
    .help("How strongly the body leans into its starts, stops and turns, times each graph's own gains (their limit stays)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The body's live tunables (`anim.body.*`).
pub const BODY_TUNABLES: &[&dyn AnyDef] = &[&BODY_HIPS, &BODY_LEAN, &BODY_LEAN_SCALE];

/// [`BODY_TUNABLES`] as set now, over every graph's own numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyTuning {
    /// `keep_length` of every graph counts (off: 0).
    pub hips: bool,
    /// `BodySway::lean` of every graph counts (off: no lean).
    pub lean: bool,
    /// Times the gains of `BodySway::lean`.
    pub lean_scale: f32,
}

impl Default for BodyTuning {
    fn default() -> Self {
        Self { hips: BODY_HIPS.default_value(), lean: BODY_LEAN.default_value(), lean_scale: BODY_LEAN_SCALE.default_value() }
    }
}

impl BodyTuning {
    /// These for a character whose host lets it sway by `share` (0-1: none, all).
    #[must_use]
    pub fn swaying(mut self, share: f32) -> Self {
        self.lean_scale *= share;
        self
    }
}

/// How a body leans with its acceleration ([`OpSpec::BodySway`](crate::asset::OpSpec::BodySway)). What a graph file leaves out
/// is 0, and it has to say `max` and `accel_halflife`: the numbers are the body's, not the code's.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LeanSpec {
    /// Radians toward the acceleration per m/s²: speeding up, braking, to either side (a turn at speed). 0: none.
    pub forward: f32,
    pub back: f32,
    pub side: f32,
    /// The angle it eases into however hard the push, radians.
    pub max: f32,
    /// What it turns about: 0 the ground under the hips, 1 the hips (the trunk alone leans), in between.
    pub pivot: f32,
    /// Half-life of the velocity's low-pass the acceleration is read from, seconds.
    pub accel_halflife: f32,
    /// Half-life with which the body follows, seconds.
    pub halflife: f32,
    /// `(m/s, share)`, speeds rising: how much of the lean a body has at that speed, straight lines between. Empty: all of it.
    pub by_speed: Vec<(f32, f32)>,
}

impl LeanSpec {
    /// The share of the lean at horizontal `speed`, m/s.
    pub(crate) fn share(&self, speed: f32) -> f32 {
        let (Some(&first), Some(&last)) = (self.by_speed.first(), self.by_speed.last()) else { return 1.0 };
        if speed <= first.0 {
            return first.1;
        }
        self.by_speed.windows(2).find(|w| speed <= w[1].0).map_or(last.1, |w| w[0].1 + (w[1].1 - w[0].1) * (speed - w[0].0) / (w[1].0 - w[0].0).max(1e-6))
    }

    /// The lean's angles toward +X and +Z (radians) at `acceleration`, m/s², both character space.
    pub(crate) fn tilt(&self, acceleration: Vec2, speed: f32, scale: f32) -> Vec2 {
        let along = if acceleration.y >= 0.0 { self.forward } else { self.back };
        let asked = Vec2::new(self.side * acceleration.x, along * acceleration.y) * self.share(speed) * scale;
        let angle = asked.length();
        if angle > 1e-6 { asked * (self.max * (angle / self.max).tanh() / angle) } else { Vec2::ZERO }
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        let numbers = [self.forward, self.back, self.side, self.max, self.pivot, self.accel_halflife, self.halflife];
        let finite = numbers.iter().chain(self.by_speed.iter().flat_map(|(v, s)| [v, s])).all(|x| x.is_finite());
        if !finite || self.accel_halflife <= 0.0 || self.halflife < 0.0 || self.max <= 0.0 {
            return Err("BodySway lean: finite numbers, max and accel_halflife over 0, halflife 0 or more".into());
        }
        if self.by_speed.windows(2).any(|w| w[1].0 <= w[0].0) {
            return Err("BodySway lean: the speeds of by_speed rise".into());
        }
        Ok(())
    }
}

/// The low-pass of half-life `halflife` after `dt`, of an input that went straight from `from` to `to` meanwhile: the same at any
/// update rate, which holding the input still for the update is not.
fn follow(value: Vec2, from: Vec2, to: Vec2, halflife: f32, dt: f32) -> Vec2 {
    let x = LN_2 * dt / halflife.max(1e-5);
    let e = (-x).exp();
    let behind = (from - value) * e + (to - from) * if x > 1e-4 { (1.0 - e) / x } else { 1.0 };
    to - behind
}

/// A `BodySway` op's state. Vectors are horizontal (x, z) in character space and turn back as the body turns.
#[derive(Clone, Debug, Default)]
pub(crate) struct SwayState {
    /// The op's weight (`None` until the first update sets it, and the velocity, without blending).
    weight: Option<Spring>,
    /// The velocity at the last update and its low-pass.
    velocity: Vec2,
    slow: Vec2,
    /// The lean asked for at the last update and the one that follows it, radians toward +X and +Z.
    goal: Vec2,
    tilt: Vec2,
    /// How far the hips are down so that the legs reach, and the need they hold (as `StrideWarp`'s).
    drop: (Spring, f32),
}

impl SwayState {
    /// How much of the op the pose still shows (it is cut only near 0).
    pub(crate) fn shown(&self) -> f32 {
        if self.tilt.length() > 1e-3 || self.drop.0.value > 1e-3 { self.weight.map_or(0.0, |w| w.value) } else { 0.0 }
    }
}

/// `BodySway`: turns the root joint (`pelvis`) and all that hangs from it toward the acceleration and solves the legs back to
/// where the feet stand; a foot in mid-swing goes with the body. `fading`: past the LOD cut-off.
pub(crate) fn body_sway(cx: &mut ProceduralCx<'_>, op: &Op, st: &mut SwayState, fading: bool, local: &mut LocalPose, model: &mut ModelPose) {
    let Op::BodySway { pelvis, legs, lean, counter, land, pelvis_halflife, hold, max_drop, blend_halflife, gate } = op else { return };
    let (g, s, dt, tuning) = (cx.graph, cx.skeleton, cx.dt, &cx.inputs.body);
    // A full-body montage, physics and the LOD cut-off own the body.
    let own = if fading || cx.hidden { 0.0 } else { 1.0 - legs_physics(cx, legs) };
    let fresh = st.weight.is_none();
    let weight = st.weight.get_or_insert(Spring { value: own, velocity: 0.0 }).update(own, *blend_halflife, dt).clamp(0.0, 1.0);

    let v = horizontal(cx.inputs.velocity);
    let (v, yaw) = (Vec2::new(v.x, v.z), if fresh { 0.0 } else { cx.inputs.moved.yaw });
    if !(v.is_finite() && yaw.is_finite() && weight.is_finite()) {
        *st = SwayState::default();
        return;
    }
    if fresh {
        (st.velocity, st.slow) = (v, v);
    }
    if let Some(lean) = lean {
        // What was measured before this update's turn, in the frame after it.
        let (sin, cos) = yaw.sin_cos();
        let turned = |a: Vec2| Vec2::new(a.x * cos - a.y * sin, a.x * sin + a.y * cos);
        let (before, goal) = (turned(st.velocity), turned(st.goal));
        st.slow = follow(turned(st.slow), before, v, lean.accel_halflife, dt);
        st.velocity = v;
        let acceleration = (v - st.slow) * (LN_2 / lean.accel_halflife);
        let scale = if tuning.lean { tuning.lean_scale.max(0.0) } else { 0.0 } * gate_value(cx, *gate);
        st.goal = lean.tilt(acceleration, v.length().max(st.slow.length()), scale);
        st.tilt = follow(turned(st.tilt), goal, st.goal, lean.halflife, dt);
    }

    let tilt = st.tilt * weight;
    let angle = tilt.length();
    if angle < 1e-5 && st.drop.0.value < 1e-5 && st.drop.1 < 1e-5 {
        st.drop = (Spring::default(), 0.0);
        return;
    }
    // Up tips toward the lean: about up × lean.
    let turn = if angle < 1e-5 { Quat::IDENTITY } else { Quat::from_axis_angle(Vec3::new(tilt.y, 0.0, -tilt.x) / angle, angle) };
    let hips = model.translation(usize::from(*pelvis));
    let about = hips.with_y(hips.y * lean.as_ref().map_or(0.0, |l| l.pivot));
    // The drop that lets every leg reach its foot, a leg as long as the clip has it counting as reaching; held and followed
    // as `StrideWarp`'s, so that the hips settle through the steps of a lean instead of bobbing with each.
    let (mut need, mut shortest) = (0.0f32, f32::INFINITY);
    let mut feet = Vec::with_capacity(legs.len());
    for &li in legs {
        let leg = &g.legs[usize::from(li)];
        let (hip, foot) = (model.translation(usize::from(leg.solved()[0])), model.translation(usize::from(leg.effector())));
        let reach = reach(model, leg);
        // Keeping a foot that swings behind the body would pull the hips down and the knee straight.
        let planted = leg.contact.map_or(0.0, |c| cx.curves[usize::from(c)]).clamp(0.0, 1.0);
        let free = (about + turn * (foot - about) - foot) * (1.0 - landing_share(foot.y - leg.sole, land * reach).max(planted));
        shift_probes(cx.probes, leg, li, horizontal(free));
        need = need.max(-rise_to_length(about + turn * (hip - about), foot + free, reach.max(hip.distance(foot))));
        shortest = shortest.min(reach);
        feet.push((leg, foot + free, model.rotation(usize::from(leg.effector()))));
    }
    let limit = if shortest.is_finite() { max_drop * shortest } else { 0.0 };
    st.drop.1 = damper(st.drop.1, 0.0, *hold, dt).max(need).min(limit);
    let down = st.drop.0.update(st.drop.1, *pelvis_halflife, dt).clamp(0.0, limit) * weight;

    let shift = about + turn * (hips - about) - hips - Vec3::Y * down;
    if !(shift.is_finite() && turn.is_finite()) {
        *st = SwayState::default();
        return;
    }
    let pelvis = usize::from(*pelvis);
    countered(s, local, model, counter, |local, model| {
        translate_joint(s, local, model, pelvis, shift);
        rotate_joint(s, local, model, &ROOT, pelvis, turn);
    });
    for (leg, foot, rotation) in feet {
        solve_leg(s, local, model, leg, foot, Some(rotation), 1.0);
    }
}

/// How far a limb's root at `hip` has to rise for the limb to be `length` long to `target`; as far as it gets when the
/// target is further than that to the side.
pub(crate) fn rise_to_length(hip: Vec3, target: Vec3, length: f32) -> f32 {
    let d = Vec3::new(target.x - hip.x, 0.0, target.z - hip.z).length();
    target.y - hip.y + if d < length { (length * length - d * d).sqrt() } else { 0.0 }
}

/// What the hips make of a girdle's legs: gathered leg by leg ([`LegLengths::add`]).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LegLengths {
    sum: f32,
    count: f32,
    /// The highest rise at which every leg that carries the body keeps to its share of stretch, and to its reach.
    stretched: f32,
    reached: f32,
}

impl Default for LegLengths {
    fn default() -> Self {
        Self { sum: 0.0, count: 0.0, stretched: f32::INFINITY, reached: f32::INFINITY }
    }
}

impl LegLengths {
    /// A leg from `hip` whose animated foot is at `foot` and goes to `target`; `reach` is its longest. `carries` is how much
    /// of the body it has (1 planted, 0 in mid-swing): a swinging leg holds the hips `slack` lower only, so that its limit
    /// comes back as the foot comes down and not in the frame it lands.
    pub(crate) fn add(&mut self, hip: Vec3, foot: Vec3, target: Vec3, reach: f32, (carries, slack): (f32, f32), stretch: f32) {
        let length = hip.distance(foot).min(reach);
        self.sum += rise_to_length(hip, target, length);
        self.count += 1.0;
        let free = (1.0 - carries) * slack;
        self.stretched = self.stretched.min(rise_to_length(hip, target, length + stretch * (reach - length)) + free);
        self.reached = self.reached.min(rise_to_length(hip, target, reach) + free);
    }

    /// The girdle's goal and the bound of its spring, `keep` of the way from the lowest foot's (`goal`, `cap`): never under them.
    pub(crate) fn fit(&self, keep: f32, goal: f32, cap: f32) -> (f32, f32) {
        if keep <= 0.0 || self.count == 0.0 {
            return (goal, cap);
        }
        let mean = (self.sum / self.count).min(self.stretched);
        let to = |from: f32, to: f32| if to > from { if keep >= 1.0 { to } else { from + keep * (to - from) } } else { from };
        (to(goal, mean), to(cap, self.reached))
    }
}

/// How much of the body a foot `height` over where it stands is about to carry, 0-1: all of it on the ground, none from `land` on.
pub(crate) fn landing_share(height: f32, land: f32) -> f32 {
    let x = if land > 0.0 { (height / land).clamp(0.0, 1.0) } else { f32::from(height > 0.0) };
    1.0 - x * x * (3.0 - 2.0 * x)
}
