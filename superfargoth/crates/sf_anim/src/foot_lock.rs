//! [`ClipRules::foot_lock`](crate::ClipRules::foot_lock): foot-contact
//! clean-up of a clip on its target rig at cook time, and the verdict that
//! rejects a clip whose feet would still slide (motion-quality.md Goal 1,
//! BG-193).
//!
//! The retarget's leg pin (`Retargeter::frames`) puts the target's feet where
//! the source's are, so it carries a source's skate over faithfully; nothing
//! else holds a planted foot still in the clip. This rule does, after the root
//! track and the pelvis fit and before the mirror (`Retargeter::clip_post`):
//!
//! 1. **Jitter.** Joint rotations are smoothed with a Gaussian (sign-aligned
//!    quaternions, sigma [`FootLock::smooth_s`]); the smoothing tapers to
//!    nothing at a one-shot clip's first and last frames, so the hub poses a
//!    piece starts and ends on stay exact, and wraps around a loop.
//! 2. **Contacts.** Each leg's foot joint, in clip space (the root track's
//!    position and heading times the model pose), is planted while its height
//!    above that foot's floor (its [`FootLock::floor_quantile`] height in the
//!    clip) stays under [`FootLock::plant_m`], until it rises over
//!    [`FootLock::release_m`] (a Schmitt trigger). Low is not enough in a
//!    travelling clip: a walk's swing foot crosses the plant band before it
//!    lands (BG-200). So a swing at either edge of a low run is freed, low and
//!    slow being a contact as in Kimodo's own labels
//!    (`kimodo/motion_rep/feet.py`). From the edge inwards: the frames where the
//!    foot overtakes the body at [`FootLock::swing_speed`] or more (furniture
//!    slides measure 0.3-0.65 m/s under a still body, a short step 1.8), then
//!    the ones it brakes in, losing its speed at [`FootLock::swing_brake`] per
//!    second or faster, until it is slow: under [`FootLock::plant_speed`], or under
//!    [`FootLock::plant_speed_ratio`] of the body's speed when that is more (a
//!    path-forced jog skates at 0.8 m/s under a body at 4.5). A step inside a low
//!    run (a turn on the spot lifts its feet 1-5 cm) splits it by the same test: the
//!    foot goes from slow over [`FootLock::swing_speed`] to slow again, and
//!    gains and loses its speed at that rate on average. The speed test
//!    never excuses a slide: a foot dragged between two spots, sliding on
//!    after it lands (a slide keeps its speed) or carried along under the body
//!    stays planted, and shows as a correction the verdict rejects. Runs
//!    shorter than [`FootLock::min_run_s`] are dropped. On a loop a run
//!    through the seam is one run.
//! 3. **Targets** (ground plane only; the height stays the animation's, so
//!    heel and toe roll survive). A run holding the clip's first frame locks
//!    there, one holding the last frame locks there, otherwise at its mean
//!    (`GenMM` `constrain_from_contact`). A one-shot run holding both ends
//!    (a foot that never lifts) moves from the first frame's spot to the
//!    last's, so both hub joins stay exact: when they are more than
//!    [`FootLock::conflict_m`] apart that is a conflict (the feet slide
//!    between hubs) and rejects the clip.
//! 4. **Blend.** Inside a run the foot is on its target; around it the
//!    correction fades out over [`FootLock::blend_s`] with a smoothstep
//!    (`GenMM`'s `2t³ - 3t² + 1` over ~5 frames; Kovar et al. 2002 blend the IK
//!    change into the neighbouring frames). A one-shot clip can start or end in
//!    a swing, with no room for the fade: when it would move the foot at the
//!    clip's first or last frame by more than [`FootLock::end_move_m`], it
//!    runs inside the run instead, so the clip joins the next one where the
//!    take does. Then two-bone leg IK reaches the
//!    goal, keeping the animated foot rotation (as `pelvis_fit` solves). With
//!    [`FootLock::max_drop_m`] (off by default) the body first sinks, smoothly
//!    and by no more than that, where a locked foot is out of the leg's reach:
//!    a gait's leg is nearly straight at both ends of a stance. Every foot
//!    keeps its own height and path.
//! 5. **Verdict** ([`FootLockStats::rejection`]): a conflict, a travelling loop
//!    with a foot that never plants (a stride needs both), a correction
//!    larger than [`FootLock::max_correction_m`] (the take slides more than a
//!    clean-up should hide: the body would read as dragged), or an IK
//!    residual over [`FootLock::max_residual_m`] (a locked foot out of the
//!    leg's reach). A rejected clip fails its `anim.retarget` product, and
//!    the graph compile then takes the slot's next candidate or its fallback
//!    (`sf_anim_graph` steps: a reference whose product fails is missing).
//!
//! Sources: `superfargoth/docs/research/animation/furniture-footlock-2026-12-03.md`
//! (`GenMM` `utils/contact.py`; Kovar, Schreiner, Gleicher 2002). The thresholds
//! are ours (no source publishes any): Guess, printed by the `foot_lock_survey`
//! measurement over the generated takes.

