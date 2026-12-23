//! What was asked of the player's sheet and spell book while the fixed tick stands (as while a screen is open): a save
//! holds what was asked before it, a load drops what was asked after it. The tick goes on after the load.

#![allow(clippy::float_cmp, reason = "whole numbers, set and read back")]

use bevy_time::{Time, TimePlugin, TimeUpdateStrategy, Virtual};
use mw_game_core::player::HOST_KEY;
use mw_rpg_bevy::cast::readied::{PickSpell, Readied};
use mw_rpg_bevy::effects::test_records::{self, FORTIFY_STRENGTH_POTION, HEAL_SPELL, NPC_SPELL, TOUCH_SPELL};
use mw_rpg_bevy::item_use::{self, UseItemRequest};
use sf_effects_bevy::sf_effects::EffectOp;
use sf_effects_bevy::{EffectCommand, Effects};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes, Stats};

use super::*;

const PLAYER: StatOwner = StatOwner::Player(HOST_KEY);

/// A game with sheets and magic, its time running.
pub(super) fn game(name: &str) -> (App, PathBuf) {
    let root = temp_root(name);
    (game_in(root.clone()), root)
}

/// [`game`] with its saves in `root`: started again, when they are another game's.
pub(super) fn game_in(root: PathBuf) -> App {
    let db = test_records::spell_db(&[]);
    let mut app = drop_app(root, &db);
    if !app.world().contains_resource::<StatTableRes>() {
        mw_rpg_bevy::stats::add(&mut app, Some(db));
    }
    app.add_plugins(TimePlugin).insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(50)));
    ticks(&mut app);
    app
}

pub(super) fn ticks(app: &mut App) {
    app.world_mut().resource_mut::<Time<Virtual>>().unpause();
    for _ in 0..4 {
        app.update();
    }
}

fn stand_still(app: &mut App) {
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
}

fn alchemy(app: &mut App) -> f32 {
    let table = app.world().resource::<StatTableRes>().0.clone();
    let stats = app.world_mut().query_filtered::<&Stats, With<Effects>>().single(app.world()).unwrap();
    stats.sheet.view(&table).base(table.find("alchemy").unwrap())
}

pub(super) fn book(app: &mut App) -> (Vec<String>, Option<String>) {
    let book = &app.world_mut().query::<&Effects>().single(app.world()).unwrap().book;
    (book.known().iter().map(|id| id.as_str().to_owned()).collect(), book.selected().map(|id| id.as_str().to_owned()))
}

pub(super) fn ask(app: &mut App, ops: Vec<EffectOp>) {
    app.world_mut().write_message(EffectCommand::new(PLAYER, ops));
}

pub(super) fn learn(spell: &str) -> EffectOp {
    EffectOp::Learn { source: RecordId::new(spell) }
}

/// Brewed on an open screen, then loaded: the ingredients come back, so the skill they gave must not come too.
#[test]
fn a_skill_use_not_yet_counted_does_not_outlive_a_load() {
    let (mut app, root) = game("skill-use");
    let skill = app.world().resource::<StatTableRes>().0.find("alchemy").unwrap();
    // As a brew writes it (`mw_rpg_bevy::alchemy`), enough of it to raise the skill.
    let brew = || StatCommand::new(PLAYER, CauseKind::Rules, vec![StatOp::UseSkill { skill, use_kind: 0, scale: 1000.0 }]);
    let before = alchemy(&mut app);
    let file = save_file(&mut app);
    stand_still(&mut app);
    app.world_mut().write_message(brew());
    app.update();
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!(alchemy(&mut app), before);
    app.world_mut().write_message(brew());
    ticks(&mut app);
    assert!(alchemy(&mut app) > before, "the same use counts when no load comes between");
    let _ = std::fs::remove_dir_all(&root);
}

