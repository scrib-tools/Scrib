//! The level-up host headless on the player's real sheet ([`crate::effects::test_records::spell_db`], `mw_stats`'
//! `OpenMW` rules): ready follows the tally, the menu offers it by default, a `level.offer.*` override moves the
//! offer to sleep (classic), and the picks apply by `OpenMW`'s numbers.

#![allow(clippy::float_cmp)]

use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::PlayerCharacter;
use sf_rpg::level_up::{OFFER_MENU, OFFER_SLEEP, OfferTrigger};
use sf_rpg::rest::{RestKind, RestPlan};
use sf_stats_bevy::Stats;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::StatCommand;
use sf_tunables_bevy::Tunables;
use sf_ui_bevy::Toasts;
use smallvec::smallvec;

use crate::level_up::{LevelUpAsk, LevelUpChosen, LevelUpOffered, LevelUpState};
use crate::rest::RestEnded;
use crate::stats::MwStats;

pub(crate) fn app() -> App {
    let mut app = unstarted();
    app.update();
    app
}

/// [`app`] before its first frame (a test that adds plugins with startup systems).
pub(crate) fn unstarted() -> App {
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(crate::effects::test_records::spell_db(&[])));
    crate::level_up::add(&mut app);
    app
}

fn player(app: &mut App) -> Entity {
    app.world_mut().query_filtered::<Entity, With<PlayerCharacter>>().single(app.world()).unwrap()
}

/// The player's base of a stat.
pub(crate) fn base(app: &mut App, stat: sf_stats_bevy::sf_stats::StatIdx) -> f32 {
    let e = player(app);
    let stats = app.world().resource::<MwStats>().clone();
    app.world().get::<Stats>(e).unwrap().sheet.view(&stats.table.table).base(stat)
}

/// Fills the level tally: progress to `iLevelUpTotal`, Strength's tally 5 (x3), Endurance's 10 (x5).
pub(crate) fn fill_tally(app: &mut App) {
    let stats = app.world().resource::<MwStats>().clone();
    let i = &stats.table.idx;
    let ops = vec![
        StatOp::CounterSet { stat: i.level_progress, value: stats.gmst.level_up_total },
        StatOp::CounterSet { stat: i.levelup_attr[mw_stats::attr::STRENGTH], value: 5.0 },
        StatOp::CounterSet { stat: i.levelup_attr[mw_stats::attr::ENDURANCE], value: 10.0 },
    ];
    app.world_mut().write_message(StatCommand::new(StatOwner::Player(mw_game_core::player::HOST_KEY), CauseKind::Debug, ops));
    for _ in 0..3 {
        app.update();
    }
}

fn offers(app: &mut App) -> Vec<OfferTrigger> {
    app.world_mut().resource_mut::<Messages<LevelUpOffered>>().drain().map(|o| o.0).collect()
}

fn ask(app: &mut App, trigger: OfferTrigger) -> Vec<OfferTrigger> {
    app.world_mut().write_message(LevelUpAsk(trigger));
    app.update();
    offers(app)
}

fn rest_ended(app: &mut App, kind: RestKind) -> Vec<OfferTrigger> {
    app.world_mut().write_message(RestEnded { plan: RestPlan::new(8, kind, 24) });
    app.update();
    offers(app)
}

#[test]
fn level_up_ready_follows_the_tally_and_the_menu_offers_it_by_default() {
    let mut app = app();
    assert_eq!(*app.world().resource::<LevelUpState>(), LevelUpState::default());
    assert!(ask(&mut app, OfferTrigger::Menu).is_empty(), "nothing before the tally is full");
    fill_tally(&mut app);
    assert_eq!(*app.world().resource::<LevelUpState>(), LevelUpState { ready: true, menu_entry: true, cue: true });
    assert_eq!(ask(&mut app, OfferTrigger::Menu), [OfferTrigger::Menu]);
    assert!(rest_ended(&mut app, RestKind::Sleep).is_empty(), "modern: sleeping does not open it");
    assert_eq!(ask(&mut app, OfferTrigger::Asked), [OfferTrigger::Asked]);
}

/// "Level up from the menu" is of no use on the level-up screen itself; what else was told stays.
#[test]
fn the_word_that_a_level_is_ready_goes_when_the_level_up_is_offered() {
    let mut app = unstarted();
    app.init_resource::<Toasts>();
    app.update();
    app.world_mut().resource_mut::<Toasts>().push("Taken");
    fill_tally(&mut app);
    let told = |app: &App| app.world().resource::<Toasts>().queue().visible().iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    assert_eq!(told(&app).len(), 2, "{:?}", told(&app));
    assert_eq!(ask(&mut app, OfferTrigger::Menu), [OfferTrigger::Menu]);
    app.world_mut().write_message(LevelUpOffered(OfferTrigger::Menu));
    app.update();
    assert_eq!(told(&app), ["Taken"]);
    app.update();
    assert_eq!(told(&app), ["Taken"], "and is not told again for the same level");
}

