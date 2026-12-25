//! A finer joint of a limb takes a share of a turn about the limb's length (`docs/specs/human-rig.md`, "Twist"), so that a turned wrist
//! turns the forearm bit by bit and does not wring it.

use glam::{Quat, Vec3};

use crate::{ModelPose, twist_angle};

/// A joint of the skeleton, and the turn that takes the body's own rest axes into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bound {
    pub joint: usize,
    pub bind: Quat,
}

impl Bound {
    /// How far the pose has turned the body here since its rest.
    fn turn(&self, pose: &ModelPose) -> Quat {
        pose.rotation(self.joint) * self.bind
    }
}

/// A joint beside the skeleton. It sits on `parent`, which it follows but for its turn about the limb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TwistShare {
    pub parent: usize,
    /// Whose twist it takes a share of: that of the first against the second. Without a second, against the body.
    pub driver: Bound,
    pub against: Option<Bound>,
    /// The limb's length, a unit vector in the body's rest axes, and the same in `parent`'s.
    pub axis: Vec3,
    pub own_axis: Vec3,
    /// What it adds to `parent`'s turn: 0.25 is a quarter of the driver's twist, -1 takes the whole of it back.
    pub share: f32,
}

impl TwistShare {
    /// Its turn beside `parent`.
    #[must_use]
    pub fn rotation(&self, pose: &ModelPose) -> Quat {
        let against = self.against.map_or(Quat::IDENTITY, |a| a.turn(pose));
        let twist = twist_angle(against.inverse() * self.driver.turn(pose), self.axis);
        Quat::from_axis_angle(self.own_axis, self.share * twist)
    }
}