/// Paid, then loaded: the gold comes back, the spell does not come.
#[test]
fn a_paid_spell_not_yet_in_the_book_does_not_outlive_a_load() {
    let (mut app, root) = game("paid-spell");
    let before = book(&mut app);
    let file = save_file(&mut app);
    stand_still(&mut app);
    ask(&mut app, vec![learn(HEAL_SPELL)]);
    app.update();
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!(book(&mut app), before);
    ask(&mut app, vec![learn(HEAL_SPELL)]);
    ticks(&mut app);
    assert!(book(&mut app).0.iter().any(|s| s == HEAL_SPELL), "a command after the load is carried out");
    let _ = std::fs::remove_dir_all(&root);
}

/// The reset comes before the sections: a command one of them writes is the loaded game's own.
#[test]
fn what_the_load_itself_asks_for_is_carried_out() {
    let (mut app, root) = game("load-asks");
    let skill = app.world().resource::<StatTableRes>().0.find("alchemy").unwrap();
    app.add_save_section(SaveSection::value(
        SectionKey::new(OWNER, "asks").unwrap(),
        1,
        |_: &World| Some(77_u32),
        move |w: &mut World, _: u32| {
            w.write_message(StatCommand::new(PLAYER, CauseKind::Debug, vec![StatOp::SetBase { stat: skill, value: 77.0 }]));
            w.write_message(EffectCommand::new(PLAYER, vec![learn(TOUCH_SPELL)]));
        },
    ));
    let file = save_file(&mut app);
    stand_still(&mut app);
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!(alchemy(&mut app), 77.0);
    assert!(book(&mut app).0.iter().any(|s| s == TOUCH_SPELL));
    let _ = std::fs::remove_dir_all(&root);
}

/// A spell switched to while the tick stood is dropped with its command: what is readied is what the loaded book says.
#[test]
fn a_spell_switch_under_way_does_not_outlive_a_load() {
    let (mut app, root) = game("switch");
    ask(&mut app, vec![learn(NPC_SPELL), learn(HEAL_SPELL), EffectOp::Select { source: Some(RecordId::new(NPC_SPELL)) }]);
    ticks(&mut app);
    let readied = |app: &App| app.world().resource::<Readied>().source.as_ref().map(|id| id.as_str().to_owned());
    assert_eq!(readied(&app).as_deref(), Some(NPC_SPELL));
    let file = save_file(&mut app);
    stand_still(&mut app);
    app.world_mut().write_message(PickSpell(RecordId::new(HEAL_SPELL)));
    app.update();
    assert_eq!(readied(&app).as_deref(), Some(HEAL_SPELL));
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!((book(&mut app).1.as_deref(), readied(&app).as_deref()), (Some(NPC_SPELL), Some(NPC_SPELL)));
    let _ = std::fs::remove_dir_all(&root);
}

/// One brew's skill use, as `mw_rpg_bevy::alchemy` writes it: enough for a raise, so a second time shows.
fn brewed(app: &App) -> StatCommand {
    let skill = app.world().resource::<StatTableRes>().0.find("alchemy").unwrap();
    StatCommand::new(PLAYER, CauseKind::Rules, vec![StatOp::UseSkill { skill, use_kind: 0, scale: 1000.0 }])
}

/// The potions in the bag, and per potion at work how many ticks it has run; the player's Strength.
fn drunk(app: &mut App) -> (u32, Vec<u32>, f32) {
    let table = app.world().resource::<StatTableRes>().0.clone();
    let (stats, fx) = app.world_mut().query::<(&Stats, &Effects)>().single(app.world()).unwrap();
    let potion = RecordId::new(FORTIFY_STRENGTH_POTION);
    let running = fx.active.sources().iter().filter(|s| s.source.record == potion).map(|s| s.effects[0].elapsed).collect();
    let strength = stats.sheet.view(&table).modified(table.find("strength").unwrap());
    let bag = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks().iter().filter(|s| s.item == potion).map(|s| s.count).sum();
    (bag, running, strength)
}

