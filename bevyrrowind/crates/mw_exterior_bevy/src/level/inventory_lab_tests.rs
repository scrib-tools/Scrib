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
/// records come out heaviest first; the game's content (install + mods) carries the Wear view's framings.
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
    assert!(framing.is_some_and(|f| !f.shots.is_empty()), "the game's records carry the Wear view's framings");
}

/// What C1's check asks for, over the game's own content: the tabs have their word and an icon file that exists, the sort
/// control has several orders, and the pack holds something to wear with a number, two weapons to compare and a potion.
#[test]
fn real_install_the_carry_view_has_its_tabs_sorts_and_verbs() {
    let (_, level) = crate::level::find(LEVEL).expect("the inventory level loads");
    let Some(game) = mw_testkit::game() else { return };
    let data = mw_rpg_bevy::inventory_ui::inventory_data(&game.db);
    let tabs: Vec<&str> = data.tabs.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(tabs, ["all", "weapon", "apparel", "magic", "misc", "equipped"]);
    for tab in &data.tabs {
        assert!(!tab.label.starts_with('s') || !tab.label.ends_with("Tab"), "{} has the install's word", tab.label);
        let icon = tab.icon.as_deref().and_then(|i| i.strip_prefix("sf_ui_content://")).expect("a UI content path");
        let relative = format!("../../../superfargoth/base/{icon}");
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        assert!(file.is_file(), "{} is shipped", file.display());
    }
    assert!(data.sorts.len() > 1, "the sort control has something to cycle");
    let pack: Vec<_> = level.player_items.iter().map(|(i, _)| mw_rpg_bevy::inventory_ui::carry_info(&game.db, &data, &RecordId::new(i))).collect();
    for info in &pack {
        eprintln!("{}: {} {:?} {:?}", info.category, info.name, info.stats, info.line);
        assert!(data.category(&info.category).is_some(), "{} has a category row", info.name);
    }
    let of = |category: &str| pack.iter().filter(|i| i.category.as_str() == category).collect::<Vec<_>>();
    assert!(of("weapon").len() >= 2 && of("weapon").iter().all(|w| w.stat("damage").is_some() && w.line.is_some()));
    assert!(of("armor").iter().any(|a| a.stat("armor").is_some() && a.line.is_some()));
    assert!(of("potion").iter().all(|p| p.line.as_ref().is_some_and(|l| !l.contains("sEffect"))), "effects in the install's words");
    let offered = |category: &str| data.category(&RecordId::new(category)).is_some_and(|c| !c.verbs.is_empty());
    assert!(offered("weapon") && offered("armor") && offered("potion") && !offered("book"));
}
