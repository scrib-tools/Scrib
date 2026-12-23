//! Repairing one's own gear headless, over made-up gear: from Use on a hammer in the bag to its last use.

use std::sync::Arc;
use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use mw_rpg::{ATTR_HEALTH, MwEquipRules};
use sf_records::RecordId;
use sf_rpg::{AttrValue, Attrs, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTableRes, Stats};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_ui_bevy::motion::UiFeelEvent;
use tes3::esp::{RepairItem, Weapon, WeaponType};

use crate::alchemy_tests::{stack_of, use_item};
use crate::dialogue::Rpg;
use crate::effects::test_records;
use crate::inventory::ItemRecords;
use crate::self_repair::{Refusal, RepairEvent, RepairRequest, RepairSession, bench};

pub(crate) const SWORD: &str = "test_reed_sword";
pub(crate) const HAMMER: &str = "test_clay_hammer";

pub(crate) fn worn(health: i64) -> Attrs {
    Attrs::new().with(ATTR_HEALTH, AttrValue::Int(health)).with("test.mark", AttrValue::Int(7))
}

/// A sword (best condition 1000) and a hammer (3 uses) of quality 0.5; `items` in the bag, repairing switched on.
fn app(items: &[(&str, u32, Attrs)]) -> App {
    app_with(items, |_| {})
}

/// [`app`] with `extra` on it.
pub(crate) fn app_with(items: &[(&str, u32, Attrs)], extra: impl FnOnce(&mut App)) -> App {
    let mut db = test_records::db(&[]);
    {
        let db = Arc::get_mut(&mut db).expect("not shared yet");
        let src = db.add_source("gear", &[]);
        let mut sword = Weapon { id: SWORD.into(), name: "Reed Sword".into(), ..Weapon::default() };
        (sword.data.health, sword.data.weapon_type) = (1000, WeaponType::LongBladeOneHand);
        db.define(src, RecordId::new(SWORD), sword).unwrap();
        let mut hammer = RepairItem { id: HAMMER.into(), name: "Clay Hammer".into(), ..RepairItem::default() };
        (hammer.data.uses, hammer.data.quality) = (3, 0.5);
        db.define(src, RecordId::new(HAMMER), hammer).unwrap();
    }
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(db.clone()));
    let mut rpg = Rpg::new(db.clone()).expect("rpg host");
    for (item, count, attrs) in items {
        rpg.state.pc.loadout.add(RecordId::new(item), *count, attrs.clone()).unwrap();
    }
    app.insert_resource(rpg).insert_resource(ItemRecords(db)).init_resource::<sf_ai_bevy::AiHostilities>();
    crate::item_use::add(&mut app);
    crate::self_repair::add(&mut app);
    extra(&mut app);
    switch(&mut app, true);
    app
}

pub(crate) fn switch(app: &mut App, on: bool) {
    app.world_mut().write_message(SetTunable::new("self_repair.enabled", on.to_string(), SetBy::Console));
    app.update();
    app.update();
}

/// 90: every try succeeds, and the skill still learns; 0: only a roll of 0 does.
pub(crate) fn set_skill(app: &mut App, value: f32) {
    let table = app.world().resource::<StatTableRes>().0.clone();
    let ops = ["armorer", "strength", "luck"].map(|key| StatOp::SetBase { stat: table.find(key).expect(key), value });
    app.world_mut().write_message(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Debug, ops.to_vec()));
    app.update();
    app.update();
}

fn learned(app: &mut App) -> f32 {
    app.update();
    let table = app.world().resource::<StatTableRes>().0.clone();
    let (skill, on_the_way) = (table.find("armorer").unwrap(), table.find("progress.armorer").unwrap());
    let mut sheets = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>();
    let view = sheets.single(app.world()).unwrap().view(&table);
    view.base(skill) * 100.0 + view.base(on_the_way)
}

/// The bag's stacks of `item`: pieces and condition.
fn stacks(app: &App, item: &str) -> Vec<(u32, Option<i64>)> {
    let key = RecordId::new(ATTR_HEALTH);
    let health = |a: &Attrs| match a.get(&key) {
        Some(AttrValue::Int(v)) => Some(*v),
        _ => None,
    };
    let bag = app.world().resource::<Rpg>().state.pc.loadout.inventory().stacks();
    bag.iter().filter(|s| s.item.as_str() == item).map(|s| (s.count, health(&s.attrs))).collect()
}

fn mend(app: &mut App, stack: StackId) -> RepairEvent {
    app.world_mut().write_message(RepairRequest::Mend(stack));
    app.update();
    app.world().resource::<RepairSession>().open.as_ref().expect("still open").note.clone().expect("an answer")
}

