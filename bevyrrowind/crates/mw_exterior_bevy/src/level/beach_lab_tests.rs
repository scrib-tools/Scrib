//! What the owner's WA-41 check asks is there (CONTRIBUTING "A check is proven reachable first"): the beach lab declares a sea,
//! its shore is worked out from the lab's land as the game does it (`level::sea_of`), the water query answers sea with a
//! swell offshore, an open shore at the beach and dry sand above the waterline, and the panel binds the game.

use std::sync::Arc;

use bevy::math::{DVec2, IVec3, Vec3};
use sf_coords::WorldPos;
use sf_scenekit_bevy::sf_scenekit::Kit;
use mw_environment_bevy::water::{SeaPlace, sea_parts, shore_settings};
use sf_water::{Cascades, ShoreField, ShoreWaves, WaterKind, WaterQuery, WaterWorld, WaveTwin, WorldspaceWater, TWIN_RESOLUTION};

const LEVEL: &str = "beach-lab";

#[test]
#[allow(clippy::cast_possible_truncation)]
fn the_beach_labs_sea_has_a_swell_an_open_shore_and_dry_sand() {
    let level = Arc::new(crate::level::find(LEVEL).expect("the lab parses and validates").1);
    let id = crate::level::worldspace(LEVEL);
    let (sea, mask) = crate::level::sea_of(&level, &id).expect("the lab has a sea");
    assert_eq!((sea.worldspace.clone(), sea.level, sea.wind.toward), (id.clone(), 0.0, Vec3::X.truncate()));
    let mask = mask.expect("the lab's land gives the shore");
    // As `mw_environment_bevy::water::add` builds the sea: the game's ocean body, its spectrum at the level's wind, the shore.
    let (params, bodies) = sea_parts(&SeaPlace { worldspace: id.clone(), level: sea.level }, sea.wind);
    let cascades = Cascades::default();
    let settings = shore_settings();
    let field = ShoreField::bake(&mask, settings);
    println!("shore {}x{} at {} m: {:?}", field.width, field.height, field.texel, field.stats);
    let mut water = WorldspaceWater::new(bodies);
    water.set_waves(Some(WaveTwin::new(&params, &cascades, mw_environment_bevy::water::SEED, 1, TWIN_RESOLUTION)));
    water.set_shore_waves(Some(ShoreWaves::new(&params, &cascades, &settings)));
    water.set_shore(Some(Arc::new(field)));
    water.set_bed(Some(Arc::new(sf_water_host_bevy::level::LandBed(level.clone()))));
    let mut world = WaterWorld::new();
    world.insert(id.clone(), water);
    let at = |x: f32, z: f32| WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, z));
    // Offshore (40 m in from the open edge, 15 m deep): sea, and its height moves with the swell.
    let heights: Vec<f64> = (0..40)
        .map(|k| {
            world.step(f64::from(k) * 0.5);
            let s = world.sample(&id, at(-110.0, 0.0)).expect("sea offshore");
            assert_eq!(s.kind, WaterKind::Ocean);
            assert!(s.depth > 8.0, "deep offshore: {}", s.depth);
            s.height
        })
        .collect();
    let (lo, hi) = heights.iter().fold((f64::MAX, f64::MIN), |(a, b), h| (a.min(*h), b.max(*h)));
    println!("offshore surface over 20 s: {lo:.2} .. {hi:.2} m");
    assert!(hi - lo > 0.2, "a swell offshore: {lo:.2} .. {hi:.2}");
    // In the shallows before the beach: open to the sea.
    let shore = world.get(&id).and_then(WorldspaceWater::shore).expect("the shore");
    for (x, z) in [(-20.0, 0.0), (-10.0, 30.0), (-30.0, -40.0)] {
        let (d, open) = shore.sample(x, z);
        assert!(d > 0.0 && open > 0.5, "({x}, {z}): {d:.1} m from the shore, openness {open:.2}");
    }
    // Above the waterline: dry sand, no water.
    let land = level.land.as_ref().expect("a land");
    for x in [8.0, 20.0, 40.0] {
        assert!(land.ground(DVec2::new(x, 10.0)).is_some_and(|g| g > 0.3), "sand above the sea at x {x}");
        assert!(world.sample(&id, at(x as f32, 10.0)).is_none(), "dry at x {x}");
    }
    for camera in ["beach", "surf", "headland", "overview"] {
        assert!(level.cameras.iter().any(|c| c.name == camera), "no camera {camera}");
    }
}

