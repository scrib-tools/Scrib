//! Running an object use (interaction-object-use.md "Runtime", OU2), Bevy-free: the clip timeline's marks
//! read as edges ([`UseRun::advance`]), and the maths that turn a use's grips into the prop's pose in the hand,
//! the other hand's IK target, `keep` corrections and prop tracks. The shell (`sf_interaction_bevy::object_use`)
//! feeds the holder's animated bones and the playing clip's playhead each tick.
//!
//! Frames compose as rigid transforms: `a * b` is `b` expressed in `a`'s parent ([`compose`]).
//!
//! **Timing lives in the clip, place in the data** (UE Motion Warping split): the use clip carries only marks,
//! `attach` (the prop joins the grip hand), `contact.<left|right>` (that hand reaches its grip), `release` (the prop
//! leaves the hands) and named windows (`tilt`, `sweep`) the `keep` rules' `during` name. A clip without
//! `attach` attaches at its start; without `release` the use holds until ended; the shell logs both once.
//!
//! **Reach and place** (interaction-object-use.md "Reach and place"): the clip is never trusted to bring the hand
//! to the prop. Each hand's IK weight rises to 1 by its grasp moment ([`grasp_time`], [`reach_weight`]) on a target
//! the prop's grip gives, and a put-down carries the prop to a destination pose by the same reach toward `release`.

use glam::{Quat, Vec3};

use crate::def::Frame;
use crate::object_use::{Bounds, KeepRule, KeepSubject, PropClass, PropMotion, UseGrip};

/// The clip mark names a use clip carries.
pub const MARK_ATTACH: &str = "attach";
/// Prefix of a hand's contact mark (`contact.left`, `contact.right`).
pub const MARK_CONTACT: &str = "contact.";
pub const MARK_RELEASE: &str = "release";

/// One mark of the use clip: a point (`end == None`) or a window.
#[derive(Clone, Debug, PartialEq)]
pub struct ClipMark {
    pub name: String,
    /// Seconds into the clip.
    pub time: f32,
    pub end: Option<f32>,
}

/// The playing use clip's marks (from its cooked events) and length.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UseTimeline {
    pub duration: f32,
    pub marks: Vec<ClipMark>,
}

impl UseTimeline {
    /// The first point mark named `name`.
    #[must_use]
    pub fn time_of(&self, name: &str) -> Option<f32> {
        self.marks.iter().find(|m| m.name == name).map(|m| m.time)
    }

    /// The earliest contact mark (`contact.*`).
    #[must_use]
    pub fn first_contact(&self) -> Option<f32> {
        self.marks.iter().filter(|m| m.name.starts_with(MARK_CONTACT)).map(|m| m.time).reduce(f32::min)
    }

    /// Whether window `name` holds `t`.
    #[must_use]
    pub fn in_window(&self, name: &str, t: f32) -> bool {
        self.marks.iter().any(|m| m.name == name && m.end.is_some_and(|end| (m.time..=end).contains(&t)))
    }
}

/// Where a running use is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UsePhase {
    /// Before `attach`: the clip reaches, the prop rests.
    #[default]
    Reaching,
    /// Between `attach` and `release`.
    Held,
    /// After `release` (the use ends this tick).
    Released,
}

/// What one advance crossed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UseEdges {
    pub attached: bool,
    pub released: bool,
}

/// A running use's clock state.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UseRun {
    pub phase: UsePhase,
    /// The playhead at the last advance (`None` before the first).
    pub last: Option<f32>,
    /// Seconds held (grip blend clock).
    pub held_s: f32,
}

impl UseRun {
    /// Moves to playhead `now` (`dt` seconds later): crossing `attach` holds, crossing `release` lets go.
    pub fn advance(&mut self, timeline: &UseTimeline, now: f32, dt: f32) -> UseEdges {
        let crossed = |t: f32, last: Option<f32>| match last {
            None => now >= t,
            // Forward over `t`, or a loop wrap back past it.
            Some(prev) => (prev < t || now < prev) && now >= t,
        };
        let mut edges = UseEdges::default();
        if self.phase == UsePhase::Reaching && crossed(timeline.time_of(MARK_ATTACH).unwrap_or(0.0), self.last) {
            self.phase = UsePhase::Held;
            edges.attached = true;
        } else if self.phase == UsePhase::Held {
            self.held_s += dt;
        }
        if self.phase == UsePhase::Held
            && let Some(release) = timeline.time_of(MARK_RELEASE)
            && crossed(release, self.last)
        {
            self.phase = UsePhase::Released;
            edges.released = true;
        }
        self.last = Some(now);
        edges
    }

