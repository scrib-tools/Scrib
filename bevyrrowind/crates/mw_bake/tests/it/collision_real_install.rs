//! Collision sources of known vanilla models (`mw_bake::collision`). Skips
//! (passes) when no Morrowind install is detected. Whole-install numbers:
//! `cargo run --release -p mw_bake --example collision_report`.

use mw_bake::collision::{NoCollision, Source, collision_of};
use mw_install::MorrowindInstall;
use sf_vfs::{Vfs, VfsPath};

#[test]
fn vanilla_models_take_the_expected_collision_source() {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let cases = [
        ("meshes/i/in_cave_plant10.nif", Source::Authored),
        ("meshes/x/ex_t_menhir_l_01.nif", Source::AllGeometry),
        ("meshes/l/light_com_candle_13.nif", Source::RestPose),
        ("meshes/f/flora_kelp_02.nif", Source::None(NoCollision::Marker)),
        ("meshes/editormarker.nif", Source::None(NoCollision::EditorMarker)),
        ("meshes/r/slaughterfish.nif", Source::None(NoCollision::Actor)),
    ];
    for (path, expected) in cases {
        let bytes = vfs.read(&VfsPath::new(path).unwrap()).unwrap_or_else(|e| panic!("{path}: {e}"));
        let (source, mesh) = collision_of(&mw_nif::load(&bytes).unwrap(), 1e-3);
        assert_eq!(source, expected, "{path}");
        match source {
            Source::None(_) => assert!(mesh.is_empty(), "{path}"),
            _ => assert!(!mesh.is_empty(), "{path}"),
        }
    }
}

/// PH-18 reachability (physics-fix-plan.md slices 11-12): the owner check's room, the Census
/// Office, holds loose clutter for the player to bump, push and carry (items the physics hook
/// turns into dynamic bodies), and statics with collision to hold them up.
#[test]
fn census_office_has_clutter_for_the_capsule_check() {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
    let cell = mw_world::find_cell(&db, "Seyda Neen, Census and Excise Office").expect("the office");
    let (placements, _) = mw_world::cell_placements(&db, cell);
    let items: Vec<&str> = placements.iter().filter(|p| p.kind == mw_world::BaseKind::Item && p.model.is_some()).map(|p| p.base_id.as_str()).collect();
    let statics = placements.iter().filter(|p| p.kind == mw_world::BaseKind::Static).count();
    eprintln!("census office: {} items ({:?}...), {statics} statics", items.len(), &items[..items.len().min(8)]);
    assert!(items.len() >= 10, "loose clutter to bump: {}", items.len());
    assert!(statics >= 20, "a room of statics: {statics}");
}
