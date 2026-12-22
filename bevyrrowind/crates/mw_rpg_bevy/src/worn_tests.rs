//! Worn enchantments headless, over made-up rings: put on through [`UseItemRequest`], lost every way, saved and loaded.

#![allow(clippy::float_cmp)]

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use sf_effects_bevy::sf_effects::{EffectOp, EffectsSave, InstanceFlags, RollSeed, SourceClass, SourceRef};
use sf_effects_bevy::{EffectCommand, Effects};
use sf_records::RecordId;
use sf_rpg::{Attrs, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatEvent, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatMessage, StatTableRes, Stats};
use sf_tunables_bevy::Tunables;
use tes3::esp::{
    AttributeId2, Clothing, ClothingData, ClothingType, Effect, EffectId, EffectId2, EffectRange, EnchantType, Enchanting, EnchantingData, MagicEffect,
    SkillId2,
};

use crate::created::{get_or_create, replace};
use crate::dialogue::Rpg;
use crate::effects::test_records::RESTORE_HEALTH_POTION;
use crate::inventory::ItemRecords;
use crate::item_use::UseItemRequest;

const STEADY: &str = "test_ring_steady";
const ROLLED: &str = "test_ring_rolled";
const USED: &str = "test_ring_used";
/// Restores 30 health a second.
const MENDING: &str = "test_ring_mending";
/// 50 health more while worn, on the one neck.
const HALE: [&str; 2] = ["test_amulet_hale", "test_amulet_hale_too"];
const HERO: StatOwner = StatOwner::Player(HOST_KEY);

fn on_self(magic_effect: EffectId2, attribute: AttributeId2, min: u32, max: u32) -> Effect {
    let (skill, range) = (SkillId2::None, EffectRange::OnSelf);
    Effect { magic_effect, skill, attribute, range, area: 0, duration: 1, min_magnitude: min, max_magnitude: max }
}

fn enchanting(id: &str, enchant_type: EnchantType, effect: Effect) -> Enchanting {
    let data = EnchantingData { enchant_type, ..EnchantingData::default() };
    Enchanting { id: id.into(), effects: vec![effect], data, ..Enchanting::default() }
}

fn ring(id: &str, enchanting: &str) -> Clothing {
    let data = ClothingData { clothing_type: ClothingType::Ring, ..ClothingData::default() };
    Clothing { id: id.into(), enchanting: enchanting.into(), data, ..Clothing::default() }
}

fn app(on: bool) -> App {
    let mut db = crate::effects::test_records::db(&[]);
    let d = Arc::get_mut(&mut db).expect("not shared yet");
    let src = d.add_source("rings", &[]);
    let might = |min, max| on_self(EffectId2::FortifyAttribute, AttributeId2::Strength, min, max);
    for (id, kind, effect) in [
        (STEADY, EnchantType::ConstantEffect, might(5, 5)),
        (ROLLED, EnchantType::ConstantEffect, might(1, 1000)),
        (USED, EnchantType::CastWhenUsed, might(7, 7)),
        (MENDING, EnchantType::ConstantEffect, on_self(EffectId2::RestoreHealth, AttributeId2::None, 30, 30)),
    ] {
        let ench = format!("{id}_e");
        d.define(src, RecordId::new(&ench), enchanting(&ench, kind, effect)).unwrap();
        d.define(src, RecordId::new(id), ring(id, &ench)).unwrap();
    }
    let mgef = MagicEffect { effect_id: EffectId::FortifyHealth, ..MagicEffect::default() };
    d.define(src, RecordId::new("fortifyhealth"), mgef).unwrap();
    for id in HALE {
        let ench = format!("{id}_e");
        let hale = on_self(EffectId2::FortifyHealth, AttributeId2::None, 50, 50);
        d.define(src, RecordId::new(&ench), enchanting(&ench, EnchantType::ConstantEffect, hale)).unwrap();
        let mut amulet = ring(id, &ench);
        amulet.data.clothing_type = ClothingType::Amulet;
        d.define(src, RecordId::new(id), amulet).unwrap();
    }
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(db.clone()));
    app.insert_resource(Rpg::new(db.clone()).expect("rpg host")).insert_resource(ItemRecords(db.clone()));
    crate::created::add(&mut app, db);
    crate::item_use::add(&mut app);
    app.insert_resource(sf_world_bevy::WorldOverlay::default());
    app.update();
    if on {
        switch(&mut app, "true");
    }
    app
}

