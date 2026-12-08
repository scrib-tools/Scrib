//! [`ClipRules::pose_match`](crate::ClipRules::pose_match): a clip starts and ends in the pose of the clip it joins.
//!
//! A clip made on its own (a generated or captured take) ends a few centimetres from the clip that follows, and the
//! blend between them then carries a body at rest over that gap: a drift the eye catches, whatever its length. This
//! rule closes the gap inside the clip, on the target rig, while the body moves and the feet step, and refuses a take
//! whose gap is too large to hide. It runs last, after the foot lock and the mirror (`Retargeter::clip_post`).
//!
//! 1. **Reference.** [`PoseMatch::start`] and [`PoseMatch::end`] name the clips before and after; the adapter says which
//!    product a name is on this skeleton (`AnimRules::pose_products`). [`reference_pose`]: a loop is entered at its
//!    first frame and left from where its loop starts, a one-shot is entered at its first frame and left at its last.
//! 2. **Gap.** The largest distance between a joint of the clip's end frame and the reference's, both in the
//!    character's frame (root motion taken out). Over [`PoseMatch::max_gap_m`] the take is refused.
//! 3. **Body.** At each end every joint's difference (rotation, and translation where it has one) is added to the clip,
//!    whole at the end frame and fading inwards (motion warping, Witkin and Popovic 1995). It fades over the body's own
//!    movement, not over time: never faster than [`PoseMatch::share`] of the mean joint speed, so a still body is not
//!    moved. A clip that moves too little for that spreads it over all the movement it has.
//! 4. **Feet.** A planted foot is moved by one offset for its whole stance, so it slides no more than before: the end's
//!    difference for the stance the clip starts or ends on, what the body has at that moment for one in between. The
//!    change from one to the next is made in the swing, along the foot's own path. Leg IK then puts each foot there. A
//!    foot that never lifts has no step to hide a change in: it goes from one end's place to the other's by at most
//!    [`PoseMatch::max_slide_m`], the rest of its gap stays.
//! 5. **Verdict** ([`PoseMatchStats::rejection`]): a gap over the limit, one that could not be closed (more than
//!    [`PoseMatch::max_left_m`] left), a body that moves too little to hide it ([`PoseMatch::max_share`]), or a planted
//!    foot out of the leg's reach ([`PoseMatch::max_residual_m`]). A refused clip fails its `anim.retarget` product: the
//!    slot plays its next candidate, then its fallback.
//!
//! The retarget of a matched clip also turns each foot's place with the body (`Retargeter::frames`, "stance"): without
//! it a take that turns ends on other feet than it started on, whatever the take did.
//!
//! Sources and design: `superfargoth/docs/specs/animation.md` "Pose matching". The limits are ours (`Guess`), set from a
//! survey of a game's clips.

// Frame counts are small (seconds of animation at tens of Hz): the casts between them can't wrap.
#![allow(clippy::cast_precision_loss)]

use std::collections::BTreeSet;

use glam::{Affine3A, Quat, Vec3};
use serde::{Deserialize, Serialize};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::foot_lock::{Run, planted_runs, root_of, smoothstep};
use crate::ik::{LimbGoal, limb_pole, solve_limb};
use crate::math::affine_rotation;
use crate::pelvis_fit::{FitRig, body_joint};
use crate::{Clip, FootLock, FrameClip, LocalPose, ModelPose, RigProfile, Skeleton, Trs, local_to_model};

macro_rules! bake_def {
    ($id:literal = $v:expr, $lo:expr, $hi:expr, $unit:expr, $help:literal) => {
        def!(float $id = $v)
            .range($lo, $hi)
            .unit($unit)
            .help($help)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Presentation)
            .lifetime(Lifetime::Bake)
    };
}

pub const MAX_GAP_M: Def<f32> = bake_def!("anim.cook.pose_match.max_gap_m" = 0.15, 0.0, 1.0, Unit::Meters,
    "Largest distance of a joint, m, between a clip's end and the clip it joins that the bake closes; more refuses the take");
pub const MAX_LEFT_M: Def<f32> = bake_def!("anim.cook.pose_match.max_left_m" = 0.01, 0.0, 0.5, Unit::Meters,
    "Largest distance of a joint, m, still left after a pose match (a foot that never steps); more refuses the take");
