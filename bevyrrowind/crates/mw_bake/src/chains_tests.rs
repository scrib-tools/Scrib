//! The bake's own chains on made-up records, one after another and side by side: the same products and the same report.

use std::sync::{Arc, OnceLock};

use sf_bake::{Baker, Chain, Manifest, Store, run_chains};
use sf_records::RecordDb;
use sf_vfs::{MemSource, Vfs};
use tes3::esp::{FileType, Header, Light, LightData, Plugin, Script, Static, TES3Object};

use crate::texture_profiles::TextureSources;

fn db() -> RecordDb {
    let mut objects: Vec<TES3Object> = vec![Header { file_type: FileType::Esm, ..Header::default() }.into()];
    for i in 0..40 {
        let text = if i == 7 { "begin s7\nset x to (\nend".to_owned() } else { format!("begin s{i}\nshort n\nset n to {i}\nif ( n > 3 )\n  set n to 0\nendif\nend") };
        objects.push(Script { id: format!("s{i}"), text, ..Script::default() }.into());
        objects.push(Light { id: format!("lamp {i}"), mesh: format!("l\\light_{i}.nif"), data: LightData::default(), ..Light::default() }.into());
        objects.push(Static { id: format!("furn_chair_{i}"), mesh: format!("f\\furn_chair_{i}.nif"), ..Static::default() }.into());
    }
    let bytes = Plugin { objects }.save_bytes().unwrap();
    let vfs = Vfs::builder().mount(MemSource::new("data").with("Test.esm", bytes)).build();
    mw_records::load(&vfs, &["Test.esm".to_owned()]).unwrap().db
}

/// The manifest and what the chains report, times left out.
fn bake(at_once: usize) -> (Manifest, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("Data Files")).unwrap();
    std::fs::write(dir.path().join("Data Files/Morrowind.esm"), "").unwrap();
    let (db, vfs) = (Arc::new(db()), Arc::new(Vfs::builder().build()));
    let install = mw_install::MorrowindInstall::open(dir.path()).unwrap();
    let inputs = crate::VfsInputs::new(vfs.clone(), &install, dir.path().join("filehash.memo")).with_records(db.clone());
    let store = Store::open(dir.path().join("store")).unwrap();
    let baker: Baker = crate::model_baker(store.clone(), Arc::new(inputs));
    let paths: Vec<String> = (0..40).map(|i| format!("meshes/f/furn_chair_{i}.nif")).collect();
    let sources = TextureSources::default();
    let alpha = OnceLock::new();
    let (said, times) = run_chains(at_once, vec![
        Chain::new("objects", &[], || {
            let interact = crate::interact::bake_interact(&mut baker.clone(), &db);
            let lamps = crate::lamps::bake_lamp_emitters(&mut baker.clone(), &db);
            format!("{:?} {:?} {:?} {:?}", interact.defs, interact.failures, lamps.emitters, lamps.failures)
        }),
        Chain::new("scripts", &[], || {
            let r = crate::script::bake_scripts(&mut baker.clone(), &store, &db);
            format!("{:?} {:?}", r.failures, r.report)
        }),
        Chain::new("textures", &[], || {
            let mut baker = baker.clone();
            let delight = crate::delight::bake_delight(&mut baker, &crate::importers(), &vfs, &paths, crate::delight::DEFAULT_STRENGTH, &sources);
            let cook = crate::cook::bake_cook(&mut baker, &vfs, &delight, &sources);
            alpha.set(delight.alpha_classes).unwrap();
            format!("{:?} {:?}", delight.failures, cook.failures)
        }),
        Chain::new("catalog", &["textures"], || {
            assert!(alpha.get().is_some(), "the textures ended");
            let models = crate::catalog::catalog_models(&db, &paths, &[]);
            format!("{:?}", crate::catalog::bake_catalog(&mut baker.clone(), crate::catalog::MwCatalogSource::new(models)).map_err(|e| e.to_string()))
        }),
    ]);
    assert_eq!((said.len(), times.limit), (4, at_once));
    (baker.manifest(), said)
}

#[test]
fn chains_of_the_bake_make_and_say_the_same_side_by_side() {
    let apart = bake(1);
    for step in [crate::interact::INTERACT_DEFS, crate::script::COVERAGE, crate::script::TRANSLATE] {
        assert!(apart.0.products.keys().any(|k| k.step == step), "{step} is there");
    }
    // No model file is there: the lamps' step refuses, and says so the same way.
    assert!(apart.1[0].contains(crate::lamps::LAMP_EMITTERS), "{}", apart.1[0]);
    assert!(apart.0.products.len() > 40, "{}", apart.0.products.len());
    for _ in 0..10 {
        assert_eq!(bake(4), apart);
    }
}
