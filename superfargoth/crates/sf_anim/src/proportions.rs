//! One clip, bodies of any proportions (`docs/specs/human-rig.md`): turns a pose of a skeleton into the pose of a person whose bones
//! have other lengths, on the same joints. The feet stand where the clip puts them, the hips sink when a leg is too short, hands
//! that are close together stay as far apart as in the clip.
//!
//! Everything is in the skeleton's own size: a body that is larger as a whole carries that as a scale outside the pose.

use glam::{Affine3A, Quat, Vec3};

use crate::ik::{LimbGoal, limb_pole, rotate_joint, solve_limb};
use crate::{LimbSolver, LocalPose, ModelPose, Skeleton, local_to_model};

/// How high a joint of the foot is over the ground when the foot stands flat: on the skeleton, and on the person.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sole {
    pub skeleton: f32,
    pub person: f32,
}

/// A leg whose foot stays where the clip puts it.
#[derive(Clone, Debug, PartialEq)]
pub struct LegFit {
    /// From the hip to the ankle.
    pub joints: Vec<usize>,
    pub solver: LimbSolver,
    pub ankle: Sole,
    pub toe: Option<(usize, Sole)>,
}

/// Two arms (upper arm, lower arm, hand) whose hands belong together when they are close.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandsFit {
    pub arms: [[usize; 3]; 2],
    /// Nearer than this the hands keep the clip's distance, m.
    pub near: f32,
    /// Farther than this each follows its own arm, m.
    pub far: f32,
}

/// What makes a person of a skeleton.
#[derive(Clone, Debug, PartialEq)]
pub struct Proportions {
    /// How many joints the skeleton has.
    joints: usize,
    /// Added to a joint's local translation.
    moves: Vec<(usize, Vec3)>,
    hips: usize,
    legs: Vec<LegFit>,
    /// For each leg: the foot's turn when it stands flat, inverted.
    flat: Vec<Quat>,
    /// For each leg: where a straight knee would bend, in the thigh's frame.
    front: Vec<Vec3>,
    hands: Option<HandsFit>,
}

/// How much of a leg's length its goal may ask for: a knee never locks.
// tunables: const (keeps the solver off its singular straight leg)
const REACH: f32 = 0.999;

impl Proportions {
    /// `offsets`: for each joint of `skeleton` its local translation on the person. The rest pose of `skeleton` stands flat, facing +Z.
    #[must_use]
    pub fn new(skeleton: &Skeleton, offsets: &[Vec3], hips: usize, legs: Vec<LegFit>, hands: Option<HandsFit>) -> Self {
        let rest = skeleton.rest_model();
        let turn = |leg: &LegFit| leg.joints.last().map_or(Quat::IDENTITY, |&foot| rest[foot].to_scale_rotation_translation().1.inverse());
        let front = legs.iter().map(|leg| leg.joints.first().map_or(Vec3::Z, |&hip| rest[hip].to_scale_rotation_translation().1.inverse() * Vec3::Z)).collect();
        let moves = skeleton.rest().iter().zip(offsets).map(|(r, o)| *o - r.translation).enumerate();
        Self { joints: skeleton.len(), moves: moves.filter(|(_, m)| m.length() > 1e-6).collect(), hips, flat: legs.iter().map(turn).collect(), front, legs, hands }
    }