// Frame counts and indices are small (seconds of animation at tens of Hz): the casts between them can't wrap.
#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap, clippy::cast_precision_loss)]

use glam::{Affine3A, Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::ik::{LimbGoal, limb_pole, solve_limb};
use crate::math::align_hemisphere;
use crate::pelvis_fit::FitRig;
use crate::{FrameClip, LocalPose, ModelPose, RigProfile, Skeleton, local_to_model};

macro_rules! bake_def {
    ($ty:ident $id:literal = $v:expr, $lo:expr, $hi:expr, $unit:expr, $help:literal) => {
        def!($ty $id = $v)
            .range($lo, $hi)
            .unit($unit)
            .help($help)
            .source(Source::Guess)
            .scope(Scope::Dev)
            .net(Net::Presentation)
            .lifetime(Lifetime::Bake)
    };
}

pub const PLANT_M: Def<f32> = bake_def!(float "anim.cook.foot_lock.plant_m" = 0.03, 0.0, 0.2, Unit::Meters,
    "Foot joint height above its floor, m, under which a foot-locked clip's foot plants");
pub const RELEASE_M: Def<f32> = bake_def!(float "anim.cook.foot_lock.release_m" = 0.05, 0.0, 0.3, Unit::Meters,
    "Foot joint height above its floor, m, over which a planted foot lifts (Schmitt release, above plant_m)");
pub const PLANT_SPEED: Def<f32> = bake_def!(float "anim.cook.foot_lock.plant_speed" = 0.3, 0.0, 5.0, Unit::None,
    "Ground speed, m/s, over which a low foot at the edge of its run is still swinging (annotate.rs CONTACT_SPEED on a 0.9 m leg; Kimodo labels at 0.15)");
pub const PLANT_SPEED_RATIO: Def<f32> = bake_def!(float "anim.cook.foot_lock.plant_speed_ratio" = 0.35, 0.0, 1.0, Unit::Ratio,
    "The same limit as a share of the body's ground speed, used when it is higher (a skating stance in a fast gait still plants)");
pub const SWING_SPEED: Def<f32> = bake_def!(float "anim.cook.foot_lock.swing_speed" = 1.0, 0.0, 10.0, Unit::None,
    "Ground speed, m/s, a low foot must reach (and pass the body's) at a run's edge to count as stepping, not sliding");
pub const SWING_BRAKE: Def<f32> = bake_def!(float "anim.cook.foot_lock.swing_brake" = 10.7, 0.0, 100.0, Unit::None,
    "Rate, 1/s, at which a landing foot must lose its speed to be still swinging (exponential: 10.7 leaves 0.7 of it per frame at 30 Hz; a slide keeps its speed)");
pub const MAX_DROP_M: Def<f32> = bake_def!(float "anim.cook.foot_lock.max_drop_m" = 0.0, 0.0, 0.3, Unit::Meters,
    "How far a foot lock may lower the body, m, to bring a locked foot into the leg's reach (0: never)");
pub const FLOOR_QUANTILE: Def<f32> = bake_def!(float "anim.cook.foot_lock.floor_quantile" = 0.02, 0.0, 0.5, Unit::Ratio,
    "Quantile of a foot joint's heights in the clip taken as its floor (low, not the minimum: one dipping frame)");
pub const MIN_RUN_S: Def<f32> = bake_def!(float "anim.cook.foot_lock.min_run_s" = 0.1, 0.0, 1.0, Unit::Seconds,
    "Shortest planted run, s, a foot lock keeps (shorter ones are a swing grazing the floor)");
pub const BLEND_S: Def<f32> = bake_def!(float "anim.cook.foot_lock.blend_s" = 0.17, 0.0, 1.0, Unit::Seconds,
    "Smoothstep fade of a foot-lock correction outside its run, s (GenMM: 5 frames at 30 Hz)");
pub const SMOOTH_S: Def<f32> = bake_def!(float "anim.cook.foot_lock.smooth_s" = 0.05, 0.0, 0.5, Unit::Seconds,
    "Gaussian sigma, s, of the joint-rotation jitter smoothing before contacts are found (0: off)");
pub const CONFLICT_M: Def<f32> = bake_def!(float "anim.cook.foot_lock.conflict_m" = 0.02, 0.0, 0.2, Unit::Meters,
    "A one-shot clip whose foot never lifts but ends this far from where it started, m, is rejected (it slides between hubs)");
pub const END_MOVE_M: Def<f32> = bake_def!(float "anim.cook.foot_lock.end_move_m" = 0.005, 0.0, 0.1, Unit::Meters,
    "Most a fade may move a foot at a one-shot clip's first or last frame, m; a fade that would move it more runs inside the stance instead");
pub const MAX_CORRECTION_M: Def<f32> = bake_def!(float "anim.cook.foot_lock.max_correction_m" = 0.12, 0.0, 1.0, Unit::Meters,
    "Largest foot move, m, a foot lock may make to hold a planted foot; more rejects the clip (it slides too much to hide)");
pub const MAX_RESIDUAL_M: Def<f32> = bake_def!(float "anim.cook.foot_lock.max_residual_m" = 0.01, 0.0, 0.2, Unit::Meters,
    "Largest leg IK miss, m, of a foot lock; more rejects the clip (a locked foot out of the leg's reach)");

/// The foot lock's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &PLANT_M,
    &RELEASE_M,
    &PLANT_SPEED,
    &PLANT_SPEED_RATIO,
    &SWING_SPEED,
    &SWING_BRAKE,
    &MAX_DROP_M,
    &FLOOR_QUANTILE,
    &MIN_RUN_S,
    &BLEND_S,
    &SMOOTH_S,
    &CONFLICT_M,
    &END_MOVE_M,
    &MAX_CORRECTION_M,
    &MAX_RESIDUAL_M,
];

