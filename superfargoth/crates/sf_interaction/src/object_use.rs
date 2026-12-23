//! Object use as data (interaction-object-use.md, OU0): the `sf.interact.prop_class`, `sf.interact.use`,
//! `sf.anim.hand_pose` and `sf.anim.hand_frame` record kinds, their file form, keypoints as expressions over a
//! model's bounds, and validation into [`DataIssue`]s. Bevy-free; the shell (`sf_interaction_bevy`) rebuilds the
//! [`ObjectUseTable`] on load and on dev record reload.
//!
//! An object is held **for a use** (`cup.drink`, `chair.pull_out`): each use has its own grips (which hand,
//! where on the object, palm frame, finger pose and curl, pivot and twist allowance), orientation rules (`keep`),
//! clip family, prop motion, chain (`then`) and interruption rule. No grip, offset, angle or finger value lives
//! in code: code holds the schema and the maths.
//!
//! Conventions: the object (class) frame is the framework's, +Y up (`up` may name another axis); files use
//! metres and degrees, memory radians. Rotations in files are `[x, y, z]` Euler degrees applied X, then Y, then Z
//! (`EulerRot::XYZ`). The **hand frame** (fixed by the framework): origin at the palm centre, +Y toward the middle
//! fingertip, +Z out of the palm, +X toward the thumb for the right hand (mirrored for the left); each skeleton
//! family's `sf.anim.hand_frame` record gives its hand bone → palm frame, so a grip row is skeleton-free.
//!
//! A bad entry is skipped (as if absent) with one issue; a use whose grip cannot be placed is skipped whole.

use std::collections::BTreeMap;

use glam::{EulerRot, Quat, Vec3};
use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::data::{ClipSettle, DataIssue, FilterData, Problem, Vocabulary, last_source};
use crate::def::{ClipFamily, Frame, TagFilter, TagId};

/// Record kind of a prop class ([`PropClassData`]).
pub const PROP_CLASS_KIND: &str = "sf.interact.prop_class";
/// Record kind of one use of one class ([`UseData`]), record id `<class>.<use>`.
pub const USE_KIND: &str = "sf.interact.use";
/// Record kind of a named finger pose ([`HandPoseData`]).
pub const HAND_POSE_KIND: &str = "sf.anim.hand_pose";
/// Record kind of a skeleton family's hand frames and body points ([`HandFrameData`]), record id = the family.
pub const HAND_FRAME_KIND: &str = "sf.anim.hand_frame";
/// Record kind of how carrying gates the holder ([`CarryClassData`]): speed, sprint, roll (IN35).
pub const CARRY_CLASS_KIND: &str = "sf.interact.carry_class";

/// Registers the five kinds (called by [`crate::data::register_kinds`]).
///
/// # Errors
/// A kind name already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<PropClassData>(PROP_CLASS_KIND)?;
    db.register_serde::<UseData>(USE_KIND)?;
    db.register_serde::<HandPoseData>(HAND_POSE_KIND)?;
    db.register_serde::<HandFrameData>(HAND_FRAME_KIND)?;
    db.register_serde::<CarryClassData>(CARRY_CLASS_KIND)
}

// ---------------------------------------------------------------------------------------------------------
// File form

/// A point in a file: `[x, y, z]` metres, or a name (a keypoint, or a bounds expression such as `"top"`,
/// `"bottom+0.02"`, `"max_x-0.03x"`; see [`BoundsExpr::parse`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PointData {
    At([f32; 3]),
    Name(String),
}

/// A frame in a file: translation metres, rotation `[x, y, z]` Euler degrees (XYZ).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FrameData {
    pub t: [f32; 3],
    pub r: [f32; 3],
}

impl FrameData {
    /// The frame in memory (radians).
    #[must_use]
    pub fn frame(&self) -> Frame {
        let [x, y, z] = self.r.map(f32::to_radians);
        Frame { translation: Vec3::from(self.t), rotation: Quat::from_euler(EulerRot::XYZ, x, y, z) }
    }
}

/// `sf.interact.prop_class`: a kind of object, independent of any game's model ids; only geometry.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PropClassData {
    /// Named points of the class frame (`opening`, `base`, `handle`, `back_top`, ...).
    pub keypoints: BTreeMap<String, PointData>,
    /// The class's up axis (`"+y"` when absent).
    pub up: Option<String>,
    /// How heavy one is, kg, when physics moves it (`IN6b`, the first field of OU6's movables as data): a
    /// furniture piece made dynamic takes it; absent, its collision volume × the physics density.
    pub mass_kg: Option<f32>,
}

/// Which hands a use takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hands {
    Right,
    Left,
    /// One hand, the holder's dominant one (the adapter's handedness).
    #[default]
    Either,
    Both,
}

/// One grip of a use, by name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GripData {
    /// Where on the object: a keypoint, a bounds expression or a point.
    pub at: PointData,
    /// The palm frame relative to `at`, in the object frame.
    #[serde(default)]
    pub palm: FrameData,
    /// A `sf.anim.hand_pose` record (`None`: the clip's fingers).
    #[serde(default)]
    pub pose: Option<String>,
    /// Weight toward the pose, 0-1.
    #[serde(default = "one")]
    pub curl: f32,
    /// The point the grip may swing about to face the holder (Final IK `pivot`); `None`: `at`.
    #[serde(default)]
    pub pivot: Option<PointData>,
    /// Degrees the grip may twist about the pivot's up axis to face the holder.
    #[serde(default)]
    pub twist: f32,
}

