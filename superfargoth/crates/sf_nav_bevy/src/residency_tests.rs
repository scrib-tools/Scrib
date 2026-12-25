//! nav.md "Streaming" (`NV4c`, `NV5`): [`NavRingPlugin`] over a synthetic bake in a temporary
//! `sf_bake` store, riding a streaming scheduler the test ticks by hand (as the streaming drive
//! does). A flat 56 × 8 m floor baked into 8 m tiles `(0..7, 0)` through `sf_nav_recast`, tile
//! `(7, 0)` stored empty, a gameplay anchor walked along it. Exact: which tiles are read and added
//! per frame (2 reads in flight), the drops past the unload radius, a worldspace change after the
//! linger, the counters; a `nearest` and a `find_path` query on the loaded tiles. Activate and
//! deactivate budgets are lifted so debug-build timings never split a frame; the budgets
//! themselves are `sf_world`'s grid product tests.

use std::sync::Arc;

use bevy::MinimalPlugins;
use glam::{DVec3, Vec3};
use sf_bake::{Manifest, ProductKey, Store};
use sf_console_bevy::ConsolePlugin;
use sf_coords::WorldPos;
use sf_nav::{
    AgentClass, AgentClassId, AreaDef, AreaId, AreaTable, BakedTile, BuildConfig, ClassTiling,
    DEFAULT_EXTENT, Goal, MAX_CLASSES, NavBackend, NavError, PathQuery, PathStatus, PolyFlags,
    QueryFilter, RegionFrame, RingLayout, TileInput, TileKey,
};
use sf_nav_bake::{TILES, tile_subject};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_tunables_bevy::{SetBy, Tunables};
use sf_world::{Anchor, AnchorId, AnchorRole, Location, SchedulerConfig, TickInput, WorldspaceId};
use sf_world_bevy::{Streaming, StreamingConfig};

use super::*;

const H: AgentClassId = AgentClassId(0);
const GROUND: AreaId = AreaId(1);
const STRIP_TILES: i32 = 7;

fn ws() -> WorldspaceId {
    WorldspaceId::new("test")
}

fn loc(x: f64, z: f64) -> Location {
    Location::new(ws(), WorldPos::from_f64(DVec3::new(x, 0.0, z)))
}

fn key(x: i32) -> TileKey {
    TileKey {
        ws: ws(),
        class: H,
        region: 0,
        x,
        z: 0,
    }
}

fn table() -> AreaTable {
    AreaTable::new(vec![AreaDef {
        id: GROUND,
        name: "ground".into(),
        cost: [1.0; MAX_CLASSES],
        flags: PolyFlags::WALK,
    }])
    .unwrap()
}

/// 0.2 m voxels, 40 per tile: 8 m tiles.
fn cfg() -> BuildConfig {
    BuildConfig {
        class: AgentClass {
            id: H,
            radius: 0.3,
            height: 1.8,
            max_climb: 0.4,
            max_slope_deg: 45.0,
            can_swim: false,
            links: sf_nav::LinkRules::NONE,
        },
        cell_size: 0.2,
        cell_height: 0.1,
        tile_cells: 40,
        detail_spacing: 1.2,
        detail_error: 0.1,
    }
}

/// Bakes the strip into a fresh store: tiles `(0..7, 0)` with polygons, `(7, 0)` empty.
fn bake(dir: &std::path::Path) -> (Store, Manifest) {
    let store = Store::open(dir).unwrap();
    let mut manifest = Manifest::default();
    let builder = RecastBackend::new(RecastConfig::new(vec![cfg()])).unwrap();
    #[allow(clippy::cast_precision_loss, reason = "a few whole tiles")]
    let end = STRIP_TILES as f32 * 8.0;
    let verts = vec![
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::new(0.0, 0.0, 8.0),
        Vec3::new(end, 0.0, 8.0),
        Vec3::new(end, 0.0, 0.0),
    ];
    let tris = vec![[0, 1, 2], [0, 2, 3]];
    for x in 0..=STRIP_TILES {
        let bytes = if x < STRIP_TILES {
            let input = TileInput {
                tile_x: x,
                tile_z: 0,
                verts: verts.clone(),
                tris: tris.clone(),
                tri_areas: vec![GROUND; tris.len()],
                volumes: Vec::new(),
            };
            let blob = builder.build_tile(&input, &cfg(), &table()).unwrap();
            assert!(!blob.is_empty(), "tile ({x}, 0) has polygons");
            BakedTile {
                blob,
                doors: Vec::new(),
            }
            .encode()
            .unwrap()
        } else {
            Vec::new()
        };
        let digest = store.put(&bytes, false).unwrap();
        manifest
            .products
            .insert(ProductKey::new(TILES, tile_subject(&key(x))), digest);
    }
    (store, manifest)
}

