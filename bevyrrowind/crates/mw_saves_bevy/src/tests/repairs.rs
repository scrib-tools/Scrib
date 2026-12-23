//! The player's own repairs, through a real save file.

use mw_rpg_bevy::effects::test_records;
use mw_rpg_bevy::self_repair::{self, RepairEvent, RepairOpen, RepairRequest, RepairSession};
use sf_rpg::{AttrValue, Attrs};
use tes3::esp::{RepairItem, Weapon, WeaponType};

use super::*;

/// The bag: item, pieces, condition.
fn bag(app: &App) -> Vec<(String, u32, Option<AttrValue>)> {
    let health = RecordId::new(mw_rpg::ATTR_HEALTH);
    let stacks = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks();
    stacks.iter().map(|s| (s.item.as_str().to_owned(), s.count, s.attrs.get(&health).cloned())).collect()
}

/// Used by the game's own host, not only stored: the hammer's uses and the sword's condition come back in a new process.
#[test]
fn a_half_used_hammer_comes_back_half_used() {
    let root = temp_root("half-used");
    let mut db = test_records::db(&[]);
    {
        let db = Arc::get_mut(&mut db).unwrap();
        let src = db.add_source("gear", &[]);
        let mut sword = Weapon { id: "reed_sword".into(), ..Default::default() };
        (sword.data.health, sword.data.weapon_type) = (1000, WeaponType::LongBladeOneHand);
        db.define(src, RecordId::new("reed_sword"), sword).unwrap();
        let mut hammer = RepairItem { id: "clay_hammer".into(), ..Default::default() };
        (hammer.data.uses, hammer.data.quality) = (4, 0.5);
        db.define(src, RecordId::new("clay_hammer"), hammer).unwrap();
    }
    let start = |root: PathBuf| {
        let mut app = drop_app(root, &db);
        if !app.world().contains_resource::<sf_stats_bevy::StatTableRes>() {
            mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
        }
        self_repair::add(&mut app);
        app.add_plugins(bevy_time::TimePlugin)
            .insert_resource(bevy_time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(50)));
        app.update();
        app
    };
    let mut app = start(root.clone());
    let worn = Attrs::new().with(mw_rpg::ATTR_HEALTH, AttrValue::Int(5));
    let [sword, tool] = [("reed_sword", 1, worn), ("clay_hammer", 2, Attrs::new())]
        .map(|(id, n, attrs)| app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(id), n, attrs).unwrap());
    app.world_mut().write_message(RepairOpen { player: PlayerId::HOST, tool });
    app.update();
    for _ in 0..2 {
        app.world_mut().write_message(RepairRequest::Mend(sword));
        app.update();
    }
    let note = app.world().resource::<RepairSession>().open.as_ref().and_then(|s| s.note.clone());
    assert!(matches!(note, Some(RepairEvent::Tried { .. })), "{note:?}");
    let before = bag(&app);
    let hammers: Vec<_> = before.iter().filter(|(id, ..)| id == "clay_hammer").map(|(_, n, uses)| (*n, uses.clone())).collect();
    assert_eq!(hammers, [(1, None), (1, Some(AttrValue::Int(2)))], "one whole, one half used");
    let file = save_file(&mut app);

    let mut app = start(root.clone());
    assert_eq!(bag(&app), []);
    load_file(&mut app, file);
    assert_eq!(bag(&app), before);
    let _ = std::fs::remove_dir_all(&root);
}