pub const MAX_SLIDE_M: Def<f32> = bake_def!("anim.cook.pose_match.max_slide_m" = 0.005, 0.0, 0.1, Unit::Meters,
    "How far a pose match may slide a foot that never lifts, m, from the place it starts on to the one it ends on");
pub const MAX_RESIDUAL_M: Def<f32> = bake_def!("anim.cook.pose_match.max_residual_m" = 0.01, 0.0, 0.2, Unit::Meters,
    "Largest leg IK miss, m, of a planted foot in a pose match; more refuses the take (the foot is out of the leg's reach)");
pub const SHARE: Def<f32> = bake_def!("anim.cook.pose_match.share" = 0.25, 0.01, 1.0, Unit::Ratio,
    "Speed of a pose match's correction, at most, as a share of the body's own mean joint speed at that moment");
pub const MAX_SHARE: Def<f32> = bake_def!("anim.cook.pose_match.max_share" = 0.6, 0.01, 10.0, Unit::Ratio,
    "The same share in a clip that moves too little for it, at most; more refuses the take (the correction would show as a drift)");

/// The pose match's tunables (a game's catalogue lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&MAX_GAP_M, &MAX_LEFT_M, &MAX_SLIDE_M, &MAX_RESIDUAL_M, &SHARE, &MAX_SHARE];

macro_rules! defaults {
    ($($f:ident => $d:ident),* $(,)?) => {
        $(fn $f() -> f32 { $d.default_value() })*
    };
}

defaults!(d_gap => MAX_GAP_M, d_left => MAX_LEFT_M, d_slide => MAX_SLIDE_M, d_residual => MAX_RESIDUAL_M, d_share => SHARE, d_max_share => MAX_SHARE);

/// The clips a clip joins, and how much of a gap to them is closed (module docs). Every limit defaults to its tunable; a
/// game's clip data may override one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PoseMatch {
    /// The clip it starts from, by the adapter's name.
    #[serde(default)]
    pub start: Option<String>,
    /// The clip it ends on.
    #[serde(default)]
    pub end: Option<String>,
    #[serde(default = "d_gap")]
    pub max_gap_m: f32,
    #[serde(default = "d_left")]
    pub max_left_m: f32,
    #[serde(default = "d_slide")]
    pub max_slide_m: f32,
    #[serde(default = "d_residual")]
    pub max_residual_m: f32,
    #[serde(default = "d_share")]
    pub share: f32,
    #[serde(default = "d_max_share")]
    pub max_share: f32,
}

impl Default for PoseMatch {
    fn default() -> Self {
        Self {
            start: None,
            end: None,
            max_gap_m: d_gap(),
            max_left_m: d_left(),
            max_slide_m: d_slide(),
            max_residual_m: d_residual(),
            share: d_share(),
            max_share: d_max_share(),
        }
    }
}

impl PoseMatch {
    /// The name at one end.
    pub fn name(&self, end: ClipEnd) -> Option<&str> {
        match end {
            ClipEnd::Start => self.start.as_deref(),
            ClipEnd::End => self.end.as_deref(),
        }
    }

    /// The same match with no refusal (measurement: the stats of a clip the limits would refuse).
    #[must_use]
    pub fn unlimited(&self) -> Self {
        Self { max_gap_m: f32::INFINITY, max_left_m: f32::INFINITY, max_residual_m: f32::INFINITY, max_share: f32::INFINITY, ..self.clone() }
    }
}

/// One end of a clip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipEnd {
    Start,
    End,
}

/// The poses (local, on the target skeleton) a clip is matched to; `None`: that end stays as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MatchPoses {
    pub start: Option<Vec<Trs>>,
    pub end: Option<Vec<Trs>>,
}

/// The pose a clip joined to `reference` at its end `end` has there (module docs, step 1).
pub fn reference_pose(reference: &Clip, end: ClipEnd) -> Vec<Trs> {
    let at = match (end, reference.loop_range) {
        (ClipEnd::End, _) => 0.0,
        (ClipEnd::Start, Some((from, _))) => from,
        (ClipEnd::Start, None) => reference.duration,
    };
    let mut pose = LocalPose::new(reference.joint_count());
    reference.sample(at, &mut pose, None);
    pose.to_vec()
}

