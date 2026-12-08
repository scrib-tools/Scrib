//! The game's exposure, headless: the real doors, sky and phases, no GPU (the meter's reading is written by hand).
#![allow(clippy::float_cmp, reason = "exact: copied values")]

use std::collections::{BTreeMap, HashMap};

use bevy::camera::Exposure;
use bevy::light::atmosphere::ScatteringMedium;
use bevy::mesh::MeshPlugin;
use bevy::post_process::auto_exposure::{AutoExposure, AutoExposureState};
use mw_doors_bevy::{DoorUser, WorldLinks};
use mw_game_core::perf::Off;
use sf_app_bevy::AppPhasePlugin;
use sf_app_bevy::bevy_state::app::StatesPlugin;
use sf_app_bevy::bevy_state::prelude::NextState;
use sf_save_bevy::LoadError;
use sf_sky_bevy::sf_sky::SkySettings;
use sf_sky_bevy::{CurrentSky, ExposureReadout, GameClock, SkyCamera, SkyPlugin};
use sf_tunables_bevy::{SetTunable, TunablesPlugin};
use sf_world::{Location, WorldspaceId};
use sf_world_bevy::{ActiveWorldspace, FadeTransition, StartTravel, WorldStreamingPlugin, WorldspaceRegistry, to_grid};

use super::*;

struct Lab {
    app: App,
    camera: Entity,
}

/// Noon outdoors, in the game; `room` is the one interior.
fn lab(measured: bool, room: &WorldspaceId, env: mw_world::CellEnvironment) -> Lab {
    let settings = SkySettings::default();
    let mut clock = GameClock::at(172.0, 12.0, settings.calendar.day_ms());
    clock.paused = true;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin, TunablesPlugin, StatesPlugin))
        .init_asset::<ScatteringMedium>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_resource::<GlobalAmbientLight>()
        .init_resource::<Off>()
        .init_resource::<mw_assets::LightCalibration>()
        .add_plugins(WorldStreamingPlugin::default())
        .add_plugins(AppPhasePlugin { after_boot: AppPhase::Loading })
        .add_plugins(SkyPlugin { settings, clock, ..default() });
    add(&mut app, measured);
    mw_doors_bevy::add(&mut app, WorldLinks { links: Vec::new(), worldspaces: BTreeMap::new(), environments: HashMap::from([(room.clone(), env)]) }, 0);
    app.finish();
    app.cleanup();
    {
        let mut fade = app.world_mut().resource_mut::<FadeTransition>();
        fade.fade_secs = 0.0;
        fade.max_hold_secs = 0.02;
    }
    let camera = spawn_camera(&mut app, &mw_world::ids::exterior());
    app.update();
    app.update();
    Lab { app, camera }
}

/// The world camera as `exterior::setup` spawns it: a sky camera, wherever it starts.
fn spawn_camera(app: &mut App, ws: &WorldspaceId) -> Entity {
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), ws).root;
    app.insert_resource(ActiveWorldspace(Some(ws.clone())));
    let (cell, transform) = to_grid(sf_coords::WorldPos::ORIGIN);
    app.world_mut().spawn((SkyCamera::default(), DoorUser, cell, transform, ChildOf(root))).id()
}

impl Lab {
    fn ev(&self) -> f32 {
        self.app.world().get::<Exposure>(self.camera).expect("exposure").ev100
    }

    fn readout(&self) -> ExposureReadout {
        *self.app.world().get::<ExposureReadout>(self.camera).expect("readout")
    }

    fn schedule(&self) -> f32 {
        self.app.world().resource::<CurrentSky>().0.ev100
    }

    fn set(&mut self, name: &str, value: &str, by: SetBy) {
        self.app.world_mut().write_message(SetTunable::new(name, value, by));
        self.app.update();
    }

    /// Whether the frames since the last call asked for a reset; clears it, as the renderer does.
    fn took_reset(&mut self) -> bool {
        self.app.world_mut().get_mut::<AutoExposure>(self.camera).is_some_and(|mut a| std::mem::take(&mut a.reset))
    }