fn app(store: Store, manifest: Manifest) -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        ConsolePlugin,
        NavPlugin,
        NavRingPlugin {
            store,
            live: None,
            manifest: Arc::new(manifest),
            layout: RingLayout {
                classes: vec![ClassTiling::of(&cfg())],
                regions: BTreeMap::default(),
                default_regions: vec![RegionFrame {
                    region: 0,
                    origin: WorldPos::ORIGIN,
                }],
            },
        },
    ));
    app.insert_resource(NavMeshes(Box::new(
        RecastBackend::new(RecastConfig::new(vec![cfg()])).unwrap(),
    )));
    let mut config = StreamingConfig::default();
    config.scheduler = SchedulerConfig {
        budgets: sf_world::Budgets {
            activate_ms: 1e6,
            deactivate_ms: 1e6,
            ..sf_world::Budgets::default()
        },
        ..config.scheduler
    };
    app.insert_resource(Streaming::new(config));
    // Small radii and read cap for an 8 m tile strip, through the tunables (the bindings own
    // NavRingSettings).
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let load = t.id_of(&RING_LOAD_M).unwrap();
        let unload = t.id_of(&RING_UNLOAD_M).unwrap();
        let reads = t.id_of(&RING_READS_IN_FLIGHT).unwrap();
        t.write(load, 16.0, SetBy::CommandLine).unwrap();
        t.write(unload, 24.0, SetBy::CommandLine).unwrap();
        t.write(reads, 2, SetBy::CommandLine).unwrap();
    }
    app.update();
    app
}

/// One frame at `now` with a gameplay anchor at `at` (none: no anchor): the scheduler's tick (the
/// streaming drive's part), the nav systems, then a wait for the reads it started.
fn step(app: &mut App, now: f64, at: Option<Location>) {
    let anchors: Vec<Anchor> = at
        .into_iter()
        .map(|l| Anchor::new(AnchorId(0), AnchorRole::Gameplay, l))
        .collect();
    app.world_mut()
        .resource_mut::<Streaming>()
        .scheduler_mut()
        .update(&TickInput {
            now,
            anchors: &anchors,
        });
    app.update();
    for _ in 0..10_000 {
        if app.world().resource::<BakedNavRing>().reads_finished() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("tile reads never finished");
}

/// Resident `x`s of row 0, ascending.
fn resident(app: &App) -> Vec<i32> {
    let mut xs: Vec<i32> = app
        .world()
        .resource::<NavMeshes>()
        .0
        .tile_summaries()
        .iter()
        .map(|t| t.key.x)
        .collect();
    xs.sort_unstable();
    xs
}

fn ring(app: &App) -> RingStats {
    app.world().resource::<BakedNavRing>().stats()
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "one walk along the strip, step by step"
)]
fn baked_tiles_follow_the_anchor() {
    let dir = tempfile::tempdir().unwrap();
    let (store, manifest) = bake(dir.path());
    let mut app = app(store, manifest);
    let settings = *app.world().resource::<NavRingSettings>();
    assert_eq!(
        (
            settings.radii.load,
            settings.radii.unload,
            settings.reads_in_flight
        ),
        (16.0, 24.0, 2)
    );

    // No anchor yet: nothing loads.
    step(&mut app, 0.0, None);
    assert!(resident(&app).is_empty());
    assert_eq!(ring(&app).pending, 0);

    // x = 12 (tile 1), load 16 m: tiles -1..=3 of row 0 (12 m to the farthest; -1 is unbaked),
    // x -1..=3 at z = +-1 (4 m off the row) and x 0..=2 at z = +-2 (12 m off), all unbaked: 21
    // tiles. Two reads at once, nearest first: tile 1, then tile 0 (4 m, first in tile order).
    // A read lands the frame after it started, or at once when it is quick; its tile is added that frame.
    let mut now = 1.0;
    let here = loc(12.0, 4.0);
    step(&mut app, now, Some(here.clone()));
    // (A read on another thread can be done before its own frame ends: at most the two started are in.)
    let r = ring(&app);
    assert!(resident(&app).iter().all(|x| [0, 1].contains(x)), "nearest first: {r:?}");
    assert!(r.reading + resident(&app).len() <= 2, "two reads at once: {r:?}");
    assert_eq!(r.pending + r.resident + r.unbaked, 21);
    now += 0.01;
    step(&mut app, now, Some(here.clone()));
    assert!(resident(&app).starts_with(&[0, 1]), "{:?}", resident(&app));
    // Two reads per two frames (started in one tick, reported and added the next): 21 tiles in 22.
    for _ in 0..24 {
        now += 0.01;
        step(&mut app, now, Some(here.clone()));
    }
    assert_eq!(resident(&app), vec![0, 1, 2, 3]);
    let r = ring(&app);
    assert_eq!(
        (r.pending, r.reading, r.empty, r.failed, r.loads, r.drops),
        (0, 0, 0, 0, 4, 0)
    );
    assert_eq!(r.resident + r.unbaked, 21);

    // Queries on the loaded tiles.
    {
        let meshes = &app.world().resource::<NavMeshes>().0;
        let filter = QueryFilter::for_class(&table(), H);
        let p = meshes
            .nearest(&here, H, DEFAULT_EXTENT, &filter)
            .expect("the anchor stands on the mesh");
        assert!(p.loc.pos.delta_f32(here.pos).length() < 0.5);
        let path = meshes
            .find_path_now(PathQuery::new(
                H,
                loc(2.0, 4.0),
                Goal::Point(loc(30.0, 4.0)),
                filter.clone(),
            ))
            .unwrap();
        assert_eq!(path.status, PathStatus::Complete);
        // Tile 5 isn't resident: a goal there is off the mesh.
        assert!(matches!(
            meshes.find_path_now(PathQuery::new(
                H,
                loc(2.0, 4.0),
                Goal::Point(loc(44.0, 4.0)),
                filter,
            )),
            Err(NavError::GoalOffMesh)
        ));
    }

    // x = 28 (tile 3): tiles 4 and 5 join (4 m, 12 m); tile 0 is 20 m away, past the load
    // radius but within the unload radius: it stays (hysteresis).
    for _ in 0..16 {
        now += 0.01;
        step(&mut app, now, Some(loc(28.0, 4.0)));
    }
    assert_eq!(resident(&app), vec![0, 1, 2, 3, 4, 5]);

    // x = 44 (tile 5): tile 0 (36 m) and tile 1 (28 m) go; tile 6 joins; tile 7 is empty.
    for _ in 0..16 {
        now += 0.01;
        step(&mut app, now, Some(loc(44.0, 4.0)));
    }
    assert_eq!(resident(&app), vec![2, 3, 4, 5, 6]);
    assert!(
        app.world()
            .resource::<NavMeshes>()
            .0
            .tile(&key(0))
            .is_none()
    );
    let r = ring(&app);
    assert_eq!((r.empty, r.loads, r.drops, r.pending), (1, 7, 2, 0));

    // nav.stats carries the ring.
    let line = NavStats::of(app.world()).line();
    assert!(line.starts_with("nav: 5 tiles (class 0: 5), "), "{line}");
    assert!(
        line.contains("; ring: 0 pending, 1 empty, ")
            && line.contains(", 7 loaded, 2 dropped, last "),
        "{line}"
    );

    // Another worldspace: this one's tiles stay for the scheduler's linger (5 s, the door's
    // residency cache), then every one goes.
    let inside = Some(Location::new(WorldspaceId::new("inside"), WorldPos::ORIGIN));
    now += 0.01;
    step(&mut app, now, inside.clone());
    assert_eq!(resident(&app), vec![2, 3, 4, 5, 6]);
    now += 6.0;
    step(&mut app, now, inside);
    assert!(resident(&app).is_empty());
    let r = ring(&app);
    assert_eq!((r.resident, r.empty, r.drops), (0, 0, 7));
}