/// What a pose match did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoseMatchStats {
    /// Largest joint distance to the reference before and after, meters, at the start and the end (`None`: no reference).
    pub start: Option<(f32, f32)>,
    pub end: Option<(f32, f32)>,
    /// Largest speed of the correction, as a share of the body's own ([`PoseMatch::share`] when the clip moves enough).
    pub share: f32,
    /// Largest slide given to a foot that never lifts, meters.
    pub max_slide_m: f32,
    /// Largest leg IK miss of a planted foot, meters.
    pub max_residual_m: f32,
}

impl PoseMatchStats {
    /// Why `rule` refuses the clip, or `None` when it passes.
    pub fn rejection(&self, rule: &PoseMatch) -> Option<String> {
        let cm = |m: f32| m * 100.0;
        let ends = [("starts", &rule.start, self.start), ("ends", &rule.end, self.end)];
        for (does, name, gap) in &ends {
            let (Some(name), Some((before, _))) = (name, gap) else { continue };
            if *before > rule.max_gap_m {
                return Some(format!("it {does} {:.1} cm from {name:?} (limit {:.1})", cm(*before), cm(rule.max_gap_m)));
            }
        }
        for (does, name, gap) in &ends {
            let (Some(name), Some((before, after))) = (name, gap) else { continue };
            if *after > rule.max_left_m {
                return Some(format!("it {does} {:.1} cm from {name:?} and {:.1} cm can't be closed (limit {:.1}): a foot never steps", cm(*before), cm(*after), cm(rule.max_left_m)));
            }
        }
        if self.share > rule.max_share {
            return Some(format!(
                "the body moves too little to hide the way to the clips it joins: {:.2} of its own speed (limit {:.2})",
                self.share, rule.max_share
            ));
        }
        (self.max_residual_m > rule.max_residual_m)
            .then(|| format!("a planted foot is {:.1} cm out of the leg's reach (limit {:.1})", cm(self.max_residual_m), cm(rule.max_residual_m)))
    }
}

impl std::fmt::Display for PoseMatchStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let gap = |g: Option<(f32, f32)>| g.map_or_else(|| "-".to_owned(), |(a, b)| format!("{:.1} -> {:.1}", a * 100.0, b * 100.0));
        write!(f, "start {} cm, end {} cm, at {:.2} of the body's speed, foot slid {:.1} cm, IK residual {:.2} cm", gap(self.start), gap(self.end), self.share, self.max_slide_m * 100.0, self.max_residual_m * 100.0)
    }
}

/// Why no pose match was applied.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum PoseMatchError {
    #[error("no rig profile with support legs on one girdle")]
    NoLegs,
    #[error("the reference pose is another skeleton's")]
    Skeleton,
}

fn model_pose(skeleton: &Skeleton, local: &[Trs]) -> ModelPose {
    let mut m = ModelPose::new(skeleton.len());
    local_to_model(skeleton, &LocalPose::from_trs(local), &mut m, &Affine3A::IDENTITY);
    m
}

/// The joints a gap is measured on: the rig's girdles, spine, neck, head and limbs down to hands and feet (not fingers,
/// hair or sockets, whose few centimetres nobody sees).
fn body_joints(profile: &RigProfile) -> Vec<usize> {
    let mut out: BTreeSet<u16> = profile.girdles.iter().map(|g| g.joint).collect();
    out.extend(profile.spine.iter().chain(profile.neck_head.iter().map(|n| &n.neck)).flat_map(|c| &c.joints));
    out.extend(profile.neck_head.iter().map(|n| n.head));
    out.extend(profile.limbs.iter().flat_map(|l| &l.joints));
    out.into_iter().map(usize::from).collect()
}

/// Largest distance between a joint of two poses, over the body's joints, meters.
pub fn pose_gap(skeleton: &Skeleton, profile: &RigProfile, a: &[Trs], b: &[Trs]) -> f32 {
    let (a, b) = (model_pose(skeleton, a), model_pose(skeleton, b));
    body_joints(profile).into_iter().map(|j| a.translation(j).distance(b.translation(j))).fold(0.0, f32::max)
}

/// `w` of the rotation `q` (from nothing to all of it).
fn part(q: Quat, w: f32) -> Quat {
    Quat::IDENTITY.slerp(if q.w < 0.0 { -q } else { q }, w)
}