fn one() -> f32 {
    1.0
}

/// An orientation rule held by IK while the use runs. Exactly one of `axis` / `keypoint`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeepData {
    /// An axis of the class (`"up"`, `"+x"`, `"-z"`).
    pub axis: Option<String>,
    /// A keypoint: its direction from the class centre.
    pub keypoint: Option<String>,
    /// `"world_up"`, `"world_down"`, or `"bone:<point>"` (a point of the holder's `sf.anim.hand_frame`).
    pub toward: String,
    /// Allowed deviation, degrees.
    pub within: f32,
    /// A named clip window (`tilt`); `None`: the whole use.
    pub during: Option<String>,
}

/// How the prop moves during the use.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PropMotionData {
    /// Rides the grip hand.
    #[default]
    FollowHand,
    /// Kinematic slide along a class axis between `contact` and `release` (a chair pulled out), metres.
    Slide { axis: String, distance: f32 },
    /// Turns about a class axis through the keypoint `at` (a lid), degrees.
    Hinge { axis: String, at: String, angle: f32 },
    /// Held up before the body, off the hands: its centre at `at` from the body point `point` (`sf.anim.hand_frame`
    /// `points`), in the body's facing frame (+X its left, +Y up, +Z ahead; metres on a body of scale 1, turn in degrees).
    /// `keep` rules turn it there and every hand reaches its grip (a page read standing, a tray).
    BeforeBody { point: String, at: FrameData },
    /// Stays put, hands only (wiping a table).
    None,
}

/// What an interruption (stagger, knockdown, takeover, pre-emption) does to the prop.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OnInterrupt {
    /// Let go as a physics body with the hand's velocity.
    #[default]
    Drop,
    /// Put away (inventory) when the holder can.
    Stow,
    /// Strapped on: stays in the hand.
    Keep,
}

/// `sf.interact.carry_class`: what holding a prop for a use does to the holder's moves (interaction-carry.md
/// "Mass and class gates"; IN35). A use names one (`carry_class`); several uses share it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CarryClassData {
    /// The holder's move speed multiplier while it holds, ratio 0.2-1.0.
    pub speed_mul: f32,
    /// Sprinting (free-run) is allowed.
    pub can_sprint: bool,
    /// Rolls and dodges are allowed.
    pub can_roll: bool,
}

impl Default for CarryClassData {
    fn default() -> Self {
        // tunables: const (identity: no gate; the values are the records' `sf.interact.carry_class` rows)
        Self { speed_mul: 1.0, can_sprint: true, can_roll: true }
    }
}

/// The validated gates of a carry class (no gate: [`CarryGates::default`]).
pub type CarryGates = CarryClassData;

/// The body part a use's clip plays on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UseLayer {
    /// Masked to the upper body, over locomotion (carry, drink).
    #[default]
    Upper,
    /// The whole body (a chair pulled out: the feet step).
    Full,
}

/// Where the user stands for a use, in the seat frame (front +Z), `IN9b2`: the chair pulled out from behind its
/// backrest (`at: (0, 0, -0.85)`, `yaw: 0` facing +Z).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ApproachData {
    /// The feet, m.
    pub at: [f32; 3],
    /// The facing about up, degrees (0 faces the frame's +Z).
    pub yaw: f32,
}

/// A validated approach spot (yaw in radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Approach {
    pub at: Vec3,
    pub yaw: f32,
}

impl Approach {
    /// The feet and the world yaw (yaw 0 faces +Z) of this spot in `frame` (the seat's world frame).
    #[must_use]
    pub fn in_frame(&self, frame: &Frame) -> (Vec3, f32) {
        let f = frame.rotation * Quat::from_rotation_y(self.yaw) * Vec3::Z;
        (frame.translation + frame.rotation * self.at, f.x.atan2(f.z))
    }
}

