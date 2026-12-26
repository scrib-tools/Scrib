//! `IN37c3` headless tests of the bash inputs (interaction-adapter.md "Bashing (IN37c)"): the host
//! player's `BashBlows` from Strength 50, readiness and the `CarriedRight` club (14 blunt drawn, 4
//! hand sheathed or empty, 7 at half condition, `None` for an actor and with the switch off), and
//! `InteractionBashRules` following a tunable change; `IN37c4` applying `Bashed` (a punch costs
//! health down to the death, wear 1.4 takes one condition point and unequips at 0, fragile contents
//! break by risk with the blow's seed, an actor's blow changes nothing).
#![allow(clippy::float_cmp)] // the forces are exact in f32

use std::sync::Arc;
use std::time::Duration;

use bevy_app::{App, Last};
use bevy_ecs::prelude::*;
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::{PlayerAvatar, PlayerCharacter};
use mw_interaction::breakable::kind;
use mw_interaction::tunables as t;
use mw_rpg::{ATTR_HEALTH, MwEquipRules, MwSlot, item_health};
use mw_stats::attr;
use sf_character::Readiness;
use sf_character_bevy::CharacterReadiness;
use sf_interaction_bevy::sf_interaction::{self, BashResult, Blow, Tick, UserKey, bash_seed};
use sf_interaction_bevy::{BashBlows, Bashed, InteractionBashRules};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, AttrValue, Attrs};
use sf_stats_bevy::sf_stats::{Cause, CauseKind, StatEvent, StatOp};
use sf_stats_bevy::{StatMessage, StatRules, Stats};
use sf_tunables_bevy::{SetBy, Tunables, TunablesPlugin};
use sf_world::PlacementId;
use tes3::esp::{Alchemy, MiscItem, Weapon, WeaponType};

use crate::bash::{PLAYER_USER, fragile_losses};
use crate::dialogue::Rpg;
use crate::stats::MwStats;

const CLUB: &str = "test_club";

/// The effects fixture plus a one-handed club: chop 14 (its best), condition 100.
fn db() -> Arc<RecordDb> {
    let mut db = Arc::into_inner(crate::effects::test_records::db(&[])).expect("unshared");
    let src = db.add_source("weapons", &[]);
    let mut club = Weapon { id: CLUB.into(), mesh: "w\\club.nif".into(), ..Default::default() };
    club.data.weapon_type = WeaponType::BluntOneHand;
    club.data.health = 100;
    (club.data.chop_max, club.data.slash_max, club.data.thrust_max) = (14, 10, 4);
    db.define(src, RecordId::new(CLUB), club).unwrap();
    Arc::new(db)
}

/// The player at Strength 50, the avatar `readiness`, the bash inputs registered.
fn app(readiness: Readiness) -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
        .init_resource::<InteractionBashRules>()
        .init_resource::<BashBlows>();
    let db = db();
    crate::stats::add(&mut app, Some(db.clone()));
    app.insert_resource(Rpg::new(db).expect("rpg host"));
    app.world_mut().spawn((PlayerAvatar, CharacterReadiness(readiness)));
    crate::bash::add(&mut app);
    set_strength(&mut app, 50.0);
    app
}

fn set_strength(app: &mut App, value: f32) {
    let world = app.world_mut();
    let stats = world.resource::<MwStats>().clone();
    let rules = world.resource::<StatRules>().0.clone();
    let mut q = world.query_filtered::<&mut Stats, With<PlayerCharacter>>();
    let mut sheet = q.single_mut(world).expect("the player sheet");
    let op = StatOp::SetBase { stat: stats.table.idx.attributes[attr::STRENGTH], value };
    let cause = Cause { kind: CauseKind::Rules, source: None, tick: 0 };
    assert_eq!(sheet.apply(&stats.table.table, &rules, &[op], cause, &mut Vec::new()), 0);
}

/// The club into the player's loadout at `attrs`, equipped in `CarriedRight`.
fn equip_club(app: &mut App, attrs: Attrs) {
    let world = app.world_mut();
    let rules = MwEquipRules::from_records(&world.resource::<MwStats>().db.clone());
    let mut rpg = world.resource_mut::<Rpg>();
    let loadout = &mut rpg.state.pc.loadout;
    let stack = loadout.add(RecordId::new(CLUB), 1, attrs).expect("added");
    rules.equip(loadout, stack).expect("equipped");
}

