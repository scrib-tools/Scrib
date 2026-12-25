//! A soft light on the face of somebody the picture is about, in dark places (`docs/specs/talk-layout.md` "The light on the person"):
//! the settings and the numbers. It is measured in what the picture shows, not in lumens, so it is as quiet by a candle as in a hall.

use std::f32::consts::PI;

use glam::{Quat, Vec3};
use sf_tunables::{AnyDef, Cost, Def, Effect, FeatureSwitch, Group, Source, Unit, def};

/// `light.face.enabled`.
// spec: superfargoth/docs/specs/talk-layout.md
pub const ENABLED: Def<bool> = def!(bool "light.face.enabled" = false)
    .help("A soft light on the person talked to, in dark places (off until the owner passed its look and its cost)")
    .source(Source::Guess)
    .group(Group::Lighting);

/// `light.face.level`.
pub const LEVEL: Def<f32> = def!(float "light.face.level" = 0.35)
    .range(0.0, 2.0)
    .unit(Unit::Ratio)
    .help("Face light: how bright it alone draws something white, 1 being the brightest the picture holds")
    .source(Source::Guess)
    .group(Group::Lighting);

/// `light.face.side_deg`.
pub const SIDE: Def<f32> = def!(float "light.face.side_deg" = 35.0)
    .range(0.0, 80.0)
    .unit(Unit::Degrees)
    .help("Face light: how far beside the camera it stands, on the player's side")
    .source(Source::Guess)
    .group(Group::Lighting);

/// `light.face.up_deg`.
pub const UP: Def<f32> = def!(float "light.face.up_deg" = 30.0)
    .range(0.0, 80.0)
    .unit(Unit::Degrees)
    .help("Face light: how far above the face it stands")
    .source(Source::Guess)
    .group(Group::Lighting);

/// `light.face.distance_m`.
pub const DISTANCE: Def<f32> = def!(float "light.face.distance_m" = 1.5)
    .range(0.5, 5.0)
    .unit(Unit::Meters)
    .help("Face light: how far from the face it stands")
    .source(Source::Guess)
    .group(Group::Lighting);

/// `light.face.cone_deg`.
pub const CONE: Def<f32> = def!(float "light.face.cone_deg" = 25.0)
    .range(5.0, 60.0)
    .unit(Unit::Degrees)
    .help("Face light: half the angle of its cone; it fades from the middle to there")
    .source(Source::Guess)
    .group(Group::Lighting);

/// `light.face.dark_ev100`.
pub const DARK: Def<f32> = def!(float "light.face.dark_ev100" = 8.0)
    .range(-4.0, 16.0)
    .help("Face light: whole in places of this exposure (EV100) and darker")
    .source(Source::Guess)
    .group(Group::Lighting);

/// `light.face.bright_ev100`.
pub const BRIGHT: Def<f32> = def!(float "light.face.bright_ev100" = 11.0)
    .range(-4.0, 20.0)
    .help("Face light: none in places of this exposure (EV100) and brighter")
    .source(Source::Guess)
    .group(Group::Lighting);

/// `light.face.fade_s`.
pub const FADE: Def<f32> = def!(float "light.face.fade_s" = 0.6)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("Face light: how long it takes to come and to go")
    .source(Source::Guess)
    .group(Group::Lighting);

/// This module's tunables.
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &LEVEL, &SIDE, &UP, &DISTANCE, &CONE, &DARK, &BRIGHT, &FADE];

/// The feature switch on [`ENABLED`].
// spec: superfargoth/docs/specs/talk-layout.md
pub const SWITCH: FeatureSwitch = FeatureSwitch::new(&ENABLED)
    .label("Light on the person talked to")
    .effect(Effect::Skips)
    .cost(&[Cost::Cpu("sf_sky_bevy::face_light")])
    .at(file!(), line!());

/// The light's reach, times its distance: what is behind the person stays dark.
const REACH: f32 = 1.7; // tunables: const (shape of the falloff; `gain` takes it out again at the face)

