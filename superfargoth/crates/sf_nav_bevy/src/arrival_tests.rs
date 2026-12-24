//! A cover waits for the navmesh tiles near the arrival, and never for long (nav.md "Waiting at an
//! arrival"). The strip, the bake with holes and the builder that waits for a test are
//! [`crate::rebuild_tests`]'; the cover is a small client of the real [`RevealGate`], and in the last
//! test the real fade of a travel. The clock moves a sixtieth of a second per frame, whatever the
//! machine does.

use std::sync::Arc;
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::asset::{AssetApp, AssetPlugin};
use bevy::image::Image;
use bevy::mesh::MeshPlugin;
use bevy::pbr::StandardMaterial;
use bevy::time::TimeUpdateStrategy;
use bevy::transform::components::Transform;
use glam::Quat;
use sf_console_bevy::ConsolePlugin;
use sf_coords::WorldPos;
use sf_nav::TileState;
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_world::{IndexParams, MemoryIndex, WorldIndex};
use sf_world_bevy::{
    ActiveWorldspace, FadeTransition, PlayerPlace, RevealAsk, RevealCheck, RevealGate, RevealHolds, StartTravel, Streaming, StreamingAnchor,
    WorldIndexSource, WorldStreamingPlugin, WorldspaceRegistry, to_grid,
};

use crate::arrival::{ARRIVAL_MAX_WAIT_S, ARRIVAL_WAIT_M, NAV_HOLD, NavArrival};
use crate::corridor_tests::{loc, ws};
use crate::rebuild::{REBUILD_BUSY, REBUILD_ENABLED};
use crate::rebuild_tests::{Bake, Rig, Shop, TILES_X, cfg, layout, resident, state};
use crate::residency::RING_LOAD_M;
use crate::*;

/// A cover that asks the gate each frame until it opens.
#[derive(Resource, Default)]
struct Cover {
    up: bool,
    /// Cells and textures are there.
    read: bool,
    frames: u32,
}

fn cover(mut cover: ResMut<Cover>, mut reveal: RevealCheck) {
    if cover.up {
        cover.frames += 1;
        let ask = RevealAsk { kind: "loading", place: "", focus: None, cells: cover.read, gated: false, give_up: false, precompile: false };
        cover.up = !reveal.step(ask).open;
    }
}

#[test]
fn tiles_are_built_at_the_loading_pace_until_the_cover_opens_also_once_it_gave_up_on_them() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = rig(&bake, &shop, 4.0);
    rig.tune(&REBUILD_BUSY, 1000);
    rig.tune(&ARRIVAL_MAX_WAIT_S, 0.5);
    // Something else keeps the cover up, as the pipelines do.
    rig.app.world_mut().resource_mut::<RevealGate>().max_secs = 1e9;
    rig.app.world_mut().resource_mut::<RevealHolds>().set("other", true);
    for _ in 0..60 {
        rig.frame();
    }
    assert!(is_up(&rig.app) && !holds(&rig.app), "it waits for the other, no longer for tiles");
    shop.set(|d| d.held = [4, 5, 6].into());
    rig.until("the near ones", |app| resident(app) == [0, 1, 2, 3]);
    rig.until("all others at once", |app| app.world().resource::<BakedNavRing>().stats().building == 3);
    assert!(is_up(&rig.app));
    shop.release();
}

/// The app of the builder's tests with a cover, up from the start.
fn rig(bake: &Bake, shop: &Arc<Shop>, at: f32) -> Rig {
    let mut rig = Rig::new(bake, shop, loc(at, 0.0, 4.0));
    rig.app
        .init_resource::<RevealGate>()
        .init_resource::<RevealHolds>()
        .insert_resource(PlayerPlace { location: Some(loc(at, 0.0, 4.0)), cell: None })
        .insert_resource(Cover { up: true, read: true, frames: 0 })
        .add_systems(bevy_app::Update, cover);
    rig
}

fn is_up(app: &App) -> bool {
    app.world().resource::<Cover>().up
}

fn frames(rig: &Rig) -> u32 {
    rig.app.world().resource::<Cover>().frames
}

fn holds(app: &App) -> bool {
    app.world().resource::<RevealHolds>().is_pending(NAV_HOLD)
}

