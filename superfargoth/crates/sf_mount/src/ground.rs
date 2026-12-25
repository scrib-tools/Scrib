//! A mount does not run off a cliff: the ground ahead, sampled by the host along the way it goes, says how fast it dares to
//! be. A rider jumps a ditch by asking for the jump; the mount alone stops before it.

use crate::kinds::Mount;

/// The ground at one place ahead.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ahead {
    /// From the mount's middle, m.
    pub at: f32,
    /// Above its feet, m; `None`: nothing there within the host's reach.
    pub height: Option<f32>,
}

/// The fastest `mount` goes on, m/s, over the ground `ahead` of it, the nearest first: whatever lets it stand `shy` before
/// the first drop deeper than it goes down. No such drop: as fast as it likes.
#[must_use]
pub fn dares(mount: &Mount, ahead: &[Ahead]) -> f32 {
    let (mut last, mut near) = (0.0, 0.0);
    // Where the last ground it can walk on ends: a drop is as deep as all of it, however finely it was sampled.
    let mut brink = (0.0, 0.0);
    for a in ahead {
        let steepest = (a.at - near).max(0.0) * mount.slope_deg.to_radians().tan();
        match a.height {
            // A long way down is no drop while each step of it can be walked.
            Some(height) if last - height <= steepest => brink = (height, a.at),
            Some(height) if brink.0 - height <= mount.drop => {}
            _ => return (2.0 * mount.brake * (brink.1 - mount.shy).max(0.0)).sqrt(),
        }
        (last, near) = (a.height.unwrap_or(last), a.at);
    }
    f32::INFINITY
}
