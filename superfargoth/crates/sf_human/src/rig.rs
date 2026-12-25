//! A person on a game's own skeleton, so that every clip of the game plays on it (`docs/specs/human-rig.md`).
//!
//! Both rigs stand in the same T-pose ([`sf_character::auto_align`]). There the person's joints give the skeleton's bones their
//! lengths, and the inverse binds lead from the model's own pose to the skeleton's joints. The mesh is left as it is.

use glam::{Affine3A, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use sf_anim::{Bound, HandsFit, LegFit, Proportions, Skeleton, SkeletonError, Sole, SourceJoint, Trs, TwistShare};
use sf_character::{HumanoidBone, Limb, RetargetOptions, RigMap, RigMapError, Side};
use sf_model::CookedJoint;

use crate::{EvaluatedHuman, HumanModel, TwistRig};

/// Which joint of a human model is which bone: a file beside the model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct JointMap {
    /// A joint that is not here follows its parent. Names the model does not have are left out.
    pub bones: Vec<(String, HumanoidBone)>,
    /// Hands nearer than the first keep the distance a clip gives them, beyond the second each follows its arm, m.
    #[serde(deserialize_with = "crate::numbers::near_far")]
    pub hands_together: (f32, f32),
}

impl JointMap {
    /// Of the framework's own model, in the VFS and in [`sf_base::FRAMEWORK`].
    pub const PATH: &str = "framework/human/gnm_joints.ron";

    pub fn parse(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }

    /// The framework's own file from disk. A game reads [`Self::PATH`] through its VFS, where a mod's wins.
    pub fn framework() -> Result<Self, String> {
        let text = sf_base::FRAMEWORK.read(Self::PATH).map_err(|e| e.to_string())?;
        Self::parse(&text).map_err(|e| format!("{}: {e}", Self::PATH))
    }
}

/// A person ready to be moved by a game's clips.
#[derive(Clone, Debug, PartialEq)]
pub struct HumanRig {
    /// How large the body is as a whole: the scale of the entity that carries the skeleton.
    pub scale: f32,
    /// What is left when that is done: for each posed frame.
    pub proportions: Proportions,
    /// For each joint of the *model*, so [`HumanModel::skin`] stays as it is: the skeleton's joint that moves it, and its inverse bind.
    pub palette: Vec<CookedJoint>,
    /// The finer way to move the mesh, when the model has one.
    pub twisted: Option<TwistedRig>,
}

/// Instead of [`HumanModel::skin`] and [`HumanRig::palette`]: [`TwistRig::skin`] with this palette.
#[derive(Clone, Debug, PartialEq)]
pub struct TwistedRig {
    /// For each joint of the [`TwistRig`]. It names joints of the skeleton and those of `joints`.
    pub palette: Vec<CookedJoint>,
    /// Joints to add beside the skeleton. Their names begin with [`TWIST_JOINT`].
    pub joints: Vec<(String, TwistShare)>,
}