/// The settings, bound from [`TUNABLES`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceLightSettings {
    pub enabled: bool,
    pub level: f32,
    pub side_deg: f32,
    pub up_deg: f32,
    pub distance_m: f32,
    pub cone_deg: f32,
    pub dark_ev100: f32,
    pub bright_ev100: f32,
    pub fade_s: f32,
}

impl Default for FaceLightSettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            level: LEVEL.default_value(),
            side_deg: SIDE.default_value(),
            up_deg: UP.default_value(),
            distance_m: DISTANCE.default_value(),
            cone_deg: CONE.default_value(),
            dark_ev100: DARK.default_value(),
            bright_ev100: BRIGHT.default_value(),
            fade_s: FADE.default_value(),
        }
    }
}

impl FaceLightSettings {
    /// How much of the light a place of this reference exposure gets, 0 to 1.
    #[must_use]
    pub fn share(&self, place_ev100: f32) -> f32 {
        let span = (self.bright_ev100 - self.dark_ev100).max(1e-3);
        ((self.bright_ev100 - place_ev100) / span).clamp(0.0, 1.0)
    }

    /// Where the light stands from the face: beside the line to the camera, on the side where `partner` is, and above.
    #[must_use]
    pub fn stand(&self, to_camera: Vec3, to_partner: Vec3) -> Vec3 {
        let flat = Vec3::new(to_camera.x, 0.0, to_camera.z).normalize_or(Vec3::Z);
        let side = if flat.cross(to_partner).y < 0.0 { -1.0 } else { 1.0 };
        let beside = Quat::from_rotation_y(side * self.side_deg.to_radians()) * flat;
        let up = self.up_deg.to_radians();
        self.distance_m * (beside * up.cos() + Vec3::Y * up.sin())
    }

    /// The light's range, metres.
    #[must_use]
    pub fn range(&self) -> f32 {
        REACH * self.distance_m
    }

    /// Lumens (as Bevy's spot lights count them, over the whole sphere) that draw a white face at `level` through a camera at `ev100`.
    #[must_use]
    pub fn lumens(&self, ev100: f32) -> f32 {
        let lux = self.level * PI * 1.2 * ev100.exp2();
        let gain = (1.0 - REACH.powi(-4)).powi(2);
        lux * self.distance_m.powi(2) * 4.0 * PI / gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_places_get_it_and_bright_ones_do_not() {
        let s = FaceLightSettings::default();
        for (ev100, want) in [(-2.0, 1.0), (s.dark_ev100, 1.0), (s.bright_ev100, 0.0), (15.0, 0.0)] {
            assert!((s.share(ev100) - want).abs() < 1e-5, "{ev100}");
        }
        let half = s.share(f32::midpoint(s.dark_ev100, s.bright_ev100));
        assert!((half - 0.5).abs() < 1e-5);
    }

    /// Before the face as the camera sees it, above it, on the partner's side of the camera.
    #[test]
    fn it_stands_on_the_partners_side_of_the_camera() {
        let s = FaceLightSettings::default();
        for partner in [Vec3::new(1.0, 0.0, 1.0), Vec3::new(-1.0, 0.3, 1.0)] {
            let at = s.stand(Vec3::new(0.0, 0.2, 1.7), partner);
            assert!(at.x * partner.x > 0.0 && at.z > 0.0 && at.y > 0.0, "{at}");
            assert!((at.length() - s.distance_m).abs() < 1e-4);
        }
        assert!(s.stand(Vec3::Y, Vec3::ZERO).is_finite(), "a camera straight above");
    }

    /// One stop more on the camera takes twice the light: the face is drawn alike.
    #[test]
    fn it_follows_the_exposure() {
        let s = FaceLightSettings::default();
        assert!((s.lumens(8.0) / s.lumens(7.0) - 2.0).abs() < 1e-4);
        assert!(FaceLightSettings { level: 0.0, ..s }.lumens(7.0).abs() < 1e-6);
    }
}
