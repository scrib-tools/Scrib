//! A body's breath, shared between the breath system that writes it
//! (`mw_environment_bevy::breath`, swimming.md SW-8) and the HUD that shows it (`mw_player_bevy::hud`, SW-9).

use bevy_ecs::component::Component;

/// On a body that is under water or still refilling: seconds of breath left, and the full hold
/// they count down from (`swim.breath.hold_s` when written). Removed once full out of the water.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    pub left_s: f32,
    pub hold_s: f32,
}

impl Breath {
    /// The share of a full breath left, `0..=1` (`1` for a zero hold).
    #[must_use]
    pub fn share(&self) -> f32 {
        if self.hold_s > 0.0 { (self.left_s / self.hold_s).clamp(0.0, 1.0) } else { 1.0 }
    }

    /// Less than a full breath left.
    #[must_use]
    pub fn is_short(&self) -> bool {
        self.left_s < self.hold_s
    }
}