macro_rules! defaults {
    ($($f:ident => $d:ident),* $(,)?) => {
        $(fn $f() -> f32 { $d.default_value() })*
    };
}

defaults!(
    d_plant => PLANT_M, d_release => RELEASE_M, d_speed => PLANT_SPEED, d_speed_ratio => PLANT_SPEED_RATIO, d_swing => SWING_SPEED, d_brake => SWING_BRAKE, d_drop => MAX_DROP_M, d_floor => FLOOR_QUANTILE, d_min_run => MIN_RUN_S, d_blend => BLEND_S,
    d_smooth => SMOOTH_S, d_conflict => CONFLICT_M, d_end_move => END_MOVE_M, d_correction => MAX_CORRECTION_M, d_residual => MAX_RESIDUAL_M,
);

/// Foot-contact clean-up and rejection of a clip on its target rig (module docs).
/// Every field defaults to its tunable; a game's clip data may override one.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FootLock {
    #[serde(default = "d_plant")]
    pub plant_m: f32,
    #[serde(default = "d_release")]
    pub release_m: f32,
    #[serde(default = "d_speed")]
    pub plant_speed: f32,
    #[serde(default = "d_speed_ratio")]
    pub plant_speed_ratio: f32,
    #[serde(default = "d_swing")]
    pub swing_speed: f32,
    #[serde(default = "d_brake")]
    pub swing_brake: f32,
    #[serde(default = "d_drop")]
    pub max_drop_m: f32,
    #[serde(default = "d_floor")]
    pub floor_quantile: f32,
    #[serde(default = "d_min_run")]
    pub min_run_s: f32,
    #[serde(default = "d_blend")]
    pub blend_s: f32,
    #[serde(default = "d_smooth")]
    pub smooth_s: f32,
    #[serde(default = "d_conflict")]
    pub conflict_m: f32,
    #[serde(default = "d_end_move")]
    pub end_move_m: f32,
    #[serde(default = "d_correction")]
    pub max_correction_m: f32,
    #[serde(default = "d_residual")]
    pub max_residual_m: f32,
}

impl Default for FootLock {
    fn default() -> Self {
        Self {
            plant_m: d_plant(),
            release_m: d_release(),
            plant_speed: d_speed(),
            plant_speed_ratio: d_speed_ratio(),
            swing_speed: d_swing(),
            swing_brake: d_brake(),
            max_drop_m: d_drop(),
            floor_quantile: d_floor(),
            min_run_s: d_min_run(),
            blend_s: d_blend(),
            smooth_s: d_smooth(),
            conflict_m: d_conflict(),
            end_move_m: d_end_move(),
            max_correction_m: d_correction(),
            max_residual_m: d_residual(),
        }
    }
}

impl FootLock {
    /// The same clean-up with no rejection limits (measurement: the stats of
    /// a clip the default limits would reject).
    #[must_use]
    pub fn unlimited(&self) -> Self {
        Self { conflict_m: f32::INFINITY, max_correction_m: f32::INFINITY, max_residual_m: f32::INFINITY, ..self.clone() }
    }
}

/// What a foot lock did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FootLockStats {
    /// Legs cleaned.
    pub legs: u32,
    /// Planted runs kept, all legs.
    pub runs: u32,
    /// Leg-frames on a lock (weight 1), all legs.
    pub frames_locked: u32,
    /// Largest move of a planted foot onto its lock, meters (the skate the
    /// lock hid).
    pub max_correction_m: f32,
    /// Largest leg IK miss, meters.
    pub max_residual_m: f32,
    /// Largest distance between the ends of a one-shot run that holds both
    /// ends of the clip, meters (0 without one).
    pub max_end_gap_m: f32,
    /// Legs without one planted run in a loop that travels.
    pub unplanted: u32,
    /// How far the body sank at most, meters.
    pub max_drop_m: f32,
}