#[test]
fn the_cover_lifts_when_the_near_tiles_are_there_and_not_before() {
    let bake = Bake::of([0]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = rig(&bake, &shop, 4.0);
    // Tile 1 begins 4 m away, tile 2 12 m.
    rig.tune(&ARRIVAL_WAIT_M, 10.0);
    rig.queued(6);
    for _ in 0..60 {
        rig.frame();
    }
    assert!(is_up(&rig.app) && holds(&rig.app));
    shop.set(|d| d.held.remove(&1));
    rig.until("the picture", |app| !is_up(app));
    assert_eq!(state(&rig.app, 1), Some(TileState::Resident));
    assert_eq!(state(&rig.app, 2), Some(TileState::Building), "a far one holds nothing");
    rig.frame();
    rig.frame();
    assert!(!holds(&rig.app) && *rig.app.world().resource::<NavArrival>() == NavArrival::default());
    shop.release();
}

#[test]
fn a_builder_that_never_answers_holds_the_cover_as_long_as_the_tunable_says() {
    for (set, about) in [(None, 300), (Some(1.0), 60)] {
        let bake = Bake::of([0]);
        let shop = bake.shop();
        shop.hold(0..TILES_X);
        let mut rig = rig(&bake, &shop, 4.0);
        if let Some(s) = set {
            rig.tune(&ARRIVAL_MAX_WAIT_S, s);
        }
        // The clock starts once cells and textures are there.
        rig.app.world_mut().resource_mut::<Cover>().read = false;
        for _ in 0..100 {
            rig.frame();
        }
        rig.app.world_mut().resource_mut::<Cover>().read = true;
        rig.until("the picture", |app| !is_up(app));
        let waited = frames(&rig) - 100;
        assert!((about..about + 10).contains(&waited), "{waited} frames at {set:?}");
        // The builds go on, and the next cover waits again.
        assert!(rig.stats().building > 0);
        rig.frame();
        rig.app.insert_resource(Cover { up: true, read: true, frames: 0 });
        for _ in 0..30 {
            rig.frame();
        }
        assert!(is_up(&rig.app) && holds(&rig.app));
        shop.release();
        rig.until("the next picture", |app| !is_up(app));
    }
}

#[test]
fn holes_failures_and_the_worlds_end_hold_nothing() {
    let bake = Bake::of([1]);
    let shop = bake.shop();
    shop.set(|d| {
        d.broken.insert(0);
    });
    let mut rig = rig(&bake, &shop, 4.0);
    // Never by the cap.
    rig.tune(&ARRIVAL_MAX_WAIT_S, 60.0);
    rig.app.world_mut().resource_mut::<RevealGate>().max_secs = 1e9;
    rig.until("the picture", |app| !is_up(app));
    assert_eq!(state(&rig.app, 0), Some(TileState::Failed));
    // Nothing built at all: every missing tile is a hole.
    let mut rig = self::rig(&Bake::of([]), &shop, 4.0);
    rig.tune(&ARRIVAL_MAX_WAIT_S, 60.0);
    rig.tune(&REBUILD_ENABLED, false);
    rig.app.world_mut().resource_mut::<RevealGate>().max_secs = 1e9;
    rig.until("the picture", |app| !is_up(app));
    assert!(resident(&rig.app).is_empty());
}

#[test]
fn tiles_are_built_at_the_loading_pace_while_a_cover_waits_and_no_longer() {
    let bake = Bake::of([]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let mut rig = rig(&bake, &shop, 4.0);
    rig.tune(&REBUILD_BUSY, 1000);
    rig.until("four under way", |app| app.world().resource::<BakedNavRing>().stats().building == 4);
    assert!(is_up(&rig.app));
    rig.until("the cap", |app| !is_up(app));
    for _ in 0..3 {
        rig.frame();
    }
    // The nearest four end; of the others one at a time.
    shop.set(|d| d.held = [4, 5, 6].into());
    rig.until("the near ones", |app| resident(app) == [0, 1, 2, 3]);
    rig.until("the next", |app| app.world().resource::<BakedNavRing>().stats().building == 1);
    for _ in 0..30 {
        rig.frame();
    }
    let s = rig.stats();
    assert_eq!((s.building, s.waiting), (1, 2));
    shop.release();
}

#[test]
fn a_radius_past_the_rings_waits_for_the_ring_only() {
    let bake = Bake::of(0..TILES_X);
    let shop = bake.shop();
    let mut rig = rig(&bake, &shop, 4.0);
    rig.tune(&ARRIVAL_WAIT_M, 4096.0);
    rig.tune(&ARRIVAL_MAX_WAIT_S, 60.0);
    rig.tune(&RING_LOAD_M, 19.0);
    rig.app.world_mut().resource_mut::<RevealGate>().max_secs = 1e9;
    rig.until("the picture", |app| !is_up(app));
    assert_eq!(resident(&rig.app), [0, 1, 2], "within 19 m");
}

#[test]
fn a_zero_never_waits_and_without_a_cover_nothing_runs() {
    for def in [&ARRIVAL_WAIT_M, &ARRIVAL_MAX_WAIT_S] {
        let bake = Bake::of([]);
        let shop = bake.shop();
        shop.hold(0..TILES_X);
        let mut rig = rig(&bake, &shop, 4.0);
        rig.tune(def, 0.0);
        // No rest between two builds: it is measured in real time, which the frames here are not.
        rig.tune(&REBUILD_BUSY, 1000);
        rig.until("the picture", |app| !is_up(app));
        assert!(frames(&rig) < 10, "{} frames", frames(&rig));
        for _ in 0..3 {
            rig.frame();
        }
        rig.queued(7);
        // The hold isn't even spoken of from here on.
        rig.app.insert_resource(RevealHolds::default());
        for _ in 0..30 {
            rig.frame();
        }
        assert!(!rig.app.world().is_resource_changed::<NavArrival>() && !rig.app.world().is_resource_changed::<RevealHolds>());
        // What began under the cover ends; then the usual pace.
        shop.set(|d| d.held = [4, 5, 6].into());
        rig.until("the near ones", |app| resident(app) == [0, 1, 2, 3]);
        rig.until("the next", |app| app.world().resource::<BakedNavRing>().stats().building == 1);
        for _ in 0..30 {
            rig.frame();
        }
        assert_eq!(rig.stats().building, 1, "the usual pace");
        shop.release();
    }
}

/// A door or a save: the fade holds its black for the tiles at the place it goes to, wherever the player was.
#[test]
fn a_fade_waits_for_the_tiles_where_it_goes() {
    let bake = Bake::of([0, 1]);
    let shop = bake.shop();
    shop.hold(0..TILES_X);
    let params = IndexParams::default();
    let mut index = MemoryIndex::new();
    let (pages, stats) = sf_world::build_pages(&params, Vec::new(), &|_| None);
    index.insert(&WorldIndex { directory: sf_world::build_directory(ws(), &params, &pages), pages, stats });
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), MeshPlugin, ConsolePlugin))
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .add_plugins((WorldStreamingPlugin::default(), NavPlugin))
        .add_plugins(NavRingPlugin { store: bake.store(), manifest: bake.manifest.clone(), layout: layout(), live: Some(shop.clone()) })
        .insert_resource(NavMeshes(Box::new(RecastBackend::new(RecastConfig::new(vec![cfg()])).unwrap())))
        .insert_resource(WorldIndexSource(Arc::new(index)))
        .insert_resource(ActiveWorldspace(Some(ws())));
    app.finish();
    app.cleanup();
    let mut rig = Settings(app);
    rig.set(&ARRIVAL_WAIT_M, 2.0);
    rig.set(&ARRIVAL_MAX_WAIT_S, 60.0);
    rig.set(&RING_LOAD_M, 16.0);
    let app = &mut rig.0;
    {
        // Frames go faster than the threads that read: only the tiles decide here.
        let mut fade = app.world_mut().resource_mut::<FadeTransition>();
        (fade.fade_secs, fade.max_hold_secs) = (0.0, 1e9);
        app.world_mut().resource_mut::<RevealGate>().max_secs = 1e9;
    }
    let root = WorldspaceRegistry::ensure_in(app.world_mut(), &ws()).root;
    let (cell, at): (_, Transform) = to_grid(WorldPos::from_f64(glam::DVec3::new(4.0, 0.0, 4.0)));
    let origin = sf_world_bevy::big_space::prelude::FloatingOrigin;
    let player = app.world_mut().spawn((cell, at, StreamingAnchor::gameplay(), origin, ChildOf(root))).id();
    let step = |app: &mut App| {
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    };
    for _ in 0..200 {
        step(app);
    }
    assert!(app.world().resource::<Streaming>().has_directory(&ws()) && resident(app) == [0, 1]);

    app.world_mut().write_message(StartTravel { traveler: player, to: loc(44.0, 0.0, 4.0), rotation: Quat::IDENTITY, reload: false, party: false });
    for _ in 0..500 {
        step(app);
    }
    assert!(app.world().resource::<FadeTransition>().is_holding() && holds(app), "black until tile 5 is there");
    assert!(app.world().resource::<RevealGate>().cpu_ready(), "all else is");
    shop.release();
    for _ in 0..20_000 {
        if !app.world().resource::<FadeTransition>().is_holding() {
            assert_eq!(state(app, 5), Some(TileState::Resident));
            step(app);
            assert!(!holds(app));
            return;
        }
        step(app);
    }
    panic!("the fade never lifted");
}

struct Settings(App);

impl Settings {
    fn set(&mut self, def: &sf_tunables::Def<f32>, value: f32) {
        let mut t = self.0.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
        let id = t.id_of(def).unwrap();
        t.write(id, value, sf_tunables_bevy::SetBy::CommandLine).unwrap();
    }
}
