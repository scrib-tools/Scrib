//! The light that reaches what no lighting pass shades (water, spray, particles), on the CPU: each directional light as a colour and a
//! direction, the sky's share, and what a cloud of small bodies sends on of them to the eye.

use bevy_ecs::prelude::*;
use bevy_light::{AmbientLight, DirectionalLight, GlobalAmbientLight, PointLight};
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

/// How much of the flat ambient on a sky's cameras stands in for the light of a cloud deck, `[0, 1]`. Written by who owns
/// the sky (`sf_sky_bevy`), for who has the deck's real light to give instead.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct DeckShare(pub f32);

/// The light the sky sends onto level ground, linear RGB lux, without the flat ambient: what surfaces get from the sky's
/// environment map, for what is lit on the CPU. Written by who owns the sky (`sf_sky_bevy`); `None`: no sky here, and each
/// reader guesses a share of the lights instead ([`Self::or_share`]).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct SkyIrradiance(pub Option<Vec3>);

impl SkyIrradiance {
    /// The `ambient` and `sky_fill` to give [`light_of`]: with a known sky its light joins the ambient (a white level surface
    /// sends on `E / π`) and no share of the lights is guessed on top.
    #[must_use]
    pub fn or_share(sky: Option<&Self>, ambient: Vec3, sky_fill: f32) -> (Vec3, f32) {
        match sky.and_then(|s| s.0) {
            Some(lux) => (ambient + lux.max(Vec3::ZERO) * std::f32::consts::FRAC_1_PI, 0.0),
            None => (ambient, sky_fill),
        }
    }
}

/// What a white body with a forward lobe sends on of a light, per steradian; `forward`: 1 with the light right behind it.
fn sent_on(forward: f32) -> f32 {
    const G: f32 = 0.7; // tunables: const (physics: Henyey-Greenstein of water drops, after many scatterings)
    let lobe = (1.0 - G * G) / (4.0 * std::f32::consts::PI * (1.0 + G * G - 2.0 * G * forward).max(1e-3).powf(1.5));
    0.5 * std::f32::consts::FRAC_1_PI + 0.25 * lobe
}

/// A lamp as [`lamp_light`] reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub at: Vec3,
    /// Colour times candela, before exposure.
    pub candela: Vec3,
    pub range_m: f32,
}

impl Lamp {
    /// `light`, if it shines at all.
    #[must_use]
    pub fn of(light: &PointLight, at: Vec3) -> Option<Self> {
        let c = light.color.to_linear();
        let candela = Vec3::new(c.red, c.green, c.blue) * (light.intensity / (4.0 * std::f32::consts::PI));
        (candela.max_element() > 0.0 && light.range > 0.0).then_some(Self { at, candela, range_m: light.range })
    }
}

/// What the `lamps` send to the eye (`to_eye`: unit) by a white cloud of small bodies at `at`, about `spread_m` across to each side,
/// before exposure. They fall off as Bevy's point lights do; a lamp within the cloud lights it as from its edge.
#[must_use]
pub fn lamp_light(lamps: &[Lamp], at: Vec3, spread_m: f32, to_eye: Vec3) -> Vec3 {
    let sent = |lamp: &Lamp| {
        let way = lamp.at - at;
        let d2 = way.length_squared();
        let window = (1.0 - (d2 / (lamp.range_m * lamp.range_m)).powi(2)).max(0.0).powi(2);
        lamp.candela * (window / (d2 + spread_m * spread_m).max(1e-2) * sent_on(-way.normalize_or(Vec3::Y).dot(to_eye)))
    };
    lamps.iter().filter(|l| l.at.distance_squared(at) < l.range_m * l.range_m).map(sent).sum()
}

/// The `most` of `lamps` that light `at` most, strongest first.
#[must_use]
pub fn strongest(lamps: &[Lamp], at: Vec3, most: usize) -> Vec<Lamp> {
    /// Nearer than this a lamp counts as from here, metres.
    const NEAR_M: f32 = 2.0; // tunables: const (maths: keeps the order steady beside a lamp)
    let mut by: Vec<(f32, Lamp)> = lamps.iter().map(|l| (l.candela.element_sum() / l.at.distance_squared(at).max(NEAR_M * NEAR_M), *l)).collect();
    by.sort_by(|a, b| b.0.total_cmp(&a.0));
    by.into_iter().take(most).map(|(_, l)| l).collect()
}