fn switch(app: &mut App, value: &str) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.id("magic.worn.enabled").expect("registered");
    t.set_text(id, value).expect("a switch value");
    run(app);
}

fn run(app: &mut App) {
    for _ in 0..3 {
        app.update();
    }
}

fn give(app: &mut App, item: &str) -> StackId {
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(RecordId::new(item), 1, Attrs::new()).unwrap()
}

/// The player's request to use the stack: puts it on, or takes it off.
fn use_item(app: &mut App, stack: StackId) {
    app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    run(app);
}

fn strength(app: &mut App) -> f32 {
    let table = app.world().resource::<StatTableRes>().0.clone();
    let mut q = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>();
    q.single(app.world()).unwrap().view(&table).modified(table.find("strength").unwrap())
}

fn running(app: &mut App) -> usize {
    let mut q = app.world_mut().query_filtered::<&Effects, With<PlayerCharacter>>();
    q.single(app.world()).unwrap().active.sources().len()
}

#[test]
fn a_worn_ring_acts_until_it_is_taken_off_dropped_or_sold() {
    let mut app = app(true);
    let base = strength(&mut app);
    let ring = give(&mut app, STEADY);
    run(&mut app);
    assert_eq!(strength(&mut app), base, "in the bag it does nothing");
    use_item(&mut app, ring);
    assert_eq!((strength(&mut app), running(&mut app)), (base + 5.0, 1));
    use_item(&mut app, ring);
    assert_eq!((strength(&mut app), running(&mut app)), (base, 0), "taken off");

    use_item(&mut app, ring);
    let ws = sf_world::WorldspaceId::new("test");
    assert!(crate::item_drop::drop_stack(app.world_mut(), ring, 1, &ws, sf_coords::WorldTransform::IDENTITY).is_some());
    run(&mut app);
    assert_eq!((strength(&mut app), running(&mut app)), (base, 0), "dropped");

    let ring = give(&mut app, STEADY);
    use_item(&mut app, ring);
    assert_eq!(strength(&mut app), base + 5.0);
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.take(ring, 1).unwrap();
    run(&mut app);
    assert_eq!((strength(&mut app), running(&mut app)), (base, 0), "taken out of the bag, as a sale does");
}

#[test]
fn two_rings_of_one_record_both_act_and_a_cast_enchantment_does_not() {
    let mut app = app(true);
    let base = strength(&mut app);
    let used = give(&mut app, USED);
    use_item(&mut app, used);
    assert_eq!((strength(&mut app), running(&mut app)), (base, 0));
    use_item(&mut app, used);
    for _ in 0..2 {
        let ring = give(&mut app, STEADY);
        use_item(&mut app, ring);
    }
    assert_eq!((strength(&mut app), running(&mut app)), (base + 10.0, 2));
}

#[test]
fn the_switch_is_off_by_default_and_ends_running_effects() {
    let mut app = app(false);
    let base = strength(&mut app);
    let ring = give(&mut app, STEADY);
    use_item(&mut app, ring);
    assert_eq!(strength(&mut app), base, "off in the game");
    switch(&mut app, "true");
    assert_eq!(strength(&mut app), base + 5.0);
    switch(&mut app, "false");
    assert_eq!((strength(&mut app), running(&mut app)), (base, 0));
}

#[test]
fn a_load_keeps_the_roll_and_starts_what_a_save_lacks() {
    let mut app = app(true);
    let ring = give(&mut app, ROLLED);
    use_item(&mut app, ring);
    let worn = strength(&mut app);
    let table = app.world().resource::<StatTableRes>().0.clone();
    let mut q = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>();
    let sheet = q.single(app.world()).unwrap().sheet.to_save(&table);
    let effects = crate::effects::player_effects_save(app.world(), HOST_KEY).unwrap();
    // Through the bytes a save file holds.
    let effects: EffectsSave = postcard::from_bytes(&postcard::to_stdvec(&effects).unwrap()).unwrap();
    crate::stats::restore_player_sheet(app.world_mut(), HOST_KEY, Some(&sheet), Some(&effects));
    run(&mut app);
    assert_eq!((strength(&mut app), running(&mut app)), (worn, 1), "neither doubled nor rolled again");
    // A save from before worn items acted.
    crate::stats::restore_player_sheet(app.world_mut(), HOST_KEY, Some(&sheet), Some(&EffectsSave::default()));
    run(&mut app);
    assert_eq!(running(&mut app), 1);
}