/// `sf.interact.use`: one use of one class, record id `<class>.<use>`. It is also a move of activity model 2
/// ([`crate::life`]); the move fields at the end are optional, and a use without them is a move whose loop is `clips`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct UseData {
    pub hands: Hands,
    /// `main` for one hand (`right`, `left`, `either`); `left` + `right` for `both`.
    pub grips: BTreeMap<String, GripData>,
    pub keep: Vec<KeepData>,
    /// The clip family (`use.drink.cup`): clips carry events only (`attach`, `contact.<hand>`, `release`, windows).
    pub clips: String,
    pub prop_motion: PropMotionData,
    /// The next step: another use id, or `slot:<verb>` (the object's slot of that verb).
    pub then: Option<String>,
    /// A use id run when the user leaves the `then` slot (the pull-out's push back, `IN9b`); none: the object
    /// stays where this use left it.
    pub on_leave: Option<String>,
    pub on_interrupt: OnInterrupt,
    /// Who may (body type, size class); empty: anyone.
    pub users: FilterData,
    /// A `sf.interact.carry_class` record: how holding for this use gates the holder (`None`: no gate).
    pub carry_class: Option<String>,
    /// Where the use clip plays.
    pub layer: UseLayer,
    /// Where the user stands to start it, in the seat frame (`IN9b2`; none: where it stands).
    pub approach: Option<ApproachData>,
    /// Share of the piece's own move (`prop_motion`) the user's feet go along with, 0..=1 (0: it stands still and
    /// only its arms take the move). A clip authored in place for a 0.4 m pull covers a longer one this way.
    pub step_with: f32,
    /// Playback rate of the clip while the piece moves (its first contact to `release`); 0 or less: 1. Below 1 a
    /// longer move keeps a walking pace.
    pub track_rate: f32,
    /// Which of the clip's joins settle.
    pub settle: ClipSettle,
    /// Move: its parts (`loop` required; enter, exit, fast exit, variations, reaction); none: `clips` is the loop.
    pub parts: Option<crate::life::PartsData>,
    /// Move: the channels it moves; empty: the hands of `hands` (`either`: the right), and the pose on a `full` layer.
    pub channels: Vec<crate::mannerism::ChannelData>,
    /// Move: the thing must be in the hand first (the runner takes it).
    pub held: bool,
    /// Move: the stand-in's length, s (none: the clip's).
    pub length_s: Option<f32>,
    /// Move: named moments, s from its start.
    pub marks: BTreeMap<String, crate::life::MarkData>,
    /// Move: what it does to the world at a mark. Its undo is `on_leave`.
    pub effects: Vec<crate::life::EffectData>,
}

/// One skeleton family's version of a hand pose: a one-frame clip, or joint rotations.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PoseSourceData {
    /// A clip whose first frame is the pose.
    pub clip: Option<String>,
    /// Joint name → `[x, y, z]` Euler degrees **relative to the bind pose** (rest local × this).
    pub joints: BTreeMap<String, [f32; 3]>,
}

/// `sf.anim.hand_pose`: a named finger pose (`wrap_cyl`, `pinch`, `hook_handle`), per skeleton family. The
/// joints are the right hand's; the left mirrors by the family's `sf.anim.hand_frame` joint map.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandPoseData {
    pub skeletons: BTreeMap<String, PoseSourceData>,
}

/// A point on a bone: the bone's name and an offset in its frame (metres).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BonePointData {
    pub bone: String,
    pub t: [f32; 3],
}

/// `sf.anim.hand_frame`: a skeleton family's hands and the body points `keep` rules aim at; record id = family.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HandFrameData {
    /// The left and right hand bones.
    pub left_bone: String,
    pub right_bone: String,
    /// Hand bone → palm frame (the module's hand frame convention), per side.
    pub left: FrameData,
    pub right: FrameData,
    /// Right-hand finger joint → its left-hand twin (hand poses are authored for the right hand).
    pub mirror: BTreeMap<String, String>,
    /// Named body points (`mouth`, `chest`).
    pub points: BTreeMap<String, BonePointData>,
}

// ---------------------------------------------------------------------------------------------------------
// Bounds expressions

/// A model's cooked bounds in the class frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    #[must_use]
    pub fn centre(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }
}

/// The anchor of a bounds expression.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Centre,
    /// The face in the up direction (centre elsewhere).
    Top,
    Bottom,
    /// The face at the minimum (`false`) or maximum (`true`) of one axis (0 x, 1 y, 2 z).
    Face { axis: usize, max: bool },
}

/// `anchor(&anchor)* (±metres[axis])*`: anchors of the bounds (each sets its own axis, the rest stay at the
/// centre) plus offsets, each along `x`, `y`, `z` or (no letter) the class's up axis. Anchors: `centre`/`center`,
/// `top`, `bottom`, `min_x`..`max_z`; `"top&min_z+0.03z"` is the top edge on the -z side, 3 cm in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoundsExpr {
    /// Up to three anchors (later ones win on a shared axis).
    pub anchors: [Option<Anchor>; 3],
    /// Explicit-axis offsets, metres.
    pub offset: Vec3,
    /// Offsets along the up axis, metres.
    pub up_offset: f32,
}

