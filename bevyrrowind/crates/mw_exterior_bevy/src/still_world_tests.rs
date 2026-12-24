//! What the whole game does while nothing happens: `exterior::build` over a made-up level and made-up records, no window,
//! no GPU, no install, every system watched for a hundred frames of one fixed step each (`sf_diag_bevy::still`).
//!
//! `cargo test -p mw_exterior_bevy --features bevy/debug --lib still_world -- --ignored --nocapture`, with
//! `STILL_CRATE=<crate>` for the systems behind that crate's numbers.
//!
//! Left out: the render world, models, clips and the navmesh (nothing is baked), and so what people do with a body.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use bevy::ecs::error::FallbackErrorHandler;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use mw_assets::LightCalibration;
use mw_devtools_bevy::perf::{Perf, PerfFlags};
use mw_environment_bevy::render::RenderSettings;
use mw_game_core::exterior::Quality;
use mw_rpg_bevy::effects::test_records::{NPC, spell_db};
use sf_app_bevy::AppPhase;
use sf_bake::{Manifest, ProductKey, Store};
use sf_diag_bevy::still::Still;

use crate::exterior::{ExteriorOptions, IniQuestions, build};
use crate::level::{LevelSetup, actors, worldspace};

const FRAMES: u32 = 100;
const SETTLE: u32 = 300;
const PEOPLE: usize = 20;

/// Flat ground with [`PEOPLE`] standing on it.
fn level() -> sf_level::Level {
    use std::fmt::Write as _;
    let (mut spawns, mut people) = (String::new(), String::new());
    for i in 0..PEOPLE {
        let _ = write!(spawns, "(name: \"p{i}\", at: ({}.0, 0.0, {}.0)),", (i % 5) * 3, (i / 5) * 3 + 4);
        let _ = write!(people, "(id: \"{NPC}\", spawn: \"p{i}\", ai: true),");
    }
    let text = format!(
        "(name: \"still\", description: \"flat ground and people\", hour: Some(12.0), land_draw: Terrain, land: Some((size: (128.0, 128.0), height: 0.0, cell: 2.0, ground_layer: Some(\"made-up ground\"))),
          cameras: [(name: \"start\", eye: (0.0, 2.0, -4.0), target: (0.0, 1.0, 4.0))],
          spawns: [(name: \"start\", at: (0.0, 0.0, -4.0)),{spawns}],
          objects: [(name: \"floor\", shape: Ground(size: (60.0, 60.0)))], actors: [{people}])"
    );
    sf_level::Level::parse(&text).expect("the made-up level")
}

fn options(store: Store) -> ExteriorOptions {
    let db = spell_db(&[("rat", 20)]);
    let mut manifest = Manifest::default();
    let nothing = store.put(&[], false).expect("an empty product");
    manifest.products.insert(ProductKey::new(sf_world::bake::DIR_STEP, mw_world::ids::exterior().as_str()), nothing);
    let level = level();
    let (ws, people) = (worldspace(&level.name), actors::resolve(&level, &db));
    assert_eq!(people.len(), PEOPLE);
    let eye = DVec3::new(0.0, 2.0, -4.0);
    let setup = LevelSetup {
        level: Arc::new(level),
        worldspace: ws.clone(),
        actors: people.into(),
        placed: Vec::new(),
        solids: Vec::new(),
        texture_lab: None,
        rock_lab: None,
        camera: "start".into(),
    };
    ExteriorOptions {
        title: "still".into(),
        prepare_again: false,
        questions: IniQuestions::default(),
        eye,
        target: DVec3::new(0.0, 1.0, 4.0),
        screenshot: None,
        screenshot_anyway: false,
        settle: 0.0,
        store,
        manifest,
        lod_tint: false,
        scene: false,
        terrain_lod: false,
        wireframe: false,
        rings: false,
        physics_debug: false,
        near_ring: None,
        far_ring: None,
        no_lights: false,
        far_tint: false,
        prepass: false,
        mute: true,
        hour: 12.0,
        day: 1.0,
        sun_size: None,
        clouds: None,
        haze: None,
        dust: None,
        fog: None,
        weather: Some(mw_environment_bevy::weather::WeatherSetup::build(&db, eye, 36.0, None, 0)),
        quality: Quality::Medium,
        quality_set: true,
        menu_graphics: false,
        prepare_again: false,
        questions: crate::exterior::IniQuestions::default(),
        texture_cap: None,
        perf: Perf::new(&PerfFlags::default(), None, false, BTreeMap::new(), |_| {}).expect("no flags"),
        lights: HashMap::new(),
        calibration: LightCalibration::default(),
        render: RenderSettings::new(false, None, true, Quality::Medium).expect("raster"),
        world: mw_doors_bevy::WorldLinks::build(&db),
        use_door: 0,
        activate: 0,
        open_ui: None,
        actors: Some(db.clone()),
        anim_hot: None,
        bodies: sf_character_bevy::SmoothBodies::default(),
        cloth: mw_physics::ClothMode::default(),
        worldspace: ws,
        water: mw_environment_bevy::water::WaterInputs::build(&db),
        level: Some(setup),
        worldgen: None,
        start_in_main_menu: false,
        movies: crate::main_menu::MenuMovies::from_ini(|_| None),
        day_cycle: mw_actors::held::DayCycle::default(),
    }
}

#[test]
#[ignore = "measurement: systems per schedule and crate, and how many ran and changed nothing in 100 still frames"]
fn still_world() {
    let dir = tempfile::tempdir().unwrap();
    let base = sf_vfs::DirSource::scan("base", concat!(env!("CARGO_MANIFEST_DIR"), "/../../base")).expect("the game's base folder");
    let framework = sf_vfs::DirSource::scan("framework", concat!(env!("CARGO_MANIFEST_DIR"), "/../../../superfargoth/base")).expect("the framework's");
    let vfs = Arc::new(sf_vfs::Vfs::builder().mount(framework).mount(base).build());
    let mut app = build(vfs, options(Store::open(dir.path()).unwrap()), true).expect("the game builds");
    // What needs a GPU or a window fails quietly here; the table counts it.
    app.insert_resource(FallbackErrorHandler(|_, _| {}));
    let step = app.world().resource::<Time<Fixed>>().timestep();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(step));
    app.finish();
    app.cleanup();
    let still = Still::watch(&mut app);
    app.insert_resource(mw_game_core::exterior::Settled);
    // No model, clip or pipeline ever comes here: the loading screen does not wait for them.
    let mut gate = app.world_mut().resource_mut::<sf_world_bevy::RevealGate>();
    (gate.max_secs, gate.gates_max_secs, gate.precompile_max_secs) = (0.0, 0.0, 0.0);
    let in_game = |app: &App| *app.world().resource::<State<AppPhase>>().get() == AppPhase::InGame;
    for _ in 0..2000 {
        if in_game(&app) {
            break;
        }
        app.update();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(in_game(&app), "a loading screen is not the game");
    // The arrival's own work is done.
    for _ in 0..SETTLE {
        app.update();
    }
    let world = app.world_mut();
    let people = world.query::<&sf_character_bevy::CharacterPlacement>().iter(world).count();
    println!("phase {:?}, {people} people, {} entities", world.resource::<State<AppPhase>>().get(), world.entities().count_spawned());
    still.start();
    let began = std::time::Instant::now();
    for _ in 0..FRAMES {
        app.update();
    }
    println!("{FRAMES} watched frames in {:.1?}\n\n{}", began.elapsed(), still.report().table(FRAMES));
    if let Ok(krate) = std::env::var("STILL_CRATE") {
        println!("{}", still.report().details(FRAMES, &krate));
    }
}
