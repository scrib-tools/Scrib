//! Fall damage on the host player's real sheet ([`crate::effects::test_records::spell_db`]): a high
//! fall hurts and trains Acrobatics (`Acrobatics_Fall`), a short one does neither.

#![allow(clippy::float_cmp)]

use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use sf_effects_bevy::Effects;
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, Stats};

use super::{ACROBATICS_FALL, fall_ops};
use crate::stats::MwStats;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0));
    crate::stats::add(&mut app, Some(crate::effects::test_records::spell_db(&[])));
    app.update();
    app
}

fn player(app: &mut App) -> Entity {
    app.world_mut().query_filtered::<Entity, With<PlayerCharacter>>().single(app.world()).unwrap()
}

/// The ops of a fall of `m` metres on the player's sheet now.
fn ops(app: &mut App, m: f32) -> Vec<StatOp> {
    let e = player(app);
    let stats = app.world().resource::<MwStats>().clone();
    let w = app.world();
    fall_ops(&stats, w.get::<Stats>(e).unwrap(), w.get::<Effects>(e), m)
}

fn health(app: &mut App) -> f32 {
    let e = player(app);
    let stats = app.world().resource::<MwStats>().clone();
    app.world().get::<Stats>(e).unwrap().sheet.view(&stats.table.table).current(stats.table.idx.health)
}

#[test]
fn a_high_fall_hurts_and_trains_acrobatics_a_short_one_does_neither() {
    let mut app = app();
    let stats = app.world().resource::<MwStats>().clone();
    let acrobatics = stats.table.table.find("acrobatics").unwrap();
    let owner = StatOwner::Player(HOST_KEY);
    app.world_mut().write_message(StatCommand::new(owner, CauseKind::Debug, vec![StatOp::SetBase { stat: acrobatics, value: 60.0 }]));
    app.update();

    // 3 m (~210 units) is under fFallDamageDistanceMin (400 units).
    assert!(ops(&mut app, 3.0).is_empty());

    // 20 m (1400 units): it hurts, and Acrobatics 60 takes it without a knockdown, so it trains.
    let high = ops(&mut app, 20.0);
    assert!(high.iter().any(|o| matches!(o, StatOp::PoolAdjust { pool, delta, .. } if *pool == stats.table.idx.health && *delta < 0.0)), "{high:?}");
    assert!(high.iter().any(|o| matches!(o, StatOp::UseSkill { skill, use_kind, .. } if *skill == acrobatics && *use_kind == ACROBATICS_FALL)), "{high:?}");
    let before = health(&mut app);
    app.world_mut().write_message(StatCommand::new(owner, CauseKind::Rules, high));
    app.update();
    assert!(health(&mut app) < before, "health {before} -> {}", health(&mut app));
}