#[test]
fn the_beach_labs_panel_binds_the_game() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/beach-lab.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    assert!(kit.tunables().any(|n| n == "water.sea_wind_mps"), "the swell row");
    assert_eq!(kit.tunables().filter(|n| n.starts_with("water.foam.")).count(), 21, "the foam rows");
    // S3: the shore's panel rows (the toggle adds/removes the simulated shore live).
    for name in ["shore.enabled", "shore.audio", "shore.sand", "shore.swell.height", "shore.swell.period", "shore.swell.angle", "shore.foam.gain", "shore.foam.life"] {
        assert!(kit.tunables().any(|n| n == name), "{name} row");
    }
    // FO-3: RayEngine's foam against the picture cut, live, with its size, roll and roughness.
    for name in ["water.foam.style", "water.foam.bubble_m", "water.foam.whitewater_m", "water.foam.cover_roughness"] {
        assert!(kit.tunables().any(|n| n == name), "{name} row");
    }
    assert!(kit.quick_keys().is_empty());
    assert!(mw_base::GAME.text("scenes.ron").contains("level: \"beach-lab\""));
    // The shore's tunables are in the game catalog (and the level builds its square from them).
    let mut store = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    let settings = sf_shore::ShoreSettings::read(&mut store).expect("shore tunables read");
    assert!(settings.enabled && settings.cells == 1536, "{settings:?}");
    for d in sf_shore::TUNABLES {
        assert!(store.id(d.name()).is_some(), "{} is not in the game's catalog", d.name());
    }
}

/// S3 reachability: the beach lab's shore square builds from its own land and objects and the solver's tunables
/// drive it (the cells tunable picks the resolution; an override changes the setup).
#[test]
fn the_beach_labs_shore_is_reachable_from_its_level() {
    let level = crate::level::find(LEVEL).expect("the lab parses and validates").1;
    assert!(level.shore.is_some(), "beach-lab declares its shore");
    let mut store = sf_tunables_bevy::sf_tunables::Tunables::default();
    let base = sf_shore::ShoreSettings::read(&mut store).expect("registers");
    let setup = crate::level::shore::setup_of(&level, base.cells).expect("the lab builds its shore");
    assert_eq!(setup.cells, 1536, "High preset cells");
    assert!((setup.frame.at - bevy::math::Vec2::new(-12.0, 46.0)).length() < 1e-4);
    assert!(setup.placement.shelf > 1.0 && setup.placement.far > setup.placement.shelf, "{:?}", setup.placement);
    assert!(setup.bed.iter().all(|h| h.is_finite()));
    assert_eq!(setup.solids.pixels.len(), 1536 * 1536 * 4);
    // S4a: the sand grid follows Swash's quality table from the water cells (High: water 1536, sand 2048) and its
    // scene and fixed body maps are baked at the sand grid: the pier posts stand in the sand.
    assert_eq!(setup.sand_cells, 2048);
    assert_eq!(setup.sand_scene.len(), 2 * 2048 * 2048);
    assert_eq!(setup.sand_under.len(), 2048 * 2048);
    assert!(setup.sand_scene.iter().all(|v| v.is_finite()));
    assert!(setup.sand_under.iter().any(|&v| v != sf_shore::solids::f16_bits(sf_shore::sand::EMPTY_BODY)), "the pier posts are in the body map");
    // The resolution override reaches the setup: Low (768 cells) halves it, and the sand grid drops to 1024.
    let id = store.id_of(&sf_shore::tunables::CELLS).expect("registered");
    store.write(id, 768, sf_tunables_bevy::sf_tunables::SetBy::User).expect("in range");
    let low = sf_shore::ShoreSettings::read(&mut store).expect("reads");
    let low_setup = crate::level::shore::setup_of(&level, low.cells).expect("builds");
    assert_eq!(low_setup.cells, 768);
    assert_eq!(low_setup.sand_cells, 1024);
}