impl FootLockStats {
    /// Why `rule` rejects the clip, or `None` when it passes.
    pub fn rejection(&self, rule: &FootLock) -> Option<String> {
        let cm = |m: f32| m * 100.0;
        if self.max_end_gap_m > rule.conflict_m {
            return Some(format!(
                "a foot that never lifts ends {:.1} cm from where it started (limit {:.1}): it slides between the hubs",
                cm(self.max_end_gap_m),
                cm(rule.conflict_m)
            ));
        }
        if self.unplanted > 0 && rule.max_correction_m.is_finite() {
            return Some(format!("{} feet never plant in a loop that travels", self.unplanted));
        }
        if self.max_correction_m > rule.max_correction_m {
            return Some(format!(
                "a planted foot slides {:.1} cm off its lock (limit {:.1})",
                cm(self.max_correction_m),
                cm(rule.max_correction_m)
            ));
        }
        if self.max_residual_m > rule.max_residual_m {
            return Some(format!(
                "a locked foot is {:.1} cm out of the leg's reach (limit {:.1})",
                cm(self.max_residual_m),
                cm(rule.max_residual_m)
            ));
        }
        None
    }
}

impl std::fmt::Display for FootLockStats {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} runs, {} leg-frames locked, correction {:.1} cm, IK residual {:.2} cm, end gap {:.1} cm, body drop {:.1} cm",
            self.runs,
            self.frames_locked,
            self.max_correction_m * 100.0,
            self.max_residual_m * 100.0,
            self.max_end_gap_m * 100.0,
            self.max_drop_m * 100.0
        )
    }
}

/// Why no foot lock was applied.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum FootLockError {
    #[error("no rig profile with support legs on one girdle")]
    NoLegs,
}

pub(crate) fn smoothstep(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Step 1: Gaussian smoothing of every joint's rotation (module docs).
fn smooth_rotations(clip: &mut FrameClip, joints: usize, looped: bool, sigma_frames: f32) {
    let n = clip.frame_count;
    if sigma_frames < 0.3 || n < 3 {
        return;
    }
    let period = if looped { n - 1 } else { n };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let radius = (3.0 * sigma_frames).ceil() as usize;
    #[allow(clippy::cast_precision_loss)]
    let kernel: Vec<f32> = (0..=radius).map(|k| (-0.5 * (k as f32 / sigma_frames).powi(2)).exp()).collect();
    let original: Vec<Quat> = clip.frames.iter().map(|t| t.rotation).collect();
    #[allow(clippy::cast_possible_wrap)]
    let at = |f: usize, k: isize| -> usize {
        let i = f as isize + k;
        if looped { i.rem_euclid(period as isize) as usize } else { i.clamp(0, n as isize - 1) as usize }
    };
    for f in 0..period {
        // Tapered to nothing at a one-shot clip's ends (its hub poses stay exact).
        #[allow(clippy::cast_precision_loss)]
        let taper = if looped { 1.0 } else { smoothstep(f.min(n - 1 - f) as f32 / radius as f32) };
        if taper <= 0.0 {
            continue;
        }
        for j in 0..joints {
            let centre = original[f * joints + j];
            let mut sum = centre * kernel[0];
            #[allow(clippy::cast_possible_wrap)]
            for k in 1..=radius as isize {
                let w = kernel[k.unsigned_abs()];
                sum += align_hemisphere(original[at(f, k) * joints + j], centre) * w;
                sum += align_hemisphere(original[at(f, -k) * joints + j], centre) * w;
            }
            let avg = sum.normalize();
            clip.frames[f * joints + j].rotation = crate::nlerp(centre, avg, taper);
        }
    }
    if looped {
        for j in 0..joints {
            clip.frames[(n - 1) * joints + j].rotation = clip.frames[j].rotation;
        }
    }
}

/// The root transform of frame `f` (identity without a root track).
pub(crate) fn root_of(clip: &FrameClip, f: usize) -> Affine3A {
    clip.root_motion.as_ref().and_then(|r| r.frames.get(f)).map_or(Affine3A::IDENTITY, |&[x, y, z, yaw]| {
        Affine3A::from_rotation_translation(Quat::from_rotation_y(yaw), Vec3::new(x, y, z))
    })
}

/// A planted run on the frame cycle: `len` frames from `start` (wrapping on a loop).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub(crate) start: usize,
    pub(crate) len: usize,
}

/// Ground speed per cycle frame, m/s, of a point at `points` (clip space): central differences, one-sided at a
/// one-shot clip's ends, through the seam (`lap`) of a loop.
fn ground_speeds(points: &[Vec3], looped: bool, lap: Affine3A, rate: f32) -> Vec<f32> {
    let p = points.len();
    let back = lap.inverse();
    (0..p)
        .map(|f| {
            let (prev, a) = match f {
                0 if looped => (back.transform_point3(points[p - 1]), 1.0),
                0 => (points[0], 0.0),
                _ => (points[f - 1], 1.0),
            };
            let (next, b) = match f + 1 {
                n if n < p => (points[n], 1.0),
                _ if looped => (lap.transform_point3(points[0]), 1.0),
                _ => (points[f], 0.0),
            };
            xz(next - prev).length() * rate / f32::max(a + b, 1.0)
        })
        .collect()
}

