//! Brewing headless, over made-up ingredients: from Use on the mortar in the bag to the potion's effect.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemState;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_crafting::brewing::{BREWING_KIND, Brewing, POTION};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use sf_effects_bevy::Effects;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{Attrs, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes, Stats};
use sf_ui_screens::InventoryOutcome;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use tes3::esp::{
    Alchemy, Apparatus, ApparatusData, ApparatusType, EffectId, Ingredient, IngredientData, MagicEffect, MagicEffectData,
};

use crate::alchemy::{AlchemyEvent, AlchemyRequest, AlchemySession, Refusal};
use crate::created::CreatedRecords;
use crate::dialogue::Rpg;
use crate::effects::test_records;
use crate::inventory::ItemRecords;
use crate::item_use::UseItemRequest;

pub(crate) const MORTAR: &str = "test_mortar";
/// Restore Health; Restore Health and Drain Strength; Drain Strength alone.
pub(crate) const LEAF: &str = "test_leaf";
pub(crate) const ROOT: &str = "test_root";
pub(crate) const ASH: &str = "test_ash";

/// The test content with a mortar, the ingredients, base costs and the shipped brewing record.
pub(crate) fn content() -> Arc<RecordDb> {
    let mut shared = test_records::db(&[]);
    let db = Arc::get_mut(&mut shared).expect("not shared yet");
    mw_crafting::brewing::register_kind(db).unwrap();
    let src = db.add_source("brewing", &[]);
    let file = mw_base::GAME.text("records/brewing.ron");
    let outcome = sf_records::apply_record_file(db, src, &file, sf_records::RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    for (id, effect_id) in [("restorehealth", EffectId::RestoreHealth), ("drainattribute", EffectId::DrainAttribute)] {
        let data = MagicEffectData { speed: 1.0, base_cost: 5.0, ..MagicEffectData::default() };
        db.define(src, RecordId::new(id), MagicEffect { effect_id, data, ..MagicEffect::default() }).unwrap();
    }
    let none = EffectId::None;
    for (id, effects) in [
        (LEAF, [EffectId::RestoreHealth, none, none, none]),
        (ROOT, [EffectId::RestoreHealth, EffectId::DrainAttribute, none, none]),
        (ASH, [EffectId::DrainAttribute, none, none, none]),
    ] {
        // The drain is one of Strength; an effect that takes no attribute does not read it.
        let data = IngredientData { effects, attributes: [tes3::esp::AttributeId::Strength; 4], weight: 0.2, ..IngredientData::default() };
        db.define(src, RecordId::new(id), Ingredient { id: id.into(), name: id.into(), data, ..Ingredient::default() }).unwrap();
    }
    let data = ApparatusData { apparatus_type: ApparatusType::MortarAndPestle, quality: 1.0, ..ApparatusData::default() };
    db.define(src, RecordId::new(MORTAR), Apparatus { id: MORTAR.into(), name: "Mortar".into(), data, ..Apparatus::default() }).unwrap();
    shared
}

/// `items` in the bag and brewing switched on.
pub(crate) fn app(items: &[(&str, u32)]) -> App {
    app_with(items, |_| {})
}

/// [`app`], with `extra` after its plugins.
pub(crate) fn app_with(items: &[(&str, u32)], extra: impl FnOnce(&mut App)) -> App {
    let db = content();
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(db.clone()));
    let mut rpg = Rpg::new(db.clone()).expect("rpg host");
    for &(item, count) in items {
        rpg.state.pc.loadout.add(RecordId::new(item), count, Attrs::new()).unwrap();
    }
    app.insert_resource(rpg).insert_resource(CreatedRecords::new(db.clone())).insert_resource(ItemRecords(db));
    crate::item_use::add(&mut app);
    crate::alchemy::add(&mut app);
    extra(&mut app);
    switch(&mut app, true);
    app.update();
    app.update();
    app
}

fn switch(app: &mut App, on: bool) {
    app.world_mut().write_message(SetTunable::new("alchemy.enabled", on.to_string(), SetBy::Console));
}

/// The player's skill for certain (a factor of 99 or more) or never (below every roll).
pub(crate) fn set_skill(app: &mut App, value: f32) {
    let table = app.world().resource::<StatTableRes>().0.clone();
    let ops = ["alchemy", "intelligence", "luck"].map(|key| StatOp::SetBase { stat: table.find(key).expect(key), value });
    app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Debug, ops.to_vec()));
    app.update();
    app.update();
}

