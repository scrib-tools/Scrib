//! Worn enchantments headless, over made-up rings: put on through [`UseItemRequest`], lost every way, saved and loaded.

#![allow(clippy::float_cmp)]

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use sf_effects_bevy::Effects;
use sf_effects_bevy::sf_effects::EffectsSave;
use sf_records::RecordId;
use sf_rpg::{Attrs, PlayerId, StackId};
use sf_stats_bevy::{StatTableRes, Stats};
use sf_tunables_bevy::Tunables;
use tes3::esp::{
    AttributeId2, Clothing, ClothingData, ClothingType, Effect, EffectId2, EffectRange, EnchantType, Enchanting, EnchantingData, SkillId2,
};

use crate::dialogue::Rpg;
use crate::inventory::ItemRecords;
use crate::item_use::UseItemRequest;

const STEADY: &str = "test_ring_steady";
const ROLLED: &str = "test_ring_rolled";
const USED: &str = "test_ring_used";

fn app(on: bool) -> App {
    let mut db = crate::effects::test_records::db(&[]);
    let d = Arc::get_mut(&mut db).expect("not shared yet");
    let src = d.add_source("rings", &[]);
    for (ring, kind, min, max) in
        [(STEADY, EnchantType::ConstantEffect, 5, 5), (ROLLED, EnchantType::ConstantEffect, 1, 1000), (USED, EnchantType::CastWhenUsed, 7, 7)]
    {
        let ench = format!("{ring}_e");
        let effect = Effect {
            magic_effect: EffectId2::FortifyAttribute,
            skill: SkillId2::None,
            attribute: AttributeId2::Strength,
            range: EffectRange::OnSelf,
            area: 0,
            duration: 1,
            min_magnitude: min,
            max_magnitude: max,
        };
        let data = EnchantingData { enchant_type: kind, ..EnchantingData::default() };
        d.define(src, RecordId::new(&ench), Enchanting { id: ench.clone(), effects: vec![effect], data, ..Enchanting::default() }).unwrap();
        let data = ClothingData { clothing_type: ClothingType::Ring, ..ClothingData::default() };
        d.define(src, RecordId::new(ring), Clothing { id: ring.into(), enchanting: ench, data, ..Clothing::default() }).unwrap();
    }
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(db.clone()));
    app.insert_resource(Rpg::new(db.clone()).expect("rpg host")).insert_resource(ItemRecords(db));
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
