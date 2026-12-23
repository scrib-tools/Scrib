//! BG-42 / IN-38 reachability over the real install: the breakables table the game builds
//! (`mw_interaction_bevy::breakable::insert_records`, as `exterior.rs` calls it) lists `CONT`
//! crates, barrels, urns and sacks (classed by their model, `mw_interaction::breakable` "Set"), and
//! every crate and barrel placed on the Seyda Neen docks (chargen's, which only its own script
//! disables) gets the destructible def the index hook
//! attaches on R0 activation (`index.rs` `activated` -> `breakable::attach`): the def the shell's
//! `Destructibles` registers and the dev key `Delete` breaks (`dev_break` on the focused placement).
//! CHECK IN-38b3: what those containers spill when broken (seeded and spilled by the game's code),
//! each kept stack a placeable item prompting Take.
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
    let mut content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &mut content.db;
    mw_interaction::break_class::register_kinds(db).unwrap();
    let source = db.add_source("breakables", &[]);
    let shipped = mw_base::GAME.text("records/breakables.ron");
    sf_records::apply_record_file(db, source, &shipped, sf_records::RecordFormat::Ron).unwrap();
    let db = &*db;

    // The table as the game inserts it (the startup log line's counts).
    let mut app = App::new();
    let _statics = insert_records(&mut app, db);
    let table = app.world().resource::<BreakablesTable>().clone();
    let (_, counts) = BreakablesTable::build(db, &mw_interaction_bevy::breakable::named_tokens(db));
    eprintln!("breakables: {} records, {:?}, refused {:?}, {} statics", table.0.len(), counts.breakable, counts.refused, counts.statics);
    // Classes by name: this crate reaches `mw_interaction`'s types only through the shell.
    let mut containers: BTreeMap<String, u32> = BTreeMap::new();
    for (id, b) in table.0.iter() {
        if db.get::<Container>(id).is_some() {
            assert!(b.spills, "{}", id.as_str());
            *containers.entry(b.class.id.as_str().to_owned()).or_default() += 1;
        }
    }
    eprintln!("CONT listed per class: {containers:?}");
    let logged: BTreeMap<String, u32> = counts.breakable.iter().map(|(c, n)| (c.as_str().to_owned(), *n)).collect();
    for class in ["crate", "barrel", "urn", "sack"] {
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
    let class_names: Vec<String> = docks.iter().map(|(_, _, _, l)| l.as_ref().map_or_else(|| "unlisted".to_owned(), |b| b.class.id.as_str().to_owned())).collect();
    assert_eq!(class_names.iter().filter(|c| *c == "crate").count(), 4, "{docks:?}");
    assert_eq!(class_names.iter().filter(|c| *c == "barrel").count(), 4, "{docks:?}");
    assert_eq!(docks.len(), 8, "{docks:?}");
    for (_, base, ..) in &docks {
        let def = attach(app.world(), base, None).unwrap_or_else(|| panic!("{} gets no def", base.as_str()));
        let d = def.destructible.as_ref().expect("a destructible def");
        assert!(d.health > 0.0, "{}", base.as_str());
        assert!(def.material.is_some(), "{}", base.as_str());
    }
}

/// CHECK IN-38b3: what the dock crates and barrels spill when broken, through the game's own code:
/// each placement's store seeded as opening it does (`container_store`, player level 1), thinned
/// by `spill_stacks` at no overkill (a plain break), each kept stack a placeable record
/// (`resolve_base`, as the spill spawns it) whose prompt is the player's Take (or Read).
#[test]
#[ignore = "needs a Morrowind install; proves IN-38b3 is reachable: a broken dock crate spills takeable items"]
fn seyda_neen_dock_crates_spill_takeable_items() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;

    let mut spilling = 0;
    for grid in DOCK_CELLS {
        let cell = db.get::<Cell>(&mw_records::keys::exterior(grid)).expect("Seyda Neen cell");
        let mut refs: Vec<_> = cell.references.iter().collect();
        refs.sort_unstable_by_key(|(key, _)| **key);
        for (&(source, refr), r) in refs {
            let base = RecordId::new(&r.id);
            let Some(c) = db.get::<Container>(&base) else { continue };
            let mesh = c.mesh.to_ascii_lowercase();
            if !(mesh.contains("contain_crate") || mesh.contains("contain_barrel")) {
                continue;
            }
            let id = mw_world::ids::placement_id(&db.source(sf_records::SourceId(source)).name, refr);
            let mut state = mw_rpg_bevy::dialogue::RpgState::default();
            let store = mw_rpg_bevy::inventory::container_store(&mut state, db, sf_ai::ActorKey(id.0), &base, 1);
            let stacks = store.loadout.inventory().stacks().to_vec();
            // The adapter's default spill values (`SpillParams`, not nameable from this crate).
            #[allow(clippy::default_trait_access)]
            let loose = mw_rpg_bevy::breakable::spill_stacks(db, &stacks, 1, 0.0, false, |_| false, &Default::default());
            let words: Vec<String> = loose
                .iter()
                .map(|s| {
                    let (item, l) = (&s.item, &s.loose);
                    assert!(mw_world::source::resolve_base(db, item.as_str()).is_some(), "{}: no placeable record", item.as_str());
                    let (_, verb) = mw_player_bevy::activatable(db, item.as_str()).unwrap_or_else(|| panic!("{} not activatable", item.as_str()));
                    assert!(matches!(verb, Some("Take" | "Read")), "{}: prompt {verb:?}", item.as_str());
                    format!("{} x{}", item.as_str(), l.count)
                })
                .collect();
            eprintln!("{grid:?} {} ({}): {} stacks -> spills {words:?}", base.as_str(), c.mesh, stacks.len());
            if !loose.is_empty() {
                spilling += 1;
            }
        }
    }
    assert!(spilling > 0, "a dock crate or barrel spills something");
}