/// One foot's and the body's ground speeds per cycle frame, m/s: which low frames are a step (module docs, step 2).
struct Speeds<'a> {
    foot: &'a [f32],
    body: &'a [f32],
    rule: &'a FootLock,
    /// The largest share of a frame's speed a braking foot keeps in the next.
    keep: f32,
}

impl Speeds<'_> {
    fn overtakes(&self, f: usize) -> bool {
        self.foot[f] >= self.rule.swing_speed && self.foot[f] > self.body[f]
    }

    fn slow(&self, f: usize) -> bool {
        self.foot[f] <= self.rule.plant_speed.max(self.rule.plant_speed_ratio * self.body[f])
    }

    /// How many frames from the start of `at` (a low run's frames from one edge inwards) the foot still swings: it
    /// overtakes the body, then brakes frame by frame until it is slow.
    fn edge(&self, at: impl Iterator<Item = usize>) -> usize {
        let mut n = 0;
        let mut last = f32::INFINITY;
        let mut braking = false;
        for f in at {
            let v = self.foot[f];
            if braking || !self.overtakes(f) {
                if n == 0 || self.slow(f) || v > self.keep * last {
                    break;
                }
                braking = true;
            }
            last = v;
            n += 1;
        }
        n
    }

    /// How many of the frames `at`, going away from a frame at speed `from`, pass before the foot is slow; `None` when
    /// it never is, or loses its speed more slowly, over them all, than a landing does (a slide).
    fn settle(&self, at: impl Iterator<Item = usize>, from: f32) -> Option<usize> {
        let (mut n, mut v, mut limit) = (0, from, from);
        for f in at {
            if self.slow(f) {
                return (v <= limit).then_some(n);
            }
            v = self.foot[f];
            limit *= self.keep;
            n += 1;
        }
        None
    }

    /// The steps inside a low run (frames `at`, in order), as ranges of `at`: the foot speeds up from slow, overtakes
    /// the body and brakes to slow again.
    fn steps(&self, at: &[usize]) -> Vec<std::ops::Range<usize>> {
        let mut steps = Vec::new();
        let mut k = 0;
        while k < at.len() {
            let n = at[k..].iter().take_while(|&&f| self.overtakes(f)).count();
            k += n;
            if n > 0
                && let Some(before) = self.settle(at[..k - n].iter().rev().copied(), self.foot[at[k - n]])
                && let Some(after) = self.settle(at[k..].iter().copied(), self.foot[at[k - 1]])
            {
                steps.push(k - n - before..k + after);
                k += after;
            }
            k += 1;
        }
        steps
    }

    /// The parts of a low run (frames `at`, in order) the foot is planted in: the run without the swings at its edges
    /// and the steps inside it. Parts shorter than `min_len` are dropped (a swing grazing the band).
    fn planted(&self, at: &[usize], min_len: usize) -> Vec<std::ops::Range<usize>> {
        let start = self.edge(at.iter().copied());
        let end = at.len() - self.edge(at[start..].iter().rev().copied());
        let mut parts = Vec::new();
        let mut from = start;
        for step in self.steps(&at[start..end]) {
            parts.push(from..start + step.start);
            from = start + step.end;
        }
        parts.push(from..end);
        parts.retain(|p| p.len() >= min_len);
        parts
    }
}

/// Per cycle frame, how far under its pose the body must be for every locked foot (`goals`) to be within its leg's
/// reach, at most `max`.
fn drop_needs(skeleton: &Skeleton, rig: &FitRig, clip: &FrameClip, roots: &[Affine3A], feet: &[Vec<Vec3>], goals: &[Goals], max: f32) -> Vec<f32> {
    let joints = skeleton.len();
    let mut mp = ModelPose::new(joints);
    (0..feet[0].len())
        .map(|f| {
            local_to_model(skeleton, &LocalPose::from_trs(&clip.frames[f * joints..(f + 1) * joints]), &mut mp, &Affine3A::IDENTITY);
            let to_model = roots[f].inverse();
            let need = rig.legs.iter().enumerate().filter_map(|(li, leg)| {
                let goal = goals[li][f]?;
                let goal = to_model.transform_point3(Vec3::new(goal.x, feet[li][f].y, goal.y));
                let hip = mp.translation(leg.joints[0]);
                let reach: f32 = leg.joints.windows(2).map(|w| mp.translation(w[0]).distance(mp.translation(w[1]))).sum();
                let height = (reach * reach - xz(goal - hip).length_squared()).max(0.0).sqrt();
                Some(hip.y - goal.y - height)
            });
            need.fold(0.0, f32::max).min(max)
        })
        .collect()
}