fn tried(event: RepairEvent) -> (Option<i32>, bool) {
    match event {
        RepairEvent::Tried { points, tool_gone, .. } => (points, tool_gone.is_some()),
        RepairEvent::Refused(why) => panic!("{why:?}"),
    }
}

fn sounds(app: &mut App) -> Vec<&'static str> {
    app.world_mut().resource_mut::<Messages<UiFeelEvent>>().drain().map(|e| e.action).collect()
}

fn fight(app: &mut App) {
    use sf_ai::{HostileReason, PerceptClock, PerceptTarget};
    let key = sf_rpg::ActorKey(7);
    app.world_mut().spawn(sf_ai_bevy::AiActor(key));
    let cfg = sf_ai_bevy::AiCombatConfig::default().0;
    let now = PerceptClock { tick: 0, tick_s: 1.0 / 60.0 };
    let mut all = app.world_mut().resource_mut::<sf_ai_bevy::AiHostilities>();
    let _ = all.entry(key).add(PerceptTarget::Player(HOST_KEY), HostileReason::Script, now, &cfg);
}

#[test]
fn a_hammer_mends_the_worn_sword() {
    let mut app = app(&[(SWORD, 1, worn(5)), (HAMMER, 1, Attrs::new())]);
    let sword = stack_of(&app, SWORD);
    let rules = MwEquipRules::from_records(&app.world().resource::<ItemRecords>().0);
    rules.equip(&mut app.world_mut().resource_mut::<Rpg>().state.pc.loadout, sword).unwrap();
    set_skill(&mut app, 90.0);
    use_item(&mut app, HAMMER);
    let before = learned(&mut app);
    sounds(&mut app);
    let (points, gone) = tried(mend(&mut app, sword));
    let points = i64::from(points.expect("certain"));
    assert!((1..=148).contains(&points) && !gone, "{points}: 3 x 0.5 x the roll");
    assert_eq!((stacks(&app, SWORD), stacks(&app, HAMMER)), (vec![(1, Some(5 + points))], vec![(1, Some(2))]));
    let loadout = &app.world().resource::<Rpg>().state.pc.loadout;
    assert!(loadout.is_equipped(sword), "still in the hand");
    let attrs = &loadout.inventory().get(sword).unwrap().attrs;
    assert_eq!(attrs.get(&RecordId::new("test.mark")), Some(&AttrValue::Int(7)), "only the condition changed");
    assert_eq!(sounds(&mut app), ["self_repair.mended"]);
    assert!(learned(&mut app) > before, "a repair teaches");
}

#[test]
fn a_whole_piece_joins_the_whole_ones_and_leaves_the_list() {
    let nearly = Attrs::new().with(ATTR_HEALTH, AttrValue::Int(999));
    let mut app = app(&[(SWORD, 1, Attrs::new()), (SWORD, 1, nearly), (HAMMER, 1, Attrs::new())]);
    set_skill(&mut app, 90.0);
    use_item(&mut app, HAMMER);
    let rows = |app: &App| {
        let session = app.world().resource::<RepairSession>().open.clone().unwrap();
        let loadout = &app.world().resource::<Rpg>().state.pc.loadout;
        let bench = bench(&app.world().resource::<ItemRecords>().0, loadout, &session);
        (bench.tool.map(|(_, _, t)| (t.uses, t.max_uses)), bench.rows.iter().map(|r| r.stack).collect::<Vec<_>>())
    };
    let (tool, damaged) = rows(&app);
    assert_eq!((tool, damaged.len()), (Some((3, 3)), 1));
    assert_eq!(tried(mend(&mut app, damaged[0])), (Some(1), false), "no more than was missing");
    assert_eq!(stacks(&app, SWORD), [(2, None)]);
    assert_eq!(rows(&app), (Some((2, 3)), vec![]));
    assert_eq!(mend(&mut app, damaged[0]), RepairEvent::Refused(Refusal::NothingToMend));
    assert_eq!(stacks(&app, HAMMER), [(1, Some(2))], "a refusal uses nothing");
}

#[test]
fn one_hammer_is_split_off_its_stack() {
    let mut app = app(&[(SWORD, 1, worn(5)), (HAMMER, 3, Attrs::new())]);
    use_item(&mut app, HAMMER);
    let sword = stack_of(&app, SWORD);
    for left in [2, 1] {
        mend(&mut app, sword);
        assert_eq!(stacks(&app, HAMMER), [(2, None), (1, Some(left))], "always the same one");
    }
}

