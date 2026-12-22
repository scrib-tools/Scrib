//! [`crate::follow`] on the directive drive's harness ([`super::directive_drive_tests`]: the real systems on the fixed
//! tick over a flat 40 m room): the follow comes from a script's push, the leader is a player body the test moves.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_math::Vec3;
use mw_ai::MorrowindPolicy;
use mw_ai::packages::{NOWHERE, PackageExtra};
use mw_game_core::player::{HOST_KEY, PlayerBody};
use sf_action_bevy::ActionBody;
use sf_ai::{DirectiveKind, DirectiveSource, DirectiveSpec, DirectiveStack, GameTime, yaw_toward};
use sf_ai_bevy::{AiActor, AiLogical, AiTimeSkips};
use sf_controller::Locomotion;
use sf_controller_bevy::{Dormant, Mover, MoverParams};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_sky_bevy::GameClock;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world::{Location, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;
use tes3::esp::{AiFollowPackage, AiPackage, FixedString};

use super::Walker;
use super::directive_drive_tests::{HZ, spawn, stack, units};
use super::drive_tests::{SPEED, app_with, home, nav_ws, spawn_wanderer, wrap};
use crate::directive_drive::DirectiveDrive;
use crate::directives::AiPackageExtras;
use crate::follow_ends::FollowEnds;
use crate::performer::WalkerBody;
use crate::script_ai::{AiPackageKind, AiRuns, ScriptAiPush};

const STAND_M: f32 = 3.66;
const BAND_M: f32 = 0.43;

fn at(x: f32, z: f32) -> WorldPos {
    home().offset(Vec3::new(x, 0.0, z))
}

fn room(player: WorldPos) -> (App, Entity) {
    let mut app = app_with(|app| {
        app.insert_resource(GameClock::default()).insert_resource(ActiveWorldspace(Some(nav_ws())));
    });
    let body = ActionBody::new(Locomotion::new(player, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let player = app.world_mut().spawn((PlayerBody, body)).id();
    (app, player)
}

/// A script tells `key` to follow the player for `hours`, until `end` in `cell`.
fn tell(app: &mut App, key: u128, hours: u16, cell: &str, end: Option<WorldPos>) {
    let package = AiPackage::Follow(AiFollowPackage {
        location: end.map_or([NOWHERE; 3], units),
        duration: hours,
        target: FixedString("player".to_owned()),
        reset: 0,
        cell: cell.to_owned(),
    });
    app.world_mut().write_message(ScriptAiPush { actor: ActorKey(key), package });
}

fn feet(app: &App, e: Entity) -> WorldPos {
    app.world().get::<Mover>(e).unwrap().loco.position
}

fn gap(app: &App, e: Entity, player: Entity) -> f32 {
    app.world().get::<ActionBody>(player).unwrap().loco.position.delta_f32(feet(app, e)).with_y(0.0).length()
}

fn speed(app: &App, e: Entity) -> f32 {
    app.world().get::<Mover>(e).unwrap().loco.motion.velocity.with_y(0.0).length()
}

/// The player goes to `to` at `mps`, `each` looking on every tick.
fn go(app: &mut App, player: Entity, to: WorldPos, mps: f32, mut each: impl FnMut(&App)) {
    let dt = 1.0 / 60.0;
    loop {
        let mut body = app.world_mut().get_mut::<ActionBody>(player).unwrap();
        let left = body.loco.position.delta_f32(to).with_y(0.0);
        let there = left.length() <= mps * dt;
        body.loco.motion.velocity = if there { Vec3::ZERO } else { left.normalize() * mps };
        body.loco.position = if there { to } else { body.loco.position.offset(left.normalize() * mps * dt) };
        app.update();
        each(app);
        if there {
            return;
        }
    }
}

fn wait(app: &mut App, secs: usize) {
    for _ in 0..secs * HZ {
        app.update();
    }
}

fn faces(app: &App, e: Entity, player: Entity) -> bool {
    let to = yaw_toward(feet(app, e), app.world().get::<ActionBody>(player).unwrap().loco.position).unwrap();
    wrap(to - app.world().get::<Mover>(e).unwrap().loco.motion.yaw).abs() <= 46_f32.to_radians()
}

/// Told by a script across the room: runs up, walks and runs with a player who does, never far behind, stops beside
/// them and turns to them. A wanderer in the same room goes on wandering.
#[test]
fn a_person_told_to_follow_keeps_up_with_a_moving_player() {
    let (mut app, player) = room(at(16.0, 16.0));
    let (e, _) = spawn(&mut app, 1, Vec::new());
    let (other, others) = spawn(&mut app, 2, Vec::new());
    wait(&mut app, 1);
    tell(&mut app, 1, 0, "", None);
    let mut top = 0.0_f32;
    for _ in 0..12 * HZ {
        app.update();
        top = top.max(speed(&app, e));
    }
    assert!(top > 1.5 * SPEED, "far away it runs: {top} m/s");
    assert!(gap(&app, e, player) <= STAND_M + BAND_M, "it came: {} m", gap(&app, e, player));
    let served = app.world().resource::<AiRuns>().get(ActorKey(1));
    assert_eq!((served.last, served.done), (Some(AiPackageKind::Follow), false));
    assert!(faces(&app, e, player));

    let corners = [at(16.0, -16.0), at(-16.0, -16.0), at(-16.0, 16.0), at(16.0, 16.0)];
    for (mps, most) in [(1.2, 5.5), (4.5, 8.0), (7.0, 12.0)] {
        let (mut farthest, mut stops, mut stood) = (0.0_f32, 0, false);
        // The first side brings it up to speed.
        go(&mut app, player, corners[0], mps, |_| {});
        for &c in &corners[1..] {
            go(&mut app, player, c, mps, |app| {
                farthest = farthest.max(gap(app, e, player));
                let stands = speed(app, e) < 0.2;
                stops += usize::from(stands && !stood);
                stood = stands;
            });
        }
        println!("player at {mps} m/s: at most {farthest:.2} m behind, stopped {stops} times");
        assert!(farthest < most, "{farthest} m behind a player at {mps} m/s");
        // At a corner the player comes nearer across it, and it may wait a moment.
        assert!(stops <= corners.len(), "it stopped {stops} times behind a player at {mps} m/s");
    }
    wait(&mut app, 6);
    let (d, v) = (gap(&app, e, player), speed(&app, e));
    println!("stands {d:.2} m from the player");
    assert!(v < 0.05 && d > 1.5 && d <= STAND_M + BAND_M, "beside the player: {d} m, {v} m/s");
    // The player steps around it: it turns, on the spot.
    let was = feet(&app, e);
    let behind = was.offset(was.delta_f32(app.world().get::<ActionBody>(player).unwrap().loco.position) * -0.9);
    go(&mut app, player, behind, 3.0, |_| {});
    wait(&mut app, 3);
    assert!(faces(&app, e, player));
    assert!(feet(&app, e).delta_f32(was).length() < 1.0);

    let w = app.world();
    let wanderer = w.get::<Walker>(other).unwrap();
    assert!(!w.get::<WalkerBody>(other).unwrap().moved(), "the wanderer was paused");
    assert_eq!(w.get::<DirectiveDrive>(other).unwrap().stats, crate::directive_drive::DirectiveDriveStats::default());
    assert!(stack(&app, 2).get(others[0]).is_some());
    assert!(wanderer.driver.arrival_count() >= 3, "{} arrivals", wanderer.driver.arrival_count());
}

/// Near its end point the order is over, `GetAIPackageDone` reads it, and it stands there; without a cell named, the same
/// point inside a room ends nothing.
#[test]
fn the_end_point_ends_it_in_its_cell_only() {
    for (cell, ends) in [("nav_room", true), ("", false), ("Some Other Room", false)] {
        let (mut app, player) = room(at(2.0, 0.0));
        let (e, _) = spawn(&mut app, 1, Vec::new());
        tell(&mut app, 1, 0, cell, Some(at(14.0, 0.0)));
        go(&mut app, player, at(4.0, 0.0), 1.2, |_| {});
        assert!(!stack(&app, 1).is_empty(), "not there yet");
        let mut done = false;
        go(&mut app, player, at(16.0, 0.0), 1.2, |app| done |= app.world().resource::<AiRuns>().get(ActorKey(1)).done);
        assert_eq!((done, stack(&app, 1).is_empty()), (ends, ends), "cell {cell:?}");
        if ends {
            assert!(feet(&app, e).delta_f32(at(14.0, 0.0)).length() < STAND_M + 1.0);
            let was = feet(&app, e);
            go(&mut app, player, at(-14.0, 0.0), 4.5, |_| {});
            assert!(feet(&app, e).delta_f32(was).length() < 1.0, "it stays where the order ended");
        }
    }
}

#[test]
fn the_hours_of_the_order_end_it() {
    let (mut app, player) = room(at(6.0, 0.0));
    let (e, _) = spawn(&mut app, 1, Vec::new());
    tell(&mut app, 1, 2, "", None);
    wait(&mut app, 4);
    app.world_mut().resource_mut::<GameClock>().skip(118 * 60_000);
    wait(&mut app, 1);
    assert!(!stack(&app, 1).is_empty(), "minutes are left");
    app.world_mut().resource_mut::<GameClock>().skip(3 * 60_000);
    app.update();
    assert!(stack(&app, 1).is_empty() && app.world().resource::<AiRuns>().get(ActorKey(1)).done);
    let was = feet(&app, e);
    go(&mut app, player, at(-16.0, 0.0), 4.5, |_| {});
    assert!(feet(&app, e).delta_f32(was).length() < 1.0, "it walked on after its hours");
}

/// The second to set off stands farther out; the stop distance is the tunable's, live.
#[test]
fn a_second_follower_stands_farther_and_the_distance_is_a_tunable() {
    let (mut app, player) = room(at(16.0, 0.0));
    let (second, _) = spawn(&mut app, 1, Vec::new());
    let (first, _) = spawn(&mut app, 2, Vec::new());
    tell(&mut app, 2, 0, "", None);
    wait(&mut app, 1);
    tell(&mut app, 1, 0, "", None);
    wait(&mut app, 15);
    let gaps = (gap(&app, first, player), gap(&app, second, player));
    assert!(gaps.0 <= STAND_M + BAND_M && gaps.1 > 5.0 && gaps.1 <= STAND_M + 2.74 + BAND_M, "{gaps:?}");
    app.world_mut().write_message(SetTunable::new("ai.follow.stand_m", "1.5", SetBy::Console));
    wait(&mut app, 8);
    let nearer = gap(&app, first, player);
    assert!(nearer <= 1.5 + BAND_M, "{nearer} m with a stop distance of 1.5 m");
}

/// A follow of its own record waits for the player to come near, then goes with them.
#[test]
fn a_follower_by_record_sets_off_once_the_player_was_near() {
    let (mut app, player) = room(at(16.0, 0.0));
    let (e, ids) = spawn(&mut app, 1, vec![DirectiveKind::Follow(ActorKey::player(HOST_KEY))]);
    app.world_mut().get_mut::<AiPackageExtras>(e).unwrap().0.push((ids[0], PackageExtra::None));
    wait(&mut app, 5);
    assert!(feet(&app, e).delta_f32(home()).length() < 0.5, "it waits");
    go(&mut app, player, at(8.0, 0.0), 4.5, |_| {});
    go(&mut app, player, at(16.0, 0.0), 4.5, |_| {});
    wait(&mut app, 6);
    assert!(gap(&app, e, player) <= STAND_M + BAND_M, "it came along: {} m", gap(&app, e, player));
}

/// The end point of a script's follow is kept by actor and directive: a body that despawned and came back walks to the
/// same end; an order that repeats takes it along; one that ended, or another order, drops it.
#[test]
fn the_end_point_of_a_script_follow_outlives_the_body() {
    let ends = |app: &App| app.world().resource::<FollowEnds>().iter().map(|(k, id, _)| (k, id)).collect::<Vec<_>>();
    let (mut app, player) = room(at(2.0, 0.0));
    let (e, _) = spawn(&mut app, 1, Vec::new());
    tell(&mut app, 1, 0, "nav_room", Some(at(14.0, 0.0)));
    wait(&mut app, 1);
    let id = stack(&app, 1).serving().expect("the follow").id;
    assert_eq!(ends(&app), [(ActorKey(1), id)]);
    assert!(app.world().get::<AiPackageExtras>(e).unwrap().get(id).is_none(), "not on the body");

    app.world_mut().despawn(e);
    wait(&mut app, 1);
    let body = spawn_wanderer(&mut app, &nav_ws(), home(), 1, 11);
    app.world_mut().entity_mut(body).insert((AiActor(ActorKey(1)), AiPackageExtras::default(), DirectiveDrive::default()));
    go(&mut app, player, at(16.0, 0.0), 1.2, |_| {});
    assert!(stack(&app, 1).is_empty(), "it ended at its end point");
    assert!(ends(&app).is_empty());

    tell(&mut app, 1, 0, "nav_room", Some(at(-14.0, 0.0)));
    wait(&mut app, 1);
    assert_eq!(ends(&app).len(), 1);
    tell(&mut app, 1, 0, "", None);
    wait(&mut app, 1);
    assert!(ends(&app).is_empty(), "the next order has no end point");
}

/// `AIFollow` with its reset flag: when the hours are over it follows again, to the same end point.
#[test]
fn a_repeating_follow_keeps_its_end_point() {
    let actor = ActorKey(1);
    let who = DirectiveKind::Follow(ActorKey::player(HOST_KEY));
    let order = || DirectiveSpec::new(who.clone(), DirectiveSource::Script);
    let end = Location::new(nav_ws(), at(14.0, 0.0));
    for repeats in [true, false] {
        let mut stack = DirectiveStack::new(actor, GameTime::default());
        let mut events = Vec::new();
        let spec = if repeats { order().repeating() } else { order() };
        let id = stack.push(spec, GameTime::default(), &MorrowindPolicy, &mut events);
        let mut ends: FollowEnds = [(actor, id, end.clone())].into_iter().collect();
        stack.finish(id, GameTime::default(), &MorrowindPolicy, &mut events);
        ends.settle(actor, Some(&stack));
        let again = stack.top().map(|d| d.id);
        assert_eq!((again.is_some(), again.and_then(|id| ends.get(actor, id))), (repeats, repeats.then_some(&end)));
        assert_eq!(ends.is_empty(), !repeats);
        // A new order without an end point never gets the old one's.
        stack.push(order().repeating(), GameTime::default(), &MorrowindPolicy, &mut events);
        ends.pushed(actor, &[], &stack);
        ends.settle(actor, Some(&stack));
        assert!(ends.is_empty());
    }
}

/// Left behind (asleep at tier 0, the player elsewhere): it stays where it stood, also through a night's rest, and never
/// jumps beside the player; the order stays, and once the player is back it walks up to them.
#[test]
fn a_follower_left_behind_waits_where_it_was_and_follows_again() {
    let (mut app, player) = room(at(4.0, 0.0));
    let (e, _) = spawn(&mut app, 1, Vec::new());
    wait(&mut app, 1);
    tell(&mut app, 1, 0, "", None);
    wait(&mut app, 4);
    let left = feet(&app, e);
    let follows = |app: &App| matches!(stack(app, 1).serving().unwrap().spec.kind, DirectiveKind::Follow(_));
    assert!(follows(&app));

    for elsewhere in [Some(WorldspaceId::new("made_up_cellar")), Some(nav_ws())] {
        app.insert_resource(ActiveWorldspace(elsewhere.clone()));
        let away = if elsewhere == Some(nav_ws()) { at(17.0, 17.0) } else { WorldPos::ORIGIN };
        app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.position = away;
        app.world_mut().entity_mut(e).insert(Dormant);
        wait(&mut app, 2);
        assert!(app.world().resource::<AiLogical>().contains(ActorKey(1)), "tier 0 holds it");
        let from = app.world().resource::<GameClock>().now;
        let to = from.plus(8 * sf_ids::clock::MS_PER_HOUR);
        app.world_mut().resource_mut::<GameClock>().now = to;
        app.world_mut().resource_mut::<AiTimeSkips>().record(from, to);
        wait(&mut app, 2);
        let kept = app.world().resource::<AiLogical>().get(ActorKey(1)).unwrap().pos.clone();
        assert!(kept.worldspace == nav_ws() && kept.pos.delta_f32(left).length() < 0.1, "it stands where it was left: {kept:?}");
        assert!(feet(&app, e).delta_f32(left).with_y(0.0).length() < 0.1);
        assert!(follows(&app), "the order is still on");
    }

    app.world_mut().entity_mut(e).remove::<Dormant>();
    wait(&mut app, 12);
    let gap = gap(&app, e, player);
    assert!(gap <= STAND_M + BAND_M, "it came to the player again: {gap} m");
    assert!(feet(&app, e).delta_f32(left).length() > 5.0 && follows(&app));
}
