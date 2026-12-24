//! The share of the sky's lights that reaches the water.

use bevy_app::{App, PostUpdate};
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_sky_bevy::sf_sky::{RenderPath, SkyLight};
use sf_sky_bevy::{ActiveRenderPath, CurrentSky, MoonLight, SunLight};
use sf_water_bevy::{WaterLightTransmittance, WaterSystems};

/// U3-T (`water-underwater.md`): the sky's sun and moon carry the atmosphere's share
/// ([`WaterLightTransmittance`], required, 1 until the first write), and one system copies it from
/// the evaluated sky before the water reads the lights. At build: a requirement must be registered
/// before the first `SunLight` exists (`spawn_sky` is `Startup`); `try_` leaves an earlier one.
pub fn add_light_transmittance(app: &mut App) {
    let _ = app.try_register_required_components::<SunLight, WaterLightTransmittance>();
    let _ = app.try_register_required_components::<MoonLight, WaterLightTransmittance>();
    app.add_systems(PostUpdate, light_transmittance.before(WaterSystems::Medium));
}

/// The share of a sky light's `colour × illuminance` that reaches the water: on the raster path the
/// light is above the atmosphere (`sf_sky_bevy` `write_light`: colour `tint`, illuminance above it;
/// Bevy's PBR applies the transmittance per pixel), so the share is the transmittance without the
/// light's own tint (the moon's `transmittance` holds it, the sun's tint is 1); a channel with no
/// tint has no light, 0. Under a storm's deck the water keeps what the deck leaves (`SkyLight::deck_share`): its own
/// terms do not all read the cloud shadow. Off raster (Solari) the light is the ground light already: 1.
#[must_use]
pub fn sky_light_transmittance(light: &SkyLight, raster: bool) -> Vec3 {
    if !raster {
        return Vec3::ONE;
    }
    let lit = light.tint.cmpgt(Vec3::splat(TINT_EPSILON));
    Vec3::select(lit, light.transmittance / light.tint.max(Vec3::splat(TINT_EPSILON)), Vec3::ZERO) * light.deck_share
}

/// A tint channel at or under this has no light (a division guard, not a look).
const TINT_EPSILON: f32 = 1e-6;

type SunShare<'w, 's> = Query<'w, 's, &'static mut WaterLightTransmittance, (With<SunLight>, Without<MoonLight>)>;
type MoonShare<'w, 's> = Query<'w, 's, &'static mut WaterLightTransmittance, (With<MoonLight>, Without<SunLight>)>;

/// Writes each sky light's [`sky_light_transmittance`] when it changes (no sky: nothing).
fn light_transmittance(sky: Option<Res<CurrentSky>>, path: Option<Res<ActiveRenderPath>>, mut suns: SunShare, mut moons: MoonShare) {
    let Some(sky) = sky else { return };
    let raster = path.is_none_or(|p| p.0 == RenderPath::Raster);
    let sun = WaterLightTransmittance(sky_light_transmittance(&sky.0.sun, raster));
    let moon = WaterLightTransmittance(sky_light_transmittance(&sky.0.moon, raster));
    for mut share in &mut suns {
        share.set_if_neq(sun);
    }
    for mut share in &mut moons {
        share.set_if_neq(moon);
    }
}
