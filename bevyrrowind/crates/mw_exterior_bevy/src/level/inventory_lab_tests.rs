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
    for want in ["Add 1,000 items", "Move to a tight corner", "Fill past capacity", "Fill to heavy"] {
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
    let framing = mw_rpg_bevy::inventory_ui::framing_shot(&game.db, None, |_| None);
    assert!(framing.is_some(), "the game's records carry the Wear view's framings");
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

/// What C2's check asks for: every action of the bag has its row, each cue is a sound of the install with its file, each time
/// is a tunable, and the pack holds a piece to wear, a stack to drink from and a book to be refused.
#[test]
fn real_install_every_feel_row_has_its_sound_and_its_time() {
    use sf_ui::motion::FeelTable;
    let Some(game) = mw_testkit::game() else { return };
    let table = FeelTable::from_db(&game.db);
    for action in ["open", "close", "focus", "equip", "take_off", "use", "drop", "refuse"] {
        let row = table.resolve(&format!("inventory.{action}"), None);
        assert!(row.sound.is_some(), "{action} has a sound");
        assert!(action == "close" || row.motion.is_some() && row.time.is_some(), "{action} has a motion");
    }
    assert_eq!(table.resolve("inventory.equip", Some("armor.Heavy")).sound, Some(RecordId::new("Item Armor Heavy Up")));
    let times: Vec<&str> = mw_rpg_bevy::inventory_ui::INVENTORY_TUNABLES.iter().map(|d| d.name()).collect();
    for (id, row) in &table.0 {
        if let Some(sound) = &row.sound {
            assert!(game.db.get::<tes3::esp::Sound>(sound).is_some(), "{id}: {sound} is a sound of the install");
        }
        assert!(row.time.as_deref().is_none_or(|t| times.contains(&t)), "{id}: {:?}", row.time);
        for sound in &row.sounds {
            assert!(game.db.get::<tes3::esp::Sound>(sound).is_some(), "{id}: {sound} (more cues) is a sound of the install");
        }
    }
    // The page turn: two cues, each a record of the install whose file the VFS holds (wav or mp3).
    let page = table.resolve("inventory.switch_view", None);
    let names: Vec<&str> = std::iter::once(page.cue(0)).chain(std::iter::once(page.cue(1))).flatten().map(RecordId::as_str).collect();
    assert_eq!(names, ["book page", "book page2"], "the switch plays two page sounds in turn");
    for name in names {
        let sound = game.db.get::<tes3::esp::Sound>(&RecordId::new(name)).expect("the SOUN record");
        let file = format!("Sound/{}", sound.sound_path.trim_start_matches(['\\', '/']).replace('\\', "/"));
        let stem = file.rsplit_once('.').map_or(file.as_str(), |(s, _)| s);
        let held = ["", ".wav", ".mp3"].iter().any(|ext| {
            let candidate = if ext.is_empty() { file.clone() } else { format!("{stem}{ext}") };
            sf_vfs::VfsPath::new(&candidate).is_ok_and(|p| game.vfs.contains(&p))
        });
        assert!(held, "{name}: {file} loads from the VFS");
        println!("{name}: {file}, one of {} sounds of the install", game.db.iter::<tes3::esp::Sound>().count());
    }
    let (_, level) = crate::level::find(LEVEL).expect("the inventory level loads");
    let has = |category: &str, n: u32| level.player_items.iter().any(|(i, c)| *c >= n && item_info(&game.db, &RecordId::new(i)).category.as_str() == category);
    assert!(has("armor", 1) && has("potion", 3) && has("book", 1));
}

/// What W1's check asks for, over the game's own content and the level's pack: the inventory has a Wear view, its switch has a
/// key and a pad button, every slot's empty icon is shipped, and the head, the feet and the weapon hand each have a fitting item.
#[test]
fn real_install_the_wear_view_opens_and_the_pack_dresses_its_slots() {
    use mw_rpg_bevy::inventory_ui::{CarryCatalog, inventory_data};
    use sf_ui_inventory::InventoryView;
    use sf_ui_screens::{InventoryLayout, InventoryScreen};
    let (_, level) = crate::level::find(LEVEL).expect("the inventory level loads");
    let Some(game) = mw_testkit::game() else { return };
    let data = inventory_data(&game.db);
    let rules = mw_rpg::MwEquipRules::from_records(&game.db);
    let mut loadout = sf_rpg::Loadout::new();
    for (item, count) in &level.player_items {
        loadout.add(RecordId::new(item), *count, sf_rpg::Attrs::new()).unwrap();
    }
    let mut view = InventoryView::new(sf_rpg::Holder::Player(sf_rpg::PlayerId::HOST), data.tabs.clone(), 1.0, 1.0);
    view.sync(&loadout, &mw_rpg::slot_table(), &CarryCatalog { db: &game.db, data: &data, equip: Some(&rules) });
    let mut screen = InventoryScreen::new(view).with_layout(InventoryLayout::Carry).with_data(data, 0);
    screen.switch_view();
    assert_eq!(screen.layout, InventoryLayout::Wear);
    // It opens on the "All" entry: the whole body, and a list of what the pack can wear, grouped by the slots' order.
    screen.settle_wear();
    assert_eq!((screen.wear_slot().map(RecordId::as_str), screen.on_all(), screen.wear_aimed()), (Some("all"), true, false));
    let wearable = screen.view.rows().iter().filter(|(_, r)| !r.info.fits.is_empty()).count();
    assert!(!screen.fitting().is_empty() && screen.fitting().len() <= wearable, "{} of {wearable}", screen.fitting().len());
    let group = |s: &sf_rpg::StackId| screen.data.slots.iter().position(|(id, _)| screen.view.row(*s).is_some_and(|r| r.info.fits.contains(id)));
    let groups: Vec<_> = screen.fitting().iter().map(group).collect();
    assert!(groups.windows(2).all(|w| w[0] <= w[1]), "grouped in the slots' order: {groups:?}");
    let keys = sf_ui_bevy::UiAction::SwitchView.def().defaults;
    assert!(format!("{keys:?}").contains("KeyT") && format!("{keys:?}").contains("LeftTrigger2"), "{keys:?}");
    for (slot, layout) in &screen.data.slots {
        let icon = layout.icon.as_deref().and_then(|i| i.strip_prefix("sf_ui_content://")).expect("an icon for the empty slot");
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../../superfargoth/base/{icon}"));
        assert!(file.is_file(), "{slot}: {} is shipped", file.display());
    }
    for slot in ["helmet", "boots", "carried_right"] {
        let slot = RecordId::new(slot);
        let fitting: Vec<_> = loadout.inventory().stacks().iter()
            .filter(|s| screen.view.row(s.id).is_some_and(|r| r.info.fits.contains(&slot))).map(|s| s.item.to_string()).collect();
        assert!(!fitting.is_empty(), "{slot} has something to wear");
    }
}

/// What INV-W4 and INV-W5 need of the pack, over the real install: two things for the head and the feet, a robe, a shield and a
/// torch for the left hand, three rings for the two ring slots.
#[test]
fn real_install_the_pack_gives_the_checks_what_they_need() {
    use mw_rpg_bevy::inventory_ui::{CarryCatalog, inventory_data};
    use sf_ui_inventory::InventoryView;
    let (_, level) = crate::level::find(LEVEL).expect("the inventory level loads");
    let Some(game) = mw_testkit::game() else { return };
    let (data, rules) = (inventory_data(&game.db), mw_rpg::MwEquipRules::from_records(&game.db));
    let mut loadout = sf_rpg::Loadout::new();
    for (item, count) in &level.player_items {
        loadout.add(RecordId::new(item), *count, sf_rpg::Attrs::new()).unwrap();
    }
    let mut view = InventoryView::new(sf_rpg::Holder::Player(sf_rpg::PlayerId::HOST), data.tabs.clone(), 1.0, 1.0);
    view.sync(&loadout, &mw_rpg::slot_table(), &CarryCatalog { db: &game.db, data: &data, equip: Some(&rules) });
    let fitting = |slot: &str| -> Vec<String> {
        let slot = RecordId::new(slot);
        loadout.inventory().stacks().iter().filter(|s| view.row(s.id).is_some_and(|r| r.info.fits.contains(&slot))).map(|s| s.item.to_string()).collect()
    };
    for (slot, least) in [("helmet", 2), ("boots", 2), ("robe", 1), ("carried_left", 2), ("left_ring", 3), ("right_ring", 3)] {
        let got = fitting(slot);
        println!("{slot}: {got:?}");
        assert!(got.len() >= least, "{slot} has {got:?}");
    }
    let left = fitting("carried_left");
    let is_light = |i: &String| game.db.get::<Light>(&RecordId::new(i.as_str())).is_some_and(|l| l.data.flags.contains(tes3::esp::LightFlags::CAN_CARRY));
    assert!(left.iter().any(is_light), "a torch for the left hand: {left:?}");
    assert!(left.iter().any(|i| game.db.get::<Armor>(&RecordId::new(i.as_str())).is_some_and(|a| a.data.armor_type == tes3::esp::ArmorType::Shield)), "a shield: {left:?}");
}

/// INV-6b over the real content: the new game's bag holds the `player` record's whole inventory, worn, and the body
/// built from it is the one the record gives; the kit's cuirass puts its part on the body, off it what lies under is back.
#[test]
fn real_install_the_body_wears_the_starting_clothes_and_the_packs_cuirass() {
    use sf_character::{CharacterSource, CharacterState, View, resolve_recipe};
    use tes3::esp::{Armor, ArmorType, Npc};
    let (_, level) = crate::level::find(LEVEL).expect("the inventory level loads");
    let Some(game) = mw_testkit::game() else { return };
    let mut rpg = Rpg::new(game.db.clone()).expect("the RPG host");
    rpg.give_starting_outfit();
    let player = game.db.get::<Npc>(&RecordId::new("player")).expect("the player record");
    let mut listed: Vec<_> = player.inventory.iter().map(|(n, i)| (RecordId::new(i.as_str()), n.unsigned_abs())).collect();
    let mut bag: Vec<_> = rpg.state.pc.loadout.inventory().stacks().iter().map(|s| (s.item.clone(), s.count)).collect();
    listed.sort();
    bag.sort();
    println!("the player record's inventory: {listed:?}");
    assert_eq!(bag, listed, "nothing in the record is left out");
    assert_eq!(mw_rpg::worn_items(&rpg.state.pc.loadout).len(), bag.len(), "all of it worn");

    let actors = mw_actors::MwActors::new(game.db.clone(), game.vfs.clone());
    let build = |worn: Option<Vec<RecordId>>| {
        let recipe = actors.recipe("NPC_", &RecordId::new("player"), &CharacterState { worn, held: None, person: None }).expect("the player");
        resolve_recipe(&actors, actors.slots(), &recipe, View::ThirdPerson).expect("an outfit")
    };
    let worn = |rpg: &Rpg| Some(mw_rpg::worn_items(&rpg.state.pc.loadout));
    let start = build(worn(&rpg));
    assert_eq!(start.key, build(None).key, "the starting body is the record's");
    assert_ne!(start.key, build(Some(Vec::new())).key, "which is not the undressed one");

    let cuirass = level.player_items.iter().map(|(i, _)| RecordId::new(i)).find(|i| {
        game.db.get::<Armor>(i).is_some_and(|a| a.data.armor_type == ArmorType::Cuirass)
    });
    let cuirass = cuirass.expect("the pack has a cuirass");
    let rules = mw_rpg::MwEquipRules::from_records(&game.db);
    let stack = rpg.state.pc.loadout.add(cuirass.clone(), 1, sf_rpg::Attrs::new()).unwrap();
    rules.equip(&mut rpg.state.pc.loadout, stack).unwrap();
    let with = build(worn(&rpg));
    let (only, bare) = (build(Some(vec![cuirass.clone()])), build(Some(Vec::new())));
    let parts: Vec<_> = only.parts.iter().filter(|p| !bare.parts.contains(p)).collect();
    assert!(!parts.is_empty() && parts.iter().all(|p| with.parts.contains(p) && !start.parts.contains(p)), "{cuirass}: {parts:?}");
    rpg.state.pc.loadout.unequip(mw_rpg::MwSlot::Cuirass.id()).expect("taken off");
    assert_eq!(build(worn(&rpg)).key, start.key, "the shirt is back");
}

/// Every bone an `inv.framing` row names is on the player's own skeleton, and at rest its shot shows that bone in the left
/// third of a 16:9 picture, as the whole-body shots do. (The creation screen's rows have a column of their own.)
#[test]
fn real_install_every_framing_finds_its_bone_and_holds_it_on_the_left() {
    use glam::Vec3;
    use mw_rpg_bevy::inventory_ui::framing_shot;
    use sf_character::CharacterSource;
    let Some(game) = mw_testkit::game() else { return };
    let actors = mw_actors::MwActors::new(game.db.clone(), game.vfs.clone());
    let player = actors.recipe("NPC_", &RecordId::new("player"), &sf_character::CharacterState::default()).expect("the player");
    let Some(rig) = mw_testkit::body(player.skeleton.as_str()) else { return };
    let rest = rig.skeleton.rest_model();
    // Body space: x to the body's right, which is -x of the engine's axes.
    let bone = |name: &str| rig.skeleton.find(name).map(|j| Vec3::from(rest[j].translation) * player.scale * Vec3::new(-1.0, 1.0, 1.0));
    let rows: Vec<_> = game.db.iter::<sf_ui_inventory::FramingDef>().filter(|(_, f)| f.bone.is_some() && !f.slots[0].as_str().starts_with("chargen")).collect();
    let parts = ["head", "chest", "left_hand", "right_hand", "legs", "feet", "weapon", "shield"];
    assert!(parts.iter().all(|p| rows.iter().any(|(id, _)| id.as_str() == *p)), "{rows:?}");
    for (id, row) in rows {
        let at = bone(row.bone.as_deref().unwrap()).unwrap_or_else(|| panic!("{id}: {:?} on {}", row.bone, player.skeleton));
        let shot = framing_shot(&game.db, Some(&row.slots[0]), bone).unwrap();
        let engine = |v: Vec3| v * Vec3::new(-1.0, 1.0, 1.0);
        let view = glam::camera::rh::view::look_at_mat4(engine(shot.eye), engine(shot.aim), Vec3::Y);
        let seen = (glam::camera::rh::proj::directx::perspective(shot.fov_deg.to_radians(), 16.0 / 9.0, 0.05, 100.0) * view).project_point3(engine(at));
        println!("{id}: bone {at}, on screen {seen}");
        assert!(shot.eye.y > 0.25, "{id}: the eye is off the ground: {}", shot.eye);
        assert!((-0.95..-0.33).contains(&seen.x) && seen.y.abs() < 0.8, "{id}: {seen}");
    }
}

/// INV-4's reach over the game's own content: every item of the pack offers Drop beside its main verb and has a record that
/// can lie on the ground, and the pack holds a stack to count.
#[test]
fn real_install_every_pack_item_can_be_dropped() {
    let (_, level) = crate::level::find(LEVEL).expect("the inventory level loads");
    let Some(game) = mw_testkit::game() else { return };
    let data = mw_rpg_bevy::inventory_ui::inventory_data(&game.db);
    for (item, _) in &level.player_items {
        let info = mw_rpg_bevy::inventory_ui::carry_info(&game.db, &data, &RecordId::new(item));
        let category = data.category(&info.category).expect("a category row");
        assert!(category.more.iter().any(|v| v.verb == sf_ui_inventory::SideVerb::Drop), "{item}");
        assert!(mw_world::source::resolve_base(&game.db, item).is_some_and(|b| b.model.is_some()), "{item} has a model");
    }
    assert!(level.player_items.iter().any(|(i, n)| *n > 1 && i != "gold_001"));
}

/// "Fill to heavy" lands strictly between the heavy ratio and the limit, for any starting load below the band, whatever the
/// weights; inside or past the band it adds nothing. Synthetic weights, made-up ids.
#[test]
fn fill_to_heavy_lands_in_the_band() {
    let candidates: Vec<(RecordId, f32)> = [("anvil", 90.0), ("brick", 37.5), ("cup", 4.0), ("dust", 0.1), ("air", 0.0)]
        .into_iter()
        .map(|(id, w)| (RecordId::new(id), w))
        .collect();
    let total = |plan: &[(RecordId, u32)]| -> f64 {
        plan.iter().map(|(id, n)| f64::from(candidates.iter().find(|(c, _)| c == id).unwrap().1) * f64::from(*n)).sum()
    };
    for (carried, capacity, ratio) in [(0.0, 250.0, 0.75), (40.0, 250.0, 0.75), (10.0, 80.0, 0.5), (0.0, 600.0, 0.95), (100.0, 250.0, 0.0)] {
        let plan = plan_fill_to_heavy(&candidates, carried, capacity, ratio);
        let after = carried + total(&plan);
        assert!(after > capacity * ratio && after < capacity, "{carried}/{capacity} at {ratio}: {after}");
        assert!(plan.iter().all(|(id, _)| id.as_str() != "air"), "a weightless item adds nothing");
    }
    assert!(plan_fill_to_heavy(&candidates, 200.0, 250.0, 0.75).is_empty(), "already in the band");
    assert!(plan_fill_to_heavy(&candidates, 300.0, 250.0, 0.75).is_empty(), "already past the limit");
    assert!(plan_fill_to_heavy(&candidates, 0.0, 0.0, 0.75).is_empty(), "no capacity");
}
