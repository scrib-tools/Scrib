//! Eye adaptation in the game (exposure-tonemap.md "Exposure", `sf_sky_bevy::exposure`): the metering pass, so
//! `exposure.mode` `auto` adapts; `schedule` for runs that measure or compare, whose image must not depend on what
//! was on screen before; and the cuts only the game knows of. Doors state the camera's place (`mw_doors_bevy`).

use bevy::post_process::auto_exposure::AutoExposurePlugin;
use bevy::prelude::*;
use mw_environment_bevy::shadow_tunables::set_layer;
use sf_app_bevy::AppPhase;
use sf_app_bevy::bevy_state::prelude::OnEnter;
use sf_save_bevy::LoadDone;
use sf_sky_bevy::sf_sky::exposure::MODE;
use sf_sky_bevy::sf_sky::ExposureMode;
use sf_sky_bevy::{ExposureCut, SkySystems};
use sf_tunables_bevy::{SetBy, Tunables};

/// After `SkyPlugin`, which registers the tunables. `measured`: a benchmark or a screenshot run.
pub fn add(app: &mut App, measured: bool) {
    app.add_plugins(AutoExposurePlugin);
    if measured {
        hold_to_the_schedule(app);
    }
    app.add_message::<LoadDone>()
        .add_systems(OnEnter(AppPhase::InGame), |mut cut: ResMut<ExposureCut>| cut.0 = true)
        .add_systems(Update, cut_on_load.before(SkySystems::Apply));
}

/// `exposure.mode` = `schedule` over the mods', the presets' and the player's value. The run's own `--set` and `--ab`
/// come later on the same layer and win, to measure what adapting costs.
fn hold_to_the_schedule(app: &mut App) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    set_layer(&mut tunables, &MODE, ExposureMode::Schedule.name(), SetBy::CommandLine, "benchmark or screenshot run");
}

/// A save changes place, hour and weather at once. Its fade cuts on every black frame; this is for a load that
/// moves nobody, whose fade shows the world again in the frame it applied.
fn cut_on_load(mut done: MessageReader<LoadDone>, mut cut: ResMut<ExposureCut>) {
    if done.read().any(|d| d.0.is_ok()) {
        cut.0 = true;
    }
}

#[cfg(test)]
#[path = "exposure_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "weather_light_tests.rs"]
mod weather_light;