impl BoundsExpr {
    /// Parses an expression; `None` when it is not one.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        let split = text.find(['+', '-']).unwrap_or(text.len());
        let mut anchors = [None; 3];
        for (i, name) in text[..split].split('&').enumerate() {
            let anchor = match name.trim() {
                "centre" | "center" => Anchor::Centre,
                "top" => Anchor::Top,
                "bottom" => Anchor::Bottom,
                name => {
                    let (side, axis) = name.split_once('_')?;
                    let max = match side {
                        "min" => false,
                        "max" => true,
                        _ => return None,
                    };
                    Anchor::Face { axis: axis_index(axis)?, max }
                }
            };
            *anchors.get_mut(i)? = Some(anchor);
        }
        let mut expr = Self { anchors, offset: Vec3::ZERO, up_offset: 0.0 };
        let mut rest = &text[split..];
        while !rest.is_empty() {
            let sign = if rest.starts_with('-') { -1.0 } else { 1.0 };
            let body = &rest[1..];
            let end = body.find(['+', '-']).unwrap_or(body.len());
            let term = body[..end].trim();
            let (num, axis) = match term.chars().last() {
                Some(c @ ('x' | 'y' | 'z')) => (&term[..term.len() - 1], axis_index(&c.to_string())),
                _ => (term, None),
            };
            let value: f32 = num.trim().parse().ok()?;
            if !value.is_finite() {
                return None;
            }
            match axis {
                Some(a) => expr.offset[a] += sign * value,
                None => expr.up_offset += sign * value,
            }
            rest = &body[end..];
        }
        Some(expr)
    }

    /// The point on `bounds`, `up` being the class's up axis (a unit axis).
    #[must_use]
    pub fn resolve(&self, bounds: &Bounds, up: Vec3) -> Vec3 {
        let mut p = bounds.centre();
        let up_axis = up.abs().max_position();
        let up_positive = up[up_axis] > 0.0;
        for anchor in self.anchors.iter().flatten() {
            match *anchor {
                Anchor::Centre => {}
                Anchor::Top => p[up_axis] = if up_positive { bounds.max[up_axis] } else { bounds.min[up_axis] },
                Anchor::Bottom => p[up_axis] = if up_positive { bounds.min[up_axis] } else { bounds.max[up_axis] },
                Anchor::Face { axis, max } => p[axis] = if max { bounds.max[axis] } else { bounds.min[axis] },
            }
        }
        p + self.offset + up * self.up_offset
    }
}

fn axis_index(name: &str) -> Option<usize> {
    match name {
        "x" => Some(0),
        "y" => Some(1),
        "z" => Some(2),
        _ => None,
    }
}

/// A signed unit axis: `"+x"`, `"-z"`, `"y"`.
#[must_use]
pub fn parse_axis(text: &str) -> Option<Vec3> {
    let text = text.trim();
    let (sign, name) = match text.as_bytes().first()? {
        b'-' => (-1.0, &text[1..]),
        b'+' => (1.0, &text[1..]),
        _ => (1.0, text),
    };
    let mut v = Vec3::ZERO;
    v[axis_index(name)?] = sign;
    Some(v)
}

// ---------------------------------------------------------------------------------------------------------
// Compiled form

/// A keypoint of a class.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keypoint {
    At(Vec3),
    Bounds(BoundsExpr),
}

/// A validated prop class.
#[derive(Clone, Debug, PartialEq)]
pub struct PropClass {
    pub id: RecordId,
    pub keypoints: BTreeMap<String, Keypoint>,
    /// Unit up axis of the class frame.
    pub up: Vec3,
    /// Mass when physics moves one, kg (`None`: the physics density path).
    pub mass_kg: Option<f32>,
}

impl PropClass {
    /// A keypoint on a model of `bounds`.
    #[must_use]
    pub fn keypoint(&self, name: &str, bounds: &Bounds) -> Option<Vec3> {
        self.keypoints.get(name).map(|k| self.resolve(k, bounds))
    }

    /// A keypoint value on a model of `bounds`.
    #[must_use]
    pub fn resolve(&self, keypoint: &Keypoint, bounds: &Bounds) -> Vec3 {
        match keypoint {
            Keypoint::At(p) => *p,
            Keypoint::Bounds(e) => e.resolve(bounds, self.up),
        }
    }

    /// A grip point on a model of `bounds`.
    #[must_use]
    pub fn point(&self, at: &PointRef, bounds: &Bounds) -> Vec3 {
        match at {
            PointRef::Keypoint(name) => self.keypoint(name, bounds).unwrap_or_else(|| bounds.centre()),
            PointRef::Point(k) => self.resolve(k, bounds),
        }
    }
}

/// Where a grip or pivot sits: a named keypoint of the class, or an inline point / expression.
#[derive(Clone, Debug, PartialEq)]
pub enum PointRef {
    Keypoint(String),
    Point(Keypoint),
}

/// Which hand a grip is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GripHand {
    /// The use's one hand (`right`, `left` or the holder's dominant one).
    Main,
    Left,
    Right,
}

/// A validated grip.
#[derive(Clone, Debug, PartialEq)]
pub struct UseGrip {
    pub hand: GripHand,
    pub at: PointRef,
    /// Palm frame relative to `at`, class frame (radians).
    pub palm: Frame,
    /// A known `sf.anim.hand_pose` name (dropped with an issue when unknown).
    pub pose: Option<String>,
    /// 0-1.
    pub curl: f32,
    pub pivot: Option<PointRef>,
    /// Radians.
    pub twist: f32,
}

impl UseGrip {
    /// The palm frame in the class frame on a model of `bounds`.
    #[must_use]
    pub fn palm_in_object(&self, class: &PropClass, bounds: &Bounds) -> Frame {
        let at = class.point(&self.at, bounds);
        Frame { translation: at + self.palm.translation, rotation: self.palm.rotation }
    }
}

/// What a `keep` rule turns.
#[derive(Clone, Debug, PartialEq)]
pub enum KeepSubject {
    /// A unit axis of the class frame.
    Axis(Vec3),
    /// The direction from the class centre to this keypoint.
    Keypoint(String),
}