/// A place's change in clip space: how far it moves, and turns about itself.
#[derive(Clone, Copy, Debug)]
struct Shift {
    by: Vec3,
    turn: Quat,
}

impl Shift {
    const NONE: Self = Self { by: Vec3::ZERO, turn: Quat::IDENTITY };

    fn mix(self, to: Self, w: f32) -> Self {
        Self { by: self.by.lerp(to.by, w), turn: self.turn.slerp(if self.turn.dot(to.turn) < 0.0 { -to.turn } else { to.turn }, w) }
    }

    /// Between two ends, each with its weight.
    fn of(start: Self, end: Self, (ws, we): (f32, f32)) -> Self {
        Self { by: start.by * ws + end.by * we, turn: part(end.turn, we) * part(start.turn, ws) }
    }

    /// How far it takes a foot over the floor: its turn counts at the toe.
    fn length(self) -> f32 {
        // tunables: const (geometry: a humanoid foot's ankle to toe, meters; only weighs a swivel against a slide)
        const TOE_M: f32 = 0.2;
        self.by.length() + self.turn.angle_between(Quat::IDENTITY) * TOE_M
    }
}

/// One end's difference to its reference: the body's per joint, the feet's in clip space.
struct End {
    joints: Vec<(Quat, Vec3)>,
    /// The body's top joint, in clip space (its translation above is left out).
    body: Vec3,
    feet: Vec<Shift>,
    gap: f32,
}

impl End {
    fn new(skeleton: &Skeleton, profile: &RigProfile, rig: &FitRig, top: usize, root: Affine3A, clip: &[Trs], reference: &[Trs]) -> Self {
        let (from, to) = (model_pose(skeleton, clip), model_pose(skeleton, reference));
        let turn = affine_rotation(&root);
        let parent = |m: &ModelPose| skeleton.parent(top).map_or(Affine3A::IDENTITY, |p| m.mats[p]);
        let joints = clip.iter().zip(reference).enumerate().map(|(j, (a, b))| {
            ((b.rotation * a.rotation.inverse()).normalize(), if j == top { Vec3::ZERO } else { b.translation - a.translation })
        });
        let feet = rig.legs.iter().map(|l| {
            let j = *l.joints.last().expect("legs have joints");
            Shift { by: turn * (to.translation(j) - from.translation(j)), turn: (turn * to.rotation(j) * (turn * from.rotation(j)).inverse()).normalize() }
        });
        Self {
            joints: joints.collect(),
            body: turn * (parent(&to).transform_point3(reference[top].translation) - parent(&from).transform_point3(clip[top].translation)),
            feet: feet.collect(),
            gap: pose_gap(skeleton, profile, clip, reference),
        }
    }

    /// No change (an end without a reference).
    fn none(skeleton: &Skeleton, rig: &FitRig) -> Self {
        Self { joints: vec![(Quat::IDENTITY, Vec3::ZERO); skeleton.len()], body: Vec3::ZERO, feet: vec![Shift::NONE; rig.legs.len()], gap: 0.0 }
    }
}

/// The share of an end's difference each frame has, from how far (`path`, meters of mean joint movement, rising) the
/// body has moved since that end; and the share of the body's speed the correction has at most.
fn weights(path: &[f32], gap: f32, share: f32) -> (Vec<f32>, f32) {
    let total = path.last().copied().unwrap_or(0.0);
    // A smoothstep's steepest part is 1.5 times its mean.
    let over = (1.5 * gap / share.max(1e-3)).min(total).max(f32::MIN_POSITIVE);
    (path.iter().map(|p| 1.0 - smoothstep(p / over)).collect(), 1.5 * gap / over)
}

/// Cumulated path of `points` frames long, from 0 at the first.
fn path_of(n: usize, step: impl Fn(usize) -> f32) -> Vec<f32> {
    // A floor so that a body at rest still has a path: the correction is then even in time.
    // tunables: const (numeric floor, meters a frame)
    const REST: f32 = 1e-5;
    let mut out = vec![0.0; n];
    for f in 1..n {
        out[f] = out[f - 1] + step(f) + REST;
    }
    out
}

