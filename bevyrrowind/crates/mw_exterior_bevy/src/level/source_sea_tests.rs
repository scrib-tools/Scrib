//! What WA-50 asks is there: the river of `source-sea` rests as one water from its spring to the sea, runs quick over the
//! rapids and slow in their pools, falls once, and is deep enough to dive under the fall and in the sea.

use std::sync::Arc;
use std::time::Duration;

use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use mw_environment_bevy::water::Water;
use mw_environment_bevy::water_network::{NetworkStatus, WaterNetworks};
use sf_coords::WorldPos;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_water::{WaterQuery, WaterWorld};
use sf_world_bevy::WorldspaceRegistry;

const LEVEL: &str = "source-sea";

fn status(app: &App) -> &NetworkStatus {
    app.world().resource::<WaterNetworks>().iter().next().expect("a water").1
}

#[test]
fn the_river_rests_from_its_spring_to_the_sea() {
    let level = Arc::new(crate::level::find(LEVEL).expect("the level parses").1);
    let ws = crate::level::worldspace(LEVEL);
    let dir = tempfile::tempdir().expect("a folder");
    let store = sf_bake::Store::open(dir.path()).expect("a store");
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), sf_tunables_bevy::TunablesPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_resource::<WorldspaceRegistry>()
        .insert_resource(Water { world: WaterWorld::new(), time: 0.0 });
    crate::level::land::add(&mut app, &level, &ws, &store);
    WorldspaceRegistry::ensure_in(app.world_mut(), &ws);
    app.update();
    let mut frames = 0;
    while status(&app).rest.is_none() {
        app.update();
        std::thread::sleep(Duration::from_millis(20));
        frames += 1;
        assert!(frames < 60_000 && status(&app).failed.is_none(), "{:?}", status(&app).failed);
    }
    let solved = status(&app).clone();
    let rest = solved.rest.expect("at rest");
    let out: f64 = rest.outflow.iter().sum();
    println!("SOURCE-SEA {:.1} s, {} cells, {} steps, settled {}, in {:.2} out {out:.2}, worst {:?}", solved.seconds, solved.cells, rest.steps, rest.settled, rest.inflow, rest.worst.first());

    let water = &app.world().resource::<Water>().world;
    let at = |x: f64, z: f64| water.sample(&ws, WorldPos::from_f64(DVec3::new(x, 0.0, z)));
    // The wettest place across the river, every two metres down it.
    let land = level.land.as_ref().expect("a land");
    let mut gaps = Vec::new();
    let mut highest = f64::INFINITY;
    let mut fastest: f32 = 0.0;
    for i in 0..104_u32 {
        let x = 214.0 - 2.0 * f64::from(i);
        let deepest = (-16..=16).filter_map(|z| at(x, f64::from(z) * 0.75)).max_by(|a, b| a.depth.total_cmp(&b.depth));
        let Some(s) = deepest else {
            gaps.push(x);
            continue;
        };
        println!("  x {x:5.0} level {:6.2} depth {:.2} speed {:.2}", s.height, s.depth, s.velocity.length());
        assert!(s.height < highest + 0.6, "x {x}: the river climbs from {highest} to {}", s.height);
        highest = highest.min(s.height);
        if (148.0..194.0).contains(&x) {
            fastest = fastest.max(s.velocity.length());
        }
    }
    let networks = app.world().resource::<WaterNetworks>();
    let falls = &networks.falls(networks.iter().next().expect("a water").0).expect("at rest").falls;
    for f in falls {
        println!("  fall {:.2} m3/s, {:.2} m down at {:.1}", f.discharge, f.drop, f.lip[0].at);
    }
    assert!(gaps.is_empty(), "dry across the river at {gaps:?}");
    assert!(rest.settled && (out - rest.inflow).abs() <= 0.05 * rest.inflow, "settled {}, in {} out {out}", rest.settled, rest.inflow);
    assert!(fastest > 1.0, "the rapids run: {fastest}");
    assert!((falls.iter().map(|f| f.discharge).sum::<f64>() - 3.0).abs() < 0.1 && falls.iter().all(|f| f.drop > 6.0), "the whole river falls once");
    let pool = (106..118).filter_map(|x| at(f64::from(x), 0.0)).map(|s| s.depth).fold(0.0_f32, f32::max);
    assert!(pool > 2.5, "deep enough to dive under the fall: {pool}");
    assert!(land.ground(DVec2::new(-110.0, 0.0)).is_some_and(|h| h < -12.0), "and in the sea");
    assert!(land.rocks.len() > 30, "the rapids have stones: {}", land.rocks.len());
}

#[test]
fn the_scene_its_panel_and_its_shore_are_there() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/source-sea.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    for name in kit.tunables() {
        assert!(catalog.id(name).is_some(), "{name} is not in the game's catalog");
    }
    assert!(kit.quick_keys().is_empty() && kit.["WA-50", "WA-51"].iter().all(|id| kit.checks.iter().any(|c| c.id == *id)));
    assert!(mw_base::GAME.text("scenes.ron").contains("level: \"source-sea\""));
    let level = crate::level::find(LEVEL).expect("the level parses").1;
    let setup = crate::level::shore::setup_of(&level, 64).expect("the shore builds");
    assert!((setup.frame.ez - Vec2::X).length() < 1e-4 && setup.placement.shelf > 0.2, "{:?}", setup.placement);
    let land = level.land.as_ref().expect("a land");
    for spawn in &level.spawns {
        let ground = land.ground(DVec2::new(f64::from(spawn.at.x), f64::from(spawn.at.z))).expect("on the land");
        println!("{} stands {:.2} over the ground", spawn.name, f64::from(spawn.at.y) - ground);
        assert!((0.0..1.0).contains(&(f64::from(spawn.at.y) - ground)), "{}: {} over {ground}", spawn.name, spawn.at.y);
    }
}

/// What the shipped record asks for under water exists, says so, and ends by itself where nobody stops it.
#[test]
fn the_shipped_effects_under_water_are_in_water() {
    use sf_fx_bevy::sf_fx::{SpeedStep, WaterFx};
    let library = super::effects::tests::library("");
    let db = mw_mods::base_record_db();
    let below = WaterFx::of(&db).and_then(|fx| fx.below.clone()).expect("something is to be seen under water");
    let of = |steps: &[SpeedStep]| steps.iter().map(|s| s.effect.clone()).collect::<Vec<_>>();
    let (breath, plunge, trail, plume) = (below.breath.expect("breath"), below.plunge.expect("a plunge"), below.trail.expect("a trail"), below.plume.expect("a plume"));
    let ending = [vec![breath.effect], of(&plunge.steps), of(&trail.steps)].concat();
    let streams = [below.drift.iter().map(|d| d.effect.clone()).collect(), of(&plume.steps)].concat();
    assert!(ending.len() >= 3 && streams.len() >= 3);
    for (ids, ends) in [(ending, true), (streams, false)] {
        for id in ids {
            let effect = library.get(&id).unwrap_or_else(|| panic!("no effect {id:?}"));
            assert!(effect.below() && effect.ends() == ends, "{id:?}");
        }
    }
}
