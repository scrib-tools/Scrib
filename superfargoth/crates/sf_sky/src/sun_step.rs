//! Stepped sun and moon light direction (ROADMAP 1.38 F1, bug BG-2), Bevy-free.
//!
//! A shadow map is stable only while its light basis is fixed: cascade stabilisation (a
//! bounding-sphere fit and texel snapping of the cascade centre, `bevy_light` `cascade.rs`)
//! cancels the sub-texel motion of a *translating* view, but a basis that rotates a little
//! every frame re-samples every texel every frame, so shadow edges crawl as the sun moves.
//! The rotation pivots at the light-space origin (the floating origin): a world point `r`
//! metres from it slides `r * omega` through the texel grid, ~10 cascade-0 texels/s at 100 m.
//!
//! [`DirectionStep`] holds the direction written to the light until the sky's true direction
//! has turned more than the step away, then jumps to the true direction. Between jumps the
//! basis is bit-identical, so the snapped cascades and their maps are exactly stable; each
//! jump re-samples the maps once (one sub-texel re-alias of the edges, plus the true shadow
//! motion accumulated since the last jump), instead of every frame.
//!
//! Hold-and-jump, not a fixed angular lattice: any path (sun, moons, a weather or clock jump)
//! works, the light never lags the sky by more than one step, and a direction wobbling by less
//! than a step never re-triggers (no hysteresis band needed). A jump always turns the basis by
//! more than the step, so a step at least the far-cascade hold's sun threshold
//! (`cascade_hold::CascadeHoldConfig::sun_threshold_deg`, 0.1 deg) releases held cascades
//! exactly once per jump and never between jumps.
//!
//! Industry: Unity's Time of Day asset moves its light on a timer, separately from the sky, to
//! stop shadow flicker ("Increasing Light.UpdateInterval moves the light source less frequently
//! and therefore reduces flickering", andererandre.github.io/TOD/docs); Epic's Fortnite VSM
//! notes that cached sun shadows "cheat" while the sun moves slowly enough
//! (unrealengine.com/tech-blog/virtual-shadow-maps-in-fortnite-battle-royale-chapter-4). An
//! angle step instead of a timer keeps the jump size independent of the game's time scale.

use glam::Vec3;
use sf_tunables::{AnyDef, Def, Effect, FeatureSwitch, Group, Source, Unit, def};

/// `shadow.sun.step`: [`DirectionStepConfig::enabled`]. Off writes the sky's direction every
/// frame (the continuous rotation before BG-2): the A/B arm.
pub const STEP: Def<bool> = def!(bool "shadow.sun.step" = true)
    .help("Sun and moon lights turn in small discrete steps so shadow maps hold still between steps (no edge crawl)")
    .source(Source::Industry(
        "Unity Time of Day asset Light.UpdateInterval (moves the light less often to stop shadow flicker)",
    ))
    .group(Group::Shadows);

/// The feature switch on [`STEP`]: the owner's live A/B (stepped vs continuous light).
pub const STEP_SWITCH: FeatureSwitch = FeatureSwitch::new(&STEP)
    .label("Stepped sun direction (shadow stability)")
    .effect(Effect::Hides)
    .at(file!(), line!());

/// `shadow.sun.step_deg`: [`DirectionStepConfig::step_deg`]. 0.1 deg: 5 % of the drawn sun's
/// 2 deg disk (`SunDiskLook::angular_size`) and an N.L change under 0.2 %, so a jump doesn't
/// show in the sky or the shading; equal to the far-cascade hold's sun threshold, so each jump
/// releases the held cascades once. At Morrowind's time scale 30 (0.125 deg/s) a jump every
/// ~0.8 s; the jump's true shadow motion is `h * step / sin^2(elevation)` at a caster of
/// height `h` (10 m post: 2 mm at noon, ~6 cm at 30 deg, ~0.6 m at 10 deg).
pub const STEP_DEG: Def<f32> = def!(float "shadow.sun.step_deg" = 0.1)
    .range(0.0, 2.0)
    .unit(Unit::Degrees)
    .help("Angle the sky's sun/moon must turn away from the light before the light (and its shadow maps) jumps to it; 0 = continuous")
    .source(Source::Guess)
    .group(Group::Shadows);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&STEP, &STEP_DEG];

/// Whether and by how much the sky lights' directions step (module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DirectionStepConfig {
    pub enabled: bool,
    /// The step, degrees; `<= 0` (or not finite) is continuous.
    pub step_deg: f32,
}

impl Default for DirectionStepConfig {
    fn default() -> Self {
        Self { enabled: STEP.default_value(), step_deg: STEP_DEG.default_value() }
    }
}

impl DirectionStepConfig {
    /// The step in radians; 0 when off.
    pub fn step_radians(&self) -> f32 {
        if self.enabled && self.step_deg.is_finite() && self.step_deg > 0.0 { self.step_deg.to_radians() } else { 0.0 }
    }
}

/// One light's held direction (module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DirectionStep {
    held: Option<Vec3>,
}

impl DirectionStep {
    /// The direction to write this frame for the sky's `target`, with step `step_radians`
    /// ([`DirectionStepConfig::step_radians`]). `0` passes `target` through and forgets the
    /// held direction (turning the step back on starts from the current sky).
    pub fn update(&mut self, target: Vec3, step_radians: f32) -> Vec3 {
        if step_radians <= 0.0 || !target.is_finite() {
            self.held = None;
            return target;
        }
        match self.held {
            Some(held) if angle_between(held, target) <= step_radians => held,
            _ => {
                self.held = Some(target);
                target
            }
        }
    }

    /// The held direction, if any.
    pub fn held(&self) -> Option<Vec3> {
        self.held
    }
}

