//! A level's wind (superfargoth test-levels.md "Cloth and wind"): what its file pins, its sheltered boxes, and the panel's rows for it.
//!
//! - **Pinned**, not set: [`WeatherOverrides::wind`] holds against the weather, term by term, so what is not pinned stays the weather's.
//! - **Rows** of any scene's kit, a place of the real world too: the actions below, registered when the kit names one ([`rows`]).

use bevy::prelude::*;
use sf_coords::WorldPos;
use sf_level::{Level, LevelShelter, LevelWind};
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::{Bind, Kit, KitValue};
use sf_weather_bevy::{WeatherOverrides, WindPin};
use sf_wind_bevy::{WindField, WindShelterVolume};
use sf_world::WorldspaceId;
use sf_world_bevy::{WorldspaceRegistry, to_grid};

/// Slider: the mean speed 10 m over the ground, m/s.
const SPEED: &str = "wind.speed";
/// Slider: the way it blows, degrees about +y, 0 = toward -z.
const TOWARD: &str = "wind.toward";
/// Slider: how far gusts and lulls go from the mean speed, 0-1.
const GUSTS: &str = "wind.gustiness";
/// Button: back to the wind of the level's file, or the weather's.
const OWN: &str = "wind.own";

/// What the level's file pins.
#[derive(Resource, Clone, Copy, Debug, Default)]
struct OwnWind(WindPin);

/// The level's boxes.
#[derive(Resource, Clone, Debug)]
struct Shelters(Vec<LevelShelter>, WorldspaceId);

/// Pins the level's wind and puts its shelters into its world.
pub fn add(app: &mut App, level: &Level, worldspace: &WorldspaceId) {
    if let Some(LevelWind { speed, toward, gustiness }) = level.wind {
        app.insert_resource(OwnWind(WindPin { speed_mps: Some(speed), toward: Some(LevelWind::way(toward)), gustiness }))
            .add_systems(Startup, |own: Res<OwnWind>, overrides: Option<ResMut<WeatherOverrides>>| {
                if let Some(mut overrides) = overrides {
                    overrides.wind = own.0;
                }
            });
    }
    if !level.shelters.is_empty() {
        app.insert_resource(Shelters(level.shelters.clone(), worldspace.clone())).add_systems(Update, shelter);
    }
}

/// Once the level's root is there, and again after it was gone.
fn shelter(mut commands: Commands, registry: Res<WorldspaceRegistry>, shelters: Res<Shelters>, old: Query<(), With<WindShelterVolume>>) {
    let Some(entry) = registry.get(&shelters.1).filter(|_| old.is_empty()) else { return };
    for s in &shelters.0 {
        let (cell, at) = to_grid(WorldPos::from_f64(s.middle().as_dvec3()));
        commands.spawn((
            Name::new("wind shelter"),
            WindShelterVolume { half_extents: 0.5 * s.size, factor: s.factor, edge: s.edge },
            (cell, at.with_rotation(Quat::from_rotation_y(s.yaw.to_radians()))),
            ChildOf(entry.root),
        ));
    }
}

/// Registers the wind's rows if `kit` has one.
pub(super) fn rows(app: &mut App, kit: &Kit) {
    if !kit.rows().any(|r| matches!(r.bind(), Ok(Bind::Action(a)) if [SPEED, TOWARD, GUSTS, OWN].contains(&a))) {
        return;
    }
    app.init_resource::<OwnWind>();
    #[allow(clippy::cast_possible_truncation)] // a slider's number
    let number = |v: Option<KitValue>| if let Some(KitValue::Float(v)) = v { Some(v as f32) } else { None };
    app.kit_action(SPEED, move |w, v| pin(w, number(v), |p, v| p.speed_mps = Some(v), |v| format!("Wind {v} m/s")))
        .kit_action(TOWARD, move |w, v| pin(w, number(v), |p, v| p.toward = Some(LevelWind::way(v)), |v| format!("Wind blows toward {v} degrees")))
        .kit_action(GUSTS, move |w, v| pin(w, number(v), |p, v| p.gustiness = Some(v), |v| format!("Gustiness {v}")))
        .kit_action(OWN, |w, _| {
            let own = w.resource::<OwnWind>().0;
            let Some(mut overrides) = w.get_resource_mut::<WeatherOverrides>() else { return NO_WEATHER.to_owned() };
            overrides.wind = own;
            if own == WindPin::default() { "The weather's own wind".to_owned() } else { "The level's own wind".to_owned() }
        })
        .kit_value(SPEED, |w| Some(KitValue::Float(now(w)?.speed().into())))
        .kit_value(TOWARD, |w| {
            // A calm has no way of its own: the pinned one, which the wind takes when it rises.
            let pinned = w.get_resource::<WeatherOverrides>().and_then(|o| o.wind.toward);
            Some(KitValue::Float(LevelWind::toward(pinned.unwrap_or(now(w)?.velocity)).into()))
        })
        .kit_value(GUSTS, |w| Some(KitValue::Float(now(w)?.gustiness.into())));
}

const NO_WEATHER: &str = "no weather in this run";

fn now(world: &World) -> Option<sf_wind_bevy::sf_wind::Wind> {
    Some(world.get_resource::<WindField>()?.state.wind)
}

/// Pins one term. The others stay as they are, pinned or not.
fn pin(world: &mut World, value: Option<f32>, set: impl Fn(&mut WindPin, f32), said: impl Fn(f32) -> String) -> String {
    let Some(value) = value else { return "no number".to_owned() };
    let Some(mut overrides) = world.get_resource_mut::<WeatherOverrides>() else { return NO_WEATHER.to_owned() };
    set(&mut overrides.wind, value);
    said(value)
}
