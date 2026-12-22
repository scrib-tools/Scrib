//! The light that reaches what no lighting pass shades (water, spray, particles), on the CPU: each directional light as a colour and a
//! direction, the sky's share, and what a cloud of small bodies sends on of them to the eye.

use bevy_ecs::prelude::*;
use bevy_light::{AmbientLight, DirectionalLight, GlobalAmbientLight};
use bevy_math::Vec3;
use bevy_transform::components::GlobalTransform;

/// The share of a [`DirectionalLight`]'s `colour × illuminance` that comes through the atmosphere, per linear channel
/// (`water-underwater.md` "U3-T"), for a light whose illuminance is above the atmosphere: Bevy's raster PBR applies the transmittance
/// per pixel; what reads the light on the CPU (the water's own terms, spray, particles) takes this factor instead. The host sets it
/// (from its sky, on the raster path only); absent = 1, the light as it is.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct LightTransmittance(pub Vec3);

impl Default for LightTransmittance {
    fn default() -> Self {
        Self(Vec3::ONE)
    }
}

/// What is read of a directional light: the light, where it points and the share of it the atmosphere lets through
/// ([`LightTransmittance`], absent = 1).
pub type LightItem = (&'static DirectionalLight, &'static GlobalTransform, Option<&'static LightTransmittance>);

/// `(illuminance × linear colour × transmittance, unit direction toward it)` per directional light (toward = its +Z).
#[must_use]
pub fn light_pairs<'a>(lights: impl Iterator<Item = (&'a DirectionalLight, &'a GlobalTransform, Option<&'a LightTransmittance>)>) -> Vec<(Vec3, Vec3)> {
    lights
        .map(|(l, t, through)| {
            let c = l.color.to_linear();
            let through = through.map_or(Vec3::ONE, |x| x.0);
            (Vec3::new(c.red, c.green, c.blue) * l.illuminance * through, t.rotation() * Vec3::Z)
        })
        .collect()
}

/// The flat ambient that lights the camera's surfaces (`color × brightness`): the camera's own [`AmbientLight`], else the
/// [`GlobalAmbientLight`] (Bevy's rule; `sf_atmos_bevy::view_ambient`).
#[must_use]
pub fn view_ambient(camera: Option<&AmbientLight>, global: Option<&GlobalAmbientLight>) -> Vec3 {
    let (color, brightness) = match (camera, global) {
        (Some(a), _) => (a.color, a.brightness),
        (None, Some(g)) => (g.color, g.brightness),
        (None, None) => return Vec3::ZERO,
    };
    let c = color.to_linear();
    Vec3::new(c.red, c.green, c.blue) * brightness
}

/// What a white cloud of small bodies (drops, dust) sends to the eye (`to_eye`: unit, from the cloud), before exposure: each light
/// scattered all round, with a forward lobe (the sun behind it makes it shine), and the sky's light. `lights`: [`light_pairs`];
/// `shares`: what the land lets through of each (missing = all); the sky's light comes from all round and stays.
#[must_use]
pub fn light_of(lights: &[(Vec3, Vec3)], shares: &[f32], ambient: Vec3, sky_fill: f32, to_eye: Vec3) -> Vec3 {
    const G: f32 = 0.7; // tunables: const (physics: Henyey-Greenstein of water drops, after many scatterings)
    let scattered = |(k, &(light, toward)): (usize, &(Vec3, Vec3))| {
        // A light at the horizon goes out over a degree or so, not in one frame.
        let up = (toward.y / 0.02).clamp(0.0, 1.0);
        let forward = -toward.dot(to_eye);
        let lobe = (1.0 - G * G) / (4.0 * std::f32::consts::PI * (1.0 + G * G - 2.0 * G * forward).max(1e-3).powf(1.5));
        light * shares.get(k).copied().unwrap_or(1.0) * up * (0.5 * std::f32::consts::FRAC_1_PI + 0.25 * lobe)
    };
    // What a white level surface sends on of each light (`sf_water::sun_term`).
    let level = |&(light, toward): &(Vec3, Vec3)| light * (toward.y.max(0.0) / std::f32::consts::PI);
    lights.iter().enumerate().map(scattered).sum::<Vec3>() + ambient + lights.iter().map(level).sum::<Vec3>() * sky_fill.max(0.0)
}