#[test]
fn the_last_use_breaks_the_hammer_and_the_next_is_taken_up() {
    let mut app = app(&[(SWORD, 1, worn(5)), (HAMMER, 1, worn(1)), (HAMMER, 1, Attrs::new())]);
    set_skill(&mut app, 0.0);
    use_item(&mut app, HAMMER);
    let sword = stack_of(&app, SWORD);
    sounds(&mut app);
    assert!(tried(mend(&mut app, sword)).1, "used up, whatever came of it");
    assert_eq!(stacks(&app, HAMMER), [(1, None)]);
    assert_eq!(sounds(&mut app).last(), Some(&"self_repair.next_tool"));
    let gone: Vec<bool> = (0..3).map(|_| tried(mend(&mut app, sword)).1).collect();
    assert_eq!((gone, stacks(&app, HAMMER)), (vec![false, false, true], vec![]));
    assert!(!sounds(&mut app).contains(&"self_repair.next_tool"));
    assert_eq!(mend(&mut app, sword), RepairEvent::Refused(Refusal::NoTool), "the session goes on without one");
}

#[test]
fn a_refused_try_in_a_fight_uses_nothing() {
    let mut app = app(&[(SWORD, 1, worn(5)), (HAMMER, 1, Attrs::new())]);
    use_item(&mut app, HAMMER);
    fight(&mut app);
    let sword = stack_of(&app, SWORD);
    assert_eq!(mend(&mut app, sword), RepairEvent::Refused(Refusal::Fighting));
    assert_eq!((stacks(&app, SWORD), stacks(&app, HAMMER)), (vec![(1, Some(5))], vec![(1, None)]));
    app.world_mut().write_message(RepairRequest::Close);
    app.update();
    use_item(&mut app, HAMMER);
    assert_eq!(app.world().resource::<RepairSession>().open, None, "and none opens in a fight");
}

/// The open screen stops the tick, so the tries count as well: same game, same tries, same results; not all alike.
#[test]
fn the_same_seed_gives_the_same_try() {
    let run = || {
        let mut app = app(&[(SWORD, 1, worn(5)), (HAMMER, 5, Attrs::new())]);
        set_skill(&mut app, 30.0);
        use_item(&mut app, HAMMER);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
        let sword = stack_of(&app, SWORD);
        (0..12).map(|_| tried(mend(&mut app, sword)).0).collect::<Vec<_>>()
    };
    let first = run();
    assert_eq!(first, run());
    assert!(first.iter().any(|p| *p != first[0]), "{first:?}");
}

#[test]
fn switched_off_a_hammer_does_nothing_and_the_bag_offers_nothing() {
    let mut app = app(&[(SWORD, 1, worn(5)), (HAMMER, 1, Attrs::new())]);
    switch(&mut app, false);
    use_item(&mut app, HAMMER);
    assert_eq!(app.world().resource::<RepairSession>().open, None);
    let mut db = sf_records::RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    sf_ui::motion::register_feel_kind(&mut db).unwrap();
    let src = db.add_source("base", &[]);
    for file in ["records/inventory.ron", "records/self_repair.ron"] {
        // The inventory's patches of the framework's rows find nothing here; the rows it defines are read.
        let _ = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text(file), sf_records::RecordFormat::Ron).unwrap();
    }
    let verbs = |on: bool| {
        let mut data = sf_ui_inventory::InventoryData::from_db(&db);
        data.offer(|name| on && name == crate::self_repair::ENABLED.name());
        data.categories.iter().find(|(id, _)| id.as_str() == "repair").unwrap().1.verbs.len()
    };
    assert_eq!((verbs(true), verbs(false)), (1, 0));
    let feel = sf_ui::motion::FeelTable::from_db(&db);
    for action in ["self_repair.mended", "self_repair.failed", "self_repair.next_tool"] {
        assert!(feel.resolve(action, None).sound.is_some(), "{action} has a sound in the shipped file");
    }
}

/// Another world's bag under the open session: it takes up a tool of its kind, never what now has the old stack's number.
#[test]
fn a_session_never_uses_another_thing_as_its_tool() {
    let mut app = app(&[(HAMMER, 1, Attrs::new()), (SWORD, 1, worn(5))]);
    use_item(&mut app, HAMMER);
    let mut other = sf_rpg::Loadout::new();
    let first = other.add(RecordId::new(SWORD), 1, worn(5)).unwrap();
    app.world_mut().resource_mut::<Rpg>().state.pc.loadout = other;
    assert_eq!(mend(&mut app, first), RepairEvent::Refused(Refusal::NoTool));
    assert_eq!(stacks(&app, SWORD), [(1, Some(5))]);
}

#[test]
fn only_the_host_players_session_opens() {
    let mut app = app(&[(HAMMER, 1, Attrs::new())]);
    let tool = stack_of(&app, HAMMER);
    app.world_mut().write_message(crate::self_repair::RepairOpen { player: PlayerId::new(1).unwrap(), tool });
    app.update();
    assert_eq!(app.world().resource::<RepairSession>().open, None);
}
