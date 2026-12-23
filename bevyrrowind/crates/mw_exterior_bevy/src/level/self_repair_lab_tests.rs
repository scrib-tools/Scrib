//! The repair room's reach (`levels/self-repair.ron`, scene `level-self-repair`, check SR-1): the level and its panel load,
//! the scene switches repairing on, the damaged iron and the hammers reach the player, the bag offers "Repair" on them and
//! Use opens a session over all of it; over a real install its ids are what the check needs. The screen itself:
//! `mw_rpg_bevy` `self_repair_screen_tests` (`a_whole_repair_with_the_pad_alone`).
use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use mw_game_core::player::PlayerBody;
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::inventory::ItemRecords;
use mw_rpg_bevy::item_use::UseItemRequest;
use mw_rpg_bevy::self_repair::{RepairSession, bench};
use sf_records::{RecordDb, RecordFormat, RecordId};
use sf_rpg::PlayerId;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use tes3::esp::RepairItem;

use super::alchemy_lab_tests::on_in_the_scene;
use super::gear_wear_lab_tests::db as made_up_iron;

const LEVEL: &str = "self-repair";
const SWITCH: &str = "self_repair.enabled";
const HAMMER: &str = "hammer_repair";

fn level() -> sf_level::Level {
    crate::level::find(LEVEL).expect("the repair room loads").1
}

fn on() -> bool {
    on_in_the_scene("level-self-repair", LEVEL, "SR-1", SWITCH)
}

#[test]
fn the_repair_room_loads_and_the_scene_switches_it_on() {
    let level = level();
    assert_eq!(level.problems(), Vec::<String>::new());
    assert_eq!(level.player_items, [(HAMMER.to_owned(), 2)]);
    let kit = crate::level::kit::find(LEVEL).expect("the kit parses").expect("the level has a kit");
    assert_eq!(kit.tunables().collect::<Vec<_>>(), [SWITCH]);
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["SR-1"]);

    let mut db = RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    let src = db.add_source("base", &[]);
    // Its patches of the framework's rows find nothing here; the rows it defines are read.
    let _ = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text("records/inventory.ron"), RecordFormat::Ron).unwrap();
    let mut data = sf_ui_inventory::InventoryData::from_db(&db);
    let on = on();
    data.offer(|name| on && name == SWITCH);
    let tools = &data.categories.iter().find(|(id, _)| id.as_str() == "repair").expect("the hammers' row").1;
    assert_eq!(tools.verbs.iter().map(|v| v.label.as_str()).collect::<Vec<_>>(), ["inventory-verb-repair"]);
}

/// The records are made up under the level's ids.
#[test]
fn the_damaged_iron_and_the_hammers_reach_the_player_and_use_opens_the_repair() {
    let level = level();
    let mut db = made_up_iron();
    let made_up = Arc::get_mut(&mut db).expect("not shared yet");
    let src = made_up.add_source("room", &[]);
    let mut hammer = RepairItem { id: HAMMER.into(), ..RepairItem::default() };
    (hammer.data.uses, hammer.data.quality) = (3, 0.5);
    made_up.define(src, RecordId::new(HAMMER), hammer).unwrap();

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
    app.insert_resource(Rpg::new(db.clone()).expect("rpg host")).insert_resource(ItemRecords(db.clone()));
    mw_rpg_bevy::item_use::add(&mut app);
    mw_rpg_bevy::self_repair::add(&mut app);
    super::add(&mut app, &level);
    app.world_mut().write_message(SetTunable::new(SWITCH, on().to_string(), SetBy::Console));
    app.world_mut().spawn(PlayerBody);
    for _ in 0..3 {
        app.update();
    }

    let loadout = &app.world().resource::<Rpg>().state.pc.loadout;
    let hammers = loadout.inventory().stacks().iter().find(|s| s.item == RecordId::new(HAMMER)).expect("hammers");
    assert_eq!(hammers.count, 2);
    let stack = hammers.id;
    app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    app.update();
    let session = app.world().resource::<RepairSession>().open.clone().expect("Use on the hammer opens it");
    let loadout = &app.world().resource::<Rpg>().state.pc.loadout;
    let bench = bench(&db, loadout, &session);
    assert_eq!(bench.tool.map(|(_, _, t)| t.uses), Some(3));
    let mut rows: Vec<_> = bench.rows.iter().map(|d| (d.item.clone(), u32::try_from(d.condition).ok())).collect();
    let mut wanted: Vec<_> = level.player_worn.iter().map(|w| (RecordId::new(&w.item), w.condition)).collect();
    rows.sort();
    wanted.sort();
    assert_eq!(rows, wanted, "every piece of the level is there to be mended");
    assert!(bench.rows.iter().all(|d| loadout.is_equipped(d.stack)), "and worn");
}

/// Over the real install: the hammer is a repair tool, every piece goes on and is damaged; prints how much it lacks.
#[test]
#[ignore = "needs a Morrowind install; proves what check SR-1 asks for is on the player"]
fn real_install_the_hammers_and_the_damaged_iron_are_real() {
    let db = mw_testkit::vanilla().expect("a Morrowind install").db.clone();
    let mut rpg = Rpg::new(db.clone()).expect("rpg host");
    let level = level();
    for (item, _) in &level.player_items {
        let tool = db.get::<RepairItem>(&RecordId::new(item)).unwrap_or_else(|| panic!("{item} is no repair tool"));
        println!("{item} ({}): {} uses, quality {}", tool.name, tool.data.uses, tool.data.quality);
        assert!(tool.data.uses > 0 && tool.data.quality > 0.0);
    }
    for worn in &level.player_worn {
        mw_rpg_bevy::wear::put_on(&mut rpg, &worn.item, worn.condition).expect("goes on");
    }
    let rows = mw_rpg::damaged(&db, &rpg.state.pc.loadout);
    println!("{:?}", rows.iter().map(|d| (d.item, d.condition, d.max)).collect::<Vec<_>>());
    assert_eq!(rows.len(), level.player_worn.len());
}
