//! The wind's switch and settings on near trees and cards, without a device: off, every batch has its plain material; on, a
//! twin that follows the settings and the material it was made from; what a cooked model's mesh knows of the wind.

use std::collections::HashSet;

use bevy_app::App;
use bevy_asset::{AssetApp, Assets, RenderAssetUsages};
use bevy_ecs::prelude::With;
use bevy_math::Vec4;
use bevy_mesh::{Mesh, VertexAttributeValues};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_render::storage::ShaderBuffer;
use bevy_transform::components::GlobalTransform;
use sf_terrain_bevy::TerrainCamera;
use sf_wind_bevy::WindBuffer;

use crate::tests_impostor::{app, change, shown};
use crate::tests_models::{model, parts};
use crate::{ATTRIBUTE_TREE_WIND, CanopyForest, NearTreeBatch, NearTreesStats, WindyTreeMaterial};

/// Batches with their plain material, and the different twins of the others.
fn drawn(app: &mut App) -> (usize, Vec<WindyTreeMaterial>) {
    let world = app.world_mut();
    let plain = world.query_filtered::<&MeshMaterial3d<StandardMaterial>, With<NearTreeBatch>>().iter(world).count();
    let twins: HashSet<_> = world.query_filtered::<&MeshMaterial3d<WindyTreeMaterial>, With<NearTreeBatch>>().iter(world).map(|m| m.0.clone()).collect();
    let all = world.resource::<Assets<WindyTreeMaterial>>();
    (plain, twins.iter().map(|m| all.get(m).expect("kept").clone()).collect())
}

fn settle(app: &mut App) {
    for _ in 0..5000 {
        app.update();
        if app.world().resource::<NearTreesStats>().complete {
            app.update();
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    panic!("never complete");
}

#[test]
fn the_wind_follows_its_switch_and_settings_near_and_far() {
    let mut app = app();
    app.init_asset::<StandardMaterial>();
    let field = app.world_mut().resource_mut::<Assets<ShaderBuffer>>().add(ShaderBuffer::new(vec![0_u8; sf_wind_bevy::DATA_BYTES], RenderAssetUsages::default()));
    app.insert_resource(WindBuffer(field));
    let made = parts(Some(14.0), [0, 255, 0]);
    let made = (made.measured, model(made, &mut app));
    let mut forest = app.world_mut().resource_mut::<CanopyForest>();
    forest.species[0] = made.0;
    forest.models = vec![Some(made.1.clone()), None];
    // Off the ground, so that the camera sees trees.
    let camera = app.world_mut().query_filtered::<bevy_ecs::entity::Entity, With<TerrainCamera>>().single(app.world()).expect("one");
    app.world_mut().entity_mut(camera).insert(GlobalTransform::from_xyz(0.0, 10.0, 0.0));
    for (name, value) in [("mesh.enabled", "true"), ("impostor.frames", "4"), ("impostor.frame_px", "16"), ("impostor.enabled", "true")] {
        change(&mut app, &format!("bigworld.{name}"), value);
    }
    settle(&mut app);
    let calm = shown(&mut app);
    let (plain, twins) = drawn(&mut app);
    assert!(plain >= 3 && twins.is_empty() && app.world().resource::<Assets<WindyTreeMaterial>>().is_empty() && !calm.windy, "off by default");
    let trees = app.world().resource::<NearTreesStats>().drawn;

    change(&mut app, "bigworld.wind.enabled", "true");
    settle(&mut app);
    let field = app.world().resource::<WindBuffer>().0.clone();
    let cards = shown(&mut app);
    let (still, twins) = drawn(&mut app);
    assert_eq!((still, twins.len(), app.world().resource::<NearTreesStats>().drawn), (0, 5, trees), "bark and leaves of two levels, and the stand-in");
    assert!(cards.windy && cards.wind == field && twins.iter().all(|t| t.extension.wind == field && t.extension.params.look == cards.params.wind));
    let height = made.0.dims.height_m / made.1.stand.scale;
    assert_eq!(twins.iter().filter(|t| t.extension.params.tree == Vec4::new(0.5, height, 0.0, 0.0)).count(), 4, "the model's own size");

    let mut old = cards.params.wind;
    for name in ["lean", "sway", "sway_hz", "branch", "branch_hz", "leaf", "leaf_hz", "full_mps", "min_px"] {
        change(&mut app, &format!("bigworld.wind.{name}"), match name {
            "full_mps" | "min_px" => "12",
            "sway_hz" | "branch_hz" | "leaf_hz" => "1.5",
            _ => "0.021",
        });
        let (cards, (_, twins)) = (shown(&mut app), drawn(&mut app));
        assert_ne!(cards.params.wind, old, "{name}");
        assert!(twins.iter().all(|t| t.extension.params.look == cards.params.wind), "{name}: near as far");
        old = cards.params.wind;
    }
    change(&mut app, "bigworld.wind.min_px", "0");
    assert!(shown(&mut app).params.wind.limit.is_finite(), "no limit is still a number");

    // The host's own slider on a leaf's material.
    let leaf = made.1.leaves[0].clone();
    app.world_mut().resource_mut::<Assets<StandardMaterial>>().get_mut(&leaf).expect("kept").diffuse_transmission = 0.77;
    app.update();
    app.update();
    assert_eq!(drawn(&mut app).1.iter().filter(|t| (t.base.diffuse_transmission - 0.77).abs() < 1e-6).count(), 1);

    change(&mut app, "bigworld.wind.enabled", "false");
    settle(&mut app);
    assert_eq!((drawn(&mut app).0, app.world().resource::<NearTreesStats>().drawn), (plain, trees), "off again");
    assert!(drawn(&mut app).1.is_empty() && app.world().resource::<Assets<WindyTreeMaterial>>().is_empty() && !shown(&mut app).windy);
}

/// Bark never flutters, a leaf does about its stalk, at every level.
#[test]
fn a_cooked_model_knows_its_leaves() {
    let mut app = app();
    app.init_asset::<StandardMaterial>();
    let made = model(parts(None, [0, 255, 0]), &mut app);
    let meshes = app.world().resource::<Assets<Mesh>>();
    for lod in &made.lods {
        for (mesh, material) in &lod.parts {
            let Some(VertexAttributeValues::Unorm16x4(paint)) = meshes.get(mesh).expect("kept").attribute(ATTRIBUTE_TREE_WIND) else { panic!("no paint") };
            assert_eq!(paint.iter().any(|p| p[2] > 0), made.leaves.contains(material));
            assert!(paint.iter().any(|p| p[0] > 0));
        }
    }
}