    /// The grip blend weight, 0-1, after `blend_s` seconds held.
    #[must_use]
    pub fn blend(&self, blend_s: f32) -> f32 {
        match self.phase {
            UsePhase::Reaching => 0.0,
            UsePhase::Held | UsePhase::Released if blend_s <= 0.0 => 1.0,
            UsePhase::Held | UsePhase::Released => (self.held_s / blend_s).clamp(0.0, 1.0),
        }
    }
}

/// `a * b`: `b` (in `a`'s frame) in `a`'s parent.
#[must_use]
pub fn compose(a: &Frame, b: &Frame) -> Frame {
    Frame { translation: a.translation + a.rotation * b.translation, rotation: (a.rotation * b.rotation).normalize() }
}

/// The inverse transform.
#[must_use]
pub fn inverse(a: &Frame) -> Frame {
    let rotation = a.rotation.inverse();
    Frame { translation: rotation * -a.translation, rotation }
}

/// The prop in the hand bone's frame: `bone_to_palm * palm_in_object⁻¹` (the attach offset).
#[must_use]
pub fn prop_in_hand(bone_to_palm: &Frame, palm_in_object: &Frame) -> Frame {
    compose(bone_to_palm, &inverse(palm_in_object))
}

/// The hand bone's world frame that puts its palm on a grip of a prop at `prop_world`:
/// `prop_world * palm_in_object * bone_to_palm⁻¹`.
#[must_use]
pub fn hand_on_grip(prop_world: &Frame, palm_in_object: &Frame, bone_to_palm: &Frame) -> Frame {
    compose(&compose(prop_world, palm_in_object), &inverse(bone_to_palm))
}

/// A grip's palm in the object frame, swung about its pivot (about the class up axis) toward `holder_dir`
/// (object frame) by at most the grip's `twist` (Final IK `InteractionTarget` pivot rule).
#[must_use]
pub fn faced_grip(grip: &UseGrip, class: &PropClass, bounds: &Bounds, holder_dir: Vec3) -> Frame {
    let palm = grip.palm_in_object(class, bounds);
    if grip.twist <= 0.0 {
        return palm;
    }
    let pivot = grip.pivot.as_ref().map_or_else(|| class.point(&grip.at, bounds), |p| class.point(p, bounds));
    let up = class.up;
    let flat = |v: Vec3| (v - up * v.dot(up)).normalize_or_zero();
    let (from, to) = (flat(palm.translation - pivot), flat(holder_dir));
    if from == Vec3::ZERO || to == Vec3::ZERO {
        return palm;
    }
    let angle = from.cross(to).dot(up).atan2(from.dot(to)).clamp(-grip.twist, grip.twist);
    let turn = Quat::from_axis_angle(up, angle);
    Frame { translation: pivot + turn * (palm.translation - pivot), rotation: (turn * palm.rotation).normalize() }
}

/// What a `keep` rule's subject direction is in the object frame.
#[must_use]
pub fn keep_subject(rule: &KeepRule, class: &PropClass, bounds: &Bounds) -> Vec3 {
    match &rule.subject {
        KeepSubject::Axis(axis) => *axis,
        KeepSubject::Keypoint(name) => {
            class.keypoint(name, bounds).map_or(class.up, |p| (p - bounds.centre()).normalize_or(class.up))
        }
    }
}

/// The world rotation that brings `subject` (a unit direction of a prop at `rotation`) within `within` radians of
/// `target`, turning at most `max` radians. Returns the correction (pre-multiplied: `correction * rotation`) and
/// whether the rule is met.
#[must_use]
pub fn keep_correction(rotation: Quat, subject: Vec3, target: Vec3, within: f32, max: f32) -> (Quat, bool) {
    let (current, target) = ((rotation * subject).normalize_or_zero(), target.normalize_or_zero());
    if current == Vec3::ZERO || target == Vec3::ZERO {
        return (Quat::IDENTITY, true);
    }
    let angle = current.angle_between(target);
    if angle <= within {
        return (Quat::IDENTITY, true);
    }
    let needed = angle - within;
    let turn = needed.min(max.max(0.0));
    let axis = current.cross(target);
    let axis = if axis.length_squared() > 1e-12 { axis.normalize() } else { current.any_orthonormal_vector() };
    (Quat::from_axis_angle(axis, turn), needed <= max + 1e-5)
}