fn health(app: &mut App) -> f32 {
    let table = app.world().resource::<StatTableRes>().0.clone();
    let mut q = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>();
    q.single(app.world()).unwrap().view(&table).current(table.find("health").unwrap())
}

/// Something other than an effect sets the player's health, of 100: a blow, a script, a load.
fn set_health(app: &mut App, value: f32) {
    let pool = app.world().resource::<StatTableRes>().0.find("health").unwrap();
    let ops = vec![StatOp::SetBase { stat: pool, value: 100.0 }, StatOp::PoolSetCurrent { pool, value }];
    app.world_mut().write_message(StatCommand::new(HERO, CauseKind::Rules, ops));
    app.update();
    app.update();
}

#[test]
fn a_worn_healing_ring_leaves_the_dead_dead() {
    let mut app = app(true);
    let ring = give(&mut app, MENDING);
    set_health(&mut app, 5.0);
    use_item(&mut app, ring);
    let before = health(&mut app);
    run(&mut app);
    assert!(health(&mut app) > before, "it heals the living");
    for dead in [0.0, 0.5] {
        set_health(&mut app, dead);
        for _ in 0..60 {
            app.update();
        }
        assert_eq!((health(&mut app), running(&mut app)), (dead, 1), "worn at death");
        use_item(&mut app, ring);
        use_item(&mut app, ring);
        assert_eq!((health(&mut app), running(&mut app)), (dead, 1), "put on a dead hand");
    }
    set_health(&mut app, 5.0);
    run(&mut app);
    assert!(health(&mut app) > 5.0, "alive again, it heals again");
}

/// How often the player died over the next ticks.
fn deaths(app: &mut App) -> usize {
    let mut n = 0;
    app.world_mut().resource_mut::<Messages<StatMessage>>().clear();
    for _ in 0..3 {
        app.update();
        let sent = app.world_mut().resource_mut::<Messages<StatMessage>>().drain().filter(|m| matches!(m.0, StatEvent::Depleted { .. })).count();
        n += sent;
    }
    n
}

/// Fortified health that ends and starts again in one tick takes the player below zero in between: nobody died.
#[test]
fn swapping_a_fortify_health_amulet_while_hurt_does_not_kill() {
    let mut app = app(true);
    set_health(&mut app, 40.0);
    let [one, other] = HALE.map(|id| give(&mut app, id));
    use_item(&mut app, one);
    assert_eq!(health(&mut app), 90.0);
    set_health(&mut app, 30.0);
    app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack: other, slot: None });
    assert_eq!((deaths(&mut app), health(&mut app), running(&mut app)), (0, 30.0, 1), "one for the other");
    app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack: other, slot: None });
    assert_eq!((deaths(&mut app), health(&mut app), running(&mut app)), (1, -20.0, 0), "taken off for good");
}

#[test]
fn casting_fortify_health_again_while_hurt_does_not_kill() {
    let mut app = app(false);
    let entries = {
        let fx = &app.world().resource::<crate::effects::MwEffectsRes>().0;
        let mut hale = on_self(EffectId2::FortifyHealth, AttributeId2::None, 50, 50);
        hale.duration = 30;
        mw_effects::map_effects(fx, &[hale], true, &mut Vec::new())
    };
    let cast = |app: &mut App| {
        let source = SourceRef { record: RecordId::new("test_spell_hale"), item: None };
        let (class, flags) = (SourceClass::Cast, InstanceFlags::default());
        let op = EffectOp::Inflict { source, class, caster: Some(HERO), entries: entries.clone(), flags, rolls: RollSeed(1) };
        app.world_mut().write_message(EffectCommand::new(HERO, vec![op]));
        deaths(app)
    };
    set_health(&mut app, 40.0);
    assert_eq!((cast(&mut app), health(&mut app)), (0, 90.0));
    set_health(&mut app, 30.0);
    assert_eq!((cast(&mut app), health(&mut app), running(&mut app)), (0, 30.0, 1));
}