/// Where a `keep` rule points the subject.
#[derive(Clone, Debug, PartialEq)]
pub enum Toward {
    WorldUp,
    WorldDown,
    /// A named body point of the holder's skeleton family (`sf.anim.hand_frame` `points`).
    Body(String),
}

/// A validated orientation rule.
#[derive(Clone, Debug, PartialEq)]
pub struct KeepRule {
    pub subject: KeepSubject,
    pub toward: Toward,
    /// Radians.
    pub within: f32,
    pub during: Option<String>,
}

/// A validated prop motion (axes unit, angles radians).
#[derive(Clone, Debug, PartialEq)]
pub enum PropMotion {
    FollowHand,
    Slide { axis: Vec3, distance: f32 },
    Hinge { axis: Vec3, at: String, angle: f32 },
    /// [`PropMotionData::BeforeBody`].
    BeforeBody { point: String, at: Frame },
    None,
}

/// A use's next step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Then {
    Use(RecordId),
    /// The object's slot of this verb.
    Slot(String),
}

/// A validated use.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectUse {
    /// `<class>.<use>`.
    pub id: RecordId,
    pub class: RecordId,
    pub hands: Hands,
    pub grips: Vec<UseGrip>,
    pub keep: Vec<KeepRule>,
    pub clips: ClipFamily,
    pub prop_motion: PropMotion,
    pub then: Option<Then>,
    /// The use run when the user leaves the `then` slot ([`UseData::on_leave`]).
    pub on_leave: Option<RecordId>,
    pub on_interrupt: OnInterrupt,
    pub users: TagFilter,
    /// The carry class's gates (none named: no gate).
    pub gates: CarryGates,
    pub layer: UseLayer,
    /// Where the user stands to start it ([`UseData::approach`]).
    pub approach: Option<Approach>,
    /// Share of the piece's move the user's feet go along with ([`UseData::step_with`]).
    pub step_with: f32,
    /// [`UseData::track_rate`], above 0.
    pub track_rate: f32,
    pub settle: ClipSettle,
}

impl ObjectUse {
    /// The use's name after the class (`drink` of `cup.drink`).
    #[must_use]
    pub fn name(&self) -> &str {
        self.id.as_str().split_once('.').map_or(self.id.as_str(), |(_, n)| n)
    }

    /// The grip of `hand` (`Main` for one-hand uses).
    #[must_use]
    pub fn grip(&self, hand: GripHand) -> Option<&UseGrip> {
        self.grips.iter().find(|g| g.hand == hand)
    }
}

/// One skeleton family's pose: a clip, or joint rotations relative to the bind pose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoseSource {
    pub clip: Option<String>,
    pub joints: Vec<(String, Quat)>,
}

/// A skeleton family's hand frames and body points.
#[derive(Clone, Debug, PartialEq)]
pub struct HandFrame {
    /// Left, right hand bone.
    pub bones: [String; 2],
    /// Hand bone → palm, left then right.
    pub palm: [Frame; 2],
    pub mirror: BTreeMap<String, String>,
    pub points: BTreeMap<String, (String, Vec3)>,
}

/// Every validated object-use record: what the runtime and the generator export read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ObjectUseTable {
    pub classes: BTreeMap<RecordId, PropClass>,
    pub uses: BTreeMap<RecordId, ObjectUse>,
    /// Pose name → skeleton family → source.
    pub poses: BTreeMap<String, BTreeMap<String, PoseSource>>,
    /// Skeleton family → frames.
    pub frames: BTreeMap<String, HandFrame>,
    /// Carry class id → its gates.
    pub carry_classes: BTreeMap<RecordId, CarryGates>,
}

impl ObjectUseTable {
    #[must_use]
    pub fn class(&self, id: &RecordId) -> Option<&PropClass> {
        self.classes.get(id)
    }

    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&ObjectUse> {
        self.uses.get(id)
    }

