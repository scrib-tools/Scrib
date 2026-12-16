//! Where the stage's camera stands: a shot in the body's own space, and the glide from one to the next.

use bevy_math::{Affine3A, Vec2, Vec3};
use bevy_transform::components::Transform;

/// One shot, in body space: x to the body's right, y up, z ahead of it (a camera in front of the body has z > 0), metres
/// from the body's root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageShot {
    pub eye: Vec3,
    /// The point of the body it shows: the glow stands behind it.
    pub shown: Vec3,
    /// What it looks at. A point beside the body puts the body off the centre.
    pub aim: Vec3,
    /// Vertical field of view, degrees.
    pub fov_deg: f32,
}

impl StageShot {
    pub(crate) fn numbers(&self) -> [f32; 10] {
        let Self { eye, shown, aim, fov_deg } = *self;
        [eye.x, eye.y, eye.z, shown.x, shown.y, shown.z, aim.x, aim.y, aim.z, fov_deg]
    }

    pub(crate) fn from_numbers(n: [f32; 10]) -> Self {
        Self { eye: Vec3::new(n[0], n[1], n[2]), shown: Vec3::new(n[3], n[4], n[5]), aim: Vec3::new(n[6], n[7], n[8]), fov_deg: n[9] }
    }

    /// The camera of this shot on a body that stands at `root`.
    pub(crate) fn camera(&self, root: &Affine3A) -> Transform {
        let at = |v: Vec3| root.transform_point3(to_engine(v));
        Transform::from_translation(at(self.eye)).looking_at(at(self.aim), root.transform_vector3(Vec3::Y))
    }

    /// Where the shown point is in a picture of width / height `aspect`: 0 to 1 from the top left.
    pub(crate) fn shown_at(&self, aspect: f32) -> Vec2 {
        let seen = self.camera(&Affine3A::IDENTITY).compute_affine().inverse().transform_point3(to_engine(self.shown));
        let half = ((self.fov_deg.to_radians() * 0.5).tan() * -seen.z).max(1e-3);
        Vec2::new(0.5 + seen.x / (2.0 * half * aspect.max(1e-3)), 0.5 - seen.y / (2.0 * half))
    }
}

/// How a stage's picture is seen: from a place on its node to a ray in the world, and back. Places are 0 to 1 from the top
/// left corner of the node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StageLens {
    camera: Affine3A,
    /// Half the frame's width and height, one unit ahead of the eye.
    half: Vec2,
    /// `StageView::frame`: the whole frame, in sizes of the node.
    frame: Vec2,
}

impl StageLens {
    /// `aspect`: width / height of the whole frame.
    pub(crate) fn new(shot: &StageShot, root: &Affine3A, frame: Vec2, aspect: f32) -> Self {
        let half = (shot.fov_deg.to_radians() * 0.5).tan();
        Self { camera: shot.camera(root).compute_affine(), half: Vec2::new(half * aspect, half), frame: frame.max(Vec2::splat(1e-3)) }
    }

    /// Where the ray through `at` starts, and where it goes.
    #[must_use]
    pub fn ray(&self, at: Vec2) -> (Vec3, Vec3) {
        let off = (at / self.frame * 2.0 - Vec2::ONE) * self.half;
        (self.camera.translation.into(), self.camera.transform_vector3(Vec3::new(off.x, -off.y, -1.0)))
    }

    /// Where a point of the world is on the node; `None` when it is nearer than `near` metres, or behind the eye.
    pub(crate) fn places<const N: usize>(&self, points: [Vec3; N], near: f32) -> Option<[Vec2; N]> {
        let into = self.camera.inverse();
        let seen = points.map(|p| into.transform_point3(p));
        seen.iter().all(|p| -p.z >= near).then(|| seen.map(|p| (Vec2::new(p.x, -p.y) / (self.half * -p.z) + Vec2::ONE) * 0.5 * self.frame))
    }

    /// Whether both show the same picture, up to the last of a glide.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        // tunables: const (equal up to rounding: a tenth of a millimetre)
        const SAME: f32 = 1e-4;
        self.camera.abs_diff_eq(other.camera, SAME) && self.half.abs_diff_eq(other.half, SAME) && self.frame == other.frame
    }
}

/// The engine's axes turn the body's right to -x.
fn to_engine(v: Vec3) -> Vec3 {
    Vec3::new(-v.x, v.y, v.z)
}

/// Values that go to a goal as a critically damped spring does: they start and stop without a jerk, and a goal that
/// changes on the way keeps their speed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Damped<const N: usize> {
    pub at: [f32; N],
    speed: [f32; N],
}

impl<const N: usize> Damped<N> {
    pub fn new(at: [f32; N]) -> Self {
        Self { at, speed: [0.0; N] }
    }

    /// `dt` seconds toward `goal`, 99 % of the way after `seconds` from rest (exact: the same at every frame rate).
    pub fn step(&mut self, goal: [f32; N], seconds: f32, dt: f32) {
        if seconds <= 0.0 {
            *self = Self::new(goal);
            return;
        }
        // tunables: const (maths: (1 + x) exp(-x) = 0.01 at x = 6.64)
        let omega = 6.64 / seconds;
        let decay = (-omega * dt).exp();
        for ((at, speed), goal) in self.at.iter_mut().zip(&mut self.speed).zip(goal) {
            let off = *at - goal;
            let push = *speed + omega * off;
            *at = goal + (off + push * dt) * decay;
            *speed = (*speed - omega * push * dt) * decay;
        }
    }
}
