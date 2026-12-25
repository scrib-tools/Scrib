//! `crowns`: the trees listed are the forest's own, near, of the kinds that shed, on the slope of the ground.

use std::sync::Arc;

use bevy_math::{DVec3, Vec3};
use sf_coords::WorldPos;
use sf_fx::{Crown, SheddingCrowns};
use sf_records::RecordId;

use crate::tests_near::{World, world};
use crate::{CanopyForest, ForestSheds};

const REACH: f32 = 60.0;

fn wooded() -> World {
    let mut w = world();
    w.set("bigworld.mesh.enabled", "true");
    w.app.insert_resource(ForestSheds { kinds: vec![None, Some(RecordId::new("made_up"))], ground: Arc::new(|[x, _]| Some(0.5 * x)) });
    w.app.init_resource::<SheddingCrowns>();
    w
}

fn want(w: &mut World, at: Option<DVec3>) -> Vec<Crown> {
    w.app.world_mut().resource_mut::<SheddingCrowns>().wanted = at.map(|p| (WorldPos::from_f64(p), REACH));
    // The tiles come from worker threads.
    for _ in 0..200 {
        w.app.update();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    w.app.world().resource::<SheddingCrowns>().iter().map(|(_, c)| c.clone()).collect()
}

#[test]
fn the_near_trees_that_shed_are_listed_while_somebody_wants_them() {
    let mut w = wooded();
    let eye = DVec3::new(250.0, 10.0, 250.0);
    assert_eq!(want(&mut w, None), []);
    let crowns = want(&mut w, Some(eye));
    assert!(crowns.len() > 3, "{}", crowns.len());
    // Every one stands where a tree of the forest does, and is as large.
    let of = w.app.world().resource::<CanopyForest>().clone();
    let mut trees = Vec::new();
    for key in [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(x, z)| sf_bigworld::TileKey::new(x, z)) {
        let first = trees.len();
        of.source.tile(key, 256.0, &mut trees);
        for t in &mut trees[first..] {
            #[allow(clippy::cast_possible_truncation)]
            let [x, z] = key.min_corner(256.0).map(|v| v as f32);
            t.pos = [t.pos[0] + x, t.pos[1], t.pos[2] + z];
        }
    }
    for c in &crowns {
        let foot = c.ground.0.to_f64().as_vec3();
        let tree = trees.iter().find(|t| Vec3::from(t.pos).distance(foot) < 0.01).unwrap_or_else(|| panic!("no tree at {foot}"));
        assert_eq!(tree.species, 1);
        assert!((c.half.x - 3.0 * tree.scale).abs() < 1e-3 && (c.half.y - 4.5 * tree.scale).abs() < 1e-3, "{c:?}");
        let top = c.middle.to_f64().y + f64::from(c.half.y);
        assert!((top - f64::from(tree.pos[1] + 20.0 * tree.scale)).abs() < 0.01, "its top is the tree's");
        assert!(c.middle.to_f64().distance(eye) <= f64::from(REACH) + 0.01);
        assert!(c.ground.1.distance(Vec3::new(-0.5, 1.0, 0.0).normalize()) < 1e-3, "{}", c.ground.1);
    }
    let within = |t: &&sf_bigworld::Instance| {
        let up = Vec3::Y * (20.0 - 4.5) * t.scale;
        t.species == 1 && (Vec3::from(t.pos) + up).distance(eye.as_vec3()) < REACH - 0.01
    };
    assert_eq!(crowns.len(), trees.iter().filter(within).count(), "none is missing");
    let mut keys: Vec<_> = crowns.iter().map(|c| c.key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), crowns.len());

    // Some steps on: who is still near keeps its number.
    let moved = want(&mut w, Some(eye + DVec3::X * 20.0));
    assert!(moved.iter().any(|m| crowns.contains(m)) && moved != crowns);
    assert_eq!(want(&mut w, None), []);
    want(&mut w, Some(eye));
    w.set("bigworld.mesh.enabled", "false");
    assert_eq!(want(&mut w, Some(eye)), [], "no trees, no leaves");
}
