//! SH-46 reachability over the real install: the Census and Excise Office (scene `census-lamps-v2`)
//! has lamps for the shadow budget (`LIGH` placements, each spawned with `BudgetedShadow` by
//! `mw_assets::lights::spawn_light`) and world geometry for their static layer: its `STAT`
//! placements carry a model and get `LampShadowMobility::Static` from the predicate `NifSpawner`
//! applies at spawn (`exterior::lamp_shadow_mobility`, local-shadows §3.1).
//! Ignored: needs a Morrowind install (skips with a line when it is missing).

use std::collections::BTreeMap;

use sf_sky_bevy::lamp_cache::LampShadowMobility;
use sf_world::PlacementClass;

use crate::exterior::lamp_shadow_mobility;

const CELL: &str = "Seyda Neen, Census and Excise Office";

#[test]
#[ignore = "needs a Morrowind install; proves SH-46 is reachable: census lamps and static casters"]
fn census_office_has_lamps_and_static_casters() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let cell = mw_world::find_cell(db, CELL).expect("census cell");

    let mut classes: BTreeMap<String, u32> = BTreeMap::new();
    let (mut lamps, mut statics) = (0, 0);
    for (&(_, index), reference) in &cell.references {
        let Some(p) = mw_world::source::placement(db, "Morrowind.esm", index, reference) else { continue };
        *classes.entry(format!("{:?}", p.class)).or_default() += 1;
        let mark = lamp_shadow_mobility(p.class);
        match p.class {
            PlacementClass::Light => lamps += 1,
            PlacementClass::Static if p.model.is_some() => {
                assert_eq!(mark, Some(LampShadowMobility::Static), "{}", reference.id);
                statics += 1;
            }
            _ => assert_eq!(mark, None, "{} ({:?}) is left to the caster scan", reference.id, p.class),
        }
    }
    eprintln!("{CELL}: {lamps} lamps, {statics} static casters, classes {classes:?}");
    assert!(lamps > 0, "no lamp in {CELL}");
    assert!(statics >= 10, "too few static casters in {CELL}: {statics}");
}
