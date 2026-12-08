//! A test level as the game runs it, for headless reachability tests (CONTRIBUTING "A check is proven reachable first"): over
//! the real install, the game's own mods and the last bake, the level built by `level::add` in the game's streaming, its NPCs
//! dressed by the character plugin, moved by `walkers::add` on the level's physics and navmesh, the weather evaluated by its
//! plugin, the keys pressed through the kit. No window and no GPU.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::time::TimeUpdateStrategy;
use mw_game_core::exterior::ExteriorCamera;
use mw_weather::WeatherType;
use sf_app_bevy::{AppPhase, AppPhasePlugin};
use sf_controller_bevy::{Dormant, Mover};
use sf_coords::WorldPos;
use sf_scenekit_bevy::{ScenekitPlugin, press};
use sf_sky_bevy::{GameClock, SkyConfig, SkySystems};
use sf_sky_bevy::sf_ids::GameInstant;
use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_weather_bevy::sf_precip_bevy::Precip;
use sf_weather_bevy::{WeatherPlugin, WeatherSystems, WorldWeatherMap};
use sf_world::{IndexedPlacement, MemoryIndex, PlacementClass};
use sf_world_bevy::big_space::prelude::FloatingOrigin;
use sf_world_bevy::{
    ActiveWorldspace, PlacementSpawner, PlacementSpawners, SpawnCx, Streaming, StreamingAnchor, StreamingConfig, WorldIndexSource,
    WorldStreamingPlugin, WorldspaceRegistry, to_grid,
};

use super::LevelSetup;
use super::actors::{self, LevelActor};

/// Updates a second.
pub const HZ: u32 = 60;

/// The models of lights and things are not what is tested (their bodies come with the physics hook).
struct Nothing;

impl PlacementSpawner for Nothing {
    fn spawn(&self, _: &mut World, _: &SpawnCx<'_>, _: &IndexedPlacement) -> u32 {
        0
    }
    fn needs_model(&self, _: &IndexedPlacement) -> bool {
        false
    }
}

/// The running level.
pub struct LiveLevel {
    pub app: App,
    /// Per level actor its spawn's name.
    pub spots: Vec<String>,
}

/// The game's files and records, its mods too. Not `mw_boot_bevy::load`: that keeps this machine's profile for the whole
/// process, and the menu tests beside this one would run on its key bindings.
pub fn content(install: &mw_install::MorrowindInstall) -> (Arc<sf_vfs::Vfs>, Arc<sf_records::RecordDb>) {
    let loaded = mw_boot_bevy::mods::open(install, true).expect("the game's mods").load(&sf_script_bevy::sf_script::API_VERSION);
    (loaded.vfs, Arc::new(loaded.records))
}

impl LiveLevel {
    /// Opens built-in level `name` seen from `camera`, with `tunables` set as a scene's `--set` does, and runs it until every NPC
    /// moves. `None`: no install or no bake.
    #[allow(clippy::too_many_lines)] // one linear app setup, as the game's
    pub fn open(name: &str, camera: &str, tunables: &[(&str, &str)]) -> Option<Self> {
        let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return None;
        };
        let store = mw_bake::default_cache_root().and_then(|root| sf_bake::Store::open(root).ok())?;
        let Ok(manifest) = store.load_manifest(&mw_bake::profile_name(&install)) else {
            eprintln!("no bake for this install (run `bevyrrowind bake`); skipping");
            return None;
        };
        let (vfs, db) = content(&install);
        let (_, level) = crate::level::find(name).expect("the level");
        let ws = crate::level::worldspace(name);
        let eye = level.cameras[0].eye.as_dvec3();