/// Per cycle frame, how far the body sinks so that no locked foot is out of its leg's reach: what each frame
/// needs ([`drop_needs`]), held and smoothed over `ramp` frames, nothing at a one-shot clip's ends.
fn body_drops(need: &[f32], looped: bool, ramp: usize) -> Vec<f32> {
    let p = need.len() as i64;
    let r = (ramp as i64 / 2).max(1);
    let at = |v: &[f32], f: i64| if looped { v[f.rem_euclid(p) as usize] } else { v[f.clamp(0, p - 1) as usize] };
    // The largest need within `r` frames, then its mean over the same window: never less than the frame's own need.
    let held: Vec<f32> = (0..p).map(|f| (-r..=r).map(|k| at(need, f + k)).fold(0.0, f32::max)).collect();
    (0..p)
        .map(|f| {
            let mean = (-r..=r).map(|k| at(&held, f + k)).sum::<f32>() / (2 * r + 1) as f32;
            if looped { mean } else { mean * smoothstep(f.min(p - 1 - f) as f32 / (2 * r) as f32) }
        })
        .collect()
}

/// Step 2: planted runs of one foot from its clip-space heights and its and the body's ground speeds.
fn runs_of(heights: &[f32], speeds: &Speeds, looped: bool, min_len: usize) -> Vec<Run> {
    let rule = speeds.rule;
    let p = heights.len();
    let mut sorted = heights.to_vec();
    sorted.sort_by(f32::total_cmp);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
    let floor = sorted[((rule.floor_quantile.clamp(0.0, 1.0) * (p - 1) as f32) as usize).min(p - 1)];
    let release = rule.release_m.max(rule.plant_m);
    // Loops: a second lap settles the trigger's state at the seam.
    let laps = if looped { 2 } else { 1 };
    let mut planted = heights[0] - floor < release;
    let mut label = vec![false; p];
    for lap in 0..laps {
        for (f, &h) in heights.iter().enumerate() {
            let y = h - floor;
            planted = if planted { y <= release } else { y < rule.plant_m };
            if lap + 1 == laps {
                label[f] = planted;
            }
        }
    }
    let lifted = label.iter().position(|&l| !l);
    if looped && lifted.is_none() {
        // Low all around the loop: one run, or the parts between its steps.
        let slowest = (0..p).min_by(|&a, &b| speeds.foot[a].total_cmp(&speeds.foot[b])).unwrap_or(0);
        let at: Vec<usize> = (0..p).map(|k| (slowest + k) % p).collect();
        let steps = speeds.steps(&at);
        let Some(first) = steps.first() else { return if p >= min_len { vec![Run { start: 0, len: p }] } else { Vec::new() } };
        let until = steps[1..].iter().map(|s| s.start).chain([first.start + p]);
        return steps.iter().zip(until).filter(|(s, u)| u - s.end >= min_len).map(|(s, u)| Run { start: at[s.end % p], len: u - s.end }).collect();
    }
    // On a loop, start scanning just after a lifted frame so no run is cut by the seam.
    let first = if looped { lifted.unwrap_or(0) } else { 0 };
    let mut runs = Vec::new();
    let mut f = 0;
    while f < p {
        let i = (first + f) % p;
        if !label[i] {
            f += 1;
            continue;
        }
        let mut len = 0;
        while f + len < p && label[(first + f + len) % p] {
            len += 1;
        }
        let at: Vec<usize> = (0..len).map(|k| (i + k) % p).collect();
        runs.extend(speeds.planted(&at, min_len).into_iter().map(|part| Run { start: at[part.start], len: part.len() }));
        f += len;
    }
    runs
}

/// Step 2 for every foot of a clip: `feet` each foot's clip-space positions per cycle frame, `roots` the root track, `lap`
/// as [`plan_leg`]'s.
pub(crate) fn planted_runs(clip: &FrameClip, feet: &[Vec<Vec3>], roots: &[Affine3A], looped: bool, lap: Affine3A, rule: &FootLock) -> Vec<Vec<Run>> {
    let min_len = (rule.min_run_s * clip.rate).round().max(1.0) as usize;
    let period = feet.first().map_or(0, Vec::len);
    let body: Vec<Vec3> = roots[..period].iter().map(|r| r.translation.into()).collect();
    let body_speed = ground_speeds(&body, looped, lap, clip.rate);
    feet.iter()
        .map(|leg_feet| {
            let heights: Vec<f32> = leg_feet.iter().map(|p| p.y).collect();
            let foot_speed = ground_speeds(leg_feet, looped, lap, clip.rate);
            let speeds = Speeds { foot: &foot_speed, body: &body_speed, rule, keep: (-rule.swing_brake / clip.rate).exp() };
            runs_of(&heights, &speeds, looped, min_len)
        })
        .collect()
}

/// One leg's lock plan: per frame of the cycle, the goal's ground position
/// (clip space, the frame's own lap); `None`: FK.
type Goals = Vec<Option<Vec2>>;