/// A prop track's offset from its start frame after `progress` (0-1) of the track, in the object frame:
/// `(translation, rotation about the hinge point)`. `follow_hand`, `before_body` and `none` stay.
#[must_use]
pub fn track_offset(motion: &PropMotion, class: &PropClass, bounds: &Bounds, progress: f32) -> Frame {
    let p = progress.clamp(0.0, 1.0);
    match motion {
        PropMotion::Slide { axis, distance } => Frame { translation: *axis * (distance * p), rotation: Quat::IDENTITY },
        PropMotion::Hinge { axis, at, angle } => {
            let hinge = class.keypoint(at, bounds).unwrap_or_else(|| bounds.centre());
            let r = Quat::from_axis_angle(*axis, angle * p);
            Frame { translation: hinge - r * hinge, rotation: r }
        }
        PropMotion::FollowHand | PropMotion::BeforeBody { .. } | PropMotion::None => Frame::default(),
    }
}

/// `a` toward `b` by `t` (0-1): translation lerp, rotation slerp.
#[must_use]
pub fn lerp_frame(a: &Frame, b: &Frame, t: f32) -> Frame {
    let t = t.clamp(0.0, 1.0);
    Frame { translation: a.translation.lerp(b.translation, t), rotation: a.rotation.slerp(b.rotation, t).normalize() }
}

/// The contact mark of hand `side` (`contact.left`, `contact.right`).
#[must_use]
pub fn contact_mark(left: bool) -> &'static str {
    if left { "contact.left" } else { "contact.right" }
}

/// When a hand must be on its grip ("Reach and place"): its `contact.<side>` mark if that comes first, else the
/// use's grasp moment: a prop track's start (its first contact: every hand is on the prop before it moves), else
/// `attach`, else 0.
#[must_use]
pub fn grasp_time(timeline: &UseTimeline, left: bool, track: bool) -> f32 {
    let attach = timeline.time_of(MARK_ATTACH).unwrap_or(0.0);
    // A track moves from its first contact (`track_progress`).
    let grasp = if track { timeline.first_contact().unwrap_or(attach) } else { attach };
    timeline.time_of(contact_mark(left)).map_or(grasp, |c| c.min(grasp))
}

/// A reach weight, 0-1, at playhead `now` toward a moment `at`: a smoothstep over the `reach_s` seconds before it
/// (from the clip's start when `at` comes sooner), 1 from `at` on (Final IK's weight curve rising to the grasp).
#[must_use]
pub fn reach_weight(now: f32, at: f32, reach_s: f32) -> f32 {
    if now >= at {
        return 1.0;
    }
    let span = reach_s.min(at);
    if span <= 1e-6 {
        return 0.0;
    }
    let s = ((now - (at - span)) / span).clamp(0.0, 1.0);
    s * s * (3.0 - 2.0 * s)
}

/// A body's reach, for its stand pose ("Reach and place", "Stand pose"): the carrying shoulder in the body's frame
/// (feet at the origin, +Z forward), the arm's length (shoulder to hand bone), both scaled to the body, m; and how
/// far the trunk may carry the hand past the arm's share (full-body IK), m.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReachBody {
    pub shoulder: Vec3,
    pub arm: f32,
    pub trunk: f32,
}

impl ReachBody {
    /// The farthest a grip may lie from the shoulder with the elbow still bent: `share` of the arm plus the trunk.
    #[must_use]
    pub fn reach(&self, share: f32) -> f32 {
        self.arm * share + self.trunk
    }

    /// The shoulder in the world for feet `feet` facing `yaw` (about +Y, 0 facing +Z).
    #[must_use]
    pub fn shoulder_at(&self, feet: Vec3, yaw: f32) -> Vec3 {
        feet + Quat::from_rotation_y(yaw) * self.shoulder
    }
}

