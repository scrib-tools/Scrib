//! What the effects cost while none is there: runs are counted, never time. No renderer.

use std::time::Duration;

use bevy::prelude::*;
use bevy::time::{TimePlugin, TimeUpdateStrategy};
use sf_coords::WorldPos;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world_bevy::big_space::prelude::*;
use sf_world_bevy::{WorldspaceId, WorldspaceRoot, to_grid, world_grid};

use crate::pool::Pool;
use crate::{FxLibrary, FxPlace, FxPlugin, FxRequest, FxStats, PlayFx};

/// Frames in which `take` or `show` ran: both write the pool.
#[derive(Resource, Default)]
struct Ran(usize);

fn app() -> App {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), TimePlugin, AssetPlugin::default(), sf_world_bevy::big_space::plugin::BigSpaceMinimalPlugins, TunablesPlugin))
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<Shader>()
        .add_plugins(FxPlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .init_resource::<Ran>()
        .add_systems(Last, |pool: Res<Pool>, mut ran: ResMut<Ran>| ran.0 += usize::from(pool.is_changed()));
    let world = app.world_mut();
    let root = world.spawn((BigSpaceRootBundle { grid: world_grid(), ..default() }, WorldspaceRoot { id: WorldspaceId::new("here"), layer: 1 })).id();
    world.spawn((FloatingOrigin, Camera3d::default(), to_grid(WorldPos::ORIGIN), ChildOf(root)));
    let mut db = RecordDb::new();
    sf_fx::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let puff = r#"[define(kind: "sf.fx.effect", id: "puff", value: (emitters: [(spawn: Burst(3), life_s: (0.1, 0.2), size_m: [(0.0, 0.1)], color: [(0.0, (1.0, 1.0, 1.0, 1.0))])]))]"#;
    assert!(apply_record_file(&mut db, source, puff, RecordFormat::Ron).unwrap().errors.is_empty());
    assert!(app.world_mut().resource_mut::<FxLibrary>().0.refill(&db).is_empty());
    ran(&mut app, 3);
    app
}

/// In how many of the next `frames` frames something ran.
fn ran(app: &mut App, frames: usize) -> usize {
    app.world_mut().resource_mut::<Ran>().0 = 0;
    for _ in 0..frames {
        app.update();
    }
    app.world().resource::<Ran>().0
}

fn play(app: &mut App) -> FxStats {
    app.world_mut().write_message(FxRequest::Play(PlayFx::new(RecordId::new("puff"), FxPlace::World(WorldPos::ORIGIN))));
    app.update();
    *app.world().resource::<FxStats>()
}

/// Switched on, as in the game: nothing runs until something is asked for, and it rests again once that is over.
#[test]
fn with_nothing_alive_nothing_runs() {
    let mut app = app();
    assert_eq!(ran(&mut app, 100), 0, "nothing asked for");
    let stats = play(&mut app);
    assert_eq!(stats.running, 1);
    // Without a renderer it is never ready and given up in time.
    let mut frames = 0;
    while app.world().resource::<FxStats>().running > 0 {
        assert!(ran(&mut app, 1) == 1 && frames < 100_000, "it is looked after while it runs");
        frames += 1;
    }
    assert_eq!(ran(&mut app, 100), 0, "over");
    // Switched off with one alive: gone in that frame, and rest.
    assert_eq!(play(&mut app).running, 1);
    app.world_mut().write_message(SetTunable::new("fx.enabled", "false", SetBy::Console));
    ran(&mut app, 2);
    assert_eq!(*app.world().resource::<FxStats>(), FxStats::default());
    assert_eq!(ran(&mut app, 100), 0, "off");
    assert_eq!(play(&mut app), FxStats::default(), "asked for while off");
}