fn xz(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

/// Steps 3 and 4 for one leg: `feet` the foot's clip-space positions per
/// cycle frame, `lap` the loop's lap transform (last frame's root over the
/// first's; identity on a one-shot clip).
fn plan_leg(feet: &[Vec3], runs: &[Run], looped: bool, lap: Affine3A, ramp: usize, end_move_m: f32, stats: &mut FootLockStats) -> Goals {
    let p = feet.len();
    // A point of lap `k` (an unwrapped frame `u = f + k·p`) in lap 0's space and back.
    let pow = |k: i64| -> Affine3A {
        let step = if k >= 0 { lap } else { lap.inverse() };
        (0..k.unsigned_abs()).fold(Affine3A::IDENTITY, |m, _| m * step)
    };
    #[allow(clippy::cast_possible_wrap)]
    let lap_of = |u: i64| u.div_euclid(p as i64);
    #[allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]
    let frame_of = |u: i64| u.rem_euclid(p as i64) as usize;
    let world = |u: i64| pow(lap_of(u)).transform_point3(feet[frame_of(u)]);
    let mut inside = vec![false; p];
    let mut locked: Goals = vec![None; p];
    let mut ramps: Vec<Vec<(Vec2, f32)>> = vec![Vec::new(); p];
    for run in runs {
        #[allow(clippy::cast_possible_wrap)]
        let (s, e) = (run.start as i64, (run.start + run.len) as i64);
        let full = run.len == p;
        // The target in lap 0's space; a one-shot run holding both ends slides from one to the other.
        let (target, slide): (Vec3, Option<Vec3>) = if looped {
            if full || s == 0 {
                (feet[0], None)
            } else if e > p as i64 {
                // Through the seam: the first frame's spot, one lap on.
                (world(p as i64), None)
            } else {
                ((s..e).map(world).sum::<Vec3>() / run.len as f32, None)
            }
        } else if s == 0 && e == p as i64 {
            let (a, b) = (feet[0], feet[p - 1]);
            stats.max_end_gap_m = stats.max_end_gap_m.max(xz(b - a).length());
            (a, Some(b))
        } else if s == 0 {
            (feet[0], None)
        } else if e == p as i64 {
            (feet[p - 1], None)
        } else {
            #[allow(clippy::cast_precision_loss)]
            let mean = feet[run.start..run.start + run.len].iter().sum::<Vec3>() / run.len as f32;
            (mean, None)
        };
        stats.runs += 1;
        let fade = |d: usize| smoothstep(1.0 - d as f32 / (ramp as f32 + 1.0));
        // A fade that would move a one-shot's first or last frame (`beyond` frames from the run) runs inside the run
        // there, down to nothing at its edge: the clip's end stays exact and the swing is the take's own.
        let inward = |beyond: usize, end: usize| !looped && (1..=ramp).contains(&beyond) && xz(target - feet[end]).length() * fade(beyond) > end_move_m;
        let (first, last) = (inward(run.start, 0), inward(p.saturating_sub(run.start + run.len), p - 1));
        for u in s..e {
            let f = frame_of(u);
            let t = match slide {
                #[allow(clippy::cast_precision_loss)]
                Some(b) => target.lerp(b, (u - s) as f32 / (run.len - 1).max(1) as f32),
                None => target,
            };
            let own = xz(pow(-lap_of(u)).transform_point3(t));
            stats.max_correction_m = stats.max_correction_m.max((own - xz(feet[f])).length());
            inside[f] = true;
            let edge = |on: bool, k: i64| if on { fade((ramp + 1).saturating_sub(k as usize)) } else { 1.0 };
            let w = edge(first, u - s) * edge(last, e - 1 - u);
            stats.frames_locked += u32::from(w >= 1.0);
            locked[f] = Some(if w >= 1.0 { own } else { xz(feet[f]).lerp(own, w) });
        }
        if full {
            continue;
        }
        #[allow(clippy::cast_possible_wrap, clippy::cast_precision_loss)]
        for d in 1..=ramp as i64 {
            let w = fade(d as usize);
            for (u, inside) in [(s - d, first), (e - 1 + d, last)] {
                if !inside && (looped || (0..p as i64).contains(&u)) {
                    ramps[frame_of(u)].push((xz(pow(-lap_of(u)).transform_point3(target)), w));
                }
            }
        }
    }
    (0..p)
        .map(|f| {
            if inside[f] {
                return locked[f];
            }
            let total: f32 = ramps[f].iter().map(|r| r.1).sum();
            if total <= 0.0 {
                return None;
            }
            let fk = xz(feet[f]);
            // Several runs' ramps meet in a short gap: their pulls are averaged.
            Some(fk + ramps[f].iter().map(|&(t, w)| (t - fk) * w).sum::<Vec2>() / total.max(1.0))
        })
        .collect()
}

/// Cleans the feet of a [`FrameClip`] on its target rig (module docs) and
/// measures it. The clip is changed even when [`FootLockStats::rejection`]
/// then rejects it. Not for additive clips (callers skip those).
pub fn lock_frame_clip(skeleton: &Skeleton, profile: &RigProfile, clip: &mut FrameClip, rule: &FootLock) -> Result<FootLockStats, FootLockError> {
    let rig = FitRig::from_profile(profile).filter(|r| !r.legs.is_empty()).ok_or(FootLockError::NoLegs)?;
    let joints = skeleton.len();
    let n = clip.frame_count;
    let mut stats = FootLockStats { legs: u32::try_from(rig.legs.len()).unwrap_or(u32::MAX), ..FootLockStats::default() };
    if n < 3 || clip.frames.len() != n * joints {
        return Ok(stats);
    }
    let looped = clip.loops_whole();
    smooth_rotations(clip, joints, looped, rule.smooth_s * clip.rate);
    let period = if looped { n - 1 } else { n };
    let roots: Vec<Affine3A> = (0..n).map(|f| root_of(clip, f)).collect();
    let lap = if looped { roots[n - 1] * roots[0].inverse() } else { Affine3A::IDENTITY };
    // FK feet, clip space, per cycle frame and leg.
    let mut feet: Vec<Vec<Vec3>> = vec![Vec::with_capacity(period); rig.legs.len()];
    let mut mp = ModelPose::new(joints);
    for (f, root) in roots.iter().enumerate().take(period) {
        local_to_model(skeleton, &LocalPose::from_trs(&clip.frames[f * joints..(f + 1) * joints]), &mut mp, &Affine3A::IDENTITY);
        for (leg, out) in rig.legs.iter().zip(&mut feet) {
            out.push(root.transform_point3(mp.translation(*leg.joints.last().expect("legs have joints"))));
        }
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let ramp = (rule.blend_s * clip.rate).round().max(0.0) as usize;
    let runs = planted_runs(clip, &feet, &roots, looped, lap, rule);
    let feet_planted: Vec<usize> = runs.iter().map(Vec::len).collect();
    let goals: Vec<Goals> =
        feet.iter().zip(&runs).map(|(leg_feet, runs)| plan_leg(leg_feet, runs, looped, lap, ramp, rule.end_move_m, &mut stats)).collect();
    if looped && xz(lap.translation.into()).length() * clip.rate / period as f32 >= rule.swing_speed {
        stats.unplanted = feet_planted.iter().map(|&n| u32::from(n == 0)).sum();
    }
    // Step 4: the body sinks to bring the goals into reach, then leg IK onto them, the animated height and foot
    // rotation kept.
    let body_top = crate::pelvis_fit::body_joint(skeleton, rig.pelvis);
    let drops = if rule.max_drop_m > 0.0 {
        let need = drop_needs(skeleton, &rig, clip, &roots, &feet, &goals, rule.max_drop_m);
        body_drops(&need, looped, ramp)
    } else {
        vec![0.0; period]
    };
    stats.max_drop_m = drops.iter().copied().fold(0.0, f32::max);
    for f in 0..period {
        let sinks = drops[f] > 1e-5;
        if !sinks && goals.iter().all(|g| g[f].is_none()) {
            continue;
        }
        let pose = &mut clip.frames[f * joints..(f + 1) * joints];
        let mut lp = LocalPose::from_trs(pose);
        local_to_model(skeleton, &lp, &mut mp, &Affine3A::IDENTITY);
        if sinks {
            let down = skeleton.parent(body_top).map_or(Affine3A::IDENTITY, |p| mp.mats[p]).inverse().transform_vector3(Vec3::new(0.0, -drops[f], 0.0));
            let mut body = lp.get(body_top);
            body.translation += down;
            lp.set(body_top, body);
            pose[body_top] = body;
            local_to_model(skeleton, &lp, &mut mp, &Affine3A::IDENTITY);
        }
        let to_model = roots[f].inverse();
        for (li, leg) in rig.legs.iter().enumerate() {
            let Some(goal) = goals[li][f].or_else(|| sinks.then(|| xz(feet[li][f]))) else { continue };
            let end = *leg.joints.last().expect("legs have joints");
            let fk = feet[li][f];
            let position = to_model.transform_point3(Vec3::new(goal.x, fk.y, goal.y));
            let span = leg.solver.span(leg.joints.len()).max(2).min(leg.joints.len());
            let solved = &leg.joints[leg.joints.len() - span..];
            let axis = leg.pole_axis.map(|a| mp.rotation(rig.pelvis) * a);
            let knee = limb_pole(&mp, solved, axis);
            let target = LimbGoal { position, rotation: Some(mp.rotation(end)), pole: knee, weight: 1.0 };
            let err = solve_limb(skeleton, &mut lp, &mut mp, &Affine3A::IDENTITY, &leg.joints, leg.solver, &target);
            stats.max_residual_m = stats.max_residual_m.max(err);
        }
        for leg in &rig.legs {
            for &j in &leg.joints {
                pose[j] = lp.get(j);
            }
        }
    }
    if looped {
        let (head, tail) = clip.frames.split_at_mut((n - 1) * joints);
        for leg in &rig.legs {
            for &j in &leg.joints {
                tail[j] = head[j];
            }
        }
        if stats.max_drop_m > 0.0 {
            tail[body_top] = head[body_top];
        }
    }
    Ok(stats)
}
