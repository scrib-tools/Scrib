//! Framing a flat rectangle, as a page held up to be read: the pose in front of it that fills the screen, and the ease from
//! the rig to that pose and back. Presentation only, laid over whatever the rig did this frame.

use glam::{Quat, Vec3};
use sf_coords::WorldPos;

use crate::smoothstep;

/// A rectangle to look at straight on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameRect {
    /// Its middle.
    pub at: WorldPos,
    /// Its own axes: +X to its reader's right, +Y its top, +Z towards the reader.
    pub rotation: Quat,
    /// Width and height, metres.
    pub width: f32,
    pub height: f32,
}

/// How far from a rectangle's middle an eye fills `fill` of the view with it: of the height, or of the width where a wide
/// rectangle would not fit. `fov` is the vertical field of view, radians; `aspect` the view's width over its height.
#[must_use]
pub fn frame_distance(rect: &FrameRect, fill: f32, fov: f32, aspect: f32) -> f32 {
    let half = (0.5 * fov).tan() * fill.max(f32::EPSILON);
    (0.5 * rect.height / half).max(0.5 * rect.width / (half * aspect.max(f32::EPSILON)))
}

/// The ease between the rig's pose and a framed rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameRig {
    /// Progress in time, 0 at the rig to 1 framed.
    along: f32,
    /// The framed pose last asked for; the way out leaves from it.
    pose: Option<(WorldPos, Quat)>,
    out_s: f32,
}

impl FrameRig {
    /// One frame of `dt` seconds. `wanted`: the framed pose with the times in and out, seconds; `None` eases out. Returns the
    /// pose to use; the rig's own, untouched, while nothing is framed.
    pub fn update(&mut self, rig: (WorldPos, Quat), wanted: Option<(WorldPos, Quat, [f32; 2])>, dt: f32) -> (WorldPos, Quat) {
        let step = |secs: f32| if secs > 0.0 { dt / secs } else { 1.0 };
        if let Some((eye, rotation, [in_s, out_s])) = wanted {
            self.pose = Some((eye, rotation));
            self.out_s = out_s;
            self.along = (self.along + step(in_s)).min(1.0);
        } else if self.pose.is_some() {
            self.along -= step(self.out_s);
            if self.along <= 0.0 {
                *self = Self::default();
            }
        }
        let Some((eye, rotation)) = self.pose else { return rig };
        if self.along >= 1.0 {
            return (eye, rotation);
        }
        let w = self.weight();
        (rig.0.offset(rig.0.delta_f32(eye) * w), rig.1.slerp(rotation, w))
    }

    /// How much of the pose is the framed one, 0 to 1.
    #[must_use]
    pub fn weight(&self) -> f32 {
        smoothstep(self.along)
    }

    /// How far `eye` is from the framed pose, metres; `None` while nothing is framed.
    #[must_use]
    pub fn left(&self, eye: WorldPos) -> Option<f32> {
        self.pose.map(|(at, _)| eye.delta_f32(at).length())
    }
}

/// The pose `distance` in front of `rect`, looking at its middle with its top up.
#[must_use]
pub fn frame_pose(rect: &FrameRect, distance: f32) -> (WorldPos, Quat) {
    (rect.at.offset(rect.rotation * Vec3::Z * distance), rect.rotation)
}