fn blow_of(app: &App, user: UserKey) -> Option<Blow> {
    (app.world().resource::<BashBlows>().0)(user)
}

fn force_kind(app: &App) -> (f32, sf_interaction::TagId, bool) {
    let b = blow_of(app, PLAYER_USER).expect("the player swings");
    (b.force, b.kind, b.bare_handed)
}

#[test]
fn drawn_club_swings_fourteen_blunt() {
    let mut app = app(Readiness::Drawn);
    equip_club(&mut app, Attrs::new());
    app.update();
    assert_eq!(force_kind(&app), (14.0, kind::BLUNT, false));
    // An actor gets no blow.
    assert_eq!(blow_of(&app, UserKey::Actor(ActorKey(7))), None);
}

#[test]
fn sheathed_or_empty_hand_punches() {
    let mut sheathed = app(Readiness::Sheathed);
    equip_club(&mut sheathed, Attrs::new());
    sheathed.update();
    assert_eq!(force_kind(&sheathed), (4.0, kind::HAND, true));
    let mut empty = app(Readiness::Drawn);
    empty.update();
    assert_eq!(force_kind(&empty), (4.0, kind::HAND, true));
}

#[test]
fn half_condition_halves_the_blow() {
    let mut app = app(Readiness::Drawn);
    equip_club(&mut app, Attrs::new().with(RecordId::new(ATTR_HEALTH), AttrValue::Int(50)));
    app.update();
    assert_eq!(force_kind(&app).0, 7.0);
    // A strength change reaches the next frame's blow: Strength 100 = str term 1.5.
    set_strength(&mut app, 100.0);
    app.update();
    assert_eq!(force_kind(&app).0, 10.5);
}

#[test]
fn switch_off_gives_no_blow() {
    let mut app = app(Readiness::Drawn);
    app.update();
    assert!(blow_of(&app, PLAYER_USER).is_some());
    let id = app.world().resource::<Tunables>().id_of(&t::BASH).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(id, false, SetBy::Console).expect("a bool");
    app.update();
    assert_eq!(blow_of(&app, PLAYER_USER), None);
}

#[test]
fn rules_follow_the_tunables_and_the_gmst() {
    let mut app = app(Readiness::Drawn);
    app.update();
    let rules = app.world().resource::<InteractionBashRules>().0.clone();
    assert_eq!(rules.bare_kind, Some(kind::HAND));
    assert_eq!(rules.kind_factor[&kind::BLADE], 0.5);
    assert_eq!(rules.wear_per_force, 0.1, "fWeaponDamageMult (vanilla: the fixture has no GMSTs)");
    let id = app.world().resource::<Tunables>().id_of(&t::BASH_BLADE).expect("registered");
    app.world_mut().resource_mut::<Tunables>().write(id, 0.75, SetBy::Console).expect("a float");
    app.update();
    assert_eq!(app.world().resource::<InteractionBashRules>().0.kind_factor[&kind::BLADE], 0.75);
}

// `IN37c4`: applying `Bashed`.

const POTION: &str = "p_test_restore_health";
const GLASS: &str = "misc_de_glass_test";
const SWORD: &str = "test_sword";
/// The bashed chest's placement (its store is keyed by it).
const CHEST: PlacementId = PlacementId(0xC4E57);

/// [`db`] plus a potion, a glass and a sword (the contents test's store).
fn contents_db() -> Arc<RecordDb> {
    let mut db = Arc::into_inner(db()).expect("unshared");
    let src = db.add_source("contents", &[]);
    mw_interaction::break_class::register_kinds(&mut db).unwrap();
    let shipped = mw_base::GAME.text("records/breakables.ron");
    sf_records::apply_record_file(&mut db, src, &shipped, sf_records::RecordFormat::Ron).unwrap();
    db.define(src, RecordId::new(POTION), Alchemy { id: POTION.into(), ..Default::default() }).unwrap();
    db.define(src, RecordId::new(GLASS), MiscItem { id: GLASS.into(), ..Default::default() }).unwrap();
    let mut sword = Weapon { id: SWORD.into(), ..Default::default() };
    sword.data.weapon_type = WeaponType::LongBladeOneHand;
    sword.data.health = 100;
    db.define(src, RecordId::new(SWORD), sword).unwrap();
    Arc::new(db)
}

