//! What a container refuses ([`crate::inventory::can_store`]), through the window's own events over made-up records.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Attrs, CharacterRpg, Holder, PlayerId};
use sf_ui_bevy::{ScreenStackRes, Toasts};
use sf_ui_screens::{ContainerEvent, ContainerIntent};
use sf_world::PlacementId;
use tes3::esp::{Container, ContainerFlags, GameSetting, GameSettingValue, MiscItem, Npc};

use crate::dialogue::Rpg;
use crate::inventory::{ItemRecords, ItemsTaken, TakenSource};
use crate::inventory_ui::{OpenContainer, host_containers};

const KEY: ActorKey = ActorKey(5);
const PLAYER: Holder = Holder::Player(PlayerId::HOST);

/// The window's host over a store of `record` holding `inside` bricks of weight 2, the player with ten.
fn app(record: &str, inside: u32) -> (App, Entity) {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let mut brick = MiscItem { id: "test_brick".into(), ..MiscItem::default() };
    brick.data.weight = 2.0;
    db.define(src, RecordId::new("test_brick"), brick).unwrap();
    db.define(src, RecordId::new("test_chest"), Container { id: "test_chest".into(), encumbrance: 10.0, ..Container::default() }).unwrap();
    let plant = Container { id: "test_plant".into(), encumbrance: 100.0, container_flags: ContainerFlags::ORGANIC, ..Container::default() };
    db.define(src, RecordId::new("test_plant"), plant).unwrap();
    db.define(src, RecordId::new("test_body"), Npc { id: "test_body".into(), ..Npc::default() }).unwrap();
    for (name, text) in [("sContentsMessage2", "Plants take nothing"), ("sContentsMessage3", "It is full")] {
        let value = GameSettingValue::String(text.into());
        db.define(src, RecordId::new(name), GameSetting { id: name.into(), value, ..GameSetting::default() }).unwrap();
    }
    let db = Arc::new(db);
    let mut rpg = Rpg::new(db.clone()).unwrap();
    let bricks = |n: u32| {
        let mut c = CharacterRpg::default();
        if n > 0 {
            c.loadout.add(RecordId::new("test_brick"), n, Attrs::new()).unwrap();
        }
        c
    };
    rpg.state.pc = bricks(10);
    rpg.state.inventories.insert(KEY, bricks(inside));
    let mut app = App::new();
    app.insert_resource(rpg)
        .insert_resource(ItemRecords(db.clone()))
        .insert_resource(Toasts::new(sf_ui::ToastConfig::default()))
        .init_resource::<ScreenStackRes>()
        .add_message::<ContainerEvent>()
        .add_message::<ItemsTaken>()
        .add_systems(Update, host_containers);
    let source = TakenSource::of_store(&db, KEY, &RecordId::new(record));
    assert_eq!(source == TakenSource::Placement(PlacementId(KEY.0)), record != "test_body");
    let screen = app.world_mut().spawn(OpenContainer { key: KEY, record: RecordId::new(record), source }).id();
    (app, screen)
}

fn count(app: &App, inside: bool) -> u64 {
    let state = &app.world().resource::<Rpg>().state;
    let holder = if inside { &state.inventories[&KEY] } else { &state.pc };
    holder.loadout.count(&RecordId::new("test_brick"))
}

/// Puts `n` of the player's bricks in; how many the store holds then, and what the player was told.
fn put(record: &str, inside: u32, n: u32) -> (u64, Vec<String>) {
    let (mut app, screen) = app(record, inside);
    let stack = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks()[0].id;
    let intent = ContainerIntent::Move { from: PLAYER, to: Holder::Actor(KEY), stack, count: n };
    app.world_mut().write_message(ContainerEvent { screen, intent });
    app.update();
    assert_eq!(count(&app, true) + count(&app, false), u64::from(inside) + 10, "nothing is lost");
    let told = app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect();
    (count(&app, true), told)
}

#[test]
fn a_full_chest_refuses_the_whole_stack() {
    assert_eq!(put("test_chest", 3, 3), (3, vec!["It is full".to_owned()]), "two would fit: none goes in");
}

#[test]
fn exactly_full_fits() {
    assert_eq!(put("test_chest", 3, 2), (5, vec![]));
}

#[test]
fn a_plant_refuses() {
    assert_eq!(put("test_plant", 0, 1), (0, vec!["Plants take nothing".to_owned()]));
}

#[test]
fn a_corpse_takes_any_weight() {
    assert_eq!(put("test_body", 50, 10), (60, vec![]));
}

#[test]
fn take_all_ignores_the_limit() {
    let (mut app, screen) = app("test_chest", 50);
    app.world_mut().write_message(ContainerEvent { screen, intent: ContainerIntent::TakeAll { from: Holder::Actor(KEY), to: PLAYER } });
    app.update();
    assert_eq!((count(&app, true), count(&app, false)), (0, 60));
}
