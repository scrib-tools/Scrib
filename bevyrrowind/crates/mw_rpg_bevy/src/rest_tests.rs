//! Rest and wait headless (`rest.rs`): each refusal, a dead enemy that does not count, Wait only where the place
//! forbids sleep, the hours reaching the clock and the stats (exact against `mw_stats`), a bed opening the screen,
//! and a tunable override changing the behaviour.

#![allow(clippy::float_cmp)]

use std::time::Duration;

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::GlobalTransform;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use mw_walkers_bevy::physics::Dead;
use sf_action_bevy::ActionBody;
use sf_ai::{HostileReason, PerceptTarget};
use sf_ai_bevy::{AiActor, AiHostilities};
use sf_controller::{GroundHit, Locomotion, MoverMode, MoverParams, SurfaceId};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::Tick;
use sf_rpg::ActorKey;
use sf_interaction_bevy::RestRequested;
use sf_world::PlacementId;
use sf_rpg::rest::{RestKind, RestPlan};
use sf_script_bevy::sf_script::Handle;
use sf_sky_bevy::GameClock;
use sf_stats_bevy::{StatTableRes, Stats};
use sf_tunables_bevy::Tunables;
use sf_ui::UiRegistry;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes};
use sf_ui_screens::{RestChoice, RestScreen, RestScreenEvent};

use crate::rest::{ENEMY_RADIUS_M, MAX_HOURS, REST, RestEnded, RestOpen, RestPending, RestPlace};

const HOUR_MS: u64 = 3_600_000;
const FOE: ActorKey = ActorKey(77);

fn app() -> App {
    let mut app = App::new();
    app.insert_resource(UiRegistryRes(UiRegistry::default()))
        .init_resource::<ScreenStackRes>()
        .init_resource::<AiHostilities>()
        .insert_resource(GameClock::default())
        .add_message::<RestScreenEvent>();
    crate::rest::add(&mut app);
    app.finish();
    app
}