    /// Through a door, until the screen shows the other side.
    fn travel(&mut self, to: &WorldspaceId) {
        let to = Location::new(to.clone(), sf_coords::WorldPos::ORIGIN);
        self.app.world_mut().write_message(StartTravel { traveler: self.camera, to, rotation: Quat::IDENTITY, reload: false });
        self.app.update();
        for _ in 0..500 {
            self.app.update();
            if !self.app.world().resource::<FadeTransition>().is_active() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the travel never ended");
    }
}

fn dim() -> mw_world::CellEnvironment {
    mw_world::CellEnvironment { atmosphere: None, sky: false, water_level: None }
}

/// In and out twice in every mode: the room's reference and the sun's, at once, with nothing left of the other.
#[test]
fn doors_in_and_out_in_every_mode() {
    let room = WorldspaceId::new("a room");
    for mode in ["auto", "schedule", "fixed"] {
        let mut lab = lab(false, &room, dim());
        assert_eq!(lab.readout().mode, ExposureMode::Auto, "started as the player does, the eye adapts");
        lab.set("exposure.fixed_ev100", "9", SetBy::Console);
        lab.set("exposure.mode", mode, SetBy::Console);
        lab.app.update();
        let noon = lab.schedule();
        assert!(noon > 12.0);
        let (inside, outside) = if mode == "fixed" { (9.0, 9.0) } else { (7.0, noon) };
        for _ in 0..2 {
            lab.took_reset();
            lab.travel(&room);
            assert!(lab.app.world().get::<SkyCamera>(lab.camera).is_none());
            assert_eq!((lab.ev(), lab.app.world().get::<AutoExposure>(lab.camera).is_some()), (inside, mode == "auto"), "{mode}: in");
            assert_eq!(lab.took_reset(), mode == "auto", "{mode}: in is a cut");
            lab.travel(&mw_world::ids::exterior());
            assert!(lab.app.world().get::<SkyCamera>(lab.camera).is_some());
            assert_eq!((lab.ev(), lab.app.world().get::<AutoExposure>(lab.camera).is_some()), (outside, mode == "auto"), "{mode}: out");
            assert_eq!(lab.took_reset(), mode == "auto", "{mode}: out is a cut");
        }
        // The eye indoors: what it reads is what shows, and the camera's own value stays the reference.
        if mode == "auto" {
            lab.travel(&room);
            lab.app.world_mut().entity_mut(lab.camera).insert(AutoExposureState { ev100: Some(6.0), metered_ev100: Some(5.0) });
            lab.app.update();
            assert_eq!((lab.readout().camera_ev100, lab.ev()), (6.0, 7.0));
        }
    }
}

/// `light-lab`, the enclosed test level: started in, not walked into.
#[test]
fn an_enclosed_level_starts_at_the_indoor_exposure() {
    let (_, level) = crate::level::find("light-lab").expect("the level");
    let ws = crate::level::worldspace("light-lab");
    let mut lab = lab(false, &ws, crate::level::enclosed(&level).expect("enclosed"));
    lab.app.world_mut().despawn(lab.camera);
    lab.camera = spawn_camera(&mut lab.app, &ws);
    lab.app.update();
    assert_eq!((lab.ev(), lab.readout().mode), (7.0, ExposureMode::Auto));
    // The world built again in the same place (main menu, a load): the new camera gets its look and place too.
    lab.app.world_mut().despawn(lab.camera);
    lab.camera = spawn_camera(&mut lab.app, &ws);
    lab.app.update();
    assert!(lab.app.world().get::<SkyCamera>(lab.camera).is_none());
    assert_eq!(lab.ev(), 7.0);
    assert!(crate::level::enclosed(&crate::level::find("arena").expect("arena").1).is_none(), "an open level is under the sky");
}

/// A benchmark and a screenshot show the schedule whatever a mod, a preset or the player chose; the run's own
/// `--set` still measures the other.
#[test]
fn measured_runs_keep_to_the_schedule() {
    let room = WorldspaceId::new("a room");
    let mut lab = lab(true, &room, dim());
    for by in [SetBy::Mod, SetBy::Preset, SetBy::User] {
        lab.set("exposure.mode", "auto", by);
        assert_eq!((lab.readout().mode, lab.ev()), (ExposureMode::Schedule, lab.schedule()), "{by:?}");
    }
    lab.travel(&room);
    assert!(lab.ev() == 7.0 && lab.app.world().get::<AutoExposure>(lab.camera).is_none(), "indoors too");
    lab.set("exposure.mode", "auto", SetBy::CommandLine);
    assert_eq!(lab.readout().mode, ExposureMode::Auto, "--set");
}

/// The world's first frame on screen and a loaded save start at what they meter; a load that failed changes nothing.
#[test]
fn entering_the_game_and_loading_a_save_are_cuts() {
    let mut lab = lab(false, &WorldspaceId::new("a room"), dim());
    lab.took_reset();
    lab.app.update();
    assert!(!lab.took_reset(), "nothing happened");
    lab.app.world_mut().resource_mut::<NextState<AppPhase>>().set(AppPhase::InGame);
    lab.app.update();
    assert!(lab.took_reset(), "in the game");
    lab.app.update();
    assert!(!lab.took_reset(), "once");
    let report = sf_save_bevy::LoadReport {
        path: "a.sfsave".into(),
        meta: sf_save_bevy::sf_save::SaveMeta::default(),
        migrated: Vec::new(),
        dormant: Vec::new(),
        skipped: Vec::new(),
        prepare: std::time::Duration::ZERO,
        apply: std::time::Duration::ZERO,
    };
    for (done, cut) in [(Err(LoadError::NotFound), false), (Ok(report), true)] {
        lab.app.world_mut().write_message(LoadDone(done));
        lab.app.update();
        assert_eq!(lab.took_reset(), cut);
    }
}