pub(crate) fn bag(app: &App) -> Vec<(String, u32)> {
    let stacks = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks();
    stacks.iter().map(|s| (s.item.as_str().to_owned(), s.count)).collect()
}

pub(crate) fn stack_of(app: &App, item: &str) -> StackId {
    let stacks = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks();
    stacks.iter().find(|s| s.item.as_str() == item).expect("in the bag").id
}

pub(crate) fn use_item(app: &mut App, item: &str) {
    let stack = stack_of(app, item);
    app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
    app.update();
}

fn ask(app: &mut App, request: AlchemyRequest) -> Option<AlchemyEvent> {
    app.world_mut().write_message(request);
    app.update();
    app.world().resource::<AlchemySession>().open.as_ref().and_then(|b| b.note.clone())
}

fn stage(app: &mut App, items: &[&str]) {
    use_item(app, MORTAR);
    for item in items {
        let stack = stack_of(app, item);
        assert_eq!(ask(app, AlchemyRequest::Fill(stack)), None);
    }
}

/// How far the player has come in Alchemy.
fn progress(app: &mut App) -> f32 {
    app.update();
    let table = app.world().resource::<StatTableRes>().0.clone();
    let (skill, on_the_way) = (table.find("alchemy").unwrap(), table.find("progress.alchemy").unwrap());
    let mut sheets = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>();
    let view = sheets.single(app.world()).unwrap().view(&table);
    view.base(skill) * 100.0 + view.base(on_the_way)
}

fn brewed(event: Option<AlchemyEvent>) -> (u32, u32, Option<RecordId>) {
    match event {
        Some(AlchemyEvent::Brewed { made, tried, potion }) => (made, tried, potion),
        other => panic!("{other:?}"),
    }
}

#[test]
fn using_a_mortar_opens_alchemy() {
    let mut app = app(&[(MORTAR, 1)]);
    use_item(&mut app, MORTAR);
    assert!(app.world().resource::<AlchemySession>().open.is_some());
    ask(&mut app, AlchemyRequest::Close);
    switch(&mut app, false);
    app.update();
    app.update();
    use_item(&mut app, MORTAR);
    assert_eq!(app.world().resource::<AlchemySession>().open, None, "switched off");
}

#[test]
fn brewing_uses_the_ingredients_and_adds_a_potion() {
    let mut app = app(&[(MORTAR, 1), (LEAF, 3), (ROOT, 2)]);
    // Certain (a factor of 108), and below 100, where a skill learns no more.
    set_skill(&mut app, 90.0);
    stage(&mut app, &[LEAF, ROOT]);
    ask(&mut app, AlchemyRequest::Name("Tonic".into()));
    let before = progress(&mut app);
    let (made, tried, potion) = brewed(ask(&mut app, AlchemyRequest::Brew));
    let potion = potion.unwrap();
    assert_eq!((made, tried), (1, 1));
    assert_eq!(bag(&app), [(MORTAR.into(), 1), (LEAF.into(), 2), (ROOT.into(), 1), (potion.as_str().to_owned(), 1)]);
    let db = app.world().resource::<ItemRecords>().0.clone();
    let record = db.get::<Alchemy>(&potion).unwrap();
    assert_eq!((record.name.as_str(), record.effects.len()), ("Tonic", 1));
    let looks = &db.get::<Brewing>(&RecordId::new(POTION)).expect(BREWING_KIND).looks;
    assert!(looks.len() == 6 && looks.iter().any(|l| l.mesh == record.mesh && l.icon == record.icon), "a look of the shipped file");
    assert!(progress(&mut app) > before, "a potion made teaches");
    // Nine asked for, and the last of the root is gone: its slot is free.
    ask(&mut app, AlchemyRequest::Count(9));
    assert_eq!(brewed(ask(&mut app, AlchemyRequest::Brew)).1, 1, "one root is left");
    assert_eq!(app.world().resource::<AlchemySession>().open.as_ref().unwrap().slots, [stack_of(&app, LEAF)]);
}