/// `lamp_on(lamp, candela, at, to_eye)` for shaders put together from text: [`lamp_light`] of one lamp, its range in `lamp.w`. The same
/// as the module `sf_render_order_bevy::lamp_light`.
#[must_use]
pub fn lamp_light_text() -> &'static str {
    include_str!("lamp_light.wesl")
}

/// What a white cloud of small bodies (drops, dust) sends to the eye (`to_eye`: unit, from the cloud), before exposure: each light
/// scattered all round, with a forward lobe (the sun behind it makes it shine), and the sky's light. `lights`: [`light_pairs`];
/// `shares`: what the land lets through of each (missing = all); the sky's light comes from all round and stays.
#[must_use]
pub fn light_of(lights: &[(Vec3, Vec3)], shares: &[f32], ambient: Vec3, sky_fill: f32, to_eye: Vec3) -> Vec3 {
    let scattered = |(k, &(light, toward)): (usize, &(Vec3, Vec3))| {
        // A light at the horizon goes out over a degree or so, not in one frame.
        let up = (toward.y / 0.02).clamp(0.0, 1.0);
        light * shares.get(k).copied().unwrap_or(1.0) * up * sent_on(-toward.dot(to_eye))
    };
    // What a white level surface sends on of each light (`sf_water::sun_term`).
    let level = |&(light, toward): &(Vec3, Vec3)| light * (toward.y.max(0.0) / std::f32::consts::PI);
    lights.iter().enumerate().map(scattered).sum::<Vec3>() + ambient + lights.iter().map(level).sum::<Vec3>() * sky_fill.max(0.0)
}

#[cfg(test)]
mod lamp_tests {
    use super::*;

    const LAMP: Lamp = Lamp { at: Vec3::new(1.0, 2.0, 3.0), candela: Vec3::new(100.0, 50.0, 10.0), range_m: 8.0 };

    #[test]
    fn a_lamp_lights_by_the_square_and_ends_at_its_range() {
        let seen = |d: f32| lamp_light(&[LAMP], LAMP.at + Vec3::X * d, 0.0, Vec3::Y).x;
        assert!((seen(1.0) / seen(2.0) - 4.0).abs() < 0.1, "{} {}", seen(1.0), seen(2.0));
        assert!(seen(8.0) <= 0.0);
        assert!(seen(7.9) > 0.0 && seen(7.9) < 1e-3 * seen(1.0));
    }

    #[test]
    fn a_lamp_in_the_middle_of_a_cloud_lights_it_finitely() {
        let within = lamp_light(&[LAMP], LAMP.at, 0.5, Vec3::Y);
        let beside = lamp_light(&[LAMP], LAMP.at + Vec3::X * 0.5, 0.0, Vec3::Y);
        assert!(within.is_finite() && within.x > 0.0 && within.x < 2.0 * beside.x, "{within} {beside}");
        // Colour stays, two are twice one.
        assert!((within.x / within.y - 2.0).abs() < 1e-3);
        assert_eq!(lamp_light(&[LAMP, LAMP], LAMP.at, 0.5, Vec3::Y), within * 2.0);
    }

    #[test]
    fn the_strongest_are_those_that_light_a_place() {
        let far = Lamp { at: LAMP.at + Vec3::X * 20.0, candela: LAMP.candela * 2.0, ..LAMP };
        let dim = Lamp { candela: LAMP.candela * 0.1, ..LAMP };
        assert_eq!(strongest(&[dim, far, LAMP], LAMP.at, 2), [LAMP, dim]);
        assert_eq!(strongest(&[dim], LAMP.at, 2), [dim]);
    }

    #[test]
    fn a_dark_lamp_is_none() {
        let light = PointLight { intensity: 0.0, ..PointLight::default() };
        assert_eq!(Lamp::of(&light, Vec3::ZERO), None);
        assert!(Lamp::of(&PointLight { intensity: 4.0 * std::f32::consts::PI, ..light }, Vec3::ZERO).is_some_and(|l| (l.candela.x - 1.0).abs() < 1e-5));
    }
}