fn body(app: &mut App, mode: Option<MoverMode>, grounded: bool) -> Entity {
    let mut loco = Locomotion::new(WorldPos::ORIGIN, 0.0);
    if grounded {
        loco.grounded = Some(GroundHit::new(WorldPos::ORIGIN, Vec3::Y, 0.0, SurfaceId(0)));
    }
    if let Some(m) = mode {
        loco.mode = m;
    }
    let b = ActionBody::new(loco, MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((PlayerBody, b, GlobalTransform::default())).id()
}

/// An actor hostile to the player, `at` away from the origin.
fn foe(app: &mut App, key: ActorKey, at: Vec3, dead: bool) -> Entity {
    let now = sf_ai::PerceptClock { tick: 0, tick_s: 1.0 / 60.0 };
    let cfg = sf_ai_bevy::AiCombatConfig::default().0;
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(key).add(PerceptTarget::Player(HOST_KEY), HostileReason::Script, now, &cfg);
    let mut e = app.world_mut().spawn((AiActor(key), GlobalTransform::from_translation(at)));
    if dead {
        e.insert(Dead);
    }
    e.id()
}

/// Asks, runs a frame, and returns the open screen's model (`None`: no screen).
fn ask(app: &mut App, bed: bool) -> Option<RestScreen> {
    app.world_mut().write_message(RestOpen { bed });
    app.update();
    let mut q = app.world_mut().query::<&RestScreen>();
    q.iter(app.world()).next().cloned()
}

fn choose(app: &mut App, choice: RestChoice, hours: u32) {
    let screen = app.world_mut().query_filtered::<Entity, With<RestScreen>>().iter(app.world()).next().expect("the screen is open");
    app.world_mut().write_message(RestScreenEvent { screen, choice, hours });
    app.update();
}

fn ended(app: &mut App) -> Vec<RestEnded> {
    app.world_mut().resource_mut::<Messages<RestEnded>>().drain().collect()
}

#[test]
fn rest_is_refused_under_water_in_the_air_and_near_enemies() {
    let mut a = app();
    let b = body(&mut a, Some(MoverMode::Swim { surface: 0.0 }), true);
    let s = ask(&mut a, false).expect("a refusal screen");
    assert!(s.model.refused && !s.model.can_sleep);
    assert!(s.model.note.contains("rest-refused-ground"));
    a.world_mut().despawn(b);
    a.world_mut().resource_mut::<ScreenStackRes>().0.close(REST);
    let mut q = a.world_mut().query_filtered::<Entity, With<RestScreen>>();
    let old: Vec<_> = q.iter(a.world()).collect();
    for e in old {
        a.world_mut().despawn(e);
    }

    let mut a = app();
    body(&mut a, None, false);
    let s = ask(&mut a, false).expect("in the air");
    assert!(s.model.refused && s.model.note.contains("rest-refused-ground"));

    let mut a = app();
    body(&mut a, None, true);
    foe(&mut a, FOE, Vec3::new(10.0, 0.0, 0.0), false);
    let s = ask(&mut a, false).expect("enemies");
    assert!(s.model.refused && s.model.note.contains("rest-refused-enemies"));
    // Refused: OK only, and nothing is planned.
    assert!(a.world().resource::<RestPending>().0.is_none());
}

#[test]
fn a_dead_hostile_actor_does_not_block_rest() {
    let mut a = app();
    body(&mut a, None, true);
    foe(&mut a, FOE, Vec3::new(10.0, 0.0, 0.0), true);
    let s = ask(&mut a, false).expect("screen");
    assert!(!s.model.refused && s.model.can_sleep);
}

#[test]
fn an_enemy_beyond_the_radius_does_not_block_and_the_radius_is_a_tunable() {
    let mut a = app();
    body(&mut a, None, true);
    foe(&mut a, FOE, Vec3::new(50.0, 0.0, 0.0), false);
    assert!(ask(&mut a, false).expect("screen").model.refused, "50 m is inside the default 102.4 m");
    // Close it, shrink the radius to 10 m: the same enemy no longer counts.
    a.world_mut().resource_mut::<ScreenStackRes>().0.close(REST);
    let old: Vec<_> = a.world_mut().query_filtered::<Entity, With<RestScreen>>().iter(a.world()).collect();
    for e in old {
        a.world_mut().despawn(e);
    }
    {
        let mut t = a.world_mut().resource_mut::<Tunables>();
        let id = t.id(ENEMY_RADIUS_M.name()).expect("registered by the host");
        t.set_text(id, "10").expect("in range");
    }
    a.update();
    assert!(!ask(&mut a, false).expect("screen").model.refused, "50 m is outside 10 m");
}

#[test]
fn wait_only_where_the_place_forbids_sleep_but_a_bed_offers_rest() {
    let mut a = app();
    body(&mut a, None, true);
    a.insert_resource(RestPlace { sleep_allowed: false });
    let s = ask(&mut a, false).expect("screen");
    assert!(!s.model.refused && !s.model.can_sleep, "Wait only");
    a.world_mut().resource_mut::<ScreenStackRes>().0.close(REST);
    let old: Vec<_> = a.world_mut().query_filtered::<Entity, With<RestScreen>>().iter(a.world()).collect();
    for e in old {
        a.world_mut().despawn(e);
    }
    let s = ask(&mut a, true).expect("screen");
    assert!(s.model.can_sleep, "a bed always offers rest");
}

#[test]
fn a_beds_request_opens_the_screen() {
    let mut a = app();
    body(&mut a, None, true);
    a.world_mut().write_message(RestRequested {
        tick: Tick(0),
        user: crate::bash::PLAYER_USER,
        actor: Handle(1),
        placement: PlacementId(5),
        slot: None,
    });
    a.update();
    assert!(a.world().resource::<ScreenStackRes>().0.is_open(REST));
    let s = a.world_mut().query::<&RestScreen>().iter(a.world()).next().cloned().expect("screen");
    assert!(s.model.can_sleep);
}

#[test]
fn hours_advance_the_clock_and_the_hours_clamp_to_the_tunable() {
    let mut a = app();
    body(&mut a, None, true);
    ask(&mut a, false).expect("screen");
    let before = a.world().resource::<GameClock>().now;
    choose(&mut a, RestChoice::Rest, 8);
    let after = a.world().resource::<GameClock>().now;
    assert_eq!(after.0 - before.0, 8 * HOUR_MS);
    assert!(!a.world().resource::<ScreenStackRes>().0.is_open(REST));
    let ends = ended(&mut a);
    assert_eq!(ends.len(), 1);
    assert_eq!(ends[0].plan, RestPlan::new(8, RestKind::Sleep, 24));

    // `rest.max_hours` 6: a 20 h wait passes 6.
    {
        let mut t = a.world_mut().resource_mut::<Tunables>();
        let id = t.id(MAX_HOURS.name()).expect("registered by the host");
        t.set_text(id, "6").expect("in range");
    }
    a.update();
    for e in a.world_mut().query_filtered::<Entity, With<RestScreen>>().iter(a.world()).collect::<Vec<_>>() {
        a.world_mut().despawn(e);
    }
    ask(&mut a, false).expect("screen");
    let before = a.world().resource::<GameClock>().now;
    choose(&mut a, RestChoice::Wait, 20);
    assert_eq!(a.world().resource::<GameClock>().now.0 - before.0, 6 * HOUR_MS);
    assert_eq!(ended(&mut a)[0].plan.kind, RestKind::Wait);
}

/// The times on the screen are the clock's, to the minute, and go over midnight.
#[test]
fn the_screen_says_the_time_now_and_the_time_after_the_rest() {
    let text = |a: &mut App, minutes: u64, hours: u32| {
        let day = 24 * 60;
        a.world_mut().resource_mut::<GameClock>().now = sf_sky_bevy::sf_ids::clock::GameInstant((3 * day + minutes) * HOUR_MS / 60);
        for e in a.world_mut().query_filtered::<Entity, With<RestScreen>>().iter(a.world()).collect::<Vec<_>>() {
            a.world_mut().despawn(e);
        }
        a.world_mut().resource_mut::<ScreenStackRes>().0.close(REST);
        ask(a, false).expect("screen");
        let mut screens = a.world_mut().query::<&mut RestScreen>();
        let mut screen = screens.single_mut(a.world_mut()).unwrap();
        for _ in 1..hours {
            screen.navigate(bevy_math::CompassOctant::East);
        }
        a.update();
        let screen = a.world_mut().query::<&RestScreen>().single(a.world()).unwrap();
        (screen.model.heading.clone(), screen.model.hours_line.clone())
    };
    let mut a = app();
    let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
    let words = sf_ui::L10nSource { mod_id: "base".into(), locale: en.clone(), path: String::new(), text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl").to_owned() };
    a.insert_resource(sf_ui_bevy::UiLocalizer(sf_ui::Localizer::build(&[en], &[words], false).0));
    body(&mut a, None, true);
    assert_eq!(text(&mut a, 14 * 60 + 50, 8), ("It is 14:50".into(), "8 hours, until 22:50".into()));
    assert_eq!(text(&mut a, 23 * 60 + 5, 1), ("It is 23:05".into(), "1 hour, until 00:05".into()));
    assert_eq!(text(&mut a, 20 * 60, 11), ("It is 20:00".into(), "11 hours, until 07:00".into()));
}

#[test]
fn ok_on_a_refusal_passes_no_time() {
    let mut a = app();
    body(&mut a, None, true);
    ask(&mut a, false).expect("screen");
    let before = a.world().resource::<GameClock>().now;
    choose(&mut a, RestChoice::Cancel, 5);
    assert_eq!(a.world().resource::<GameClock>().now, before);
    assert!(ended(&mut a).is_empty());
}

/// Stats restored per hour: a sleep restores health and magicka by `mw_stats`'s per-hour rule, a wait only fatigue.
#[test]
fn a_rest_restores_the_stats_by_the_stats_rule() {
    use sf_stats_bevy::sf_stats::{StatOp, StatOwner};
    let mut a = App::new();
    a.add_plugins(TimePlugin)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(UiRegistryRes(UiRegistry::default()))
        .init_resource::<ScreenStackRes>()
        .init_resource::<AiHostilities>()
        .insert_resource(GameClock::default())
        .add_message::<RestScreenEvent>();
    crate::stats::add(&mut a, Some(crate::effects::test_records::spell_db(&[])));
    crate::rest::add(&mut a);
    a.finish();
    a.update();
    body(&mut a, None, true);
    let hero = a.world_mut().query_filtered::<Entity, With<PlayerCharacter>>().single(a.world()).unwrap();
    let stat = |a: &App, key: &str| {
        let table = &a.world().resource::<StatTableRes>().0;
        let idx = table.find(key).unwrap();
        let v = a.world().get::<Stats>(hero).unwrap().view(table);
        (v.modified(idx), v.current(idx))
    };
    let pool = |a: &App, key: &str| a.world().resource::<StatTableRes>().0.find(key).unwrap();
    let (health, magicka, fatigue) = (pool(&a, "health"), pool(&a, "magicka"), pool(&a, "fatigue"));
    let drain = |p, d: f32| StatOp::PoolAdjust { pool: p, delta: d, below_zero: false, above_max: false };
    a.world_mut().write_message(sf_stats_bevy::StatCommand::new(
        StatOwner::Player(HOST_KEY),
        sf_stats_bevy::sf_stats::CauseKind::Debug,
        vec![drain(health, -30.0), drain(magicka, -50.0), drain(fatigue, -50.0)],
    ));
    for _ in 0..3 {
        a.update();
    }
    let (h0, m0, f0) = (stat(&a, "health"), stat(&a, "magicka"), stat(&a, "fatigue"));
    let (end, int) = (stat(&a, "endurance").0, stat(&a, "intelligence").0);
    let (dh, dm) = mw_stats::sleep_restoration_per_hour(&mw_stats::MwGmst::vanilla(), end, int);

    ask(&mut a, true).expect("screen");
    choose(&mut a, RestChoice::Rest, 2);
    for _ in 0..3 {
        a.update();
    }
    assert_eq!(stat(&a, "health").1, (h0.1 + dh * 2.0).min(h0.0), "health: 2 x per hour, up to the max");
    assert_eq!(stat(&a, "magicka").1, (m0.1 + dm * 2.0).min(m0.0), "magicka");
    assert!(stat(&a, "fatigue").1 > f0.1, "fatigue restores too");

    // A wait changes health and magicka not at all.
    let (h1, m1) = (stat(&a, "health").1, stat(&a, "magicka").1);
    for e in a.world_mut().query_filtered::<Entity, With<RestScreen>>().iter(a.world()).collect::<Vec<_>>() {
        a.world_mut().despawn(e);
    }
    ask(&mut a, false).expect("screen");
    choose(&mut a, RestChoice::Wait, 3);
    for _ in 0..3 {
        a.update();
    }
    assert_eq!((stat(&a, "health").1, stat(&a, "magicka").1), (h1, m1));
}

/// Every Fluent key the host asks for is in the game's file.
#[test]
fn every_rest_key_is_in_the_game_text() {
    let ftl = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
    let source = include_str!("rest.rs");
    let mut keys: Vec<&str> = source.split('"').filter(|k| k.starts_with("rest-") && !k.contains(' ') && k.len() < 24).collect();
    keys.sort_unstable();
    keys.dedup();
    assert!(keys.len() >= 10, "the host's keys were found: {keys:?}");
    for k in keys {
        assert!(ftl.lines().any(|l| l.trim_end().starts_with(&format!("{k} ="))), "{k} is missing from bevyrrowind.ftl");
    }
}
