//! The first start's window (`docs/specs/setup.md`): the setup screen (`mw_boot_bevy::setup_app`) in an app of its own, before the game's.
//! One process holds one window loop, so the game that follows is this program started again.

use bevy::log::{BoxedLayer, LogPlugin};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, WindowMode, WindowResolution};
use mw_boot_bevy::first_start::{Setup, ask_restart};
use mw_boot_bevy::setup_app::{SetupEnd, SetupEnded, add, add_source};
use sf_ui::setup::SetupRun;

use crate::Result;

/// The game's own window (`perf.rs` `window`): the whole screen, one unit a pixel.
fn window() -> Window {
    let mode = WindowMode::BorderlessFullscreen(MonitorSelection::Primary);
    Window { title: "Bevyrrowind".into(), mode, resolution: WindowResolution::new(1280, 720).with_scale_factor_override(1.0), ..default() }
}

fn log_layer(app: &mut App) -> Option<BoxedLayer> {
    sf_diag_bevy::crash::log_layer(app)
}

/// `headless` (the test): no window of the system's and no graphics.
fn app(run: SetupRun, headless: bool) -> Result<(App, SetupEnded)> {
    let mut app = App::new();
    // DLSS builds: the project id must exist before `DefaultPlugins`.
    mw_environment_bevy::render::RenderSettings::init(&mut app);
    add_source(&mut app)?;
    let mut plugins = DefaultPlugins
        .set(LogPlugin { custom_layer: log_layer, ..default() })
        .set(WindowPlugin { primary_window: Some(window()), ..default() });
    if headless {
        let off = bevy::render::settings::WgpuSettings { backends: None, ..default() };
        let render_creation = bevy::render::settings::RenderCreation::Automatic(Box::new(off));
        plugins = plugins.disable::<bevy::winit::WinitPlugin>().set(bevy::render::RenderPlugin { render_creation, ..default() });
    }
    app.add_plugins(plugins).insert_resource(ClearColor(Color::BLACK));
    let ended = add(&mut app, run, mw_controls_bevy::strings());
    app.world_mut().spawn(Camera2d);
    Ok((app, ended))
}

/// Shows the screen until the player leaves it. Into the game: the program is to start again, once `main` has ended.
pub fn show(run: SetupRun) -> Result {
    let (mut app, ended) = app(run, false)?;
    app.run();
    if let Some(SetupEnd::Start(folder)) = ended.get() {
        ask_restart(Setup::Skip, folder.as_deref());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window's whole set of plugins goes together, and the screen runs in it.
    #[test]
    fn the_windows_app_runs_without_a_window() {
        let (mut app, ended) = app(SetupRun::start(sf_ui::setup::SetupPlan::default()), true).unwrap();
        app.finish();
        app.cleanup();
        (0..5).for_each(|_| app.update());
        let mut screens = app.world_mut().query::<&sf_ui_screens::SetupScreen>();
        assert_eq!(screens.iter(app.world()).count(), 1);
        assert_eq!(ended.get(), None, "no records: a fault to read, never the game");
    }
}
