//! Search a dead body, headless over made-up records: Search opens the container window on the body's
//! inventory (its worn cuirass and its carried bottles); taking the cuirass moves it to the player, frees it
//! (the body is a dead one for the crime host) and takes it off the body's look; the changed store survives the
//! RPG state's save round trip; a dead creature's inventory comes from its record.

use std::sync::Arc;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use mw_actors::{CREATURE_KIND, LEVELED_CREATURE_KIND, NPC_KIND};
use mw_actors_bevy::held::EquippedHeld;
use mw_walkers_bevy::physics::Dead;
use sf_character_bevy::{Character, CharacterPlacement};
use sf_interaction_bevy::UseApproved;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, Holder, PlayerId, StackId};
use sf_script_bevy::sf_script::Handle;
use sf_script_bevy::{Activated, PLAYER};
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
use sf_ui_screens::{ContainerEvent, ContainerIntent, ContainerScreen};
use sf_world::PlacementId;
use tes3::esp::{Armor, ArmorType, Creature, CreatureFlags, FixedString, LeveledCreature, MiscItem, Npc, Weapon};

use super::{DeadBodies, LootRequest, SEARCHED_BLOB, Searched, apply_loots, dress_bodies, request_loots, searched_again, settle_dead, track_dead};
use crate::dialogue::{Rpg, RpgState};
use crate::inventory::{ContainerOpened, ItemRecords, ItemsTaken, TakenSource};
use crate::inventory_ui::{CONTAINER_SCREEN, OpenContainer, PcSlots, host_containers, open_containers, sync_open};

/// A placement id (a 128-bit hash, as the save keeps: `mw_saves_bevy` `stable`).
const BODY: u128 = (0xB0D1 << 64) | 7;
const CUIRASS: &str = "test_cuirass";
const BOTTLE: &str = "test_bottle";
const STICK: &str = "flat_stick";
const BETTER: &str = "good_stick";

fn db() -> Arc<RecordDb> {
    let mut db = RecordDb::new();
    mw_records::register_kinds(&mut db).unwrap();
    let src = db.add_source("test", &[]);
    let inv = |items: &[(i32, &str)]| items.iter().map(|&(n, i)| (n, FixedString(i.into()))).collect::<Vec<_>>();
    let npc = Npc { id: "test_corpse".into(), name: "Test Corpse".into(), inventory: inv(&[(1, CUIRASS), (3, BOTTLE)]), ..Default::default() };
    db.define(src, RecordId::new("test_corpse"), npc).unwrap();
    let rat = Creature { id: "test_rat".into(), name: "Test Rat".into(), inventory: inv(&[(2, BOTTLE)]), ..Default::default() };
    db.define(src, RecordId::new("test_rat"), rat).unwrap();
    let mut zorp = Creature { id: "zorp".into(), creature_flags: CreatureFlags::WEAPON_AND_SHIELD, inventory: inv(&[(1, STICK), (1, BOTTLE)]), ..Default::default() };
    zorp.data.combat = 40;
    db.define(src, RecordId::new("zorp"), zorp).unwrap();
    db.define(src, RecordId::new(STICK), Weapon { id: STICK.into(), ..Default::default() }).unwrap();
    let mut better = Weapon { id: BETTER.into(), ..Default::default() };
    better.data.chop_max = 9;
    db.define(src, RecordId::new(BETTER), better).unwrap();
    let fighter = Npc { id: "test_fighter".into(), inventory: inv(&[(1, BETTER), (1, STICK), (1, CUIRASS)]), ..Default::default() };
    db.define(src, RecordId::new("test_fighter"), fighter).unwrap();
    let list = LeveledCreature { id: "test_list".into(), creatures: vec![("test_corpse".into(), 9), ("test_rat".into(), 1)], ..Default::default() };
    db.define(src, RecordId::new("test_list"), list).unwrap();
    let mut cuirass = Armor { id: CUIRASS.into(), name: "Test Cuirass".into(), mesh: "a\\cuirass.nif".into(), ..Default::default() };
    cuirass.data.armor_type = ArmorType::Cuirass;
    cuirass.data.armor_rating = 10;
    cuirass.data.health = 100;
    cuirass.data.value = 20;
    cuirass.data.weight = 5.0;
    db.define(src, RecordId::new(CUIRASS), cuirass).unwrap();
    db.define(src, RecordId::new(BOTTLE), MiscItem { id: BOTTLE.into(), name: "Test Bottle".into(), mesh: "m\\bottle.nif".into(), ..Default::default() }).unwrap();
    Arc::new(db)
}

