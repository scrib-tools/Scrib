//! Distant light dots (`FarLight::visible_source`, BG-294) over every exterior light reference of the install:
//! a light record without a model gets no dot (the 207 `Ghostgate Glow` fence lights among them), every one with
//! a model keeps it. Counts are printed (`-- --nocapture`). Skips (passes) without a Morrowind install.

use std::collections::BTreeMap;

use mw_bake::far::MwFarSource;
use mw_install::MorrowindInstall;
use sf_records::RecordId;
use sf_vfs::Vfs;
use tes3::esp::{Cell, CellFlags, Light};

#[test]
#[ignore = "needs a Morrowind install; BG-294 counts of distant light dots"]
fn lights_without_a_model_get_no_dot_and_modelled_ones_keep_theirs() {
    let Ok((install, _)) = MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
    let db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
    let source = MwFarSource::build(&db);
    // Per light id: (exterior refs, had a dot before = lit, has one now = lit with a source).
    let mut by_id: BTreeMap<String, (u32, bool, bool)> = BTreeMap::new();
    for (_, cell) in db.iter::<Cell>() {
        if cell.data.flags.contains(CellFlags::IS_INTERIOR) {
            continue;
        }
        for reference in cell.references.values().filter(|r| r.deleted != Some(true)) {
            let Some(light) = db.get::<Light>(&RecordId::new(&reference.id)) else { continue };
            let far = source.light_of(&reference.id);
            let e = by_id.entry(reference.id.to_ascii_lowercase()).or_insert((0, false, false));
            e.0 += 1;
            e.1 = far.intensity > 0.0;
            e.2 = far.intensity > 0.0 && far.visible_source;
            assert_eq!(far.visible_source, !light.mesh.trim().is_empty(), "{}: the source is the model", reference.id);
        }
    }
    let before: u32 = by_id.values().filter(|e| e.1).map(|e| e.0).sum();
    let after: u32 = by_id.values().filter(|e| e.2).map(|e| e.0).sum();
    let fence = by_id.get("ghostgate glow").map_or((0, 0), |e| (e.0, if e.2 { e.0 } else { 0 }));
    eprintln!("exterior light refs with a dot: before {before}, after {after}; ghostgate glow refs {} with a dot after {}", fence.0, fence.1);
    assert_eq!(fence, (207, 0), "none of the 207 fence lights keeps a dot");
    let modelled_before: u32 = by_id
        .iter()
        .filter(|(id, e)| e.1 && !db.get::<Light>(&RecordId::new(id)).is_some_and(|l| l.mesh.trim().is_empty()))
        .map(|(_, e)| e.0)
        .sum();
    assert_eq!(after, modelled_before, "every modelled light that had a dot keeps it");
}
