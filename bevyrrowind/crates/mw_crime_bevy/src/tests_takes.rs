//! Takes through the container window, over made-up records: what the window's host files is a theft only
//! where the container is owned (or is an evidence chest), never because a plain chest has no owner on record.

use bevy_app::App;
use sf_crime::{ObjectLaw, Ownership};
use sf_rpg::CharacterRpg;
use sf_ui_bevy::ScreenStackRes;
use sf_ui_screens::{ContainerEvent, ContainerIntent};
use tes3::esp::{Container, MiscItem};

use super::*;
use crate::tests::Filed;
use mw_rpg_bevy::inventory::{ItemRecords, container_store};
use mw_rpg_bevy::inventory_ui::{OpenContainer, host_containers};

const CHEST: PlacementId = PlacementId(5);
const OWNER: ActorKey = ActorKey(77);

/// The crime host and the container window's host over one chest `CHEST` holding two cups, its window open.
fn chest_app() -> (App, Entity) {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    db.define(src, RecordId::new("test_cup"), MiscItem { id: "test_cup".into(), ..MiscItem::default() }).unwrap();
    db.define(src, RecordId::new("test_chest"), Container { id: "test_chest".into(), ..Container::default() }).unwrap();
    let db = Arc::new(db);
    let mut app = tests::app(db.clone());
    let mut rpg = Rpg::new(db.clone()).unwrap();
    let store: &mut CharacterRpg = container_store(&mut rpg.state, &db, ActorKey(CHEST.0), &RecordId::new("test_chest"), 1);
    store.loadout.add(RecordId::new("test_cup"), 2, sf_rpg::Attrs::new()).unwrap();
    app.insert_resource(rpg)
        .insert_resource(ItemRecords(db))
        .init_resource::<ScreenStackRes>()
        .add_message::<ContainerEvent>()
        .add_systems(Update, host_containers);
    let open = OpenContainer { key: ActorKey(CHEST.0), record: RecordId::new("test_chest"), organic: false };
    let screen = app.world_mut().spawn(open).id();
    (app, screen)
}

/// Take all in the window; the offences filed.
fn take_all(app: &mut App, screen: Entity) -> Vec<sf_crime::OffenceAttempt> {
    let (from, to) = (Holder::Actor(ActorKey(CHEST.0)), Holder::Player(PlayerId::HOST));
    app.world_mut().write_message(ContainerEvent { screen, intent: ContainerIntent::TakeAll { from, to } });
    app.update();
    app.world_mut().run_schedule(FixedUpdate);
    let cups = app.world().resource::<Rpg>().state.pc.loadout.count(&RecordId::new("test_cup"));
    assert_eq!(cups, 2, "the player has the cups");
    app.world().resource::<Filed>().0.clone()
}

#[test]
fn an_unowned_chest_is_no_theft() {
    let (mut app, screen) = chest_app();
    let filed = take_all(&mut app, screen);
    assert!(filed.is_empty(), "{filed:?}");
}

#[test]
fn an_owned_chest_is_theft_from_its_owner() {
    let (mut app, screen) = chest_app();
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(
        CHEST,
        ObjectLaw { ownership: Ownership { owner: Owner::Actor(OWNER), lifted_by: None }, ..ObjectLaw::default() },
    );
    let filed = take_all(&mut app, screen);
    assert_eq!(filed.len(), 1, "{filed:?}");
    assert_eq!((filed[0].victim, filed[0].subject), (Some(OWNER), Some(CHEST)));
}

/// The evidence chest nobody owns has no law on record, yet taking from it is always a crime.
#[test]
fn an_unowned_evidence_chest_is_still_theft() {
    let (mut app, screen) = chest_app();
    app.world_mut().resource_mut::<MwCrimeContent>().never_take.insert(CHEST);
    let filed = take_all(&mut app, screen);
    assert_eq!(filed.len(), 1, "{filed:?}");
    assert_eq!((filed[0].victim, filed[0].subject), (None, Some(CHEST)));
}
