use std::sync::Arc;

use sf_records::{RecordDb, RecordFormat, apply_record_file};

use super::*;
use crate::level::cloud_lab::tests::{db_with, shipped};

/// The records of a game whose plugins bring no ground picture, with the shipped looks and `more`.
fn records(more: &str) -> Arc<RecordDb> {
    let mut db = db_with(&shipped());
    let source = db.add_source("looks", &[]);
    for text in [mw_base::GAME.text(mw_weather::SURFACE_LOOKS), more.to_owned()] {
        let applied = apply_record_file(&mut db, source, &text, RecordFormat::Ron).unwrap();
        assert!(applied.errors.is_empty(), "{:?}", applied.errors);
    }
    Arc::new(db)
}

/// moss.md: without a single file of the install moss has its picture, with heights; a saved change of its record draws it again, one
/// of another record does not.
#[test]
fn moss_is_drawn_without_any_file_and_again_when_its_record_is_saved() {
    let vfs = Arc::new(Vfs::builder().build());
    let db = records("[]");
    let picked = mw_weather::cover::active_layers().resolve(&db, &mw_world::ids::exterior().0).map(Option::<&SurfaceLayer>::cloned);
    let first = looks(&vfs, &picked);
    let [None, None, Some(moss)] = &first.0 else { panic!("only moss needs no file") };
    let alphas: Vec<u8> = moss.albedo_height.rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
    assert_eq!(alphas.len(), (COVER_SIZE * COVER_SIZE) as usize);
    assert!(alphas.iter().min() < Some(&60) && alphas.iter().max() > Some(&180), "tufts and gaps");

    let mut app = App::new();
    app.add_plugins(plugin).insert_resource(SharedVfs(vfs)).insert_resource(first.clone());
    app.add_systems(Update, |layers: Res<CoverLayers>, mut seen: Local<u32>, mut commands: Commands| {
        *seen += u32::from(layers.is_changed());
        commands.insert_resource(Repacked(*seen));
    });
    let save = |app: &mut App, more: &str| {
        app.insert_resource(LiveRecords(records(more)));
        app.world_mut().write_message(RecordsChanged { files: Vec::new(), errors: Vec::new() });
        app.update();
        app.world().resource::<Repacked>().0
    };
    assert_eq!(save(&mut app, "[]"), 1, "nothing of the looks changed");
    let patch = "[patch(kind: \"surface.layer\", id: \"mw_surface/moss\", set: { \"tiling_m\": 3.0 })]";
    assert_eq!(save(&mut app, patch), 2);
    let now = app.world().resource::<CoverLayers>().0[CoverChannel::Moss.index()].as_ref().expect("still there");
    assert!((now.layer.tiling_m - 3.0).abs() < 1e-6 && now.albedo_height == moss.albedo_height);
}

#[derive(Resource)]
struct Repacked(u32);
