//! The metres a body has gone since it stood and has left to its stop, for the distance-matched first and last step of a gait
//! (`superfargoth/docs/specs/foot-steps.md` "Design of 3"). The walkers' feed and a host's own (the player's) share it.
//!
//! Both are measured on the drawn root, which runs up to a tick behind the mover: what is left is the mover's own prediction
//! ([`sf_controller::stop_offset`]) and the way the drawn root has still to catch up.

use bevy_math::Vec3;
use sf_controller::{Locomotion, MoverMode, MoverParams, RootDelta, stop_offset};
use sf_coords::WorldPos;

/// [`Way::left`] of a body that is not braking on the ground: further than any clip goes.
pub const WAY_FAR: f32 = -1000.0; // tunables: const (a sentinel)

/// One update's ways, in metres of the unscaled skeleton.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// Gone since the body stood.
    pub gone: f32,
    /// Minus what is left to where it comes to rest, [`WAY_FAR`] while it does not brake.
    pub left: f32,
}

impl Default for Way {
    fn default() -> Self {
        Self { gone: 0.0, left: WAY_FAR }
    }
}

/// What the way gone is counted in; one per body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WayMeter {
    gone: f32,
}

impl WayMeter {
    /// The ways of a body whose root is drawn at `drawn` after going `moved` since the last update. `wants`: its intent asks for
    /// motion; `moving`: its graph is told that it moves. `inv` turns world metres into the skeleton's.
    pub fn step(&mut self, loco: &Locomotion, params: &MoverParams, (drawn, moved): (WorldPos, RootDelta), (wants, moving): (bool, bool), inv: Vec3) -> Way {
        // The level axes are scaled alike but for a hair (weight): their mean, as a length has no direction here.
        let inv = f32::midpoint(inv.x, inv.z);
        self.gone = if wants || moving { self.gone + moved.translation.with_y(0.0).length() } else { 0.0 };
        let brakes = !wants && loco.mode == MoverMode::Ground && loco.grounded.is_some() && !loco.traversing;
        let left = || (drawn.delta_f32(loco.position) + stop_offset(&loco.motion, &params.footing())).with_y(0.0).length();
        Way { gone: self.gone * inv, left: if brakes { -left() * inv } else { WAY_FAR } }
    }
}
