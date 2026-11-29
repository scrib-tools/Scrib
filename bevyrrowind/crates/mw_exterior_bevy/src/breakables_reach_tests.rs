//! BG-42 / IN-38 reachability over the real install: the breakables table the game builds
//! (`mw_interaction_bevy::breakable::insert_records`, as `exterior.rs` calls it) lists `CONT`
//! crates, barrels, urns and sacks (classed by their model, `mw_interaction::breakable` "Set"), and
//! every crate and barrel placed on the Seyda Neen docks (chargen's, which only its own script
//! disables) gets the destructible def the index hook
//! attaches on R0 activation (`index.rs` `activated` -> `breakable::attach`): the def the shell's
//! `Destructibles` registers and the dev key `Delete` breaks (`dev_break` on the focused placement).
//! Ignored: needs a Morrowind install (skips with a line when it is missing).

use std::collections::BTreeMap;

use bevy::app::App;
use mw_interaction_bevy::breakable::{BreakablesTable, attach, insert_records};
use sf_records::RecordId;
use tes3::esp::{Cell, Container};

/// Seyda Neen's cells with dock crates and barrels: (-2, -9), (-1, -9), (-2, -10).
const DOCK_CELLS: [(i32, i32); 3] = [(-2, -9), (-1, -9), (-2, -10)];

#[test]
#[ignore = "needs a Morrowind install; proves IN-38 is reachable: the Seyda Neen dock crates break"]
fn seyda_neen_dock_crates_are_breakable() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;

    // The table as the game inserts it (the startup log line's counts).
    let mut app = App::new();
    let _statics = insert_records(&mut app, db);
    let table = app.world().resource::<BreakablesTable>().clone();
    let (_, counts) = BreakablesTable::build(db);
    eprintln!("breakables: {} records, {:?}, refused {:?}, {} statics", table.0.len(), counts.breakable, counts.refused, counts.statics);
    // Classes by name: this crate reaches `mw_interaction`'s types only through the shell.
    let mut containers: BTreeMap<String, u32> = BTreeMap::new();
    for (id, b) in table.0.iter() {
        if db.get::<Container>(id).is_some() {
            assert!(b.spills, "{}", id.as_str());
            *containers.entry(format!("{:?}", b.class)).or_default() += 1;
        }
    }
    eprintln!("CONT listed per class: {containers:?}");
    let logged: BTreeMap<String, u32> = counts.breakable.iter().map(|(c, n)| (format!("{c:?}"), *n)).collect();
    for class in ["Crate", "Barrel", "Urn", "Sack"] {
        assert!(containers.get(class).copied().unwrap_or(0) > 0, "no {class} container listed");
        assert_eq!(logged.get(class), containers.get(class), "{class} count in the log line");
    }

    // Every crate and barrel placed on the docks: listed, and the index hook's def breaks it.
    let mut docks = Vec::new();
    for grid in DOCK_CELLS {
        let cell = db.get::<Cell>(&mw_records::keys::exterior(grid)).expect("Seyda Neen cell");
        for r in cell.references.values() {
            let base = RecordId::new(&r.id);
            let Some(c) = db.get::<Container>(&base) else { continue };
            let mesh = c.mesh.to_ascii_lowercase();
            if mesh.contains("contain_crate") || mesh.contains("contain_barrel") {
                docks.push((grid, base, c.mesh.clone(), table.get(&RecordId::new(&r.id))));
            }
        }
    }
    for (grid, base, mesh, listed) in &docks {
        eprintln!("{grid:?} {} ({mesh}): {listed:?}", base.as_str());
    }
    // Chargen's four crates and three barrels (only ever `Disable`d by `CharGenClassNPC`) and the
    // fatigue barrel: every one listed, and the index hook's def breaks it.
    let class_names: Vec<String> = docks.iter().map(|(_, _, _, l)| l.map_or_else(|| "unlisted".to_owned(), |b| format!("{:?}", b.class))).collect();
    assert_eq!(class_names.iter().filter(|c| *c == "Crate").count(), 4, "{docks:?}");
    assert_eq!(class_names.iter().filter(|c| *c == "Barrel").count(), 4, "{docks:?}");
    assert_eq!(docks.len(), 8, "{docks:?}");
    for (_, base, ..) in &docks {
        let def = attach(app.world(), base, None).unwrap_or_else(|| panic!("{} gets no def", base.as_str()));
        let d = def.destructible.as_ref().expect("a destructible def");
        assert!(d.health > 0.0, "{}", base.as_str());
        assert!(def.material.is_some(), "{}", base.as_str());
    }
}