#[test]
fn a_failed_brew_uses_the_ingredients_and_teaches_nothing() {
    let mut app = app(&[(MORTAR, 1), (LEAF, 200), (ROOT, 200)]);
    set_skill(&mut app, 25.0);
    stage(&mut app, &[LEAF, ROOT]);
    let before = progress(&mut app);
    // 31 of 100 rolls succeed: among these tries one fails, in one tick or many.
    let failed = (0..100).any(|_| {
        let pieces = bag(&app)[1].1;
        let (made, tried, potion) = brewed(ask(&mut app, AlchemyRequest::Brew));
        assert_eq!((tried, bag(&app)[1].1, potion.is_some()), (1, pieces - 1, made == 1));
        if made > 0 {
            return false;
        }
        true
    });
    assert!(failed);
    let made: u32 = bag(&app).iter().filter(|(id, _)| id.starts_with("save:")).map(|(_, n)| n).sum();
    assert_eq!(progress(&mut app) > before, made > 0, "only what was made taught something");
}

/// The open screen stops the tick; the tries of one tick still differ.
#[test]
fn many_tries_in_one_tick_do_not_all_go_the_same_way() {
    let mut app = app(&[(MORTAR, 1), (LEAF, 100), (ROOT, 100)]);
    set_skill(&mut app, 40.0);
    stage(&mut app, &[LEAF, ROOT]);
    ask(&mut app, AlchemyRequest::Count(100));
    let (made, tried, _) = brewed(ask(&mut app, AlchemyRequest::Brew));
    assert!(tried == 100 && made > 0 && made < 100, "{made} of {tried}");
}

#[test]
fn no_shared_effect_is_refused_and_keeps_the_ingredients() {
    let mut app = app(&[(LEAF, 1), (ASH, 1), (MORTAR, 1)]);
    set_skill(&mut app, 100.0);
    stage(&mut app, &[LEAF]);
    let before = bag(&app);
    let refused = |app: &mut App| match ask(app, AlchemyRequest::Brew) {
        Some(AlchemyEvent::Refused(r)) => r,
        other => panic!("{other:?}"),
    };
    assert_eq!(refused(&mut app), Refusal::TooFew);
    let ash = stack_of(&app, ASH);
    ask(&mut app, AlchemyRequest::Fill(ash));
    assert_eq!(refused(&mut app), Refusal::NothingInCommon);
    assert_eq!(bag(&app), before);
}

#[test]
fn a_brew_needs_a_name_and_a_mortar() {
    let mut app = app(&[(LEAF, 1), (ROOT, 1), (MORTAR, 1)]);
    set_skill(&mut app, 100.0);
    stage(&mut app, &[LEAF, ROOT]);
    let name = |app: &App| app.world().resource::<AlchemySession>().open.as_ref().unwrap().name.clone();
    assert!(!name(&app).is_empty(), "suggested");
    ask(&mut app, AlchemyRequest::Name(String::new()));
    assert_eq!(ask(&mut app, AlchemyRequest::Brew), Some(AlchemyEvent::Refused(Refusal::NoName)));
    ask(&mut app, AlchemyRequest::Name("Mine".into()));
    ask(&mut app, AlchemyRequest::Clear(1));
    assert_eq!(name(&app), "Mine", "a typed name stays");
    let (root, mortar) = (stack_of(&app, ROOT), stack_of(&app, MORTAR));
    ask(&mut app, AlchemyRequest::Fill(root));
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout.take(mortar, 1).unwrap();
    let before = bag(&app);
    assert_eq!(ask(&mut app, AlchemyRequest::Brew), Some(AlchemyEvent::Refused(Refusal::NoMortar)));
    assert_eq!(bag(&app), before);
}

#[test]
fn two_equal_brews_stack() {
    let mut app = app(&[(MORTAR, 1), (LEAF, 2), (ROOT, 2)]);
    set_skill(&mut app, 100.0);
    stage(&mut app, &[LEAF, ROOT]);
    let first = brewed(ask(&mut app, AlchemyRequest::Brew)).2;
    // The skill may not have risen in between: the same brewer makes the same potion.
    set_skill(&mut app, 100.0);
    assert_eq!(brewed(ask(&mut app, AlchemyRequest::Brew)).2, first);
    assert_eq!(bag(&app), [(MORTAR.into(), 1), (first.unwrap().as_str().to_owned(), 2)]);
}

