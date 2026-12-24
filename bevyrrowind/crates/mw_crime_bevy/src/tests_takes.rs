//! Takes through the container window, over made-up records: what the window's host files is a theft only
//! where the container is owned (or is an evidence chest), never because a plain chest has no owner on record.

use bevy_app::App;
use sf_crime::{ObjectLaw, Ownership};
use sf_rpg::CharacterRpg;
use sf_ui_bevy::ScreenStackRes;
use sf_ui_inventory::InventoryView;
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
    let open = OpenContainer { key: ActorKey(CHEST.0), record: RecordId::new("test_chest"), source: TakenSource::Placement(CHEST) };
    let view = || InventoryView::new(Holder::Actor(ActorKey(CHEST.0)), Vec::new(), 1.0, 1.0);
    let screen = app.world_mut().spawn((open, ContainerScreen::new(view(), view()))).id();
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

/// Whether the open window says the chest is owned.
fn says_owned(app: &mut App, screen: Entity) -> bool {
    app.update();
    app.world().get::<ContainerScreen>(screen).unwrap().owned
}

#[test]
fn opening_an_owned_chest_says_so() {
    let (mut app, screen) = chest_app();
    app.world_mut().resource_mut::<ObjectLaws>().insert_base(
        CHEST,
        ObjectLaw { ownership: Ownership { owner: Owner::Actor(OWNER), lifted_by: None }, ..ObjectLaw::default() },
    );
    assert!(says_owned(&mut app, screen));
    assert_eq!(take_all(&mut app, screen).len(), 1);
}

/// Keeps the player at `rank` in `group`, as [`sync_view`] would read it from its sheet (made-up records have no stat table).
fn member(app: &mut App, group: &RecordId, rank: i32) {
    let key = (PlayerId::HOST, group.clone());
    let set = move |mut view: ResMut<CrimeView>| {
        view.ranks.insert(key.clone(), rank);
    };
    app.add_systems(Update, set.clone().after(sync_view).before(say_owned));
    app.add_systems(FixedUpdate, set.after(sync_view).before(CrimeHostSystems::Apply));
}

/// The guild's chest is its members' at the rank it asks for: said and filed alike.
#[test]
fn a_guild_member_is_not_warned() {
    for (rank, theft) in [(None, true), (Some(1), true), (Some(2), false)] {
        let (mut app, screen) = chest_app();
        let guild = RecordId::new("test_guild");
        app.world_mut().resource_mut::<ObjectLaws>().insert_base(
            CHEST,
            ObjectLaw { ownership: Ownership { owner: Owner::Faction { id: guild.clone(), min_rank: 2 }, lifted_by: None }, ..ObjectLaw::default() },
        );
        if let Some(rank) = rank {
            member(&mut app, &guild, rank);
        }
        assert_eq!(says_owned(&mut app, screen), theft, "{rank:?}");
        assert_eq!(!take_all(&mut app, screen).is_empty(), theft, "{rank:?}");
    }
}

#[test]
fn an_unowned_chest_is_no_theft() {
    let (mut app, screen) = chest_app();
    assert!(!says_owned(&mut app, screen));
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

/// One take of what lies in the world by itself, `piece`: what is filed.
fn take_piece(app: &mut App, piece: PlacementId) -> Vec<sf_crime::OffenceAttempt> {
    app.world_mut().resource_mut::<Filed>().0.clear();
    let from = TakenSource::Placement(piece);
    app.world_mut().write_message(ItemsTaken { player: PlayerId::HOST, from, item: RecordId::new("cup"), count: 1 });
    app.world_mut().run_schedule(FixedUpdate);
    app.world_mut().run_schedule(FixedUpdate);
    app.world().resource::<Filed>().0.clone()
}

/// Breaking the chest is no way round stealing from it: its loot is still its owner's, also after a load; what nobody said came out
/// of it (the player's own) is free, and so is the loot of a chest that is nobody's.
#[test]
fn what_spilled_from_an_owned_chest_is_stolen_when_taken() {
    let (loot, own) = (PlacementId(901), PlacementId(902));
    for owned in [true, false] {
        let (mut app, _) = chest_app();
        if owned {
            let ownership = Ownership { owner: Owner::Actor(OWNER), lifted_by: None };
            app.world_mut().resource_mut::<ObjectLaws>().insert_base(CHEST, ObjectLaw { ownership, ..ObjectLaw::default() });
        }
        app.world_mut().write_message(CameOut { from: CHEST, piece: loot });
        let filed = take_piece(&mut app, loot);
        assert_eq!(filed.len(), usize::from(owned), "{filed:?}");
        assert!(filed.iter().all(|o| o.kind.as_str() == MwOffence::Theft.id() && o.victim == Some(OWNER)), "{filed:?}");
        assert!(take_piece(&mut app, own).is_empty());
        let saved = app.world().resource::<ObjectLaws>().overlay();
        app.world_mut().resource_mut::<ObjectLaws>().restore(saved);
        assert_eq!(take_piece(&mut app, loot).len(), usize::from(owned), "after a load");
    }
}

/// A thing made in play is in the items' table only: taking it is priced from there, not as worth nothing (BG-442).
#[test]
fn a_thing_made_in_play_has_its_worth() {
    use bevy_ecs::system::RunSystemOnce;
    let (mut app, _) = chest_app();
    let made = RecordId::new("test_made_cup");
    let mut db = RecordDb::over(app.world().resource::<ItemRecords>().0.clone());
    let src = db.add_source("made", &[]);
    let mut cup = MiscItem { id: "test_made_cup".into(), ..MiscItem::default() };
    cup.data.value = 40;
    db.define(src, made.clone(), cup).unwrap();
    app.insert_resource(ItemRecords(Arc::new(db)));
    app.world_mut().write_message(ItemsTaken { player: PlayerId::HOST, from: TakenSource::Placement(CHEST), item: made, count: 1 });
    app.world_mut().run_system_once(forward_takes).unwrap();
    let worth: Vec<i32> = app.world_mut().resource_mut::<Messages<ItemTaken>>().drain().map(|t| t.value).collect();
    assert_eq!(worth.last(), Some(&40));
}
