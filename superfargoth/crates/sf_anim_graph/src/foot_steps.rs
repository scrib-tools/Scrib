//! Settle steps (foot-steps.md "Design of 1"): a standing foot that has to go elsewhere is lifted and set there, one at a time,
//! instead of gliding. Part of `FootPlacement` ([`crate::procedural`]), which draws a leg by its [`Step`] while it has one and
//! by its locks else.
//!
//! The rule is Overgrowth's (`HandleFootStance`, commit 245fe48: a foot past a threshold travels to its target, led by the
//! velocity, on a low arc, and the other goes when it has landed), the threshold and the order (the one further off first)
//! those of ALS-Refactored (commit 2520189). Ideas only, no code taken over.

use glam::{Quat, Vec3};
use sf_anim::ModelPose;
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::asset::FootGuards;
use crate::compiled::Leg;
use crate::procedural::{LegState, ProceduralCx, Spring, horizontal, kept, rise_cap, yaw_about_y};

// spec: superfargoth/docs/specs/foot-steps.md
/// `anim.steps.on`: [`StepTuning::on`]. Off until the owner's look and cost.
pub const STEPS_ON: Def<bool> = def!(bool "anim.steps.on" = false)
    .help("A standing foot that has to go elsewhere (a stop, a turn on the spot) steps there instead of gliding")
    .source(Source::Reference("foot-steps.md; Overgrowth 245fe4828631 HandleFootStance"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.steps.min_m`: [`StepTuning::min`].
pub const STEPS_MIN: Def<f32> = def!(float "anim.steps.min_m" = 0.08)
    .unit(Unit::Meters)
    .range(0.0, 0.3)
    .help("A foot nearer than this to its new place stays where it stands")
    .source(Source::Reference("ALS-Refactored 25201895ab2e FootLockDistanceThreshold, 8 cm"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.steps.time_s`: [`StepTuning::time`].
pub const STEPS_TIME: Def<f32> = def!(float "anim.steps.time_s" = 0.28)
    .unit(Unit::Seconds)
    .range(0.05, 1.0)
    .help("How long a foot is in the air in a settle step")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.steps.height`: [`StepTuning::height`].
pub const STEPS_HEIGHT: Def<f32> = def!(float "anim.steps.height" = 0.2)
    .range(0.0, 1.0)
    .help("How high a settle step lifts the foot, as a share of its way")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.steps.height_max_m`: [`StepTuning::height_max`].
pub const STEPS_HEIGHT_MAX: Def<f32> = def!(float "anim.steps.height_max_m" = 0.1)
    .unit(Unit::Meters)
    .range(0.0, 0.5)
    .help("The highest a settle step lifts the foot")
    .source(Source::Reference("Overgrowth 245fe4828631 HandleFootStance, 0.1"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.steps.start_phase`: [`StepTuning::start_phase`]. Off until the owner's look and cost.
pub const STEPS_START_PHASE: Def<bool> = def!(bool "anim.steps.start_phase" = false)
    .help("A walk or run begun from standing starts at the point of its cycle nearest to where the feet stand")
    .source(Source::Reference("foot-steps.md; the foot distance of Holden's Motion-Matching 57b7250e0d34"))
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.steps.start_swing`: [`StepTuning::start_swing`].
pub const STEPS_START_SWING: Def<f32> = def!(float "anim.steps.start_swing" = 0.1)
    .range(0.0, 1.0)
    .help("How much the foot that swings counts against the one that stands when a walk looks for its starting point (0: only the standing foot counts)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// `anim.steps.fit_pace`: [`StepTuning::fit_pace`].
pub const STEPS_FIT_PACE: Def<f32> = def!(float "anim.steps.fit_pace" = 0.12)
    .range(0.0, 0.3)
    .help("How much longer or shorter the strides before a stop may get so that the walk's own last step fits (0: never; needs anim.steps.clip_parts)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The settle steps' live tunables (`anim.steps.*`).
pub const STEP_TUNABLES: &[&dyn AnyDef] = &[&STEPS_ON, &STEPS_MIN, &STEPS_TIME, &STEPS_HEIGHT, &STEPS_HEIGHT_MAX, &STEPS_START_PHASE, &STEPS_START_SWING, &STEPS_FIT_PACE];

/// [`STEP_TUNABLES`] as set now. Lengths are meters of the unscaled skeleton.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StepTuning {
    pub on: bool,
    /// A foot nearer than this to its new place stays.
    pub min: f32,
    /// A foot's time in the air, seconds.
    pub time: f32,
    /// The lift, a share of the way, and the most of it.
    pub height: f32,
    pub height_max: f32,
    /// A gait begun from standing starts at the point of its cycle whose feet are nearest to the standing ones (`GraphInstance`, `starts`).
    pub start_phase: bool,
    /// What a foot in the air counts there against one on the ground.
    pub start_swing: f32,
    /// The most the pace of a gait's cycle changes on the way to a known stop, for the feet its last step needs (`GraphInstance`, `parts`).
    pub fit_pace: f32,
}

impl Default for StepTuning {
    fn default() -> Self {
        Self {
            on: STEPS_ON.default_value(),
            min: STEPS_MIN.default_value(),
            time: STEPS_TIME.default_value(),
            height: STEPS_HEIGHT.default_value(),
            height_max: STEPS_HEIGHT_MAX.default_value(),
            start_phase: STEPS_START_PHASE.default_value(),
            start_swing: STEPS_START_SWING.default_value(),
            fit_pace: STEPS_FIT_PACE.default_value(),
        }
    }
}

/// Where the last update drew a foot (character space, carried with the world) and how fast it went there, m/s in the world.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drawn {
    pub at: Vec3,
    pub rotation: Quat,
    pub velocity: Vec3,
}

/// A leg that stands on its own spot, or is on its way to the next one.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Step {
    phase: Phase,
    /// Where the standing foot is (its ankle, with `by_toe` its toe), in the ground plane: character space, carried with the world.
    spot: Vec3,
    by_toe: bool,
    /// How the foot stands, or stood when it was lifted (carried with the world).
    facing: Quat,
    /// The foot in the pose the body is going to, character space: it moves with the body.
    goal: (Vec3, Quat),
    /// Its lock let go: it steps however near its goal is.
    must: bool,
    /// It has somewhere to go and waits for its turn.
    waits: bool,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Stand,
    /// In the air since `t` of `time` seconds, from `from` (carried with the world) at `velocity`, over an arc `lift` high.
    Swing { t: f32, time: f32, from: Vec3, velocity: Vec3, lift: f32 },
}

/// A foot in the air for this update, or standing: what `FootPlacement` draws.
pub(crate) struct Placed {
    /// The ankle; for a standing foot only its place in the ground plane.
    pub at: Vec3,
    /// Its heading over the animated foot's, radians.
    pub yaw: f32,
    /// How high it is over the ground it goes to; `None`: it stands.
    pub air: Option<f32>,
}

/// The ankle over a toe that stands at `toe_spot`, the foot turned by `yaw` over the animated one (`f`, `t` its ankle and toe).
fn over_toe(toe_spot: Vec3, yaw: f32, f: Vec3, t: Vec3) -> Vec3 {
    toe_spot + Quat::from_rotation_y(yaw) * horizontal(f - t)
}

/// Where the body will have gone in `time` seconds, braking as it does now, seen from where it is.
fn lead(velocity: Vec3, acceleration: Vec3, time: f32) -> Vec3 {
    let v = horizontal(velocity);
    let speed = v.length();
    if speed < 1e-4 || !acceleration.is_finite() {
        return Vec3::ZERO;
    }
    let brake = (-acceleration.dot(v) / speed).max(0.0);
    let way = if brake * time > speed { 0.5 * speed * speed / brake } else { speed * time - 0.5 * brake * time * time };
    v * (way / speed)
}

impl Step {
    /// A foot that stands at `spot` (its toe's with `by_toe`) and goes with `must` whatever its way.
    pub(crate) fn standing(spot: Vec3, by_toe: bool, facing: Quat, goal: (Vec3, Quat), must: bool) -> Self {
        Self { phase: Phase::Stand, spot, by_toe, facing, goal, must, waits: must }
    }

    /// Carries what stands still in the world into the frame `moved` brought the character to.
    pub(crate) fn carry(&mut self, unmove: Quat, moved: Vec3) {
        self.spot = unmove * (self.spot - moved);
        self.facing = unmove * self.facing;
        if let Phase::Swing { from, velocity, .. } = &mut self.phase {
            (*from, *velocity) = (unmove * (*from - moved), unmove * *velocity);
        }
    }

    pub(crate) fn swings(&self) -> bool {
        matches!(self.phase, Phase::Swing { .. })
    }

    /// It stands where it should: a common lock can have it.
    pub(crate) fn rests(&self) -> bool {
        !self.waits && !self.swings()
    }

    /// The standing ankle in the ground plane and its heading over the animated foot (ankle `f`, toe `toe`, rotation `rot`).
    fn stands_at(&self, f: Vec3, toe: Option<Vec3>, rot: Quat) -> (Vec3, f32) {
        let yaw = yaw_about_y(self.facing * rot.inverse());
        (toe.filter(|_| self.by_toe).map_or(self.spot, |t| over_toe(self.spot, yaw, f, t)), yaw)
    }

    /// Lifts the foot from `from`, drawn there with `facing` and `velocity`.
    fn lift(&mut self, from: Vec3, facing: Quat, velocity: Vec3, (way, turn, lever): (f32, f32, f32), rise: f32, tuning: &StepTuning) {
        let lift = (tuning.height * (way + turn * lever)).min(tuning.height_max);
        self.phase = Phase::Swing { t: 0.0, time: tuning.time.max(1e-3), from, velocity, lift: (lift - rise.max(0.0)).max(0.0) };
        (self.facing, self.must, self.waits, self.by_toe) = (facing, false, false, false);
    }

    /// One update of a foot whose animated ankle, toe and rotation are `f`, `toe`, `rot`. `ground` is the lift of the ground
    /// under an ankle there.
    pub(crate) fn advance(&mut self, (f, toe, rot): (Vec3, Option<Vec3>, Quat), (velocity, acceleration, dt): (Vec3, Vec3, f32), ground: impl Fn(Vec3) -> Option<f32>) -> Placed {
        let Phase::Swing { t, time, from, velocity: thrown, lift } = &mut self.phase else {
            let (at, yaw) = self.stands_at(f, toe, rot);
            return Placed { at, yaw, air: None };
        };
        *t += dt;
        let s = (*t / *time).clamp(0.0, 1.0);
        let place = self.goal.0 + lead(velocity, acceleration, (*time - *t).max(0.0));
        let to = place + Vec3::Y * ground(place).unwrap_or(0.0);
        let way = to - *from;
        // The throw a foot in the air comes with, never so much that it swings past its goal (Fritsch and Carlson's bound, 3).
        let throw = *thrown * *time;
        let throw = horizontal(throw).clamp_length_max(3.0 * horizontal(way).length()) + Vec3::Y * throw.y.clamp(-3.0 * way.y.abs(), 3.0 * way.y.abs());
        let eased = s * s * (3.0 - 2.0 * s);
        let at = *from + way * eased + throw * (s * (1.0 - s) * (1.0 - s)) + Vec3::Y * (*lift * 4.0 * s * (1.0 - s));
        let yaw = yaw_about_y(self.facing * rot.inverse()) * (1.0 - eased) + yaw_about_y(self.goal.1 * rot.inverse()) * eased;
        if s >= 1.0 {
            (self.phase, self.spot, self.facing) = (Phase::Stand, at, Quat::from_rotation_y(yaw) * rot);
            // Until the next plan has looked: the body may have gone on.
            self.waits = true;
        }
        Placed { at, yaw, air: Some((at.y - to.y).max(0.0)) }
    }

    /// Where the ground under this foot is looked for: under its spot (`at`), or under where it is going.
    pub(crate) fn probe(&self, at: Vec3, velocity: Vec3, acceleration: Vec3) -> Vec3 {
        match self.phase {
            Phase::Stand => at,
            Phase::Swing { t, time, .. } => self.goal.0 + lead(velocity, acceleration, (time - t).max(0.0)),
        }
    }
}

/// Starts, ends and orders the steps of an op's `legs` before they are drawn. `live`: the feet are the op's and every one of
/// them stands in the pose the body is in or going to. Otherwise all steps end where they are, into the common release.
pub(crate) fn plan(cx: &mut ProceduralCx<'_>, legs: &[u16], ls: &mut [LegState], model: &ModelPose, reaches: &[f32], guards: &FootGuards, live: bool) {
    let g = cx.graph;
    let tuning = &cx.inputs.steps;
    let animated = |leg: &Leg| {
        let foot = usize::from(leg.effector());
        (model.translation(foot), leg.toe.map(|(t, _, _)| model.translation(usize::from(t))), model.rotation(foot))
    };
    if !live {
        for (st, &li) in ls.iter_mut().zip(legs) {
            if st.step.take().is_none() {
                continue;
            }
            let Some(d) = st.drawn else { continue };
            let (f, _, rot) = animated(&g.legs[usize::from(li)]);
            let offset = horizontal(d.at - f);
            // The foot goes on from the last update's place as fast as it was drawn, not as the animated one: that is on its
            // way to another place. The release of this update takes it from there.
            st.offset_velocity = if cx.dt > 0.0 { horizontal(d.velocity) + (offset - st.offset) / cx.dt } else { Vec3::ZERO };
            (st.yaw, st.yaw_velocity) = (yaw_about_y(d.rotation * rot.inverse()), 0.0);
        }
        return;
    }
    if cx.switched {
        start(cx, legs, ls, model, reaches, guards);
    }
    if ls.iter().all(|st| st.step.is_none()) {
        return;
    }
    // Who goes: at most a third of the legs at a time (one of two), the furthest off first; a leg that would be stretched or
    // twisted past what it can take goes at once.
    let mut free = (legs.len() / 3).max(1).saturating_sub(ls.iter().filter(|st| st.step.is_some_and(|s| s.swings())).count());
    let mut waiting: Vec<(f32, usize, bool)> = Vec::new();
    let ahead = lead(cx.inputs.velocity, cx.inputs.acceleration, tuning.time);
    let mut ways = vec![(0.0, 0.0, 0.0); legs.len()];
    for (k, (st, &li)) in ls.iter_mut().zip(legs).enumerate() {
        let leg = &g.legs[usize::from(li)];
        let Some(step) = st.step.as_mut().filter(|s| !s.swings()) else { continue };
        let (f, toe, rot) = animated(leg);
        if !cx.inertializing {
            step.goal = (f, rot);
        }
        let (at, _) = step.stands_at(f, toe, rot);
        let way = horizontal(step.goal.0 + ahead - at).length();
        let turn = yaw_about_y(step.goal.1 * step.facing.inverse()).abs();
        step.waits = step.must || way > tuning.min || turn > guards.hold_angle;
        if !step.waits {
            continue;
        }
        // The foot's length: how far its tip goes when it turns on the spot.
        let lever = toe.map_or(0.0, |t| horizontal(t - f).length()).max(FOOT_LENGTH * reaches[k]);
        ways[k] = (way, turn, lever);
        let target = Vec3::new(at.x, f.y + st.height.value, at.z);
        let short = way > tuning.min && rise_cap(model, leg, target) < -guards.max_drop * reaches[k];
        waiting.push((way + turn * lever, k, short || turn > TWIST * guards.hold_angle));
    }
    waiting.sort_by(|a, b| b.2.cmp(&a.2).then(b.0.total_cmp(&a.0)));
    for (_, k, at_once) in waiting {
        if free == 0 && !at_once {
            break;
        }
        free = free.saturating_sub(1);
        let st = &mut ls[k];
        if let (Some(step), Some(d)) = (&mut st.step, st.drawn) {
            step.lift(d.at, d.rotation, Vec3::ZERO, ways[k], 0.0, tuning);
            cx.feet.stepped += 1;
        }
    }
}

/// A foot without a toe is this long, leg reaches.
const FOOT_LENGTH: f32 = 0.15; // tunables: const (a stand-in measure for rigs without a toe)
/// How many `hold_angle`s a waiting foot may stand twisted under the body before it goes whoever else is in the air.
const TWIST: f32 = 2.0; // tunables: const (the most an ankle and hip turn, about 70 degrees)

/// The body goes over into a stance: each foot stands where it is drawn, one in the air goes on to its place.
fn start(cx: &mut ProceduralCx<'_>, legs: &[u16], ls: &mut [LegState], model: &ModelPose, reaches: &[f32], guards: &FootGuards) {
    let g = cx.graph;
    let tuning = &cx.inputs.steps;
    let goal = |li: u16| cx.landing.get(usize::from(li)).copied();
    if ls.iter().any(|st| st.drawn.is_none()) || legs.iter().any(|&li| goal(li).is_none()) {
        return;
    }
    let foot = |li: u16| {
        let leg = &g.legs[usize::from(li)];
        let f = usize::from(leg.effector());
        (leg, model.translation(f), leg.toe.map(|(t, _, rest)| (model.translation(usize::from(t)), rest)), model.rotation(f))
    };
    // Off the ground: no lock holds it, and neither its ankle nor its toe is near where it stands.
    let rises: Vec<Option<f32>> = legs
        .iter()
        .zip(ls.iter())
        .zip(reaches)
        .map(|((&li, st), &reach)| {
            let (_, f, toe, _) = foot(li);
            let rise = f.y - goal(li)?.0.y;
            let low = toe.map_or(rise, |(t, rest)| rise.min(t.y - rest));
            let stood = st.lock.is_some() || st.toe_lock.is_some() || st.step.is_some_and(|s| !s.swings());
            (!stood && low > guards.toe_rise * reach).then_some(rise)
        })
        .collect();
    // None on the ground: a body that comes down, not one that stands.
    if rises.iter().all(Option::is_some) {
        return;
    }
    let mut stepped = 0;
    for (k, &li) in legs.iter().enumerate() {
        let (_, f, toe, rot) = foot(li);
        let st = &mut ls[k];
        let stands = Quat::from_rotation_y(st.heading(rot)) * rot;
        if kept(cx, guards, st, li, stands, reaches[k]).is_some() {
            continue;
        }
        let (Some(goal), Some(d)) = (goal(li), st.drawn) else { continue };
        if let Some(step) = st.step.as_mut().filter(|s| !s.swings()) {
            step.goal = goal;
            continue;
        }
        let yaw = yaw_about_y(d.rotation * rot.inverse());
        let by_toe = toe.filter(|_| st.toe_lock.is_some() || st.heel_up);
        let spot = by_toe.map_or(d.at, |(t, _)| d.at + Quat::from_rotation_y(yaw) * horizontal(t - f));
        let mut step = Step::standing(spot, by_toe.is_some(), d.rotation, goal, false);
        if rises[k].is_some() || st.step.is_some() {
            let ahead = lead(cx.inputs.velocity, cx.inputs.acceleration, tuning.time);
            let way = horizontal(goal.0 + ahead - d.at).length();
            step.lift(d.at, d.rotation, d.velocity, (way, 0.0, 0.0), rises[k].unwrap_or(f.y - goal.0.y), tuning);
            stepped += 1;
        }
        st.step = Some(step);
        (st.lock, st.toe_lock, st.steady, st.unplanting, st.heel_up) = (None, None, false, false, false);
        st.height = Spring { value: d.at.y - f.y, velocity: 0.0 };
    }
    cx.feet.stepped += stepped;
}

#[cfg(test)]
mod tests {
    use glam::Vec3;

    use super::lead;

    #[test]
    fn the_lead_is_where_the_body_will_be() {
        let v = Vec3::new(0.0, 0.0, 1.0);
        // Steady: speed times time. Stopped within the time: the braking distance. Else where it is by then.
        for (brake, time, way) in [(0.0, 0.3, 0.3), (10.0, 0.3, 0.05), (2.0, 0.25, 0.1875)] {
            let l = lead(v, Vec3::new(0.0, 0.0, -brake), time);
            assert!((l.z - way).abs() < 1e-6 && l.x == 0.0, "{brake} m/s2 over {time} s: {l}");
        }
        assert_eq!(lead(Vec3::ZERO, v, 0.3), Vec3::ZERO);
        assert!((lead(v, v, 0.3).z - 0.3).abs() < 1e-6, "speeding up counts as steady");
    }
}