    /// The uses of `class`, in id order.
    pub fn uses_of<'a>(&'a self, class: &'a RecordId) -> impl Iterator<Item = &'a ObjectUse> + 'a {
        self.uses.values().filter(move |u| &u.class == class)
    }

    /// `<class>.<name>`.
    #[must_use]
    pub fn use_of(&self, class: &RecordId, name: &str) -> Option<&ObjectUse> {
        self.uses.get(&RecordId::new(&format!("{}.{name}", class.as_str())))
    }

    /// A pose's source for a skeleton family.
    #[must_use]
    pub fn pose(&self, name: &str, family: &str) -> Option<&PoseSource> {
        self.poses.get(name)?.get(family)
    }

    /// Builds the table from the record db; `vocab` validates the `users` tags.
    #[must_use]
    pub fn from_db(db: &RecordDb, vocab: &Vocabulary) -> (Self, Vec<DataIssue>) {
        let mut table = Self::default();
        let mut issues = Vec::new();
        for (id, data) in db.iter::<HandPoseData>() {
            let mut c = Check::new(HAND_POSE_KIND, id);
            let mut per = BTreeMap::new();
            for (family, src) in &data.skeletons {
                if src.clip.is_none() && src.joints.is_empty() {
                    c.issue(Problem::BadValue, &format!("skeletons.{family}"), "neither a clip nor joints".into());
                    continue;
                }
                let joints = src.joints.iter().map(|(j, r)| (j.clone(), euler(*r))).collect();
                per.insert(family.clone(), PoseSource { clip: src.clip.clone(), joints });
            }
            table.poses.insert(id.as_str().to_owned(), per);
            c.flush::<HandPoseData>(db, &mut issues);
        }
        for (id, data) in db.iter::<HandFrameData>() {
            let mut c = Check::new(HAND_FRAME_KIND, id);
            if data.left_bone.is_empty() || data.right_bone.is_empty() {
                c.issue(Problem::BadValue, "left_bone", "both hand bones are required".into());
            } else {
                let points = data.points.iter().map(|(n, p)| (n.clone(), (p.bone.clone(), Vec3::from(p.t)))).collect();
                table.frames.insert(
                    id.as_str().to_owned(),
                    HandFrame {
                        bones: [data.left_bone.clone(), data.right_bone.clone()],
                        palm: [data.left.frame(), data.right.frame()],
                        mirror: data.mirror.clone(),
                        points,
                    },
                );
            }
            c.flush::<HandFrameData>(db, &mut issues);
        }
        for (id, data) in db.iter::<CarryClassData>() {
            let mut c = Check::new(CARRY_CLASS_KIND, id);
            let mut g = *data;
            if !(0.2..=1.0).contains(&g.speed_mul) {
                c.issue(Problem::BadValue, "speed_mul", format!("speed_mul {} outside 0.2-1.0 (clamped)", g.speed_mul));
                g.speed_mul = if g.speed_mul.is_finite() { g.speed_mul.clamp(0.2, 1.0) } else { 1.0 };
            }
            table.carry_classes.insert(id.clone(), g);
            c.flush::<CarryClassData>(db, &mut issues);
        }
        for (id, data) in db.iter::<PropClassData>() {
            let mut c = Check::new(PROP_CLASS_KIND, id);
            if let Some(class) = c.class(id, data) {
                table.classes.insert(id.clone(), class);
            }
            c.flush::<PropClassData>(db, &mut issues);
        }
        let use_ids: Vec<RecordId> = db.iter::<UseData>().map(|(id, _)| id.clone()).collect();
        for (id, data) in db.iter::<UseData>() {
            let mut c = Check::new(USE_KIND, id);
            if let Some(u) = c.use_(id, data, &table, &use_ids, vocab) {
                table.uses.insert(id.clone(), u);
            }
            c.flush::<UseData>(db, &mut issues);
        }
        (table, issues)
    }
}

fn euler(r: [f32; 3]) -> Quat {
    let [x, y, z] = r.map(f32::to_radians);
    Quat::from_euler(EulerRot::XYZ, x, y, z)
}

struct Check<'a> {
    kind: &'static str,
    record: &'a RecordId,
    issues: Vec<DataIssue>,
}

impl<'a> Check<'a> {
    fn new(kind: &'static str, record: &'a RecordId) -> Self {
        Self { kind, record, issues: Vec::new() }
    }

    fn issue(&mut self, kind: Problem, field: &str, message: String) {
        self.issues.push(DataIssue {
            kind,
            record_kind: self.kind,
            record: self.record.clone(),
            source: None,
            field: field.to_owned(),
            message,
        });
    }

