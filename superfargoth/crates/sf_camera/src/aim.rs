//! Aiming (`docs/specs/combat-delivery.md` "Ranged sheet", "Aim"): in third person the camera goes over the shoulder and
//! closer while something is drawn, closer still while the player aims; in first person aiming narrows the view a little.
//! Blended in and out, and at rest exactly the camera it was: the shell multiplies and mixes by [`AimRig`]'s values, whose
//! rest is 0, 1 and 0.
//!
//! The numbers are live tunables (`camera.aim.*`, [`TUNABLES`]) the host reads into [`AimParams`]; the host says each frame
//! how far the followed character aims ([`AimStage`]).

use sf_controller::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::ease_factor;
use crate::eye::knob;

knob!(/// Third person, drawing or aiming: how far the camera is beside the body.
    SHOULDER_M, "camera.aim.shoulder_m" = 0.4, 0.0..1.5, Meters, "Third person, drawing or aiming: how far the camera sits to the side of the body");
knob!(/// Third person, drawing.
    DRAW_ARM, "camera.aim.draw_arm" = 0.75, 0.2..1.5, Ratio, "Third person, drawing: camera distance, times the usual one");
knob!(/// Third person, aiming.
    AIM_ARM, "camera.aim.aim_arm" = 0.5, 0.2..1.5, Ratio, "Third person, aiming: camera distance, times the usual one");
knob!(/// Every change of the above and of [`NARROW`].
    BLEND_S, "camera.aim.blend_s" = 0.08, 0.0..1.0, Seconds, "Half-life of the camera's way into and out of drawing and aiming");
knob!(/// First person, aiming.
    NARROW, "camera.aim.fp_narrow" = 0.15, 0.0..0.7, Ratio, "First person, aiming: share of the picture's width taken away");

/// The aiming camera's tunables, for the host to register.
pub const TUNABLES: &[&dyn AnyDef] = &[&SHOULDER_M, &DRAW_ARM, &AIM_ARM, &BLEND_S, &NARROW];

/// How far the followed character aims.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AimStage {
    #[default]
    Off,
    /// Something is drawn, the camera is the player's.
    Draw,
    /// The player holds the aim: the look is theirs whatever target is locked.
    Aim,
}

/// Tuning for [`AimRig`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimParams {
    pub shoulder: f32,
    pub draw_arm: f32,
    pub aim_arm: f32,
    pub halflife: f32,
    pub narrow: f32,
}

impl Default for AimParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl AimParams {
    /// The params with every value read through `read`.
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { shoulder: read(&SHOULDER_M), draw_arm: read(&DRAW_ARM), aim_arm: read(&AIM_ARM), halflife: read(&BLEND_S), narrow: read(&NARROW) }
    }
}

/// How far each value may be from its goal to be on it.
// tunables: const (numerical: an exponential blend never arrives)
const THERE: f32 = 1e-3;

/// The blend's frame-rate state (presentation).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AimRig {
    /// 0 the usual shoulder offset, 1 the aiming one.
    pub shoulder: f32,
    /// Factor on the arm's length.
    pub arm: f32,
    /// Share of the first-person picture's width taken away.
    pub narrow: f32,
}

impl Default for AimRig {
    fn default() -> Self {
        Self { shoulder: 0.0, arm: 1.0, narrow: 0.0 }
    }
}

impl AimRig {
    /// Advance one frame.
    pub fn update(&mut self, stage: AimStage, first_person: bool, p: &AimParams, dt: f32) {
        let (off, by) = (Self::default(), ease_factor(p.halflife, dt));
        let goal = match (stage, first_person) {
            (AimStage::Off, _) | (AimStage::Draw, true) => off,
            (AimStage::Draw, false) => Self { shoulder: 1.0, arm: p.draw_arm, ..off },
            (AimStage::Aim, false) => Self { shoulder: 1.0, arm: p.aim_arm, ..off },
            (AimStage::Aim, true) => Self { narrow: p.narrow, ..off },
        };
        let ease = |now: f32, to: f32| if (to - now).abs() < THERE { to } else { now + (to - now) * by };
        *self = Self { shoulder: ease(self.shoulder, goal.shoulder), arm: ease(self.arm, goal.arm), narrow: ease(self.narrow, goal.narrow) };
    }

    /// `widening` (the share a first-person view is wider by, [`crate::feel::widened`]) with the narrowing counted in; below 0
    /// the view is narrower.
    #[must_use]
    pub fn widening(&self, widening: f32) -> f32 {
        if self.narrow == 0.0 { widening } else { (1.0 + widening) * (1.0 - self.narrow) - 1.0 }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // exact values are the promise
mod tests {
    use super::*;

    fn settle(rig: &mut AimRig, stage: AimStage, first_person: bool, p: &AimParams) {
        (0..240).for_each(|_| rig.update(stage, first_person, p, 1.0 / 60.0));
    }

    /// Every stage lands on its own values and going back is exactly the camera from before.
    #[test]
    fn each_stage_arrives_and_the_way_back_is_exact() {
        let p = AimParams { shoulder: 0.5, draw_arm: 0.8, aim_arm: 0.4, halflife: 0.1, narrow: 0.2 };
        let off = AimRig::default();
        let mut rig = off;
        for (stage, first_person, want) in [
            (AimStage::Draw, false, AimRig { shoulder: 1.0, arm: 0.8, narrow: 0.0 }),
            (AimStage::Aim, false, AimRig { shoulder: 1.0, arm: 0.4, narrow: 0.0 }),
            (AimStage::Off, false, off),
            (AimStage::Draw, true, off),
            (AimStage::Aim, true, AimRig { shoulder: 0.0, arm: 1.0, narrow: 0.2 }),
            (AimStage::Off, true, off),
        ] {
            settle(&mut rig, stage, first_person, &p);
            assert_eq!(rig, want, "{stage:?}, first person {first_person}");
        }
    }

    /// One half-life covers half the way, at any frame rate; none is at once; a stopped clock moves nothing.
    #[test]
    fn it_blends_by_its_half_life() {
        let p = AimParams { halflife: 0.1, ..AimParams::default() };
        for frames in [6_u8, 24] {
            let mut rig = AimRig::default();
            (0..frames).for_each(|_| rig.update(AimStage::Draw, false, &p, 0.1 / f32::from(frames)));
            assert!((rig.shoulder - 0.5).abs() < 1e-4, "{frames}: {}", rig.shoulder);
        }
        let mut rig = AimRig::default();
        rig.update(AimStage::Draw, false, &p, 0.0);
        assert_eq!(rig, AimRig::default());
        rig.update(AimStage::Draw, false, &AimParams { halflife: 0.0, ..p }, 0.01);
        assert_eq!(rig.shoulder, 1.0);
    }

    #[test]
    fn the_narrowing_goes_over_the_widening() {
        let wide = 0.1;
        assert_eq!(AimRig::default().widening(wide), wide);
        let rig = AimRig { narrow: 0.2, ..AimRig::default() };
        assert!((rig.widening(0.0) + 0.2).abs() < 1e-6 && (rig.widening(wide) - (1.1 * 0.8 - 1.0)).abs() < 1e-6);
        let fov = 1.0;
        let narrow = crate::feel::widened(fov, rig.widening(0.0));
        assert!(((narrow * 0.5).tan() / (fov * 0.5).tan() - 0.8).abs() < 1e-5);
    }
}