/// Before the name of a joint that takes a share of a twist, so that it is never taken for one of the skeleton's.
pub const TWIST_JOINT: &str = "twist#";

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum RigError {
    #[error("the person has {found} joints, the model {wanted}")]
    Joints { found: usize, wanted: usize },
    #[error("the human's joints: {0}")]
    Skeleton(String),
    #[error("the human's joint map: {0}")]
    Human(RigMapError),
    #[error("the skeleton's map: {0}")]
    Target(RigMapError),
    #[error("{0} has legs of no length")]
    Legs(&'static str),
}

impl From<SkeletonError> for RigError {
    fn from(e: SkeletonError) -> Self {
        Self::Skeleton(e.to_string())
    }
}

/// Fits `person` onto `target`, the skeleton the game's clips are made for. `map` is that skeleton's, its T-pose filled in; its rest
/// pose stands on the ground at height 0, facing +Z.
pub fn rig(model: &HumanModel, person: &EvaluatedHuman, joints: &JointMap, target: &Skeleton, map: &RigMap) -> Result<HumanRig, RigError> {
    if person.joints.len() != model.joints.len() {
        return Err(RigError::Joints { found: person.joints.len(), wanted: model.joints.len() });
    }
    if let Some(e) = map.validate(target).into_iter().next() {
        return Err(RigError::Target(e));
    }
    let (human, place) = skeleton(model, person)?;
    let bones = joints.bones.iter().filter(|(j, _)| human.find(j).is_some()).cloned().collect();
    let mut human_map = RigMap { bones, root_motion: human.name(0).to_owned(), ..RigMap::default() };
    if let Some(e) = human_map.validate(&human).into_iter().next() {
        return Err(RigError::Human(e));
    }
    human_map.auto_align(&human);
    let ground = person.positions.iter().fold(f32::INFINITY, |low, p| low.min(p[1]));
    let ground = if ground.is_finite() { ground } else { 0.0 };
    let ours = Standing::new(&human, &human_map, ground);
    let theirs = Standing::new(target, map, 0.0);
    let scale = ours.hip_height().ok_or(RigError::Legs("the human"))? / theirs.hip_height().ok_or(RigError::Legs("the skeleton"))?;

    // From the human's T-pose into the skeleton's, in the skeleton's size.
    let hips = |s: &Standing<'_>| s.bone(HumanoidBone::Hips).map_or(Vec3::ZERO, |j| s.at(j));
    let into = Affine3A::from_translation(hips(&theirs)) * Affine3A::from_scale(Vec3::splat(1.0 / scale)) * Affine3A::from_translation(-hips(&ours));
    let fitted = fitted_joints(&theirs, &ours, into);
    let offsets: Vec<Vec3> = (0..target.len())
        .map(|j| target.parent(j).map_or(Affine3A::IDENTITY, |p| fitted[p]).inverse().transform_point3(fitted[j].translation.into()))
        .collect();

    let drivers: Vec<usize> =
        place.iter().map(|&own| up(&human, own).find_map(|u| theirs.bone(human_map.bone(human.name(u))?)).unwrap_or(0)).collect();
    let palette: Vec<CookedJoint> = (0..model.joints.len())
        .map(|j| {
            let (own, driver) = (place[j], drivers[j]);
            let bind = Affine3A::from_translation(-Vec3::from(person.joints[j]));
            let inverse = fitted[driver].inverse() * into * ours.model[own] * bind;
            CookedJoint { name: target.name(driver).to_owned(), inverse_bind: Mat4::from(inverse).to_cols_array() }
        })
        .collect();

    let twisted = model.twists.as_ref().map(|t| twisted_rig(model, person, t, &palette, &drivers));

    let sole = |limb: Limb, side: Side| {
        let bone = HumanoidBone::limb(side, limb)?;
        Some(Sole { skeleton: theirs.sole(bone)?, person: ours.sole(bone).map_or_else(|| theirs.sole(bone), |s| Some(s / scale))? })
    };
    let chains = map.retarget_rig(target, RetargetOptions::default()).map_err(RigError::Target)?.chains;
    let legs = [(Side::Left, "left_leg"), (Side::Right, "right_leg")].into_iter().filter_map(|(side, name)| {
        let chain = chains.iter().find(|c| c.name == name)?;
        Some(LegFit {
            joints: chain.joints.iter().filter_map(|n| target.find(n)).collect(),
            solver: chain.solver?,
            ankle: sole(Limb::Foot, side)?,
            toe: HumanoidBone::limb(side, Limb::Toes).and_then(|b| theirs.bone(b)).zip(sole(Limb::Toes, side)),
        })
    });
    let arm = |side: Side| {
        let bone = |limb: Limb| HumanoidBone::limb(side, limb).and_then(|b| theirs.bone(b));
        Some([bone(Limb::UpperArm)?, bone(Limb::LowerArm)?, bone(Limb::Hand)?])
    };
    let (near, far) = joints.hands_together;
    let hands = arm(Side::Left).zip(arm(Side::Right)).map(|(l, r)| HandsFit { arms: [l, r], near, far });
    let hips = theirs.bone(HumanoidBone::Hips).unwrap_or(0);
    Ok(HumanRig { scale, proportions: Proportions::new(target, &offsets, hips, legs.collect(), hands), palette, twisted })
}

/// A joint that turns with `follows`, but for a share of its driver's twist about the limb.
fn twisted_rig(model: &HumanModel, person: &EvaluatedHuman, twists: &TwistRig, palette: &[CookedJoint], drivers: &[usize]) -> TwistedRig {
    let bound = |j: usize| Bound { joint: drivers[j], bind: affine_rotation(&palette[j]) };
    let mut out = TwistedRig { palette: Vec::with_capacity(twists.joints.len()), joints: Vec::new() };
    for t in &twists.joints {
        let follows = usize::from(t.follows);
        let mut entry = palette[follows].clone();
        if let Some(driver) = t.driver.map(usize::from)
            && let Some(axis) = along(model, person, follows)
        {
            // What follows its own driver has the whole twist already.
            let share = if driver == follows { t.share - 1.0 } else { t.share };
            if share != 0.0 {
                entry.name = format!("{TWIST_JOINT}{}", t.name);
                let against = model.joints[driver].parent.map(|p| bound(usize::from(p)));
                let own_axis = (bound(follows).bind * axis).normalize();
                out.joints.push((entry.name.clone(), TwistShare { parent: drivers[follows], driver: bound(driver), against, axis, own_axis, share }));
            }
        }
        out.palette.push(entry);
    }
    out
}

/// Which way the limb runs from a joint: to the farthest joint that hangs on it.
fn along(model: &HumanModel, person: &EvaluatedHuman, joint: usize) -> Option<Vec3> {
    let from = Vec3::from(person.joints[joint]);
    let children = model.joints.iter().zip(&person.joints).filter(|(j, _)| j.parent.map(usize::from) == Some(joint));
    children.map(|(_, at)| Vec3::from(*at) - from).max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?.try_normalize()
}

fn affine_rotation(joint: &CookedJoint) -> Quat {
    Mat4::from_cols_array(&joint.inverse_bind).to_scale_rotation_translation().1
}

/// The person's joints as a skeleton, unturned, and where each joint of the model went in it.
fn skeleton(model: &HumanModel, person: &EvaluatedHuman) -> Result<(Skeleton, Vec<usize>), SkeletonError> {
    let joints: Vec<SourceJoint> = model
        .joints
        .iter()
        .zip(&person.joints)
        .map(|(j, at)| {
            let parent = j.parent.map(usize::from);
            let from = parent.map_or(Vec3::ZERO, |p| Vec3::from(person.joints[p]));
            SourceJoint { name: j.name.clone(), parent, rest: Trs { translation: Vec3::from(*at) - from, rotation: Quat::IDENTITY, scale: Vec3::ONE } }
        })
        .collect();
    Skeleton::new(&joints)
}

/// A joint and those above it.
fn up(skeleton: &Skeleton, joint: usize) -> impl Iterator<Item = usize> + '_ {
    std::iter::successors(Some(joint), |&j| skeleton.parent(j))
}

