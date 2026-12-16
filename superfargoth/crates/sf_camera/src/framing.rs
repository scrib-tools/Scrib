//! Framings (inventory.md "The character screen"): a camera shot of the followed body, in the body's own space,
//! tried in order with a sphere cast from the body; the first whose eye is clear wins, and with none clear there is no shot.
//! The shell ([`sf_camera_bevy`](../../sf_camera_bevy)) blends the rig's pose toward the chosen shot. Data of a
//! game's choosing: the game turns its `inv.framing` rows into [`Shot`]s.

use glam::Vec3;
use serde::{Deserialize, Serialize};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::WorldPos;

/// One shot, in body space: x to the body's right, y up, z ahead of it (so a camera in front of the body has z > 0).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    /// Where the eye is, metres from the body's root.
    pub offset: Vec3,
    /// The point of the body it shows: the cast to the eye starts here, inside the body's own room, never at a point
    /// beside the body that a wall may hold.
    pub subject: Vec3,
    /// What it looks at, metres from the body's root (a point beside the body puts the body off the centre).
    pub aim: Vec3,
    /// Vertical field of view, degrees.
    pub fov_deg: f32,
}

/// The shot placed on a body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framed {
    pub eye: WorldPos,
    pub aim: WorldPos,
    pub fov_deg: f32,
    /// Index of the shot taken.
    pub shot: usize,
}

/// Body space to world: the body faces `(sin yaw, 0, cos yaw)`.
#[must_use]
pub fn to_world(yaw: f32, v: Vec3) -> Vec3 {
    let (s, c) = yaw.sin_cos();
    let forward = Vec3::new(s, 0.0, c);
    let right = Vec3::new(-c, 0.0, s);
    right * v.x + Vec3::Y * v.y + forward * v.z
}

/// The first of `shots` whose eye a sphere of `clearance` metres reaches from the body point it shows. `None` when none
/// does: a shot pulled in to what is free would show a hand against a wall. The probe sees the world, not the body.
pub fn frame(probe: &impl GroundProbe, shots: &[Shot], root: WorldPos, yaw: f32, clearance: f32) -> Option<Framed> {
    for (i, shot) in shots.iter().enumerate() {
        let subject = root.offset(to_world(yaw, shot.subject));
        let arm = to_world(yaw, shot.offset - shot.subject);
        let want = arm.length();
        let free = if want <= 1e-4 {
            want
        } else {
            probe.probe_one(ProbeQuery::sphere(subject, arm / want, want, clearance)).map_or(want, |h| h.distance.min(want))
        };
        if free >= want - 1e-3 {
            let aim = root.offset(to_world(yaw, shot.aim));
            return Some(Framed { eye: subject.offset(arm), aim, fov_deg: shot.fov_deg, shot: i });
        }
    }
    None
}
