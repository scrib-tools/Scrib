//! How steep the collision of the placed stairs and ramps is, against the slope limits of the navmesh classes and the
//! mover (BG-407: a flight a degree over the navmesh's limit cuts a house in two). Reads the last bake's `collision.cook`.
//!
//! `cargo test -p mw_bake --test it stair_slopes_real_install:: -- --ignored --nocapture` (`STAIRS=<part of a model name>`)
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a printed table")]

use std::collections::BTreeMap;

use mw_bake::nav::base_classes;
use mw_install::MorrowindInstall;
use sf_bake::Store;
use sf_controller::CollisionMesh;
use sf_controller::steps::COLLISION_COOK;

#[test]
#[ignore = "measurement: needs a Morrowind install and its last bake"]
fn slopes_of_placed_stairs() {
    let explicit = std::env::var_os("MORROWIND_DIR").map(std::path::PathBuf::from);
    let (install, _) = MorrowindInstall::detect(explicit.as_deref()).expect("Morrowind install");
    let store = Store::open(mw_bake::default_cache_root().expect("cache root")).expect("store");
    let manifest = store.load_manifest(&mw_bake::profile_name(&install)).expect("manifest");
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("vfs").vfs;
    let content = mw_records::load(&vfs, &install.game_files()).expect("records");
    let source = mw_world::MwWorldSource::build(&content.db, &mw_world::SourceOptions::default());
    let wanted = std::env::var("STAIRS").unwrap_or_else(|_| "stair".into());
    let mut placed: BTreeMap<String, usize> = BTreeMap::new();
    for ws in source.worldspaces() {
        for p in source.all_placements(ws) {
            if let Some(m) = p.model.as_ref().filter(|m| m.as_str().contains(&wanted)) {
                *placed.entry(m.as_str().to_owned()).or_default() += 1;
            }
        }
    }
    println!("nav limits {:?}; m2 of upward triangles per degree", base_classes().iter().map(|c| c.class.max_slope_deg).collect::<Vec<_>>());
    for (model, n) in placed {
        let mesh = manifest
            .get(COLLISION_COOK, &model)
            .and_then(|d| store.get(&d).ok())
            .and_then(|b| CollisionMesh::from_bytes(&b).ok());
        let Some(mesh) = mesh else { continue };
        let mut per_degree: BTreeMap<u32, f32> = BTreeMap::new();
        for t in &mesh.triangles {
            let [a, b, c] = t.map(|i| glam::Vec3::from_array(mesh.positions[i as usize]));
            let cross = (b - a).cross(c - a);
            let area = cross.length() * 0.5;
            if area > 1e-6 && cross.y > 0.0 {
                let deg = (cross.y / cross.length()).clamp(-1.0, 1.0).acos().to_degrees();
                if deg < 70.0 {
                    *per_degree.entry(deg.round() as u32).or_default() += area;
                }
            }
        }
        let row: Vec<String> = per_degree.iter().filter(|(_, a)| **a > 0.05).map(|(d, a)| format!("{d}:{a:.1}")).collect();
        println!("{n:4} {model}  {}", row.join(" "));
    }
}