#[test]
fn a_fresh_scheduler_starts_the_ring_over() {
    let dir = tempfile::tempdir().unwrap();
    let (store, manifest) = bake(dir.path());
    let mut app = app(store, manifest);
    for i in 0..30 {
        step(&mut app, f64::from(i) * 0.01, Some(loc(12.0, 4.0)));
    }
    assert_eq!(resident(&app), vec![0, 1, 2, 3]);
    // A new game or a loaded save replaces `Streaming`: the old tiles leave the backend and the
    // new scheduler streams them in again.
    let streaming = Streaming::new(StreamingConfig::default());
    app.insert_resource(streaming);
    step(&mut app, 0.0, Some(loc(44.0, 4.0)));
    assert!(resident(&app).is_empty());
    for i in 1..30 {
        step(&mut app, f64::from(i) * 0.01, Some(loc(44.0, 4.0)));
    }
    assert_eq!(resident(&app), vec![3, 4, 5, 6]);
}

/// Who keeps an answer of the navmesh until [`NavMeshes`] changes hears of the tiles a fresh scheduler dropped, although no
/// tile came or went in the scheduler's own budgets.
#[test]
fn a_fresh_scheduler_says_that_the_tiles_are_gone() {
    let dir = tempfile::tempdir().unwrap();
    let (store, manifest) = bake(dir.path());
    let mut app = app(store, manifest);
    for i in 0..30 {
        step(&mut app, f64::from(i) * 0.01, Some(loc(12.0, 4.0)));
    }
    let changed = |app: &App| app.world().resource_ref::<NavMeshes>().last_changed();
    let settled = changed(&app);
    step(&mut app, 0.3, Some(loc(12.0, 4.0)));
    assert_eq!(changed(&app), settled, "nothing came or went");

    app.insert_resource(Streaming::new(StreamingConfig::default()));
    let before = ring(&app);
    step(&mut app, 0.0, None);
    let after = ring(&app);
    assert!(resident(&app).is_empty());
    assert_eq!((after.loads, after.drops), (before.loads, before.drops), "neither attached nor detached by the scheduler");
    assert_ne!(changed(&app), settled, "the tiles are gone");
}
