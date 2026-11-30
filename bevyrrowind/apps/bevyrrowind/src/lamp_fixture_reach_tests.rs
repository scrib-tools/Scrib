//! BG-79 census over the installed game: where each lamp model puts its light
//! (`mw_assets::lights::attach_lights`: its `AttachLight` node, else the model root, as `OpenMW`'s
//! `SceneUtil::addLight`, `components/sceneutil/lightutil.cpp` 388d36cd). A model whose geometry
//! hangs below its root (a street lantern on its hook, a chandelier on its chain) then lights from
//! above itself, and without `shadow.lamp.fixture_out` its own body shadows its light (SH-43, SH-47).

use glam::Vec3;
use mw_install::MorrowindInstall;
use sf_vfs::VfsPath;

/// BG-79 census: where every lamp model of the game puts its light. A model with an `AttachLight`
/// node lights from it; without one the light stays at the model root (as `OpenMW`), which for a
/// hanging lantern is the hook above it. Prints how many models of each kind, and the hanging ones.
#[test]
#[ignore = "needs a Morrowind install; BG-79 census of lamp models without AttachLight"]
fn lamp_models_attach_census() {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let (vfs, content) = mw_boot_bevy::load(&install, false).expect("content loads");
    let mut models: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for (id, _) in content.db.iter::<tes3::esp::Light>() {
        if let Some((_, Some(model), Some(_))) = mw_world::resolve_base(&content.db, id.as_str()) {
            models.entry(model.to_ascii_lowercase()).or_default().push(id.as_str().to_owned());
        }
    }
    let (mut attach, mut none, mut hanging, mut outside) = (0u32, 0u32, Vec::new(), 0u32);
    for (model, ids) in &models {
        let Ok(path) = VfsPath::new(model) else { continue };
        let Some(m) = vfs.read(&path).ok().and_then(|b| mw_nif::load(&b).ok()) else { continue };
        if m.nodes.iter().any(|n| n.name.eq_ignore_ascii_case("AttachLight")) {
            attach += 1;
            continue;
        }
        none += 1;
        let Some((lo, hi)) = mw_nif::visible_bounds(&m) else { continue };
        let (lo, hi) = (Vec3::from_array(lo), Vec3::from_array(hi));
        // The root outside the model's box by more than 5 cm: the light is not in the lamp.
        if (Vec3::ZERO.clamp(lo, hi)).length() > 0.05 {
            outside += 1;
        }
        if hi.y < 0.05 && lo.y < -0.3 {
            hanging.push(format!("{model} ({}, {:.2}..{:.2} m)", ids.len(), lo.y, hi.y));
        }
    }
    eprintln!("lamp models: {} with AttachLight, {} without ({} with the root outside the model), {} hanging below their root:", attach, none, outside, hanging.len());
    for h in &hanging {
        eprintln!("  {h}");
    }
    assert!(hanging.iter().any(|h| h.contains("light_de_streetlight_01")), "the street lantern hangs below its light");
}
