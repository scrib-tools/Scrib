//! Enemy bars timing (C30, `docs/specs/combat-hud.md` "View-model"): the `combat.hud.*` tunables
//! and the two pure rules the Bevy view-model (`sf_combat_bevy::bars`) runs every frame: how long
//! a focus without a lock stays on screen ([`focus_alpha`]) and how the damage trail follows health
//! ([`trail_step`]). Presentation only: nothing here feeds gameplay.

use sf_tunables::{Def, Net, Unit, def};

pub const TARGET_HOLD_S: Def<f32> = def!(float "combat.hud.target.hold_s" = 3.0)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("How long the target bar stays fully shown after the player's last swing or hit on an unlocked enemy")
    .net(Net::Presentation);
pub const TARGET_FADE_S: Def<f32> = def!(float "combat.hud.target.fade_s" = 0.5)
    .range(0.0, 3.0)
    .unit(Unit::Seconds)
    .help("Linear fade-out of the target bar after its hold")
    .net(Net::Presentation);
pub const TARGET_ABOVE_M: Def<f32> = def!(float "combat.hud.target.above_m" = 0.6)
    .range(0.0, 2.0)
    .unit(Unit::Meters)
    .help("How far above the enemy's aim point (chest) the target bar sits")
    .net(Net::Presentation);
pub const TRAIL_DELAY_S: Def<f32> = def!(float "combat.hud.trail.delay_s" = 0.6)
    .range(0.0, 2.0)
    .unit(Unit::Seconds)
    .help("How long the damage trail stays at the old health after the latest drop")
    .net(Net::Presentation);
pub const TRAIL_RATE: Def<f32> = def!(float "combat.hud.trail.rate" = 0.6)
    .range(0.1, 5.0)
    .unit(Unit::Ratio)
    .help("How fast the damage trail falls to health, in bar fractions per second")
    .net(Net::Presentation);

/// When an unlocked focus shows (`combat.hud.target.*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetTuning {
    pub hold_s: f32,
    pub fade_s: f32,
    /// Metres above the target's aim point.
    pub above_m: f32,
}

impl Default for TargetTuning {
    fn default() -> Self {
        Self { hold_s: TARGET_HOLD_S.default_value(), fade_s: TARGET_FADE_S.default_value(), above_m: TARGET_ABOVE_M.default_value() }
    }
}

/// How the damage trail follows health (`combat.hud.trail.*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailTuning {
    pub delay_s: f32,
    pub rate: f32,
}

impl Default for TrailTuning {
    fn default() -> Self {
        Self { delay_s: TRAIL_DELAY_S.default_value(), rate: TRAIL_RATE.default_value() }
    }
}

/// The alpha of an unlocked focus `since_hit` seconds after the player's last swing or hit on it:
/// 1 for the hold, then a linear fade to 0, then `None` (no bar).
#[must_use]
pub fn focus_alpha(since_hit: f32, tuning: &TargetTuning) -> Option<f32> {
    if since_hit <= tuning.hold_s {
        return Some(1.0);
    }
    if tuning.fade_s <= 0.0 {
        return None;
    }
    let alpha = 1.0 - (since_hit - tuning.hold_s) / tuning.fade_s;
    (alpha > 0.0).then_some(alpha)
}

/// The damage trail after a step of `dt` seconds that starts `since_drop` seconds after the latest
/// health drop: held at its value for `delay_s`, then falling at `rate` (fractions per second) down
/// to `health`; never below `health` (a heal lifts it with health at once).
#[must_use]
pub fn trail_step(trail: f32, health: f32, since_drop: f32, dt: f32, tuning: &TrailTuning) -> f32 {
    if health >= trail {
        return health;
    }
    // Only the part of the step past the delay falls, so the trail is exact at any frame rate.
    let falling = (since_drop + dt - since_drop.max(tuning.delay_s)).max(0.0);
    (trail - tuning.rate * falling).max(health)
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // exact values: holds and clamps return their input unchanged
mod tests {
    use super::*;

    #[test]
    fn the_focus_holds_then_fades_linearly_then_goes() {
        let t = TargetTuning::default();
        assert_eq!(focus_alpha(0.0, &t), Some(1.0));
        assert_eq!(focus_alpha(3.0, &t), Some(1.0));
        assert_eq!(focus_alpha(3.25, &t), Some(0.5));
        assert_eq!(focus_alpha(3.5, &t), None);
        assert_eq!(focus_alpha(4.0, &t), None);
    }

    #[test]
    fn the_trail_waits_then_falls_to_health_and_a_heal_lifts_it() {
        let t = TrailTuning::default();
        // The step that crosses the delay falls only past it.
        assert_eq!(trail_step(1.0, 0.6, 0.0, 0.5, &t), 1.0);
        assert!((trail_step(1.0, 0.6, 0.5, 0.2, &t) - (1.0 - 0.6 * 0.1)).abs() < 1e-6);
        assert!((trail_step(0.9, 0.6, 0.8, 0.1, &t) - 0.84).abs() < 1e-6);
        assert_eq!(trail_step(0.62, 0.6, 2.0, 0.1, &t), 0.6);
        assert_eq!(trail_step(0.7, 0.8, 0.0, 0.1, &t), 0.8);
    }
}