#[test]
fn the_brewed_potion_can_be_drunk() {
    let mut app = app(&[(MORTAR, 1), (LEAF, 1), (ROOT, 1)]);
    set_skill(&mut app, 100.0);
    stage(&mut app, &[LEAF, ROOT]);
    let potion = brewed(ask(&mut app, AlchemyRequest::Brew)).2.unwrap();
    ask(&mut app, AlchemyRequest::Close);
    use_item(&mut app, potion.as_str());
    app.update();
    assert_eq!(bag(&app), [(MORTAR.into(), 1)]);
    let mut players = app.world_mut().query_filtered::<&Effects, With<PlayerCharacter>>();
    assert!(!players.single(app.world()).unwrap().active.is_empty(), "it works on the drinker");
}

#[test]
fn closing_keeps_the_bag_unchanged() {
    let mut app = app(&[(MORTAR, 1), (LEAF, 1), (ROOT, 1)]);
    let before = bag(&app);
    stage(&mut app, &[LEAF, ROOT]);
    ask(&mut app, AlchemyRequest::Close);
    assert_eq!((bag(&app), &app.world().resource::<AlchemySession>().open), (before, &None));
}

/// Somebody fighting the player: no session, and the bag is told why. Once they are dead it opens.
#[test]
fn no_brewing_while_an_enemy_fights_the_player() {
    use sf_ai::{HostileReason, PerceptTarget};
    use sf_ai_bevy::{AiActor, AiHostilities};
    let mut app = app_with(&[(MORTAR, 1)], |app| _ = app.init_resource::<AiHostilities>());
    let key = sf_rpg::ActorKey(7);
    let enemy = app.world_mut().spawn(AiActor(key)).id();
    let now = sf_ai::PerceptClock { tick: 0, tick_s: 1.0 / 60.0 };
    let cfg = sf_ai_bevy::AiCombatConfig::default().0;
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(key).add(PerceptTarget::Player(HOST_KEY), HostileReason::Script, now, &cfg);
    use_item(&mut app, MORTAR);
    assert_eq!(app.world().resource::<AlchemySession>().open, None);
    let mut door = SystemState::<crate::alchemy::AlchemyDoor>::new(app.world_mut());
    let refused = InventoryOutcome::Refused("alchemy-refuse-combat".into());
    assert_eq!(door.get_mut(app.world_mut()).unwrap().open(PlayerId::HOST), refused);
    app.world_mut().entity_mut(enemy).insert(mw_walkers_bevy::physics::Dead);
    use_item(&mut app, MORTAR);
    assert!(app.world().resource::<AlchemySession>().open.is_some());
}

/// Holding Use asks again and again: what is staged stays.
#[test]
fn using_the_mortar_again_goes_on_with_the_open_session() {
    let mut app = app(&[(MORTAR, 1), (LEAF, 1)]);
    stage(&mut app, &[LEAF]);
    use_item(&mut app, MORTAR);
    assert_eq!(app.world().resource::<AlchemySession>().open.as_ref().unwrap().slots.len(), 1);
}

/// The shipped row: the bag offers Use on a tool only while brewing is switched on.
#[test]
fn the_bag_offers_a_tool_only_while_brewing_is_on() {
    let mut db = RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    let src = db.add_source("base", &[]);
    let file = mw_base::GAME.text("records/inventory.ron");
    // Its patches of the framework's rows find nothing here; the rows it defines are read.
    let _ = sf_records::apply_record_file(&mut db, src, &file, sf_records::RecordFormat::Ron).unwrap();
    let verbs = |on: bool| {
        let mut data = sf_ui_inventory::InventoryData::from_db(&db);
        data.offer(|name| on && name == crate::alchemy::ENABLED.name());
        data.categories.iter().find(|(id, _)| id.as_str() == "apparatus").unwrap().1.verbs.len()
    };
    assert_eq!((verbs(true), verbs(false)), (1, 0));
}

/// Content without the record brews by the same rule as the shipped one.
#[test]
fn the_shipped_way_is_the_usual_one() {
    use mw_crafting::alchemy::{WAY, usual_way};
    assert_eq!(content().get::<sf_crafting::Way>(&RecordId::new(WAY)), Some(&usual_way()));
}