/// [`game`] with two potions in the bag, and one of them drunk with the bag open: the tick stands.
fn drink(name: &str) -> (App, PathBuf) {
    let (mut app, root) = game(name);
    app.add_message::<UseItemRequest>()
        .add_message::<item_use::ItemUsed>()
        .add_message::<item_use::IngredientFizzled>()
        .add_message::<mw_rpg_bevy::reading::ReadOpen>()
        .add_message::<mw_rpg_bevy::alchemy::AlchemyOpen>()
        .add_systems(Update, item_use::apply_item_use);
    let potion = RecordId::new(FORTIFY_STRENGTH_POTION);
    let stack = app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(potion, 2, sf_rpg::Attrs::new()).unwrap();
    stand_still(&mut app);
    app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    app.update();
    assert_eq!(drunk(&mut app).0, 1, "it is out of the bag at once");
    (app, root)
}

/// Drunk with the bag open, saved with it open: the save holds what the potion does, once and with its whole time left.
#[test]
fn a_potion_drunk_before_the_save_works_after_the_load() {
    // The same without a save.
    let (mut app, other) = drink("potion-unsaved");
    let before = drunk(&mut app).2;
    ticks(&mut app);
    let unsaved = drunk(&mut app);
    assert_eq!((unsaved.0, unsaved.1.len(), unsaved.2), (1, 1, before + 10.0));

    let (mut app, root) = drink("potion-saved");
    let file = save_file(&mut app);
    let twice = save_file(&mut app);
    ticks(&mut app);
    assert_eq!(drunk(&mut app), unsaved, "the game goes on after the saves: not a second time");
    for file in [file, twice] {
        stand_still(&mut app);
        load_file(&mut app, file);
        assert_eq!(drunk(&mut app), (1, vec![0], before + 10.0), "as saved");
        ticks(&mut app);
        assert_eq!(drunk(&mut app), unsaved);
    }
    let _ = (std::fs::remove_dir_all(&root), std::fs::remove_dir_all(&other));
}

/// Brewed on an open screen and saved there: the ingredients are gone from the save, so the skill they gave is in it, once.
#[test]
fn a_skill_use_before_the_save_is_in_it_once() {
    let (mut app, other) = game("skill-unsaved");
    let before = alchemy(&mut app);
    let command = brewed(&app);
    app.world_mut().write_message(command);
    ticks(&mut app);
    let unsaved = alchemy(&mut app);
    assert!(unsaved > before);

    let (mut app, root) = game("skill-saved");
    stand_still(&mut app);
    let command = brewed(&app);
    app.world_mut().write_message(command);
    app.update();
    let file = save_file(&mut app);
    ticks(&mut app);
    assert_eq!(alchemy(&mut app), unsaved, "the game goes on after the save: not a second time");
    stand_still(&mut app);
    load_file(&mut app, file);
    ticks(&mut app);
    assert_eq!(alchemy(&mut app), unsaved);
    let _ = (std::fs::remove_dir_all(&root), std::fs::remove_dir_all(&other));
}

/// What was asked for kills the player: no save of somebody dying, and an earlier one loads them alive and well.
#[test]
fn a_death_under_way_refuses_the_save() {
    let (mut app, root) = game("dying");
    let file = save_file(&mut app);
    stand_still(&mut app);
    let table = app.world().resource::<StatTableRes>().0.clone();
    let pool = table.role(Role::Health).unwrap();
    let blow = StatOp::PoolAdjust { pool, delta: -10_000.0, below_zero: false, above_max: false };
    app.world_mut().write_message(StatCommand::new(PLAYER, CauseKind::Effect, vec![blow]));
    for _ in 0..2 {
        app.world_mut().write_message(SaveRequest::quick());
        app.update();
        let saved: Vec<_> = app.world_mut().resource_mut::<Messages<SaveDone>>().drain().collect();
        assert!(matches!(&saved[0].0, Err(sf_save_bevy::SaveError::Refused(why)) if why == sf_death_bevy::DEAD_REFUSAL), "{saved:?}");
    }
    load_file(&mut app, file);
    save_file(&mut app);
    let _ = std::fs::remove_dir_all(&root);
}
