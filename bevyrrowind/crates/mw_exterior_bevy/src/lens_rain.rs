//! Tells the lens which rain falls at the camera (superfargoth screen-rain.md): the kinds that wet the ground, where the sky's
//! precipitation is on (never indoors), the way the drops fall, the roof over the camera and whether the player aims or fights.
//! With `water.lens.rain.enabled` off, or in the dry, it asks nothing of the physics and writes nothing.

use bevy::prelude::*;
use mw_game_core::exterior::ExteriorCamera;
use mw_player_bevy::aiming::PlayerAim;
use mw_rpg_bevy::fight_gate::FightGate;
use sf_camera::AimStage;
use sf_controller::ProbeQuery;
use sf_coords::WorldPos;
use sf_physics::Layer;
use sf_physics_bevy::Physics;
use sf_precip_bevy::{Precip, velocity};
use sf_terrain_bevy::TerrainOrigin;
use sf_water::lens_rain::{LensSky, ROOF_REACH_M, SkyCheck};
use sf_water_bevy::{WaterLensSettings, WaterLensSky, WaterSystems};
use sf_weather_bevy::fx::precip_slot;
use sf_weather_bevy::sf_precip_bevy;
use sf_weather_bevy::sf_weather::SurfaceChannel;
use sf_weather_bevy::{CurrentWeather, WeatherRecords, WeatherSystems};

pub fn add(app: &mut App) {
    app.init_resource::<WaterLensSky>().add_systems(Update, tell.after(WeatherSystems::Apply).before(WaterSystems::Drive));
}

/// The heaviest rain falling outdoors: how heavy, and which way.
fn rain(current: Option<&CurrentWeather>, records: Option<&WeatherRecords>, precip: Option<&Precip>) -> Option<(f32, Vec3)> {
    let (current, records, precip) = (current.filter(|c| c.valid)?, records?, precip.filter(|p| p.enabled)?);
    let wets = current.frame.precip.iter().map(|p| (records.0.precip_kind(p.kind), p.intensity)).filter(|(kind, i)| kind.accumulates == SurfaceChannel::Wet && *i > 0.0);
    let (kind, intensity) = wets.max_by(|a, b| a.1.total_cmp(&b.1))?;
    Some((intensity, velocity(&precip_slot(kind, intensity), precip.wind)))
}

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn tell(
    settings: Option<Res<WaterLensSettings>>,
    (current, records, precip): (Option<Res<CurrentWeather>>, Option<Res<WeatherRecords>>, Option<Res<Precip>>),
    camera: Query<&GlobalTransform, With<ExteriorCamera>>,
    origin: Option<Res<TerrainOrigin>>,
    physics: Option<Res<Physics>>,
    aim: Option<Res<PlayerAim>>,
    fights: FightGate,
    time: Res<Time>,
    mut check: Local<SkyCheck>,
    mut sky: ResMut<WaterLensSky>,
) {
    let falls = settings.filter(|s| s.rain.enabled).and_then(|s| {
        rain(current.as_deref(), records.as_deref(), precip.as_deref()).filter(|(intensity, _)| *intensity > s.rain.from)
    });
    let Some((intensity, fall)) = falls else {
        check.open(false, 0.0, |_| false);
        sky.set_if_neq(WaterLensSky::default());
        return;
    };
    let eye = camera.iter().next().zip(origin).map(|(at, origin)| WorldPos::new(origin.0.cell, at.translation()));
    let world = physics.as_ref().and_then(|p| p.worlds.active_world());
    let roofed = |off: Vec3| {
        let (Some(eye), Some(world)) = (eye, world) else { return false };
        world.probe(Layer::STATIC).cast(&ProbeQuery::ray(eye.offset(off), Vec3::Y, ROOF_REACH_M)).is_some()
    };
    let open = check.open(true, time.delta_secs(), roofed);
    let busy = aim.is_some_and(|a| a.stage != AimStage::Off) || fights.fighting();
    sky.set_if_neq(WaterLensSky(LensSky { intensity, fall, open, busy }));
}