    fn flush<T: Send + Sync + 'static>(mut self, db: &RecordDb, out: &mut Vec<DataIssue>) {
        if self.issues.is_empty() {
            return;
        }
        let source = last_source::<T>(db, self.record);
        for i in &mut self.issues {
            i.source.clone_from(&source);
        }
        out.append(&mut self.issues);
    }

    fn class(&mut self, id: &RecordId, data: &PropClassData) -> Option<PropClass> {
        let up = match data.up.as_deref() {
            None => Vec3::Y,
            Some(text) => {
                let Some(up) = parse_axis(text) else {
                    self.issue(Problem::BadValue, "up", format!("not an axis {text:?} (+x, -y, z, ...)"));
                    return None;
                };
                up
            }
        };
        let mut keypoints = BTreeMap::new();
        for (name, point) in &data.keypoints {
            let field = format!("keypoints.{name}");
            let k = match point {
                PointData::At(p) => Keypoint::At(Vec3::from(*p)),
                PointData::Name(text) => {
                    let Some(e) = BoundsExpr::parse(text) else {
                        self.issue(Problem::BadValue, &field, format!("not a bounds expression {text:?}"));
                        continue;
                    };
                    Keypoint::Bounds(e)
                }
            };
            keypoints.insert(name.clone(), k);
        }
        let mass_kg = data.mass_kg.filter(|m| {
            let ok = m.is_finite() && *m > 0.0;
            if !ok {
                self.issue(Problem::BadValue, "mass_kg", format!("not a positive mass {m} (ignored: the density path)"));
            }
            ok
        });
        Some(PropClass { id: id.clone(), keypoints, up, mass_kg })
    }

    /// A point name: a keypoint of the class, else a bounds expression.
    fn point(&mut self, field: &str, point: &PointData, class: &PropClass) -> Option<PointRef> {
        match point {
            PointData::At(p) => Some(PointRef::Point(Keypoint::At(Vec3::from(*p)))),
            PointData::Name(name) if class.keypoints.contains_key(name) => Some(PointRef::Keypoint(name.clone())),
            PointData::Name(name) => {
                if let Some(e) = BoundsExpr::parse(name) {
                    return Some(PointRef::Point(Keypoint::Bounds(e)));
                }
                self.issue(
                    Problem::UnknownKeypoint,
                    field,
                    format!("unknown keypoint {name:?} of class {:?}", class.id.as_str()),
                );
                None
            }
        }
    }

    fn class_axis(&mut self, field: &str, text: &str, class: &PropClass) -> Option<Vec3> {
        if text == "up" {
            return Some(class.up);
        }
        if text == "down" {
            return Some(-class.up);
        }
        let axis = parse_axis(text);
        if axis.is_none() {
            self.issue(Problem::BadValue, field, format!("not an axis {text:?} (up, down, +x, -z, ...)"));
        }
        axis
    }

    fn grip(&mut self, key: &str, hand: GripHand, g: &GripData, class: &PropClass, table: &ObjectUseTable) -> Option<UseGrip> {
        let field = format!("grips.{key}");
        let at = self.point(&format!("{field}.at"), &g.at, class)?;
        let pivot = match &g.pivot {
            Some(p) => Some(self.point(&format!("{field}.pivot"), p, class)?),
            None => None,
        };
        let pose = match &g.pose {
            Some(name) if !table.poses.contains_key(name) => {
                self.issue(Problem::UnknownPose, &format!("{field}.pose"), format!("unknown hand pose {name:?} (define it as an {HAND_POSE_KIND} record)"));
                None
            }
            other => other.clone(),
        };
        let curl = if (0.0..=1.0).contains(&g.curl) {
            g.curl
        } else {
            self.issue(Problem::BadValue, &format!("{field}.curl"), format!("curl {} outside 0-1 (clamped)", g.curl));
            g.curl.clamp(0.0, 1.0)
        };
        Some(UseGrip { hand, at, palm: g.palm.frame(), pose, curl, pivot, twist: g.twist.to_radians() })
    }

    /// A share (`step_with`): 0..=1, else one issue.
    fn step_with(&mut self, share: f32) -> f32 {
        if (0.0..=1.0).contains(&share) {
            return share;
        }
        self.issue(Problem::BadValue, "step_with", format!("{share} is not a share in 0..=1 (ignored: the user stands still)"));
        0.0
    }

    /// A stand spot (`approach`): finite, else one issue.
    fn approach(&mut self, a: ApproachData) -> Option<Approach> {
        if a.at.iter().chain([&a.yaw]).all(|v| v.is_finite()) {
            return Some(Approach { at: Vec3::from(a.at), yaw: a.yaw.to_radians() });
        }
        self.issue(Problem::BadValue, "approach", format!("not a finite spot {a:?} (ignored: where the user stands)"));
        None
    }

    /// A use id a field names (`on_leave`): known, else one issue.
    fn use_ref(&mut self, field: &str, name: &str, ids: &[RecordId]) -> Option<RecordId> {
        let id = RecordId::new(name);
        if ids.contains(&id) {
            return Some(id);
        }
        self.issue(Problem::UnknownUse, field, format!("unknown use {name:?}"));
        None
    }

    #[allow(clippy::too_many_lines, reason = "one record, field by field")]
    fn use_(&mut self, id: &RecordId, data: &UseData, table: &ObjectUseTable, ids: &[RecordId], vocab: &Vocabulary) -> Option<ObjectUse> {
        let Some((class_name, _)) = id.as_str().split_once('.') else {
            self.issue(Problem::BadValue, "", format!("a use id is <class>.<use>, not {:?}", id.as_str()));
            return None;
        };
        let class_id = RecordId::new(class_name);
        let Some(class) = table.classes.get(&class_id) else {
            self.issue(Problem::UnknownClass, "", format!("unknown prop class {class_name:?} (define it as an {PROP_CLASS_KIND} record)"));
            return None;
        };
        let wanted: &[(&str, GripHand)] = match data.hands {
            Hands::Both => &[("left", GripHand::Left), ("right", GripHand::Right)],
            _ => &[("main", GripHand::Main)],
        };
        let keys: Vec<&str> = data.grips.keys().map(String::as_str).collect();
        if keys.len() != wanted.len() || wanted.iter().any(|(k, _)| !data.grips.contains_key(*k)) {
            let want: Vec<&str> = wanted.iter().map(|(k, _)| *k).collect();
            self.issue(Problem::BadValue, "grips", format!("hands {:?} needs grips {want:?}, found {keys:?}", data.hands));
            return None;
        }
        let mut grips = Vec::with_capacity(wanted.len());
        for (key, hand) in wanted {
            grips.push(self.grip(key, *hand, &data.grips[*key], class, table)?);
        }
        let mut keep = Vec::new();
        for (i, k) in data.keep.iter().enumerate() {
            if let Some(rule) = self.keep(&format!("keep.{i}"), k, class) {
                keep.push(rule);
            }
        }
        let prop_motion = match &data.prop_motion {
            PropMotionData::FollowHand => PropMotion::FollowHand,
            PropMotionData::None => PropMotion::None,
            PropMotionData::BeforeBody { point, at } => {
                if !table.frames.values().any(|f| f.points.contains_key(point)) {
                    self.issue(Problem::BadValue, "prop_motion.before_body.point", format!("no skeleton family has a body point {point:?}"));
                    return None;
                }
                PropMotion::BeforeBody { point: point.clone(), at: at.frame() }
            }
            PropMotionData::Slide { axis, distance } => match self.class_axis("prop_motion.slide.axis", axis, class) {
                Some(axis) if distance.is_finite() => PropMotion::Slide { axis, distance: *distance },
                _ => PropMotion::None,
            },
            PropMotionData::Hinge { axis, at, angle } => {
                let axis = self.class_axis("prop_motion.hinge.axis", axis, class);
                let known = class.keypoints.contains_key(at);
                if !known {
                    self.issue(Problem::UnknownKeypoint, "prop_motion.hinge.at", format!("unknown keypoint {at:?}"));
                }
                match axis {
                    Some(axis) if known => PropMotion::Hinge { axis, at: at.clone(), angle: angle.to_radians() },
                    _ => PropMotion::None,
                }
            }
        };
        let then = data.then.as_deref().and_then(|t| {
            if let Some(verb) = t.strip_prefix("slot:") {
                return Some(Then::Slot(verb.to_owned()));
            }
            let next = RecordId::new(t);
            if ids.contains(&next) {
                Some(Then::Use(next))
            } else {
                self.issue(Problem::UnknownUse, "then", format!("unknown use {t:?} (a use id, or slot:<verb>)"));
                None
            }
        });
        let on_leave = data.on_leave.as_deref().and_then(|t| self.use_ref("on_leave", t, ids));
        let approach = data.approach.and_then(|a| self.approach(a));
        let step_with = self.step_with(data.step_with);
        let users = {
            let f = &data.users;
            if let Some(bad) = f.all.iter().chain(&f.any).chain(&f.none).find(|t| !vocab.tags.contains(*t)) {
                self.issue(Problem::UnknownTag, "users", format!("unknown tag {bad:?}"));
                return None;
            }
            let tags = |v: &[String]| v.iter().map(|t| TagId::of(t)).collect();
            TagFilter { all: tags(&f.all), any: tags(&f.any), none: tags(&f.none) }
        };
        if data.clips.is_empty() {
            self.issue(Problem::BadValue, "clips", "no clip family".into());
        }
        let gates = match data.carry_class.as_deref() {
            None => CarryGates::default(),
            Some(name) => table.carry_classes.get(&RecordId::new(name)).copied().unwrap_or_else(|| {
                self.issue(Problem::UnknownClass, "carry_class", format!("unknown carry class {name:?} (define it as an {CARRY_CLASS_KIND} record; no gate)"));
                CarryGates::default()
            }),
        };
        Some(ObjectUse {
            id: id.clone(),
            class: class_id,
            hands: data.hands,
            grips,
            keep,
            clips: ClipFamily(data.clips.clone()),
            prop_motion,
            then,
            on_leave,
            on_interrupt: data.on_interrupt,
            users,
            gates,
            layer: data.layer,
            approach,
            step_with,
            track_rate: if data.track_rate.is_finite() && data.track_rate > 0.0 { data.track_rate } else { 1.0 },
            settle: data.settle,
        })
    }

    fn keep(&mut self, field: &str, k: &KeepData, class: &PropClass) -> Option<KeepRule> {
        let subject = match (&k.axis, &k.keypoint) {
            (Some(axis), None) => KeepSubject::Axis(self.class_axis(&format!("{field}.axis"), axis, class)?),
            (None, Some(name)) if class.keypoints.contains_key(name) => KeepSubject::Keypoint(name.clone()),
            (None, Some(name)) => {
                self.issue(Problem::UnknownKeypoint, &format!("{field}.keypoint"), format!("unknown keypoint {name:?}"));
                return None;
            }
            _ => {
                self.issue(Problem::BadValue, field, "a keep rule names exactly one of axis, keypoint".into());
                return None;
            }
        };
        let toward = match k.toward.as_str() {
            "world_up" => Toward::WorldUp,
            "world_down" => Toward::WorldDown,
            t => match t.strip_prefix("bone:") {
                Some(point) if !point.is_empty() => Toward::Body(point.to_owned()),
                _ => {
                    self.issue(Problem::BadValue, &format!("{field}.toward"), format!("not a target {t:?} (world_up, world_down, bone:<point>)"));
                    return None;
                }
            },
        };
        if !(0.0..=180.0).contains(&k.within) {
            self.issue(Problem::BadValue, &format!("{field}.within"), format!("within {} outside 0-180 degrees", k.within));
            return None;
        }
        Some(KeepRule { subject, toward, within: k.within.to_radians(), during: k.during.clone() })
    }
}