/// One foot's [`Shift`] per frame (module docs, step 4; `body` the two ends' weights, `through` the body's path) and the slide a foot that never lifts is given.
fn plan_foot(feet: &[Vec3], runs: &[Run], start: Shift, end: Shift, body: &[(f32, f32)], through: &[f32], max_slide: f32) -> (Vec<Shift>, f32) {
    let n = feet.len();
    let last = n - 1;
    if let [run] = runs
        && run.start == 0
        && run.len == n
    {
        // Never lifts: both ends' places as far as the slide allows, about their middle.
        let apart = Shift { by: end.by - start.by, turn: end.turn * start.turn.inverse() }.length();
        let keep = if apart > max_slide { max_slide / apart } else { 1.0 };
        let (a, b) = (start.mix(end, 0.5 - 0.5 * keep), start.mix(end, 0.5 + 0.5 * keep));
        return (through.iter().map(|p| a.mix(b, smoothstep(p / through[last]))).collect(), apart * keep);
    }
    // Where the foot has which shift: its stances, and the clip's ends when they are in a swing.
    let mut holds: Vec<(usize, usize, Shift)> = runs
        .iter()
        .map(|r| {
            let (a, b) = (r.start, r.start + r.len - 1);
            let shift = if a == 0 {
                start
            } else if b == last {
                end
            } else {
                Shift::of(start, end, body[usize::midpoint(a, b)])
            };
            (a, b, shift)
        })
        .collect();
    if holds.first().is_none_or(|h| h.0 > 0) {
        holds.insert(0, (0, 0, start));
    }
    if holds.last().is_none_or(|h| h.1 < last) {
        holds.push((last, last, end));
    }
    let mut out = vec![Shift::NONE; n];
    for (k, &(a, b, shift)) in holds.iter().enumerate() {
        out[a..=b].fill(shift);
        if let Some(&(next, _, to)) = holds.get(k + 1) {
            let path = path_of(next - b + 1, |i| feet[b + i].distance(feet[b + i - 1]));
            let total = path.last().copied().unwrap_or(1.0).max(f32::MIN_POSITIVE);
            for (i, p) in path.iter().enumerate().take(next - b).skip(1) {
                out[b + i] = shift.mix(to, smoothstep(p / total));
            }
        }
    }
    (out, 0.0)
}