#[test]
fn a_heal_still_running_at_death_ends_without_a_revival() {
    let mut app = app(false);
    let entries = {
        let fx = &app.world().resource::<crate::effects::MwEffectsRes>().0;
        let mut long = on_self(EffectId2::RestoreHealth, AttributeId2::None, 30, 30);
        long.duration = 2;
        mw_effects::map_effects(fx, &[long], true, &mut Vec::new())
    };
    let drink = |app: &mut App| {
        let source = SourceRef { record: RecordId::new(RESTORE_HEALTH_POTION), item: None };
        let (class, flags) = (SourceClass::Consumable, InstanceFlags::default());
        let op = EffectOp::Inflict { source, class, caster: Some(HERO), entries: entries.clone(), flags, rolls: RollSeed(1) };
        app.world_mut().write_message(EffectCommand::new(HERO, vec![op]));
        run(app);
    };
    set_health(&mut app, 5.0);
    drink(&mut app);
    assert!(health(&mut app) > 5.0);
    set_health(&mut app, 0.0);
    drink(&mut app);
    assert_eq!((health(&mut app), running(&mut app)), (0.0, 2), "one from before, one landed since");
    for _ in 0..130 {
        app.update();
    }
    assert_eq!((health(&mut app), running(&mut app)), (0.0, 0), "both ran out");
    set_health(&mut app, 5.0);
    drink(&mut app);
    assert!(health(&mut app) > 5.0, "alive again, it heals");
}

/// An enchantment made in play acts like the content's, and is gone with the game it was made in.
#[test]
fn a_ring_enchanted_in_play_acts_while_worn() {
    let mut app = app(true);
    let base = strength(&mut app);
    let might = |m| enchanting("", EnchantType::ConstantEffect, on_self(EffectId2::FortifyAttribute, AttributeId2::Strength, m, m));
    let world = app.world_mut();
    let ench = get_or_create(world, "ENCH", "enchantment", &might(11)).unwrap();
    let made = get_or_create(world, "CLOT", "ring", &ring("", ench.as_str())).unwrap();
    assert_eq!(app.world().resource::<super::Enchantments>().0[&ench].source.id, ench, "named by its key");
    let worn = give(&mut app, made.as_str());
    use_item(&mut app, worn);
    assert_eq!((strength(&mut app), running(&mut app)), (base + 11.0, 1));
    replace(app.world_mut(), sf_save_bevy::sections::RecordOverlay::default());
    run(&mut app);
    assert!(!app.world().resource::<super::Enchantments>().0.contains_key(&ench));
    assert_eq!((strength(&mut app), running(&mut app)), (base, 0), "another game's records");
}

/// A record file saved in a dev build: the next time the ring is put on it has the new number, and what was made in play stays.
#[test]
fn a_reloaded_enchantment_is_read_again() {
    let mut app = app(true);
    let base = strength(&mut app);
    let might = |id: &str, m| enchanting(id, EnchantType::ConstantEffect, on_self(EffectId2::FortifyAttribute, AttributeId2::Strength, m, m));
    let made = get_or_create(app.world_mut(), "ENCH", "enchantment", &might("", 11)).unwrap();
    let mut edited = sf_records::RecordDb::over(app.world().resource::<ItemRecords>().0.clone());
    let src = edited.add_source("edited", &[]);
    let ench = format!("{STEADY}_e");
    edited.define(src, RecordId::new(&ench), might(&ench, 8)).unwrap();
    app.insert_resource(mw_boot_bevy::hot_reload::LiveRecords(Arc::new(edited)));
    app.update();
    let ring = give(&mut app, STEADY);
    use_item(&mut app, ring);
    assert_eq!(strength(&mut app), base + 8.0);
    assert!(app.world().resource::<super::Enchantments>().0.contains_key(&made));
}