#[test]
fn level_up_offer_override_moves_it_to_sleep() {
    let mut app = app();
    {
        let mut t = app.world_mut().resource_mut::<Tunables>();
        for (def, v) in [(OFFER_MENU.name(), "false"), (OFFER_SLEEP.name(), "true")] {
            let id = t.id(def).expect("registered by the host");
            t.set_text(id, v).expect("a bool");
        }
    }
    fill_tally(&mut app);
    assert_eq!(*app.world().resource::<LevelUpState>(), LevelUpState { ready: true, menu_entry: false, cue: true });
    assert!(ask(&mut app, OfferTrigger::Menu).is_empty(), "classic: no menu entry");
    assert!(rest_ended(&mut app, RestKind::Wait).is_empty(), "classic: waiting does not");
    assert_eq!(rest_ended(&mut app, RestKind::Sleep), [OfferTrigger::Slept]);
}

#[test]
fn level_up_picks_apply_by_openmw_numbers_and_reset_the_tally() {
    let mut app = app();
    fill_tally(&mut app);
    let stats = app.world().resource::<MwStats>().clone();
    let i = &stats.table.idx;
    let (str_, end, luck) = (i.attributes[mw_stats::attr::STRENGTH], i.attributes[mw_stats::attr::ENDURANCE], i.attributes[mw_stats::attr::LUCK]);
    let before = (base(&mut app, str_), base(&mut app, end), base(&mut app, luck), base(&mut app, i.health), base(&mut app, i.level));
    app.world_mut().write_message(LevelUpChosen { picks: smallvec![str_, end, luck] });
    for _ in 0..3 {
        app.update();
    }
    // OpenMW npcstats.cpp:256-270: tally 5 = iLevelUp05Mult (3), 10 = iLevelUp10Mult (5), Luck (no tally) x1.
    assert_eq!(base(&mut app, str_), before.0 + 3.0);
    assert_eq!(base(&mut app, end), before.1 + 5.0);
    assert_eq!(base(&mut app, luck), before.2 + 1.0);
    // levelUp(): health + Endurance (after the picks) x fLevelUpHealthEndMult (0.1); level + 1.
    assert_eq!(base(&mut app, i.health), before.3 + (before.1 + 5.0) * stats.gmst.level_up_health_end_mult);
    assert_eq!(base(&mut app, i.level), before.4 + 1.0);
    assert_eq!(base(&mut app, i.level_progress), 0.0);
    assert_eq!(base(&mut app, i.levelup_attr[mw_stats::attr::ENDURANCE]), 0.0);
    assert!(!app.world().resource::<LevelUpState>().ready, "the tally reset");
}

/// Every row says what its attribute does in the shipped words, and the values stand apart from the name.
#[test]
fn level_up_rows_tell_what_each_attribute_does() {
    let mut app = app();
    fill_tally(&mut app);
    let e = player(&mut app);
    let world = app.world();
    let words = mw_controls_bevy::strings().0;
    let (model, stats) = crate::level_up::screen_model(Some(&words), world.resource::<MwStats>(), world.resource::<sf_stats_bevy::StatRules>(), world.get::<Stats>(e).unwrap());
    assert_eq!((model.rows.len(), stats.len()), (8, 8));
    for row in &model.rows {
        assert!(row.value.contains(" → ") && !row.value.contains(&row.name), "{row:?}");
        assert!(row.detail.notes.iter().any(|n| n.len() > 10 && !n.contains("stat-")), "{row:?}");
    }
}

/// A class shows its own picture, never the stand-in the creation screen takes.
#[test]
fn a_class_without_a_picture_of_its_own_shows_none() {
    let mut db = sf_records::RecordDb::new();
    db.register_serde::<sf_rpg::chargen::ChargenFlow>(sf_rpg::chargen::FLOW_RECORD).unwrap();
    let source = db.add_source("made up", &[]);
    let outcome = sf_records::apply_record_file(&mut db, source, &mw_base::GAME.text("records/chargen.ron"), sf_records::RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    let there = |file: &str| ["textures/levelup/weaver.dds", "textures/levelup/warrior.dds"].contains(&file);
    let of = |class: &str| crate::level_up::class_picture(&db, &sf_records::RecordId::new(class), there);
    assert_eq!(of("Weaver").as_deref(), Some("textures/levelup/weaver.dds"));
    assert_eq!(of("Warrior").as_deref(), Some("textures/levelup/warrior.dds"));
    assert_eq!(of("Potter"), None);
    assert_eq!(of(""), None, "no character was made");
}