fn app(db: &Arc<RecordDb>) -> App {
    let mut app = App::new();
    crate::dialogue::add_ui_router(&mut app);
    app.add_message::<UseApproved>()
        .add_message::<LootRequest>()
        .add_message::<ItemsTaken>()
        .add_message::<ContainerOpened>()
        .add_message::<ContainerEvent>()
        .insert_resource(Rpg::new(db.clone()).unwrap())
        .insert_resource(ItemRecords(db.clone()))
        .insert_resource(UiRegistryRes(mw_boot_bevy::ui_screens::screens()))
        .init_resource::<ScreenStackRes>()
        .init_resource::<PcSlots>()
        .init_resource::<DeadBodies>()
        .init_resource::<sf_world_bevy::WorldOverlay>()
        .add_systems(Update, (track_dead, searched_again, settle_dead, request_loots, apply_loots, open_containers, host_containers, sync_open, dress_bodies).chain());
    app.finish();
    app
}

fn body(app: &mut App, kind: &str, id: &str, dead: bool) -> Entity {
    let character = Character::Record { kind: kind.into(), id: RecordId::new(id), state: sf_character::CharacterState::default() };
    let mut e = app.world_mut().spawn((CharacterPlacement(PlacementId(BODY)), character));
    if dead {
        e.insert(Dead);
    }
    e.id()
}

/// The player presses the activate key on the body (its primary use, as the prompt's).
fn press(app: &mut App) {
    let activation = Activated { target: Handle(BODY), actor: PLAYER, verb: None };
    app.world_mut().write_message(UseApproved { activation, verb: None, slot: None });
    app.update();
}

type Rows = Vec<(StackId, RecordId, u32)>;

/// The open container window: its root, rows, title, whether Take all is offered, and its two holders.
type Window = (Entity, Rows, String, bool, (Holder, Holder));

fn window(app: &mut App) -> Option<Window> {
    let rows = |view: &sf_ui_inventory::InventoryView| -> Rows { view.rows().iter().map(|(_, r)| (r.stack.id, r.stack.item.clone(), r.stack.count)).collect() };
    let mut q = app.world_mut().query::<(Entity, &ContainerScreen, &OpenContainer)>();
    q.iter(app.world()).map(|(e, s, _)| (e, rows(&s.container), s.title.clone(), s.owned, (s.container.holder(), s.player.holder()))).next()
}

fn worn(app: &App, e: Entity) -> Option<Vec<RecordId>> {
    match app.world().get::<Character>(e) {
        Some(Character::Record { state, .. }) => state.worn.clone(),
        _ => None,
    }
}

#[test]
fn searching_a_dead_npc_opens_its_inventory_and_takes_the_cuirass_off_it() {
    let db = db();
    let mut app = app(&db);
    let corpse = body(&mut app, NPC_KIND, "test_corpse", true);
    press(&mut app);
    let (screen, rows, title, owned, (from, to)) = window(&mut app).expect("Search opened the container window");
    assert!(app.world().resource::<ScreenStackRes>().0.is_open(CONTAINER_SCREEN));
    assert_eq!((title.as_str(), owned), ("Test Corpse", false), "the body's name, never owned");
    assert_eq!((from, to), (Holder::Actor(ActorKey(BODY)), Holder::Player(PlayerId::HOST)));
    let count = |rows: &Rows, item: &str| rows.iter().find(|(_, i, _)| i.as_str() == item).map(|r| (r.0, r.2));
    let (cuirass, n) = count(&rows, CUIRASS).expect("the worn cuirass is listed");
    assert_eq!((n, count(&rows, BOTTLE).map(|r| r.1)), (1, Some(3)), "the worn cuirass and the carried bottles");
    {
        let rpg = app.world().resource::<Rpg>();
        let store = &rpg.state.inventories[&ActorKey(BODY)];
        assert_eq!(mw_rpg::worn_items(&store.loadout), [RecordId::new(CUIRASS)], "the store marks the cuirass worn, as the look");
    }
    assert!(app.world().get::<Searched>(corpse).is_some());
    assert_eq!(worn(&app, corpse), None, "opening alone leaves the look as it is");
    assert!(app.world().resource::<DeadBodies>().0.contains(&ActorKey(BODY)), "the crime host reads it as dead: its things are free");

    app.world_mut().write_message(ContainerEvent { screen, intent: ContainerIntent::Move { from, to, stack: cuirass, count: 1 } });
    app.update();
    let rpg = app.world().resource::<Rpg>();
    assert_eq!(rpg.state.pc.loadout.count(&RecordId::new(CUIRASS)), 1, "the player has the cuirass");
    assert_eq!(rpg.state.inventories[&ActorKey(BODY)].loadout.count(&RecordId::new(CUIRASS)), 0, "the body no longer has it");
    let taken: Vec<ItemsTaken> = app.world().resource::<Messages<ItemsTaken>>().iter_current_update_messages().cloned().collect();
    assert_eq!(taken.len(), 1);
    assert_eq!((taken[0].from, taken[0].item.as_str()), (TakenSource::Holder(Holder::Actor(ActorKey(BODY))), CUIRASS));
    app.update();
    assert_eq!(worn(&app, corpse), Some(Vec::new()), "the cuirass left the body's look");

    // The changed store goes through the RPG state's save (postcard, as `mw_saves_bevy`'s sections) unchanged.
    let rpg = app.world().resource::<Rpg>();
    let back: RpgState = postcard::from_bytes(&postcard::to_stdvec(&rpg.state).unwrap()).unwrap();
    let store = &back.inventories[&ActorKey(BODY)];
    assert_eq!((store.loadout.count(&RecordId::new(CUIRASS)), store.loadout.count(&RecordId::new(BOTTLE))), (0, 3));
    assert_eq!(back.inventories, rpg.state.inventories);
}

