//! WA-52 is reachable (scene `level-screen-rain`): the shipped level, panel and weathers, the level's own roof as a solid body, the
//! game's host of the lens. The storm wets the screen in the yard, the porch dries it. No window, no renderer, no install.

use std::time::Duration;

use bevy::time::TimeUpdateStrategy;
use mw_game_core::exterior::ExteriorCamera;
use mw_player_bevy::aiming::PlayerAim;
use sf_level::Level;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_scenekit_bevy::{ActiveKit, KitActions, KitToast, press};
use sf_sky_bevy::{GameClock, SkyConfig};
use sf_tunables_bevy::{Tunables, TunablesAppExt, TunablesPlugin};
use sf_water::lens::{LensSettings, LensWetness};
use sf_water_bevy::{WATER_LENS_RAIN, WaterLensSettings, WaterLensSky};
use sf_weather_bevy::sf_precip_bevy::Precip;
use sf_weather_bevy::{WeatherPlugin, WeatherSite, WeatherSystems, WorldWeatherMap};
use sf_world_bevy::ActiveWorldspace;

use super::weather_pick::{self, WeatherPick};
use super::*;

const LEVEL: &str = "screen-rain";
const STEP_S: f32 = 0.05;

struct Rain {
    app: App,
    level: Arc<Level>,
    eye: Entity,
    lens: LensWetness,
}

/// The level as the scene opens it, its eye in the yard, in the weather the panel starts on.
fn stand() -> Rain {
    let level = Arc::new(find(LEVEL).expect("the level loads").1);
    let ws = worldspace(LEVEL);
    let db = super::cloud_lab::tests::db_with(&mw_base::GAME.text(mw_weather::CLOUD_RECORDS));
    let setup = mw_environment_bevy::weather::WeatherSetup::build(&db, bevy::math::DVec3::ZERO, 13.0, None, 7);
    let map = WorldWeatherMap::new(setup.raster().expect("a climate raster"));
    let kit = kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(STEP_S)))
        .insert_resource(Assets::<Image>::default())
        .insert_resource(Assets::<Mesh>::default())
        .insert_resource(Assets::<StandardMaterial>::default())
        .insert_resource(Physics::default())
        .insert_resource(GameClock::default())
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<SkyConfig>()
        .init_resource::<sf_sky_bevy::WeatherState>()
        .init_resource::<Precip>()
        .init_resource::<sf_terrain_bevy::TerrainOrigin>()
        .init_resource::<KitToast>()
        .init_resource::<PlayerAim>()
        .init_resource::<WaterLensSettings>()
        .insert_resource(map)
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .add_plugins(WeatherPlugin { book: setup.book.clone(), state: setup.state.clone() })
        .init_resource::<WeatherSite>()
        .add_systems(Update, crate::exterior::weather_site.before(WeatherSystems::Evaluate));
    let _on = app.add_tunable(&WATER_LENS_RAIN).bind_resource(|l: &mut WaterLensSettings, v| l.rain.enabled = v);
    app.register_tunables(sf_water::lens_rain::TUNABLES);
    weather_pick::add(&mut app, &ws, weather_pick::of_kit(&kit).expect("the panel has a weather row"));
    app.insert_resource(ActiveKit { scene: "level-screen-rain".into(), kit });
    crate::lens_rain::add(&mut app);
    app.insert_resource(ActiveLevel(LevelSetup {
        level: level.clone(),
        worldspace: ws.clone(),
        actors: Arc::from(Vec::new()),
        placed: Vec::new(),
        solids: Vec::new(),
        texture_lab: None,
        rock_lab: None,
        camera: String::new(),
    }));
    app.world_mut().run_system_cached(spawn).expect("the objects stand");
    let mut physics = app.world_mut().resource_mut::<Physics>();
    physics.worlds.set_active(Some(ws));
    physics.worlds.active_world_mut().expect("the level's bodies").refresh_queries();
    let eye = app.world_mut().spawn((Camera3d::default(), ExteriorCamera, Transform::default())).id();
    let mut rain = Rain { app, level, eye, lens: LensWetness::default() };
    rain.go("yard");
    rain
}