        let mut app = App::new();
        let render = RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(WgpuSettings { backends: None, ..WgpuSettings::default() })), ..RenderPlugin::default() };
        let window = WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..WindowPlugin::default() };
        app.add_plugins(DefaultPlugins.set(render).set(window).disable::<bevy::winit::WinitPlugin>().disable::<TransformPlugin>().disable::<bevy::log::LogPlugin>());
        // What the drawn game's sky, terrain, doors, scripts and lights bring. Bevy's own error handler stays: a system that
        // lacks a resource fails the test, none is skipped.
        app.init_resource::<SkyConfig>()
            .init_resource::<sf_terrain_bevy::TerrainHeightsMap>()
            .init_resource::<mw_doors_bevy::Environments>()
            .init_resource::<sf_script_bevy::ScriptPlacements>()
            .init_resource::<mw_assets::LightCalibration>()
            .add_systems(FixedUpdate, (|time: Res<Time<Fixed>>, mut clock: ResMut<GameClock>| clock.advance(time.delta())).in_set(SkySystems::Clock));
        app.add_plugins((TunablesPlugin, AppPhasePlugin { after_boot: AppPhase::Loading }, ScenekitPlugin));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1) / HZ))
            .insert_resource(Time::<Fixed>::from_hz(f64::from(HZ)))
            .insert_resource(GameClock::new(GameInstant((24 + 12) * MS_PER_HOUR), 30.0))
            .insert_resource(ActiveWorldspace(Some(ws.clone())))
            .insert_resource(WorldIndexSource(Arc::new(MemoryIndex::new())))
            .add_plugins(WorldStreamingPlugin { config: StreamingConfig::default() });
        let mut spawners = PlacementSpawners::default();
        spawners.set(PlacementClass::Light, Arc::new(Nothing));
        spawners.set(PlacementClass::Dynamic, Arc::new(Nothing));
        app.insert_resource(spawners);

        // As `exterior::run`.
        mw_actors_bevy::actors::add(&mut app, db.clone(), vfs.clone(), store.clone(), manifest.clone(), mw_physics::ClothMode::Authored);
        crate::ai_ambient::add(&mut app, &db, Some(&vfs));
        crate::ai_schedules::add(&mut app, &db);
        crate::ai_places::add(&mut app, &db);
        mw_walkers_bevy::walkers::add(&mut app, db.clone(), store.clone(), manifest.clone(), true);
        mw_walkers_bevy::nav::add(&mut app, store.clone(), Arc::new(manifest.clone()));
        mw_walkers_bevy::physics::add(&mut app, store.clone(), manifest.clone(), false, Some(db.clone()));
        let weather = mw_environment_bevy::weather::WeatherSetup::build(&db, eye, 36.0, Some(&WeatherType::Clear.preset_id()), 7);
        let raster = weather.raster().expect("the regions' raster");
        app.add_plugins(WeatherPlugin { book: weather.book, state: weather.state })
            .init_resource::<sf_terrain_bevy::TerrainOrigin>()
            .init_resource::<Precip>()
            .insert_resource(WorldWeatherMap::new(raster))
            .add_systems(Update, crate::exterior::weather_site.before(WeatherSystems::Evaluate));
        let placed = actors::resolve_placed(&level, &db);
        let setup = LevelSetup {
            actors: actors::resolve(&level, &db).into(),
            solids: crate::level::nav::solids(&placed, &store, &manifest),
            placed,
            level: Arc::new(level),
            worldspace: ws.clone(),
            texture_lab: None,
            rock_lab: None,
            camera: camera.into(),
        };
        let spots = setup.actors.iter().map(|a| a.def.spawn.clone()).collect();
        let lab = crate::level::ai_lab::LabParts::of(&setup);
        crate::level::add(&mut app, setup, &store);
        if let Some(lab) = &lab {
            crate::level::ai_lab::wire(app.world_mut(), &db, &vfs, lab);
        }
        mw_interaction_bevy::add(&mut app, &store, &manifest);
        mw_interaction_bevy::light::insert_records(&mut app, &db);
        mw_interaction_bevy::data::insert_records(&mut app, &db);

        app.finish();
        app.cleanup();
        let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws).root;
        let at = || to_grid(WorldPos::from_f64(eye));
        app.world_mut().spawn((at(), ExteriorCamera, StreamingAnchor::visual(), FloatingOrigin, ChildOf(root)));
        app.world_mut().spawn((at(), StreamingAnchor::gameplay(), ChildOf(root)));
        app.update();
        for (id, value) in tunables {
            app.world_mut().write_message(SetTunable::new(*id, *value, SetBy::Console));
        }
        let mut live = Self { app, spots };
        // The streaming and the bodies come in real time.
        for _ in 0..10_000 {
            live.app.update();
            if live.app.world().resource::<Streaming>().is_idle() && live.awake().len() == live.spots.len() {
                return Some(live);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let world = live.app.world_mut();
        let counts = (world.query::<&LevelActor>().iter(world).count(), world.query::<(&LevelActor, &Mover)>().iter(world).count());
        panic!("the level never came in: {} of {} NPCs awake; (spawned, with a mover) {counts:?}", live.awake().len(), live.spots.len());
    }

    /// The NPCs that move, by their spawn's name.
    pub fn awake(&mut self) -> BTreeMap<String, Entity> {
        let world = self.app.world_mut();
        let mut q = world.query_filtered::<(Entity, &LevelActor), (With<Mover>, Without<Dormant>)>();
        q.iter(world).map(|(e, a)| (self.spots[a.index].clone(), e)).collect()
    }

    /// Presses a kit row, and runs the second it takes to reach the world. What the toast says.
    pub fn press(&mut self, row: &str) -> String {
        let said = press(self.app.world_mut(), row, None).unwrap_or_else(|e| panic!("{row}: {e}"));
        println!("{said}");
        // The press reaches the weather, the keys and the bodies.
        for _ in 0..HZ {
            self.app.update();
        }
        said
    }
}