#[test]
fn a_living_npc_is_not_searched() {
    let db = db();
    let mut app = app(&db);
    body(&mut app, NPC_KIND, "test_corpse", false);
    press(&mut app);
    assert!(window(&mut app).is_none());
    assert!(app.world().resource::<Rpg>().state.inventories.is_empty(), "no store seeded");
}

#[test]
fn a_dead_creatures_inventory_comes_from_its_record() {
    let db = db();
    let mut app = app(&db);
    body(&mut app, CREATURE_KIND, "test_rat", true);
    press(&mut app);
    let (screen, rows, title, _, (from, to)) = window(&mut app).expect("Search opened the window");
    assert_eq!(title, "Test Rat");
    assert_eq!(rows.iter().map(|(_, i, n)| (i.as_str(), *n)).collect::<Vec<_>>(), [(BOTTLE, 2)]);
    app.world_mut().write_message(ContainerEvent { screen, intent: ContainerIntent::TakeAll { from, to } });
    app.update();
    let rpg = app.world().resource::<Rpg>();
    assert_eq!(rpg.state.pc.loadout.count(&RecordId::new(BOTTLE)), 2);
    assert!(rpg.state.inventories[&ActorKey(BODY)].loadout.inventory().stacks().is_empty());
}

#[test]
fn a_creatures_weapon_leaves_its_hand_when_taken() {
    let db = db();
    let mut app = app(&db);
    let corpse = body(&mut app, CREATURE_KIND, "zorp", true);
    press(&mut app);
    let (screen, rows, .., (from, to)) = window(&mut app).expect("Search opened the window");
    assert_eq!(app.world().get::<Searched>(corpse).unwrap().held, [RecordId::new(STICK)], "it died with the stick in its hand");
    let told = |app: &App| app.world().get::<EquippedHeld>(corpse).cloned();
    assert_eq!(told(&app), None, "opening alone leaves its hands as they are");
    let take = |app: &mut App, item: &str| {
        let stack = rows.iter().find(|(_, i, _)| i.as_str() == item).expect("listed").0;
        app.world_mut().write_message(ContainerEvent { screen, intent: ContainerIntent::Move { from, to, stack, count: 1 } });
        app.update();
        app.update();
    };
    take(&mut app, BOTTLE);
    assert_eq!(told(&app), None, "a bottle was never in its hand");
    take(&mut app, STICK);
    assert_eq!(told(&app), Some(EquippedHeld::default()), "the stick is out of its hand");
}