/// One landed blow of `culprit` on [`CHEST`] with `result`, then a few frames (one fixed tick or more).
#[allow(clippy::default_trait_access, reason = "the point (unused here) is a glam Vec3; glam is not a dep of this crate")]
fn land(app: &mut App, culprit: UserKey, result: BashResult) {
    let b = sf_interaction::Bashed {
        tick: Tick(9),
        placement: CHEST,
        culprit,
        kind: kind::HAND,
        force: 4.0,
        result,
        point: Default::default(),
        seed: bash_seed(CHEST, culprit, Tick(9)),
    };
    app.world_mut().write_message(Bashed(b));
    for _ in 0..3 {
        app.update();
    }
}

fn health(app: &mut App) -> (f32, f32) {
    let world = app.world_mut();
    let stats = world.resource::<MwStats>().clone();
    let mut q = world.query_filtered::<&Stats, With<PlayerCharacter>>();
    let view = q.single(world).expect("the player sheet").view(&stats.table.table);
    (view.max(stats.table.idx.health), view.current(stats.table.idx.health))
}

fn set_health(app: &mut App, value: f32) {
    let world = app.world_mut();
    let stats = world.resource::<MwStats>().clone();
    let rules = world.resource::<StatRules>().0.clone();
    let mut q = world.query_filtered::<&mut Stats, With<PlayerCharacter>>();
    let op = StatOp::PoolSetCurrent { pool: stats.table.idx.health, value };
    let cause = Cause { kind: CauseKind::Rules, source: None, tick: 0 };
    assert_eq!(q.single_mut(world).expect("sheet").apply(&stats.table.table, &rules, &[op], cause, &mut Vec::new()), 0);
}

/// The times the player's health was told as depleted, by a cause `deaths` (`mw_player_bevy` `vitals.rs`) always takes.
#[derive(Resource, Default)]
struct Deaths(usize);

fn count_deaths(mut told: MessageReader<StatMessage>, stats: Res<MwStats>, mut deaths: ResMut<Deaths>) {
    let health = stats.table.idx.health;
    let depleted = |e: &&StatMessage| matches!(&e.0, StatEvent::Depleted { pool, cause, .. } if *pool == health && cause.kind == CauseKind::Rules);
    deaths.0 += told.read().filter(depleted).count();
}

fn condition(app: &App) -> Option<i32> {
    let pc = &app.world().resource::<Rpg>().state.pc;
    let stack = pc.loadout.slot(MwSlot::CarriedRight.id())?;
    Some(item_health(&pc.loadout.inventory().get(stack)?.attrs, 100))
}

fn club_at(app: &mut App, condition: i64) {
    equip_club(app, Attrs::new().with(RecordId::new(ATTR_HEALTH), AttrValue::Int(condition)));
}

#[test]
fn a_punch_costs_health_and_the_last_of_it_kills() {
    let mut app = app(Readiness::Sheathed);
    app.init_resource::<Deaths>().add_systems(Last, count_deaths);
    let deaths = |app: &App| app.world().resource::<Deaths>().0;
    app.update();
    // The fixture's sheet has no attributes (max health 0): set the current by hand.
    set_health(&mut app, 10.0);
    let punch = BashResult { self_damage: 1.0, ..BashResult::default() };
    land(&mut app, PLAYER_USER, punch);
    assert_eq!(health(&mut app).1, 9.0);
    assert_eq!(deaths(&app), 0);
    set_health(&mut app, 1.0);
    land(&mut app, PLAYER_USER, punch);
    assert_eq!(health(&mut app).1, 0.0, "the last health goes too");
    assert_eq!(deaths(&app), 1, "told as a death, by a cause combat does not answer for");
    land(&mut app, PLAYER_USER, punch);
    assert_eq!((health(&mut app).1, deaths(&app)), (0.0, 1), "the dead die once");
}

#[test]
fn a_blow_wears_the_weapon_and_unequips_it_broken() {
    let swing = BashResult { weapon_wear: 1.4, ..BashResult::default() };
    let mut worn = app(Readiness::Drawn);
    club_at(&mut worn, 3);
    land(&mut worn, PLAYER_USER, swing);
    assert_eq!(condition(&worn), Some(2));
    let mut broken = app(Readiness::Drawn);
    club_at(&mut broken, 1);
    land(&mut broken, PLAYER_USER, swing);
    assert_eq!(condition(&broken), None, "unequipped at 0");
    let pc = &broken.world().resource::<Rpg>().state.pc;
    assert_eq!(pc.loadout.count(&RecordId::new(CLUB)), 1, "a broken weapon stays in the pack");
    let stack = &pc.loadout.inventory().stacks()[0];
    assert_eq!(item_health(&stack.attrs, 100), 0);
}