/// The angle between two directions, radians (`atan2(|a x b|, a . b)`: precise for small
/// angles, where `acos` of a dot near 1 loses most of its digits in `f32`).
pub fn angle_between(a: Vec3, b: Vec3) -> f32 {
    a.cross(b).length().atan2(a.dot(b))
}

#[cfg(test)]
#[expect(clippy::float_cmp, reason = "exact: a held direction is bit-identical, an off step exactly 0")]
mod tests {
    use super::*;

    /// The sun's direction `deg` degrees along a great circle from the zenith toward +X.
    fn sun(deg: f32) -> Vec3 {
        let r = deg.to_radians();
        Vec3::new(r.sin(), r.cos(), 0.0)
    }

    const STEP_RAD: f32 = 0.1 * std::f32::consts::PI / 180.0;

    #[test]
    fn off_passes_the_target_through_and_forgets() {
        let mut s = DirectionStep::default();
        assert_eq!(s.update(sun(10.0), STEP_RAD), sun(10.0));
        assert_eq!(s.update(sun(10.05), 0.0), sun(10.05));
        assert_eq!(s.held(), None);
        // Back on: starts from the sky's current direction, not the old hold.
        assert_eq!(s.update(sun(10.06), STEP_RAD), sun(10.06));
    }

    #[test]
    fn first_frame_takes_the_target() {
        let mut s = DirectionStep::default();
        assert_eq!(s.update(sun(42.0), STEP_RAD), sun(42.0));
        assert_eq!(s.held(), Some(sun(42.0)));
    }

    #[test]
    fn no_change_between_steps() {
        let mut s = DirectionStep::default();
        let first = s.update(sun(30.0), STEP_RAD);
        for i in 1..=9_u16 {
            // 0.01 deg per frame: 0.09 deg after nine frames, under the step.
            let written = s.update(sun(30.0 + 0.01 * f32::from(i)), STEP_RAD);
            assert_eq!(written.to_array(), first.to_array(), "frame {i}");
        }
    }

    #[test]
    fn crossing_the_step_jumps_to_the_target() {
        let mut s = DirectionStep::default();
        s.update(sun(30.0), STEP_RAD);
        assert_eq!(s.update(sun(30.09), STEP_RAD), sun(30.0));
        assert_eq!(s.update(sun(30.11), STEP_RAD), sun(30.11));
        assert_eq!(s.held(), Some(sun(30.11)));
        // And holds again from there.
        assert_eq!(s.update(sun(30.2), STEP_RAD), sun(30.11));
    }

    #[test]
    fn a_jump_turns_more_than_the_step_and_never_lags_more_than_one() {
        // 0.003 deg per frame (0.18 deg/s at 60 fps; Morrowind's time scale 30 is 0.125 deg/s).
        let mut s = DirectionStep::default();
        let per_frame = 0.003;
        let mut last = s.update(sun(20.0), STEP_RAD);
        let mut jumps = 0;
        for frame in 1..=1200_u16 {
            let target = sun(20.0 + per_frame * f32::from(frame));
            let written = s.update(target, STEP_RAD);
            assert!(angle_between(written, target) <= STEP_RAD, "lag over one step at frame {frame}");
            if written != last {
                jumps += 1;
                // The far-cascade hold releases on a turn >= its 0.1 deg threshold: once per jump.
                assert!(angle_between(last, written) > STEP_RAD);
                last = written;
            }
        }
        // A jump every 34 frames (0.102 deg; 33 frames are 0.099): 1200 / 34 = 35 jumps.
        assert_eq!(jumps, 35);
    }

    #[test]
    fn a_wobble_inside_the_step_never_retriggers() {
        let mut s = DirectionStep::default();
        let first = s.update(sun(50.0), STEP_RAD);
        for i in 0..100 {
            let wobble = if i % 2 == 0 { 0.09 } else { -0.09 };
            assert_eq!(s.update(sun(50.0 + wobble), STEP_RAD), first);
        }
    }

    #[test]
    fn a_large_change_jumps_at_once() {
        let mut s = DirectionStep::default();
        s.update(sun(10.0), STEP_RAD);
        // A clock or weather jump: the light follows in the same frame.
        assert_eq!(s.update(sun(80.0), STEP_RAD), sun(80.0));
    }

    #[test]
    fn each_light_keeps_its_own_hold() {
        let (mut sun_step, mut moon_step) = (DirectionStep::default(), DirectionStep::default());
        let moon = |deg: f32| -sun(deg);
        sun_step.update(sun(10.0), STEP_RAD);
        moon_step.update(moon(10.0), STEP_RAD);
        assert_eq!(sun_step.update(sun(10.2), STEP_RAD), sun(10.2));
        assert_eq!(moon_step.update(moon(10.05), STEP_RAD), moon(10.0));
    }

    #[test]
    fn config_step_radians() {
        assert!((DirectionStepConfig::default().step_radians() - STEP_RAD).abs() < 1e-9);
        assert!(DirectionStepConfig::default().enabled);
        assert_eq!(DirectionStepConfig { enabled: false, step_deg: 0.1 }.step_radians(), 0.0);
        assert_eq!(DirectionStepConfig { enabled: true, step_deg: 0.0 }.step_radians(), 0.0);
        assert_eq!(DirectionStepConfig { enabled: true, step_deg: f32::NAN }.step_radians(), 0.0);
    }

    #[test]
    fn angle_between_is_precise_for_small_angles() {
        let a = angle_between(sun(30.0), sun(30.01));
        assert!((a - 0.01_f32.to_radians()).abs() < 1e-6, "{a}");
        assert!((angle_between(Vec3::X, Vec3::Y) - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }
}