/// Makes a [`FrameClip`] start and end in `poses` on its target rig (module docs) and measures it. `contacts`: how its
/// planted feet are found. The clip is changed even when [`PoseMatchStats::rejection`] then refuses it. Not for additive
/// clips (callers skip those). A clip that loops whole joins itself: with one pose given, both its ends get it.
pub fn match_frame_clip(
    skeleton: &Skeleton,
    profile: &RigProfile,
    clip: &mut FrameClip,
    rule: &PoseMatch,
    poses: &MatchPoses,
    contacts: &FootLock,
) -> Result<PoseMatchStats, PoseMatchError> {
    let mut stats = PoseMatchStats::default();
    let (joints, n) = (skeleton.len(), clip.frame_count);
    let (mut to_start, mut to_end) = (poses.start.as_deref(), poses.end.as_deref());
    if clip.loops_whole() {
        (to_start, to_end) = (to_start.or(to_end), to_end.or(to_start));
    }
    if (to_start.is_none() && to_end.is_none()) || n < 2 || clip.frames.len() != n * joints {
        return Ok(stats);
    }
    if [to_start, to_end].into_iter().flatten().any(|p| p.len() != joints) {
        return Err(PoseMatchError::Skeleton);
    }
    let rig = FitRig::from_profile(profile).filter(|r| !r.legs.is_empty()).ok_or(PoseMatchError::NoLegs)?;
    let top = body_joint(skeleton, rig.pelvis);
    let roots: Vec<Affine3A> = (0..n).map(|f| root_of(clip, f)).collect();
    let frame = |f: usize| f * joints..(f + 1) * joints;
    let end_of = |to: Option<&[Trs]>, f: usize| to.map_or_else(|| End::none(skeleton, &rig), |p| End::new(skeleton, profile, &rig, top, roots[f], &clip.frames[frame(f)], p));
    let (start, end) = (end_of(to_start, 0), end_of(to_end, n - 1));

    // Where every joint is, clip space: the body's movement and the feet's.
    let places: Vec<Vec<Vec3>> = (0..n)
        .map(|f| {
            let m = model_pose(skeleton, &clip.frames[frame(f)]);
            (0..joints).map(|j| roots[f].transform_point3(m.translation(j))).collect()
        })
        .collect();
    let foot_rotations: Vec<Vec<Quat>> = (0..n)
        .map(|f| {
            let m = model_pose(skeleton, &clip.frames[frame(f)]);
            rig.legs.iter().map(|l| affine_rotation(&roots[f]) * m.rotation(*l.joints.last().expect("legs have joints"))).collect()
        })
        .collect();
    let step = |f: usize| places[f].iter().zip(&places[f - 1]).map(|(a, b)| a.distance(*b)).sum::<f32>() / joints as f32;
    let from_start = path_of(n, step);
    let (ws, share_start) = weights(&from_start, start.gap, rule.share);
    let (mut we, share_end) = weights(&path_of(n, |f| step(n - f)), end.gap, rule.share);
    we.reverse();
    stats.share = share_start.max(share_end);
    let body: Vec<(f32, f32)> = ws.into_iter().zip(we).collect();

    let feet: Vec<Vec<Vec3>> = rig.legs.iter().map(|l| places.iter().map(|p| p[*l.joints.last().expect("legs have joints")]).collect()).collect();
    let runs = planted_runs(clip, &feet, &roots, false, Affine3A::IDENTITY, contacts);
    let mut shifts = Vec::with_capacity(feet.len());
    for (k, (foot, runs)) in feet.iter().zip(&runs).enumerate() {
        let (shift, slide) = plan_foot(foot, runs, start.feet[k], end.feet[k], &body, &from_start, rule.max_slide_m);
        stats.max_slide_m = stats.max_slide_m.max(slide);
        shifts.push(shift);
    }

    for f in 0..n {
        let (ws, we) = body[f];
        let pose = &mut clip.frames[frame(f)];
        for (t, (a, b)) in pose.iter_mut().zip(start.joints.iter().zip(&end.joints)) {
            t.rotation = (part(b.0, we) * part(a.0, ws) * t.rotation).normalize();
            t.translation += a.1 * ws + b.1 * we;
        }
        let mut lp = LocalPose::from_trs(pose);
        let mut mp = ModelPose::new(joints);
        local_to_model(skeleton, &lp, &mut mp, &Affine3A::IDENTITY);
        let parent = skeleton.parent(top).map_or(Affine3A::IDENTITY, |p| mp.mats[p]);
        let to_model = affine_rotation(&roots[f]).inverse();
        let moved = affine_rotation(&parent).inverse() * (to_model * (start.body * ws + end.body * we));
        lp.set_translation(top, lp.get(top).translation + moved);
        local_to_model(skeleton, &lp, &mut mp, &Affine3A::IDENTITY);
        for (k, leg) in rig.legs.iter().enumerate() {
            let shift = shifts[k][f];
            let position = roots[f].inverse().transform_point3(feet[k][f] + shift.by);
            let rotation = to_model * shift.turn * foot_rotations[f][k];
            let span = leg.solver.span(leg.joints.len()).max(2).min(leg.joints.len());
            let axis = leg.pole_axis.map(|a| mp.rotation(rig.pelvis) * a);
            let bend = limb_pole(&mp, &leg.joints[leg.joints.len() - span..], axis);
            let goal = LimbGoal { position, rotation: Some(rotation), pole: bend, weight: 1.0 };
            let miss = solve_limb(skeleton, &mut lp, &mut mp, &Affine3A::IDENTITY, &leg.joints, leg.solver, &goal);
            if runs[k].iter().any(|r| (r.start..r.start + r.len).contains(&f)) {
                stats.max_residual_m = stats.max_residual_m.max(miss);
            }
        }
        for (j, t) in pose.iter_mut().enumerate() {
            *t = lp.get(j);
        }
    }
    let left = |to: Option<&[Trs]>, was: &End, f: usize| to.map(|p| (was.gap, pose_gap(skeleton, profile, &clip.frames[frame(f)], p)));
    stats.start = left(to_start, &start, 0);
    stats.end = left(to_end, &end, n - 1);
    Ok(stats)
}