impl Rain {
    /// The eye at one of the level's cameras.
    fn go(&mut self, camera: &str) {
        let at = self.level.cameras.iter().find(|c| c.name == camera).unwrap_or_else(|| panic!("no camera {camera}"));
        let to = Transform::from_translation(at.eye).looking_at(at.target, Vec3::Y);
        self.app.world_mut().entity_mut(self.eye).insert((to, GlobalTransform::from(to)));
    }

    fn pick(&mut self, label: &str) {
        let i = self.app.world().resource::<WeatherPick>().options.iter().position(|o| o.0 == label).expect(label);
        press(self.app.world_mut(), "weather", Some(KitValue::Index(i))).expect("the panel picks the weather");
        assert_eq!(self.app.world().resource::<WeatherPick>().now, i, "{label}");
    }

    /// How wet the lens is after `seconds`, stepped as the renderer's camera steps it.
    fn after(&mut self, seconds: f32) -> f32 {
        let mut left = seconds;
        while left > 0.0 {
            self.app.update();
            let world = self.app.world();
            let forward = world.get::<GlobalTransform>(self.eye).unwrap().forward().as_vec3();
            self.lens.step_rain(&world.resource::<WaterLensSky>().0, forward, STEP_S, &LensSettings::default(), &world.resource::<WaterLensSettings>().rain);
            left -= STEP_S;
        }
        self.lens.rain
    }

    fn open(&self) -> f32 {
        self.app.world().resource::<WaterLensSky>().0.open
    }
}

#[test]
fn the_storm_wets_the_screen_in_the_yard_and_the_porch_dries_it() {
    let mut rain = stand();
    rain.pick("Thunderstorm");
    assert!(rain.after(2.0) <= 0.0, "off in the game");
    assert_eq!(*rain.app.world().resource::<WaterLensSky>(), WaterLensSky::default(), "and nobody is told of the rain");

    press(rain.app.world_mut(), "on", Some(KitValue::Bool(true))).unwrap();
    let yard = rain.after(20.0);
    assert!(yard > 0.0 && rain.open() >= 1.0, "{yard} in the yard");
    rain.go("looking up");
    let up = rain.after(20.0);
    assert!(up > yard, "{up} looking up, {yard} ahead");

    // Under the porch and on the tower: a roof over all of the eye, and none.
    rain.go("under the porch");
    assert!(rain.after(30.0) <= 0.0 && rain.open() <= 0.0, "dry under the porch");
    rain.go("tower, looking down");
    let down = rain.after(20.0);
    assert!(rain.open() >= 1.0 && down < yard, "{down} looking down, {yard} ahead");
}

#[test]
fn a_drizzle_and_an_aimed_bow_leave_the_screen_dry() {
    let mut rain = stand();
    press(rain.app.world_mut(), "on", Some(KitValue::Bool(true))).unwrap();
    rain.pick("Drizzle");
    assert!(rain.after(5.0) <= 0.0, "a drizzle");
    rain.pick("Thunderstorm");
    assert!(rain.after(20.0) > 0.0);
    rain.app.world_mut().resource_mut::<PlayerAim>().stage = sf_camera::AimStage::Aim;
    assert!(rain.after(2.0) <= 0.0, "gone while the bow is aimed");
    rain.app.world_mut().resource_mut::<PlayerAim>().stage = sf_camera::AimStage::Off;
    assert!(rain.after(20.0) > 0.0, "and back after it");
}

#[test]
fn the_panel_binds() {
    let rain = stand();
    let world = rain.app.world();
    let (kit, tunables, actions) = (&world.resource::<ActiveKit>().kit, world.resource::<Tunables>(), world.resource::<KitActions>());
    kit.check_bindings(|n| tunables.id(n).is_some(), |a| a == "camera-go" || actions.has(a)).expect("every row binds something that exists");
}
