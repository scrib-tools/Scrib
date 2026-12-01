//! Headless tests for [`crate::witness`] (`AI19b`): the exact witness set of an event (in the
//! radius, outside it, behind a wall, the cap keeps the nearest), the same answer at tier 0 and
//! tier 2, crime's `WitnessQuery` over it, and the radius tunable read from the store.

// Exact assertions on purpose (values set through the store come back bit for bit).
#![allow(clippy::float_cmp)]

use bevy::MinimalPlugins;
use bevy_ecs::system::RunSystemOnce;
use glam::Vec3;
use sf_ai::{PerceptTarget, Tier};
use sf_console_bevy::ConsolePlugin;
use sf_crime::{WitnessQuery, WitnessRequest, WitnessRule};
use sf_ids::{ActorKey, PlayerId, PlayerKey};
use sf_records::RecordId;
use sf_tunables_bevy::{SetBy, SetTunable};

use super::*;
use crate::alloc::AiTier;
use crate::sight_tests::{PLAYER, Walls, app, observer, target, wpos};

const CULPRIT_AT: Vec3 = Vec3::new(0.0, 0.0, 10.0);

/// The culprit (player 1) at z 10; every observer faces +Z. 1 at 6 m sees; 3 at 10.2 m is behind
/// a wall (chest and head blocked); 5 at 11.2 m, 26.6° off its facing, sees; 4 at 30 m is out of
/// the 25 m radius.
fn scene(tier: Tier) -> App {
    let mut app = app(60.0);
    app.world_mut().resource_mut::<Walls>().0.push((Vec3::new(-3.0, 0.0, 4.0), Vec3::new(-1.0, 3.0, 5.0)));
    target(&mut app, CULPRIT_AT);
    for (key, at) in [(1, Vec3::new(0.0, 0.0, 4.0)), (3, Vec3::new(-2.0, 0.0, 0.0)), (5, Vec3::new(5.0, 0.0, 0.0)), (4, Vec3::new(0.0, 0.0, -20.0))] {
        let e = observer(&mut app, key, at);
        app.world_mut().entity_mut(e).insert(AiTier { tier, first_decide_tick: None });
    }
    app
}

fn ask(app: &mut App, culprit: Option<PerceptTarget>, radius_m: Option<f32>) -> Vec<WitnessSight> {
    app.world_mut()
        .run_system_once(move |w: AiWitnesses<Walls>| w.witnesses(wpos(CULPRIT_AT), culprit, radius_m))
        .expect("witness query runs")
}

fn keys(list: &[WitnessSight]) -> Vec<(u128, bool)> {
    list.iter().map(|w| (w.actor.0, w.saw)).collect()
}

#[test]
fn lists_who_was_there_nearest_first_and_who_saw() {
    let mut app = scene(Tier::Full);
    let got = ask(&mut app, Some(PLAYER), None);
    assert_eq!(keys(&got), vec![(1, true), (3, false), (5, true)]);
    assert!(got.iter().all(|w| w.can_report));
    assert!(got[0].visibility > 0.0 && got[1].visibility == 0.0);
    assert!((got[0].distance_m - 6.0).abs() < 1e-4);
}

#[test]
fn tier_0_answers_as_tier_2() {
    let full = keys(&ask(&mut scene(Tier::Full), Some(PLAYER), None));
    let logical = keys(&ask(&mut scene(Tier::Logical), Some(PLAYER), None));
    assert_eq!(full, logical);
}

#[test]
fn the_cap_keeps_the_nearest() {
    let mut app = scene(Tier::Full);
    app.world_mut().resource_mut::<AiPerceptionSettings>().witness.max = 2;
    assert_eq!(keys(&ask(&mut app, Some(PLAYER), None)), vec![(1, true), (3, false)]);
}

#[test]
fn an_override_through_the_store_widens_the_radius() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ConsolePlugin));
    app.init_resource::<Walls>();
    app.add_plugins(AiSightPlugin::<Walls>::default());
    target(&mut app, CULPRIT_AT);
    observer(&mut app, 1, Vec3::new(0.0, 0.0, 4.0));
    observer(&mut app, 4, Vec3::new(0.0, 0.0, -20.0));
    app.update();
    assert_eq!(keys(&ask(&mut app, Some(PLAYER), None)), vec![(1, true)]);
    app.world_mut().write_message(SetTunable::new("ai.perception.witness_radius_m", "40", SetBy::Console));
    app.world_mut().write_message(SetTunable::new("ai.perception.witness_max", "1", SetBy::Console));
    app.update();
    let w = app.world().resource::<AiPerceptionSettings>().witness;
    assert_eq!((w.radius_m, w.max), (40.0, 1));
    app.world_mut().write_message(SetTunable::new("ai.perception.witness_max", "8", SetBy::Console));
    app.update();
    // 4 stands 30 m away: there now, past its sight range.
    assert_eq!(keys(&ask(&mut app, Some(PLAYER), None)), vec![(1, true), (4, false)]);
}

#[test]
fn an_unknown_culprit_is_looked_for_at_the_place() {
    let mut app = scene(Tier::Full);
    let got = ask(&mut app, None, Some(7.0));
    assert_eq!(keys(&got), vec![(1, true)]);
    assert_eq!(got[0].band, sf_ai::AwarenessBand::Unaware);
}

#[test]
fn crime_query_marks_the_victim_and_who_cannot_report() {
    let mut app = scene(Tier::Full);
    let five = app.world_mut().query::<(Entity, &AiActor)>().iter(app.world()).find(|(_, a)| a.0 == ActorKey(5)).unwrap().0;
    app.world_mut().entity_mut(five).insert(AiCannotReport);
    let me = PlayerId::try_from(0u8).expect("slot 0");
    let req = WitnessRequest {
        offender: me,
        at: wpos(CULPRIT_AT),
        kind: RecordId::new("assault"),
        victim: Some(ActorKey(1)),
        rule: WitnessRule::Seen,
        radius_m: 25.0,
        tick: 0,
    };
    let got = app
        .world_mut()
        .run_system_once(move |w: AiWitnesses<Walls>| {
            w.crime(|id| (id == me).then_some(PlayerKey(1))).witnesses(&req)
        })
        .expect("witness query runs");
    let rows: Vec<(u128, bool, bool, bool)> = got.iter().map(|w| (w.actor.0, w.saw, w.is_victim, w.can_report)).collect();
    assert_eq!(rows, vec![(1, true, true, true), (3, false, false, true), (5, true, false, false)]);
    assert!(got.iter().all(|w| w.heard));
}
