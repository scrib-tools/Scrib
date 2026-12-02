//! Creature lab (MQ25, `bevyrrowind/docs/specs/motion-quality.md` "MQ25"): the creatures of `level-creature`
//! on the real game data. Skips (passes) without a Morrowind install.
//!
//! - `dump_creature_skeletons` (ignored, a tool): writes each lab creature's game skeleton (joint names, parents,
//!   rest local TRS and model-space rest positions, as `skeleton.cook` makes it) as JSON into
//!   `$MQ25_SKELETON_DIR`, for scrib-motiongen's creature export (the generated clips are written on these
//!   exact joints, so the bake cooks them on the creature's own skeleton with no retarget).

use std::fmt::Write as _;

use mw_install::MorrowindInstall;
use sf_records::RecordDb;
use sf_vfs::{Vfs, VfsPath};
use tes3::esp::Creature;

/// The lab's creature records (`levels/creature-lab.ron`).
pub const LAB_CREATURES: [&str; 4] = ["guar", "nix-hound", "mudcrab", "cliff racer"];

fn install() -> Option<(MorrowindInstall, Vfs, RecordDb)> {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder().mount(mw_graphs::builtin_source())).unwrap().vfs;
    let db: RecordDb = mw_records::load(&vfs, &install.game_files()).unwrap().db;
    Some((install, vfs, db))
}

fn model_of(db: &RecordDb, id: &str) -> Option<String> {
    let crea = db.get::<Creature>(&sf_records::RecordId::new(id))?;
    mw_bake::model_path(&crea.mesh)
}

fn json_vec(v: glam::Vec3) -> String {
    format!("[{:.6},{:.6},{:.6}]", v.x, v.y, v.z)
}

#[test]
#[ignore = "tool: writes the lab creatures' game skeletons as JSON into $MQ25_SKELETON_DIR"]
fn dump_creature_skeletons() {
    let Some((_, vfs, db)) = install() else { return };
    let dir = std::env::var_os("MQ25_SKELETON_DIR").map(std::path::PathBuf::from).expect("set MQ25_SKELETON_DIR");
    std::fs::create_dir_all(&dir).unwrap();
    for id in LAB_CREATURES {
        let Some(model_path) = model_of(&db, id) else {
            eprintln!("{id}: no CREA record or model");
            continue;
        };
        let bytes = vfs.read(&VfsPath::new(&model_path).unwrap()).unwrap();
        let model = mw_nif::load(&bytes).unwrap();
        let skeleton = mw_anim::rig::skeleton(&model).unwrap();
        let profile = mw_anim::rig::creature_profile(&skeleton, &model_path);
        let rest_model = skeleton.rest_model();
        let mut out = String::new();
        let _ = write!(out, "{{\"id\":\"{id}\",\"model\":\"{model_path}\",");
        let rm = skeleton.root_motion_joint().map_or("null".to_owned(), |j| format!("\"{}\"", skeleton.name(j)));
        let _ = write!(out, "\"root_motion\":{rm},\"joints\":[");
        for (j, model) in rest_model.iter().enumerate() {
            let r = skeleton.rest()[j];
            let parent = skeleton.parent(j).map_or("null".to_owned(), |p| p.to_string());
            let q = r.rotation;
            let _ = write!(
                out,
                "{}{{\"name\":\"{}\",\"parent\":{parent},\"t\":{},\"r\":[{:.7},{:.7},{:.7},{:.7}],\"s\":{},\"model\":{}}}",
                if j == 0 { "" } else { "," },
                skeleton.name(j).replace('"', "\\\""),
                json_vec(r.translation),
                q.x,
                q.y,
                q.z,
                q.w,
                json_vec(r.scale),
                json_vec(model.translation.into()),
            );
        }
        out.push_str("],\"limbs\":[");
        if let Ok(p) = &profile {
            for (i, l) in p.limbs.iter().enumerate() {
                let names: Vec<String> = l.joints.iter().map(|&j| format!("\"{}\"", skeleton.name(usize::from(j)))).collect();
                let _ = write!(out, "{}{{\"name\":\"{}\",\"kind\":\"{:?}\",\"joints\":[{}]}}", if i == 0 { "" } else { "," }, l.name, l.kind, names.join(","));
            }
        }
        out.push_str("]}\n");
        let file = dir.join(format!("{}.skeleton.json", id.replace(' ', "_")));
        std::fs::write(&file, out).unwrap();
        let legs = profile.as_ref().map_or(0, |p| p.limbs.iter().filter(|l| l.support).count());
        println!(
            "{id}: {model_path}, {} joints, root motion {rm}, profile {}, support legs {legs} -> {}",
            skeleton.len(),
            profile.as_ref().map_or_else(|e| format!("error {e}"), |p| format!("{} limbs, {} girdles", p.limbs.len(), p.girdles.len())),
            file.display()
        );
    }
}