    /// Turns `local`, a pose of `skeleton`, into the person's; `model` becomes its model pose. A pose of another skeleton stays as it is.
    pub fn apply(&self, skeleton: &Skeleton, local: &mut LocalPose, model: &mut ModelPose) {
        if skeleton.len() != self.joints || local.len() != self.joints {
            return;
        }
        let root = Affine3A::IDENTITY;
        let mut clip = ModelPose::new(skeleton.len());
        local_to_model(skeleton, local, &mut clip, &root);
        for &(joint, by) in &self.moves {
            let at = local.get(joint).translation;
            local.set_translation(joint, at + by);
        }
        local_to_model(skeleton, local, model, &root);
        let goals: Vec<Vec3> = self.legs.iter().zip(&self.flat).map(|(leg, flat)| ankle_goal(leg, *flat, &clip, model)).collect();
        let sink = self.legs.iter().zip(&goals).map(|(leg, goal)| too_short(leg, *goal, model)).fold(0.0, f32::max);
        if sink > 0.0 {
            let up = skeleton.parent(self.hips).map_or(Vec3::Y, |p| clip.rotation(p).inverse() * Vec3::Y);
            let at = local.get(self.hips).translation;
            local.set_translation(self.hips, at - up * sink);
            local_to_model(skeleton, local, model, &root);
        }
        for ((leg, front), goal) in self.legs.iter().zip(&self.front).zip(goals) {
            let (Some(&hip), Some(&foot)) = (leg.joints.first(), leg.joints.last()) else { continue };
            // The knee bends the way the clip bends it.
            let limb = &leg.joints[leg.joints.len() - leg.solver.span(leg.joints.len())..];
            let goal = LimbGoal { position: goal, rotation: Some(clip.rotation(foot)), pole: limb_pole(model, limb, Some(clip.rotation(hip) * *front)), weight: 1.0 };
            solve_limb(skeleton, local, model, &root, &leg.joints, leg.solver, &goal);
        }
        if let Some(hands) = &self.hands {
            hands.apply(skeleton, &clip, local, model);
        }
    }
}

/// Where the person's ankle goes: beside its own hip as the clip's is beside the clip's, the lower of heel and ball as high as there.
fn ankle_goal(leg: &LegFit, flat: Quat, clip: &ModelPose, person: &ModelPose) -> Vec3 {
    let (Some(&hip), Some(&foot)) = (leg.joints.first(), leg.joints.last()) else { return Vec3::ZERO };
    let ankle = clip.translation(foot);
    let mut goal = ankle + (person.translation(hip) - clip.translation(hip)).with_y(0.0);
    // How much of the sole's thickness points down.
    let down = (clip.rotation(foot) * flat * Vec3::Y).y;
    let (mut low, mut own) = (ankle.y - down * leg.ankle.skeleton, goal.y - down * leg.ankle.person);
    if let Some((toe, sole)) = leg.toe {
        low = low.min(clip.translation(toe).y - down * sole.skeleton);
        let ball = (person.translation(toe) - person.translation(foot)).y;
        own = own.min(goal.y + ball - down * sole.person);
    }
    goal.y += low - own;
    goal
}

/// How far the hip has to come down for the leg to reach.
fn too_short(leg: &LegFit, goal: Vec3, person: &ModelPose) -> f32 {
    let Some(&hip) = leg.joints.first() else { return 0.0 };
    let length = REACH * leg.joints.windows(2).map(|w| person.translation(w[0]).distance(person.translation(w[1]))).sum::<f32>();
    let hip = person.translation(hip);
    let aside = (hip - goal).with_y(0.0).length_squared();
    (hip.y - goal.y) - (length * length - aside).max(0.0).sqrt()
}

impl HandsFit {
    fn apply(&self, skeleton: &Skeleton, clip: &ModelPose, local: &mut LocalPose, model: &mut ModelPose) {
        let [a, b] = self.arms.map(|arm| arm[2]);
        let apart = clip.translation(b) - clip.translation(a);
        let far = ((apart.length() - self.near) / (self.far - self.near).max(1e-4)).clamp(0.0, 1.0);
        let weight = 1.0 - far * far * (3.0 - 2.0 * far);
        if weight <= 0.0 {
            return;
        }
        // Each hand goes half the way.
        let half = (apart - (model.translation(b) - model.translation(a))) * 0.5 * weight;
        for (arm, by) in self.arms.iter().zip([-half, half]) {
            let goal = LimbGoal { position: model.translation(arm[2]) + by, rotation: None, pole: limb_pole(model, arm, Some(Vec3::NEG_Y)), weight: 1.0 };
            solve_limb(skeleton, local, model, &Affine3A::IDENTITY, arm, LimbSolver::TwoBone, &goal);
            let turn = clip.rotation(arm[2]) * model.rotation(arm[2]).inverse();
            rotate_joint(skeleton, local, model, &Affine3A::IDENTITY, arm[2], turn);
        }
    }
}