/// The player app over [`contents_db`] with [`CHEST`]'s store: 3 potions, a glass, a sword.
fn chest_app() -> App {
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)))
        .init_resource::<InteractionBashRules>()
        .init_resource::<BashBlows>();
    let db = contents_db();
    crate::stats::add(&mut app, Some(db.clone()));
    let mut rpg = Rpg::new(db).expect("rpg host");
    let mut store = sf_rpg::CharacterRpg::default();
    for (item, count) in [(POTION, 3), (GLASS, 1), (SWORD, 1)] {
        store.loadout.add(RecordId::new(item), count, Attrs::new()).expect("stored");
    }
    rpg.state.inventories.insert(ActorKey(CHEST.0), store);
    app.insert_resource(rpg);
    app.world_mut().spawn((PlayerAvatar, CharacterReadiness(Readiness::Sheathed)));
    crate::bash::add(&mut app);
    app
}

fn chest(app: &App) -> Vec<(String, u32)> {
    let store = &app.world().resource::<Rpg>().state.inventories[&ActorKey(CHEST.0)];
    store.loadout.inventory().stacks().iter().map(|s| (s.item.as_str().to_owned(), s.count)).collect()
}

#[test]
fn a_blow_breaks_fragile_contents_by_risk() {
    let all = vec![(POTION.to_owned(), 3), (GLASS.to_owned(), 1), (SWORD.to_owned(), 1)];
    let mut sure = chest_app();
    land(&mut sure, PLAYER_USER, BashResult { contents_risk: 1.0, ..BashResult::default() });
    assert_eq!(chest(&sure), vec![(SWORD.to_owned(), 1)], "risk 1 breaks every fragile piece");
    let mut safe = chest_app();
    land(&mut safe, PLAYER_USER, BashResult { contents_risk: 0.0, ..BashResult::default() });
    assert_eq!(chest(&safe), all);
    // Same seed, same result.
    let (mut a, mut b) = (chest_app(), chest_app());
    let half = BashResult { contents_risk: 0.5, ..BashResult::default() };
    land(&mut a, PLAYER_USER, half);
    land(&mut b, PLAYER_USER, half);
    assert_eq!(chest(&a), chest(&b));
    let db = contents_db();
    let stacks = safe.world().resource::<Rpg>().state.inventories[&ActorKey(CHEST.0)].loadout.inventory().stacks().to_vec();
    assert_eq!(fragile_losses(&db, &stacks, 0.5, 7), fragile_losses(&db, &stacks, 0.5, 7));
    assert_eq!(fragile_losses(&db, &stacks, 1.0, 7), vec![(RecordId::new(POTION), 3), (RecordId::new(GLASS), 1)]);
}

/// A potion made in play is in the talk's and the bag's records, not in those the game started with: it breaks like another.
#[test]
fn a_blow_breaks_a_potion_made_in_play() {
    let mut app = chest_app();
    let made = RecordId::new("save:potion.0");
    let mut rpg = app.world_mut().resource_mut::<Rpg>();
    let mut db = RecordDb::over(contents_db());
    let src = db.add_source("save", &[]);
    db.define(src, made.clone(), Alchemy::default()).unwrap();
    rpg.set_records(Arc::new(db));
    rpg.state.inventories.get_mut(&ActorKey(CHEST.0)).unwrap().loadout.add(made, 2, Attrs::new()).unwrap();
    land(&mut app, PLAYER_USER, BashResult { contents_risk: 1.0, ..BashResult::default() });
    assert_eq!(chest(&app), vec![(SWORD.to_owned(), 1)]);
}

#[test]
fn an_actors_blow_changes_nothing() {
    let actor = UserKey::Actor(ActorKey(7));
    let everything = BashResult { lock_damage: 3, self_damage: 1.0, weapon_wear: 1.4, contents_risk: 1.0 };
    let mut app = chest_app();
    club_at(&mut app, 3);
    app.update();
    let before = (health(&mut app), condition(&app), chest(&app));
    land(&mut app, actor, everything);
    assert_eq!((health(&mut app), condition(&app), chest(&app)), before);
}
