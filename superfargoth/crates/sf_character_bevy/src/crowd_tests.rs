//! `crowd_update` on synthetic roots (no outfit builds): the per-band gauges' mesh and palette
//! counts follow every skin and body change, and the steady-state cost (perf pass 2026-12-06).

use std::sync::Arc;
use std::time::Instant;

use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;
use sf_anim_bevy::AnimLod;

use crate::{CharacterBody, CrowdStats, OutfitCacheKey};

fn app() -> App {
    let mut app = App::new();
    crate::crowd::add(&mut app);
    app.insert_resource(sf_diag_bevy::DiagCounters::default());
    app
}

fn key() -> OutfitCacheKey {
    OutfitCacheKey {
        skeleton: String::new(),
        outfit: sf_character::OutfitKey(0),
        lod: 0,
        shape: 0,
        bodies: crate::SmoothBodies::default(),
        roles: false,
    }
}

/// A character root with `meshes` skinned meshes on one palette of `joints` joints, `pixels` tall.
fn root(world: &mut World, meshes: usize, joints: usize, pixels: f32) -> Entity {
    let palette: Vec<Entity> = (0..joints).map(|_| world.spawn_empty().id()).collect();
    let skins: Vec<Entity> = (0..meshes)
        .map(|_| world.spawn(SkinnedMesh { inverse_bindposes: Handle::default(), joints: palette.clone() }).id())
        .collect();
    let mut lod = AnimLod::default();
    lod.pixels = pixels;
    let body = world.spawn(lod).id();
    world
        .spawn((
            CharacterBody { body, skeleton: String::new(), key: key(), outfit: Arc::default(), meshes: skins, cloth_joints: Vec::new() },
            Visibility::Inherited,
        ))
        .id()
}

fn stats(app: &App) -> CrowdStats {
    app.world().resource::<CrowdStats>().clone()
}

#[test]
fn palette_counts_follow_skin_and_body_changes() {
    let mut app = app();
    let a = root(app.world_mut(), 3, 40, 50.0);
    let b = root(app.world_mut(), 2, 30, 50.0);
    app.update();
    assert_eq!(stats(&app).meshes[0], 5);
    assert_eq!(stats(&app).joints[0], 70, "one palette per character");
    app.update();
    assert_eq!((stats(&app).meshes[0], stats(&app).joints[0]), (5, 70), "steady frames count the same");

    // A skin rebound to its own palette: a second palette on that character.
    let skin = app.world().get::<CharacterBody>(a).unwrap().meshes[0];
    let own: Vec<Entity> = (0..10).map(|_| app.world_mut().spawn_empty().id()).collect();
    app.world_mut().get_mut::<SkinnedMesh>(skin).unwrap().joints = own;
    app.update();
    assert_eq!((stats(&app).meshes[0], stats(&app).joints[0]), (5, 80));

    // The skin removed from its mesh entity, then given back.
    let taken = app.world_mut().entity_mut(skin).take::<SkinnedMesh>().unwrap();
    app.update();
    assert_eq!((stats(&app).meshes[0], stats(&app).joints[0]), (4, 70));
    app.world_mut().entity_mut(skin).insert(taken);
    app.update();
    assert_eq!((stats(&app).meshes[0], stats(&app).joints[0]), (5, 80));

    // A mesh entity despawned (the body still lists it).
    let gone = app.world().get::<CharacterBody>(b).unwrap().meshes[1];
    app.world_mut().despawn(gone);
    app.update();
    assert_eq!((stats(&app).meshes[0], stats(&app).joints[0]), (4, 80), "b keeps one mesh on its palette");

    // The body re-dressed: a new mesh list.
    let extra = app.world_mut().spawn(SkinnedMesh { inverse_bindposes: Handle::default(), joints: vec![Entity::PLACEHOLDER; 5] }).id();
    app.world_mut().get_mut::<CharacterBody>(b).unwrap().meshes = vec![extra];
    app.update();
    assert_eq!((stats(&app).meshes[0], stats(&app).joints[0]), (4, 55));

    // Bands move with the size; a despawned root leaves the counts.
    let body = app.world().get::<CharacterBody>(a).unwrap().body;
    app.world_mut().get_mut::<AnimLod>(body).unwrap().pixels = 2.0;
    app.update();
    assert_eq!((stats(&app).meshes, stats(&app).joints), ([1, 0, 3], [5, 0, 50]));
    app.world_mut().despawn(a);
    app.update();
    assert_eq!((stats(&app).meshes, stats(&app).joints, stats(&app).characters), ([1, 0, 0], [5, 0, 0], [1, 0, 0]));
}

#[test]
#[ignore = "measurement: crowd_update steady cost, 560 characters x 6 skins x 60 joints"]
fn measure_crowd_update_steady() {
    let mut app = app();
    for i in 0..560u16 {
        root(app.world_mut(), 6, 60, f32::from(i % 60));
    }
    for _ in 0..20 {
        app.update();
    }
    let mut runs: Vec<f64> = (0..200)
        .map(|_| {
            let t = Instant::now();
            app.update();
            t.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    runs.sort_by(f64::total_cmp);
    println!("crowd_update steady: median {:.1} us, p90 {:.1} us per frame (app.update)", runs[100], runs[180]);
}
