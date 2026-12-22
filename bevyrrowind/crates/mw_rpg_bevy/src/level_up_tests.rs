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