/// A rig in its T-pose.
struct Standing<'a> {
    skeleton: &'a Skeleton,
    map: &'a RigMap,
    model: Vec<Affine3A>,
    rest: Vec<Affine3A>,
    ground: f32,
}

impl<'a> Standing<'a> {
    fn new(skeleton: &'a Skeleton, map: &'a RigMap, ground: f32) -> Self {
        let mut out = Self { skeleton, map, model: map.retarget_pose_model(skeleton), rest: skeleton.rest_model(), ground };
        for side in [Side::Left, Side::Right] {
            let bone = |limb: Limb| HumanoidBone::limb(side, limb).and_then(|b| out.bone(b));
            // Without toes the T-pose has no direction to lay a foot along, and tilts it with the shin: it stands as at rest.
            if let (Some(foot), None) = (bone(Limb::Foot), bone(Limb::Toes)) {
                let mut flat = out.rest[foot];
                flat.translation = out.model[foot].translation;
                let turn = flat * out.model[foot].inverse();
                for j in skeleton.subtree(foot) {
                    out.model[j] = turn * out.model[j];
                }
            }
        }
        out
    }

    fn bone(&self, bone: HumanoidBone) -> Option<usize> {
        self.skeleton.find(self.map.joint(bone)?)
    }

    fn at(&self, joint: usize) -> Vec3 {
        self.model[joint].translation.into()
    }

    /// How high the joint is over the ground at rest.
    fn sole(&self, bone: HumanoidBone) -> Option<f32> {
        Some(self.rest[self.bone(bone)?].translation.y - self.ground)
    }

    /// How high the hips stand on straight legs.
    fn hip_height(&self) -> Option<f32> {
        let height = self.at(self.bone(HumanoidBone::Hips)?).y - self.at(self.bone(HumanoidBone::LeftFoot)?).y + self.sole(HumanoidBone::LeftFoot)?;
        (height > 1e-3).then_some(height)
    }
}

/// The skeleton's joints in its T-pose with the person's lengths. What the human does not have keeps its share of the way between the
/// joints it stands between, or its place beside its parent.
fn fitted_joints(theirs: &Standing<'_>, ours: &Standing<'_>, into: Affine3A) -> Vec<Affine3A> {
    let skeleton = theirs.skeleton;
    let known: Vec<Option<Vec3>> = (0..skeleton.len())
        .map(|j| Some(into.transform_point3(ours.at(ours.bone(theirs.map.bone(skeleton.name(j))?)?))))
        .collect();
    let mut out: Vec<Affine3A> = Vec::with_capacity(skeleton.len());
    for j in 0..skeleton.len() {
        let beside = || match skeleton.parent(j) {
            Some(p) => (out[p] * theirs.model[p].inverse()).transform_point3(theirs.at(j)),
            None => theirs.at(j),
        };
        let at = known[j].or_else(|| between(theirs, &known, j)).unwrap_or_else(beside);
        let mut m = theirs.model[j];
        m.translation = at.into();
        out.push(m);
    }
    out
}

/// For a joint on the way from one known joint to the next: as far along as on the skeleton itself.
fn between(theirs: &Standing<'_>, known: &[Option<Vec3>], joint: usize) -> Option<Vec3> {
    let skeleton = theirs.skeleton;
    let above = up(skeleton, joint).find(|&j| known[j].is_some())?;
    let below = skeleton.subtree(joint).find(|&j| known[j].is_some())?;
    let length = |from: usize, to: usize| {
        up(skeleton, to).take_while(|&j| j != from).map(|j| skeleton.parent(j).map_or(0.0, |p| theirs.at(p).distance(theirs.at(j)))).sum::<f32>()
    };
    let (before, after) = (length(above, joint), length(joint, below));
    let share = if before + after > 1e-6 { before / (before + after) } else { 0.0 };
    Some(known[above]?.lerp(known[below]?, share))
}
