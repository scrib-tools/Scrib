//! The inventory scene's reach: the level and its kit load, the kit's rows are the lab's actions, the pack's items
//! are item records of the real install, and the bulk rows find enough records.
use super::*;

/// The level loads with its two spawns and a pack, and the kit's every action is registered by the lab.
#[test]
fn the_inventory_level_and_kit_load_and_every_row_is_bound() {
    let (_, level) = crate::level::find(LEVEL).expect("the inventory level loads");
    assert!(level.spawn("start").is_some() && level.spawn("corner").is_some());
    assert!(!level.player_items.is_empty(), "a stocked pack");
    let kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    let labels: Vec<&str> = kit.rows().map(sf_scenekit_bevy::sf_scenekit::Row::label).collect();
    for want in ["Add 1,000 items", "Move to a tight corner", "Fill past capacity"] {
        assert!(labels.contains(&want), "{want} in {labels:?}");
    }
}

/// Over the real install: every item of the pack is an item record, 1,000 named records exist, and the heaviest
/// records come out heaviest first; the game's content (install + mods) carries the character screen's framings.
#[test]
fn real_install_the_pack_items_exist_and_the_bulk_rows_find_records() {
    let (_, level) = crate::level::find(LEVEL).expect("the inventory level loads");
    let Some(content) = mw_testkit::vanilla() else { return };
    let db = &content.db;
    for (item, _) in &level.player_items {
        let info = item_info(db, &RecordId::new(item));
        assert!(!info.name.is_empty() && info.name != *item || info.weight > 0.0, "{item} is an item record");
    }
    assert_eq!(bulk_items(db, BULK_STACKS).len(), BULK_STACKS);
    let heavy = heaviest(db, FILL_RECORDS);
    assert_eq!(heavy.len(), FILL_RECORDS);
    assert!(item_info(db, &heavy[0]).weight >= item_info(db, &heavy[1]).weight);
    let Some(game) = mw_testkit::game() else { return };
    let framing = mw_rpg_bevy::inventory_ui::framing_request(&game.db, &mw_rpg_bevy::inventory_ui::InventoryCameraSettings::default());
    assert!(framing.is_some_and(|f| !f.shots.is_empty()), "the game's records carry the character screen's framings");
}
