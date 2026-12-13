//! Lamp emitters (`mw_bake::lamps`, `mw.lamp.emitters`, BG-119) over every lamp model of the install:
//! every model without an `AttachLight` node lights from inside its glowing geometry (a glowing
//! mesh, or the emitter of a particle flame), and the street light no longer lights from its hook.
//! 2026-11-30: 138 models, 96 authored, 41 glow, 1 no glow (`light_paper_lantern_off`). Skips
//! (passes) without a Morrowind install.

use std::collections::BTreeMap;

use mw_nif::glam::Vec3;
use mw_bake::lamps::{self, EmitterSource};
use mw_install::MorrowindInstall;
use sf_vfs::{Vfs, VfsPath};

#[test]
#[ignore = "needs a Morrowind install; BG-119 census of lamp emitters"]
fn every_lamp_without_attach_lights_from_inside_its_glowing_geometry() {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
    let mut models = BTreeMap::new();
    for path in lamps::lamp_models(&db) {
        let model = VfsPath::new(&path)
            .map_err(|e| e.to_string())
            .and_then(|p| vfs.read(&p).map_err(|e| e.to_string()))
            .and_then(|b| mw_nif::load(&b).map_err(|e| e.to_string()));
        models.insert(path, model);
    }
    let overrides = lamps::parse_overrides(&lamps::OVERRIDES_BUILTIN).expect("builtin overrides parse");
    let out = lamps::lamp_emitters(&models, &overrides);
    eprintln!(
        "lamp models: {} ({} authored, {} glow, {} override, {} no glow), {} failed",
        out.models.len(),
        out.count(EmitterSource::Authored),
        out.count(EmitterSource::Glow),
        out.count(EmitterSource::Override),
        out.count(EmitterSource::NoGlow),
        out.failed.len()
    );
    let mut outside = Vec::new();
    for (path, e) in &out.models {
        let Ok(model) = &models[path] else { continue };
        let names: Vec<&str> = e.enclosure.iter().map(|n| model.nodes[*n as usize].name.as_str()).collect();
        let visible = mw_nif::visible_bounds(model).map(|(lo, hi)| (Vec3::from_array(lo), Vec3::from_array(hi)));
        let hangs = visible.is_some_and(|(lo, hi)| hi.y < 0.05 && lo.y < -0.3);
        if e.source != EmitterSource::Authored || hangs {
            eprintln!(
                "  {path}: {:?} at {:?} enclosure {names:?} of {} nodes; model y {:.2?}",
                e.source,
                e.light_at.map(|a| a.map(|v| (v * 100.0).round() / 100.0)),
                model.nodes.len(),
                visible.map(|(lo, hi)| (lo.y, hi.y))
            );
        }
        if e.source == EmitterSource::Glow {
            let (lo, hi) = lamps::glow_bounds(model).map(|(lo, hi)| (Vec3::from_array(lo), Vec3::from_array(hi))).expect("glow");
            let at = Vec3::from_array(e.light_at.expect("glow places the light"));
            if !(at.cmpge(lo - 0.001).all() && at.cmple(hi + 0.001).all()) {
                outside.push(path.clone());
            }
        }
    }
    assert!(outside.is_empty(), "lights outside their glowing geometry: {outside:?}");
    let street = out.models.get("meshes/l/light_de_streetlight_01.nif").expect("the street light is a lamp model");
    assert!(matches!(street.source, EmitterSource::Glow | EmitterSource::Override), "street light: {street:?}");
    assert!(street.light_at.is_some_and(|a| a[1] < -0.1), "the street light lights from its lantern, not its hook: {street:?}");
    // The unlit paper lantern glows nowhere: its root is right.
    let no_glow: Vec<&String> =
        out.models.iter().filter(|(p, e)| e.source == EmitterSource::NoGlow && !p.ends_with("_off.nif")).map(|(p, _)| p).collect();
    assert!(no_glow.is_empty(), "lamps without AttachLight whose glow was not found (add an override): {no_glow:?}");
}