/// One who changed weapons before it died (an archer out of arrows) lies there with the one it died with, in the hand and in the
/// store, and so again when its place is entered anew; what the store does not have, the hand lets go.
#[test]
fn a_body_holds_what_it_died_with() {
    let db = db();
    let hand = |app: &App, e: Entity| app.world().get::<EquippedHeld>(e).cloned();
    let equipped = |app: &App| super::hands(&app.world().resource::<Rpg>().state.inventories[&ActorKey(BODY)].loadout);
    let mut app = app(&db);
    let died_with = |app: &mut App, item: &str| {
        let who = body(app, NPC_KIND, "test_fighter", false);
        app.world_mut().entity_mut(who).insert(EquippedHeld(vec![item.to_owned()]));
        app.update();
        app.world_mut().entity_mut(who).insert(Dead);
        app.update();
        app.update();
        who
    };
    let corpse = died_with(&mut app, STICK);
    assert_eq!((equipped(&app), hand(&app, corpse)), (vec![RecordId::new(STICK)], Some(EquippedHeld(vec![STICK.to_owned()]))));

    app.world_mut().despawn(corpse);
    let again = body(&mut app, NPC_KIND, "test_fighter", true);
    app.update();
    app.update();
    assert_eq!(hand(&app, again), Some(EquippedHeld(vec![STICK.to_owned()])), "not the better one of its record");
    assert_eq!(worn(&app, again), None, "it wears what its record gave it");

    press(&mut app);
    let (screen, rows, .., (from, to)) = window(&mut app).expect("Search opened the window");
    assert_eq!(rows.len(), 3, "nothing was lost: {rows:?}");
    let stack = rows.iter().find(|(_, i, _)| i.as_str() == STICK).expect("listed").0;
    app.world_mut().write_message(ContainerEvent { screen, intent: ContainerIntent::Move { from, to, stack, count: 1 } });
    app.update();
    app.update();
    assert_eq!(hand(&app, again), Some(EquippedHeld::default()), "taken, it is out of its hand");

    // The stick was taken from it while it lived.
    let mut app = self::app(&db);
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    let store = super::body_store(&mut rpg.state, &db, ActorKey(BODY), NPC_KIND, &RecordId::new("test_fighter"));
    store.loadout.remove(&RecordId::new(STICK), 1).unwrap();
    let empty = died_with(&mut app, STICK);
    assert_eq!((equipped(&app), hand(&app, empty)), (Vec::new(), Some(EquippedHeld::default())), "its store has none left");
}

/// BG-461: a creature placed by a levelled list holds what the creature shown holds, under its name.
#[test]
fn a_dead_creature_of_a_levelled_list_has_the_goods_of_the_one_shown() {
    let db = db();
    let mut app = app(&db);
    body(&mut app, LEVELED_CREATURE_KIND, "test_list", true);
    press(&mut app);
    let (_, rows, title, ..) = window(&mut app).expect("Search opened the window");
    assert_eq!(title, "Test Rat");
    assert_eq!(rows.iter().map(|(_, i, n)| (i.as_str(), *n)).collect::<Vec<_>>(), [(BOTTLE, 2)]);
}

/// Deaths saved: a body searched before it last spawned (its cell loaded again, a save loaded: the overlay's
/// [`SEARCHED_BLOB`], the store kept by `MwRpgSave`) wears its store again, so the cuirass taken stays off; one never
/// searched keeps its record's look.
#[test]
fn a_searched_body_spawned_again_wears_its_store_not_its_record() {
    let db = db();
    let mut app = app(&db);
    let searched = |app: &App| app.world().resource::<sf_world_bevy::WorldOverlay>().0.read().unwrap().state(PlacementId(BODY), SEARCHED_BLOB).is_some();
    let fresh = body(&mut app, NPC_KIND, "test_corpse", true);
    app.update();
    assert!(app.world().get::<Searched>(fresh).is_none() && !searched(&app), "never searched: the record's look");
    app.world_mut().despawn(fresh);

    let corpse = body(&mut app, NPC_KIND, "test_corpse", true);
    press(&mut app);
    assert!(searched(&app), "the first search marks the placement");
    let (screen, rows, _, _, (from, to)) = window(&mut app).expect("Search opened the container window");
    let cuirass = rows.iter().find(|(_, i, _)| i.as_str() == CUIRASS).expect("the cuirass").0;
    app.world_mut().write_message(ContainerEvent { screen, intent: ContainerIntent::Move { from, to, stack: cuirass, count: 1 } });
    app.update();
    app.update();
    assert_eq!(worn(&app, corpse), Some(Vec::new()));

    app.world_mut().despawn(corpse);
    let again = body(&mut app, NPC_KIND, "test_corpse", true);
    app.update();
    app.update();
    assert!(app.world().get::<Searched>(again).is_some(), "searched again");
    assert_eq!(worn(&app, again), Some(Vec::new()), "the cuirass stays off");
}