/// Where a body stands to reach `target` (a grip or a put-down's destination) and its yaw ("Stand pose": the
/// alignment before the action of UE's motion warping and Final IK's interaction triggers): facing along the
/// approach (horizontal, from `feet` toward the target), its shoulder `share` of the arm's length from the target
/// (horizontally as near as the height difference leaves; straight above or below it at most). Feet keep their
/// height.
#[must_use]
pub fn stand_for(target: Vec3, feet: Vec3, body: &ReachBody, share: f32) -> (Vec3, f32) {
    let dir = (target - feet).with_y(0.0).try_normalize().unwrap_or(Vec3::Z);
    let yaw = dir.x.atan2(dir.z);
    let rise = target.y - (feet.y + body.shoulder.y);
    let comfortable = body.arm * share;
    let along = (comfortable * comfortable - rise * rise).max(0.0).sqrt();
    let side = Quat::from_rotation_y(yaw) * body.shoulder.with_y(0.0);
    (target.with_y(feet.y) - dir * along - side, yaw)
}

/// A place to stand so a clip's hand lands on its grip ([`stand_poses`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandPose {
    pub feet: Vec3,
    pub yaw: f32,
    /// How bad it is against the others: the wrist turn left to make, the distance left to reach, the walk there.
    pub cost: f32,
}

/// The turn of `q` about +Y.
#[must_use]
pub fn yaw_about_up(q: Quat) -> f32 {
    2.0 * q.y.atan2(q.w)
}

/// Where a body may stand for its clip to do the reach ("Stand pose"; motion warping aligns the root the same way):
/// `hand` is the clip's hand bone at its grasp in the body's frame (feet at the origin, +Z forward, m), `goal` the hand
/// bone's world frame on the grip for a body facing a yaw. The whole circle of yaws, each also up to `back_max` m behind
/// the exact spot (a table in the way: the arm makes up the rest), best first. Feet keep `from`'s height.
#[must_use]
pub fn stand_poses(hand: &Frame, from: Vec3, back_max: f32, goal: impl Fn(f32) -> Frame) -> Vec<StandPose> {
    // tunables: const (the search grid and its ranking: 30 degrees of wrist, 0.1 m of arm and 1.5 m of walk weigh the same)
    const YAWS: u16 = 72;
    // tunables: const (sampling step of the search, whose range is interact.use.stand_back_m)
    const BACK_STEP: f32 = 0.05;
    const TWIST: f32 = std::f32::consts::FRAC_PI_6;
    const BACK: f32 = 0.1;
    const WALK: f32 = 1.5;
    let mut out = Vec::new();
    for i in 0..YAWS {
        let yaw = f32::from(i) / f32::from(YAWS) * std::f32::consts::TAU;
        let turn = Quat::from_rotation_y(yaw);
        let on = goal(yaw);
        let twist = on.rotation.angle_between(turn * hand.rotation);
        let exact = on.translation - turn * hand.translation;
        let mut back = 0.0;
        while back <= back_max + 1e-4 {
            let feet = (exact - turn * Vec3::Z * back).with_y(from.y);
            let cost = twist / TWIST + back / BACK + (feet - from).length().min(WALK) / WALK;
            out.push(StandPose { feet, yaw, cost });
            back += BACK_STEP;
        }
    }
    out.sort_by(|a, b| a.cost.total_cmp(&b.cost));
    out
}

/// The angle at a limb's middle joint, degrees (180: locked straight), from the three joints' positions.
#[must_use]
pub fn limb_angle_deg(upper: Vec3, middle: Vec3, end: Vec3) -> f32 {
    (upper - middle).angle_between(end - middle).to_degrees()
}

/// A track's progress at playhead `now`: from the first contact (else `attach`, else 0) to `release` (else the
/// clip's end).
#[must_use]
pub fn track_progress(timeline: &UseTimeline, now: f32) -> f32 {
    let start = timeline.first_contact().or_else(|| timeline.time_of(MARK_ATTACH)).unwrap_or(0.0);
    let end = timeline.time_of(MARK_RELEASE).unwrap_or(timeline.duration);
    if end <= start {
        return if now >= end { 1.0 } else { 0.0 };
    }
    ((now - start) / (end - start)).clamp(0.0, 1.0)
}
