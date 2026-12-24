//! The engine's panels (`sf_devpanel_bevy`) in this game: its flags, catalog, controls pause and camera.

use bevy_app::prelude::*;
use clap::Parser;
use mw_game_core::exterior::ExteriorCamera;
use mw_game_core::player::PlayerMode;
use sf_devpanel_bevy::MeasuredCamera;
use sf_devpanel_bevy::flip_ab::{TUNABLES, specs};
use sf_tunables_bevy::TunablesPlugin;

use crate::features_panel::{FeaturesPanel, FeaturesPanelPlugin};
use crate::perf::PerfFlags;

/// A command with `--bench` and the perf flags, as the game's `view`.
#[derive(Parser)]
struct Cli {
    #[arg(long)]
    bench: Option<std::path::PathBuf>,
    #[command(flatten)]
    perf: PerfFlags,
}

fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
    Cli::try_parse_from(std::iter::once("view").chain(args.iter().copied()))
}

#[test]
fn ab_flags_parse_and_need_a_bench() {
    let cli = parse(&["--bench", "b.json", "--ab", "groundcover.blades.enabled=false,true", "--ab-phase-s", "3", "--ab-phases", "2"]).unwrap();
    assert_eq!(cli.perf.ab, ["groundcover.blades.enabled=false,true"]);
    let two = parse(&["--bench", "b.json", "--ab", "x=0,1", "--ab", "y=2,3"]).unwrap();
    assert_eq!(two.perf.ab, ["x=0,1", "y=2,3"], "one after another in one launch");
    assert_eq!((cli.perf.ab_phase_s, cli.perf.ab_phases, cli.perf.ab_settle_s), (Some(3.0), Some(2), None));
    assert!(parse(&["--ab", "x=0,1"]).is_err(), "--ab without --bench");
    let p = &cli.perf;
    let spec = specs(None, &p.ab, p.ab_phase_s, p.ab_phases, p.ab_settle_s).unwrap().remove(0);
    assert_eq!((spec.tunable.as_str(), spec.a.as_str(), spec.b.as_str()), ("groundcover.blades.enabled", "false", "true"));
    assert_eq!((spec.phase_s, spec.phases, spec.settle_s), (Some(3.0), Some(2), None));
}

#[test]
fn the_module_tunables_are_catalogued() {
    let store = crate::perf::tunables::catalog_store().unwrap();
    for def in TUNABLES {
        assert!(store.id(def.name()).is_some(), "{} not in CATALOG", def.name());
    }
}

/// The variable the owner's notes name still starts the GPU timers.
#[test]
fn the_gpu_timers_keep_the_games_variable() {
    let store = crate::perf::tunables::catalog_store().unwrap();
    let id = store.id("diag.panel.gpu_timers").unwrap();
    assert_eq!(store.var(id).meta().env_alias, Some("BEVYRROWIND_PANEL_GPU_TIMERS"));
}

#[test]
fn the_games_camera_is_the_one_measured() {
    let mut app = App::new();
    crate::live_ab::host_panels(&mut app);
    let camera = app.world_mut().spawn(ExteriorCamera).id();
    assert!(app.world().get::<MeasuredCamera>(camera).is_some());
}

/// A menu that a hit closes under the open panel leaves the player free.
#[test]
fn a_menu_that_ends_under_the_panel_leaves_no_pause() {
    use mw_rpg_bevy::dialogue::menu_is_open;
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), bevy_time::TimePlugin, TunablesPlugin, FeaturesPanelPlugin));
    app.insert_resource(PlayerMode { on: true, paused: false, body: None, last_ground: None });
    crate::live_ab::host_panels(&mut app);
    app.update();
    app.init_resource::<sf_ui_bevy::ScreenStackRes>();
    app.world_mut().resource_mut::<sf_ui_bevy::ScreenStackRes>().0.push(&mw_boot_bevy::ui_screens::screens(), "journal").unwrap();
    app.world_mut().resource_mut::<PlayerMode>().paused = true;
    assert!(menu_is_open(app.world()));
    app.world_mut().resource_mut::<FeaturesPanel>().open = true;
    app.update();
    app.world_mut().resource_mut::<sf_ui_bevy::ScreenStackRes>().0.close("journal");
    app.world_mut().resource_mut::<PlayerMode>().paused = false;
    app.world_mut().resource_mut::<FeaturesPanel>().open = false;
    app.update();
    assert!(!app.world().resource::<PlayerMode>().paused);
}
