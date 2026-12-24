//! `AI15b` on walkers, headless over the drive harness's floor and navmesh: a guard hostile to a target it is
//! Alerted to walks to ring range of the last known position and stands facing it, pinned at tier 2; once the
//! hostility is gone it walks back to its post and its routine resumes; a Searching target is searched (the search
//! layer runs the Search method), and a hostility forgotten after `ai.combat.forget_s` ends the fight while the
//! search plays out to its ttl. A walker with a flight (`AI37`) runs to a far place, then walks home.

use bevy_app::App;
use sf_ai::{AwarenessBand, CombatMethod, HostileReason, Pin};
use sf_ai_bevy::{AiActor, AiFleeRequest, AiFlight, AiCombat, AiCombatConfig, AiConcernPlugin, AiHostilities, AiPerceptClock, AiPin};
use sf_controller_bevy::Mover;
use sf_ids::ActorKey;
use sf_nav_bevy::NavCorridor;

use super::drive_tests::{Floor, home, wrap};
use super::search_tests::{HZ, TARGET, app as search_app, clear, lkp, planar, raise, spawn_stationary_at};
use crate::reaction::{Phase, Reaction};
use crate::search::Searcher;

const GUARD: u128 = 2;

fn app() -> App {
    let mut app = search_app(true);
    app.add_plugins(AiConcernPlugin::<Floor>::default());
    app
}

fn run(app: &mut App, secs: usize) {
    for _ in 0..secs * HZ {
        app.update();
    }
}

/// Makes the guard hostile to [`TARGET`] (a scripted fight: no hit needed).
fn hostile(app: &mut App) {
    let now = app.world().resource::<AiPerceptClock>().clock();
    let cfg = app.world().resource::<AiCombatConfig>().0;
    let _ = app.world_mut().resource_mut::<AiHostilities>().entry(ActorKey(GUARD)).add(TARGET, HostileReason::Script, now, &cfg);
}

#[test]
fn a_hostile_guard_walks_to_ring_range_faces_its_target_then_walks_back_to_its_post() {
    let mut app = app();
    let e = spawn_stationary_at(&mut app, home(), 0.0, GUARD);
    run(&mut app, 1);
    let post = app.world().get::<Mover>(e).unwrap().loco.position;
    hostile(&mut app);
    // Seen every second (Alerted holds only from a fresh contact; nothing here is really in view).
    for _ in 0..10 {
        raise(&mut app, e, AwarenessBand::Alerted);
        run(&mut app, 1);
    }
    let world = app.world();
    let fight = *world.get::<AiCombat>(e).expect("the combat drive won");
    assert_eq!((fight.target.target, fight.method, fight.goal), (TARGET, CombatMethod::Engage, lkp()));
    assert_eq!(world.get::<AiPin>(e).map(|p| p.0), Some(Pin::Combat));
    let r = world.get::<Reaction>(e).unwrap();
    assert_eq!((r.phase(), r.stats.fights, r.stats.repositions), (Phase::Combat, 1, 0), "{:?}", r.stats);
    let mover = world.get::<Mover>(e).unwrap();
    let dist = planar(mover.loco.position, lkp());
    println!("AI15b engage: stood {dist:.2} m from the LKP (ring {:.2} m), {:?}", fight.ring_m, r.stats);
    assert!(dist <= fight.ring_m + 0.2 && dist > 0.3, "stands at ring range, not on the spot: {dist:.2} m");
    let want = sf_ai::yaw_toward(mover.loco.position, lkp()).unwrap();
    assert!(wrap(mover.loco.motion.yaw - want).abs() < 0.2, "faces the target");

    // The target is gone (dead, despawned): no hostility and no awareness left, so no search either. The drive
    // drops and the guard goes back. (Hostility alone ending leaves a Searching band, which searches first.)
    let _ = app.world_mut().resource_mut::<AiHostilities>().remove(ActorKey(GUARD));
    clear(&mut app, e);
    run(&mut app, 15);
    let world = app.world();
    assert!(world.get::<AiCombat>(e).is_none() && world.get::<AiPin>(e).is_none());
    let r = world.get::<Reaction>(e).unwrap();
    assert_eq!((r.phase(), r.stats.returned), (Phase::Routine, 1), "{:?}", r.stats);
    assert!(planar(world.get::<Mover>(e).unwrap().loco.position, post) <= 0.5, "back on its post");
}

#[test]
fn a_searching_target_is_searched_and_a_forgotten_one_ends_the_fight() {
    let mut app = app();
    let e = spawn_stationary_at(&mut app, home(), 0.0, GUARD);
    run(&mut app, 1);
    // After the first update: the tunables' binding writes the defaults at startup.
    app.world_mut().resource_mut::<AiCombatConfig>().0.forget_s = 5.0;
    hostile(&mut app);
    raise(&mut app, e, AwarenessBand::Searching);
    run(&mut app, 3);
    let world = app.world();
    assert_eq!(world.get::<AiCombat>(e).map(|f| f.method), Some(CombatMethod::Search));
    assert!(world.get::<Searcher>(e).unwrap().is_searching(), "the search layer runs the Search method");
    // Unplaced for forget_s (the band holds, nobody sees it again): the hostility and the fight end.
    run(&mut app, 4);
    let world = app.world();
    assert!(world.resource::<AiHostilities>().get(ActorKey(GUARD)).is_none());
    assert!(world.get::<AiCombat>(e).is_none() && world.get::<AiPin>(e).is_none());
}

#[test]
fn a_walker_struck_by_the_player_runs_and_walks_home_after() {
    let mut app = app();
    let e = spawn_stationary_at(&mut app, home(), 0.0, GUARD);
    // Not on watch: a townsperson.
    app.world_mut().entity_mut(e).remove::<sf_ai_bevy::AiWatchful>();
    run(&mut app, 1);
    // A 40 m room: ten meters are far enough here.
    let mut cfg = app.world_mut().resource_mut::<sf_ai_bevy::AiFlightConfig>();
    (cfg.enabled, cfg.flee_m, cfg.rally_m, cfg.rally_s) = (true, 10.0, 8.0, 2.0);
    // What a hit does to a timid person (`sf_ai_bevy::flight` tests): it knows who, and asks to flee.
    raise(&mut app, e, AwarenessBand::Alerted);
    let actor = app.world().get::<AiActor>(e).unwrap().0;
    app.world_mut().write_message(AiFleeRequest { victim: e, actor, from: Some(TARGET), at: None });
    let (mut farthest, mut fastest, mut searched) = (0.0_f32, 0.0_f32, false);
    for _ in 0..30 * HZ {
        app.update();
        let w = app.world();
        let loco = &w.get::<Mover>(e).unwrap().loco;
        if w.get::<Reaction>(e).unwrap().phase() == Phase::Flee {
            farthest = farthest.max(planar(loco.position, lkp()));
            fastest = fastest.max(loco.motion.velocity.with_y(0.0).length());
        }
        searched |= w.get::<Searcher>(e).unwrap().is_searching();
        assert!(w.get::<AiCombat>(e).is_none());
    }
    let w = app.world();
    let r = w.get::<Reaction>(e).unwrap();
    println!("AI37 walker: {farthest:.1} m from the threat, up to {fastest:.1} m/s, {:?}", r.stats);
    assert!(farthest > 9.0, "it got away: {farthest} m");
    assert!(fastest > 1.5 * super::drive_tests::SPEED, "it ran: {fastest} m/s");
    assert!(!searched, "nobody searches for the one they ran from");
    assert_eq!((r.phase(), r.stats.flights, r.stats.returned), (Phase::Routine, 1, 1), "{:?}", r.stats);
    assert!(w.get::<AiFlight>(e).is_none() && w.get::<AiPin>(e).is_none());
    assert!(planar(w.get::<Mover>(e).unwrap().loco.position, home()) <= 0.5, "home again");
}

/// A fighter whose weapon is no longer near becomes a walker again on the run (`walkers::attach` gives it a new
/// [`Reaction`] and corridor, which know nothing of the flight): it still goes home, not to where it changed.
#[test]
fn a_fighter_that_becomes_a_walker_on_the_run_still_goes_home() {
    let mut app = app();
    let e = spawn_stationary_at(&mut app, home(), 0.0, GUARD);
    app.world_mut().entity_mut(e).remove::<sf_ai_bevy::AiWatchful>();
    run(&mut app, 1);
    let mut cfg = app.world_mut().resource_mut::<sf_ai_bevy::AiFlightConfig>();
    (cfg.enabled, cfg.flee_m, cfg.rally_m, cfg.rally_s) = (true, 10.0, 8.0, 2.0);
    raise(&mut app, e, AwarenessBand::Alerted);
    let actor = app.world().get::<AiActor>(e).unwrap().0;
    app.world_mut().write_message(AiFleeRequest { victim: e, actor, from: Some(TARGET), at: None });
    run(&mut app, 2);
    let changed_at = app.world().get::<Mover>(e).unwrap().loco.position;
    assert!(planar(changed_at, home()) > 1.0, "on the run");
    assert!(app.world().get::<AiFlight>(e).is_some_and(|f| !f.over));
    let old = app.world().get::<NavCorridor>(e).unwrap();
    let nav = NavCorridor::new(actor, old.class, old.worldspace.clone(), super::drive_tests::SPEED).with_filter(old.filter.clone());
    app.world_mut().entity_mut(e).insert((nav, Reaction::new(super::drive_tests::SPEED)));
    run(&mut app, 30);
    let w = app.world();
    let r = w.get::<Reaction>(e).unwrap();
    assert_eq!((r.phase(), r.stats.flights, r.stats.returned), (Phase::Routine, 1, 1), "{:?}", r.stats);
    assert!(w.get::<AiFlight>(e).is_none());
    assert!(planar(w.get::<Mover>(e).unwrap().loco.position, home()) <= 0.5, "home, not where it became a walker");
}

/// A walker on the run from [`TARGET`], one second in.
fn on_the_run(app: &mut App) -> bevy_ecs::entity::Entity {
    let e = spawn_stationary_at(app, home(), 0.0, GUARD);
    app.world_mut().entity_mut(e).remove::<sf_ai_bevy::AiWatchful>();
    run(app, 1);
    let mut cfg = app.world_mut().resource_mut::<sf_ai_bevy::AiFlightConfig>();
    (cfg.enabled, cfg.flee_m, cfg.rally_m, cfg.rally_s) = (true, 10.0, 8.0, 2.0);
    raise(app, e, AwarenessBand::Alerted);
    app.world_mut().write_message(AiFleeRequest { victim: e, actor: ActorKey(GUARD), from: Some(TARGET), at: None });
    run(app, 1);
    assert!(app.world().get::<AiFlight>(e).is_some_and(|f| !f.over) && app.world().get::<NavCorridor>(e).unwrap().goal.is_some(), "on the run");
    e
}

/// What a flight put on a walker is gone: the flight, its pin, the way it walks and every path asked for.
fn released(app: &App, e: bevy_ecs::entity::Entity) -> [bool; 4] {
    let w = app.world();
    let queries = w.resource::<sf_nav_bevy::NavQueries>();
    [
        w.get::<AiFlight>(e).is_none(),
        w.get::<AiPin>(e).is_none(),
        w.get::<NavCorridor>(e).is_none_or(|n| n.goal.is_none()),
        queries.published().next().is_none(),
    ]
}

#[test]
fn a_walker_killed_on_the_run_keeps_nothing_of_its_flight() {
    let mut app = app();
    crate::flee_rating::add(&mut app);
    let e = on_the_run(&mut app);
    app.world_mut().entity_mut(e).insert(crate::physics::Dead);
    run(&mut app, 1);
    assert_eq!(released(&app, e), [true; 4], "flight, pin, corridor goal, replies");
}

/// Whoever dies in a fight carries nothing of it that keeps the AI or the law awake over the corpse; a pin that is not the
/// fight's stays, and so does whom it fought.
#[test]
fn a_dead_guard_is_out_of_its_fight_its_hunt_and_its_walk() {
    use sf_ai_bevy::body::AiHurry;
    use sf_ai_bevy::{AiEngaged, AiFoe, AiSeeks, AiWalks};
    use sf_combat_bevy::npc::{NpcEngage, NpcLook, NpcSteer};
    let mut app = app();
    crate::flee_rating::add(&mut app);
    let e = spawn_stationary_at(&mut app, home(), 0.0, GUARD);
    run(&mut app, 1);
    hostile(&mut app);
    raise(&mut app, e, AwarenessBand::Alerted);
    run(&mut app, 1);
    let w = app.world_mut();
    assert_eq!(w.get::<AiPin>(e).map(|p| p.0), Some(Pin::Combat), "a fight");
    w.entity_mut(e).insert((AiEngaged, AiFoe, NpcEngage { target: None }, NpcSteer { to: lkp(), gait: 1.0 }, NpcLook(lkp())));
    w.entity_mut(e).insert((AiHurry(2.0), AiSeeks(vec![TARGET]), AiWalks));
    w.entity_mut(e).insert(crate::physics::Dead);
    let r = w.entity(e);
    let fight = [r.contains::<AiEngaged>(), r.contains::<AiFoe>(), r.contains::<NpcEngage>(), r.contains::<NpcSteer>(), r.contains::<NpcLook>(), r.contains::<AiPin>()];
    assert_eq!(fight, [false; 6], "engaged, foe, engage, steer, look, pin");
    assert_eq!([r.contains::<AiHurry>(), r.contains::<AiSeeks>(), r.contains::<AiWalks>()], [false; 3], "hurry, search, walk");
    assert!(r.contains::<AiCombat>(), "hosts still read whom it fought");
    let other = w.spawn(AiPin(Pin::Dialogue)).id();
    w.entity_mut(other).insert(crate::physics::Dead);
    assert_eq!(w.get::<AiPin>(other).map(|p| p.0), Some(Pin::Dialogue));
}

/// The switch goes off in the middle of a run: the walker stops running and goes home, as at the end of any flight.
#[test]
fn a_walker_whose_flight_is_switched_off_walks_home() {
    let mut app = app();
    let e = on_the_run(&mut app);
    app.world_mut().resource_mut::<sf_ai_bevy::AiFlightConfig>().enabled = false;
    run(&mut app, 1);
    assert_eq!(app.world().get::<Reaction>(e).unwrap().phase(), Phase::Return);
    assert!(app.world().get::<AiFlight>(e).is_none() && app.world().get::<AiPin>(e).is_none());
    run(&mut app, 20);
    let w = app.world();
    assert_eq!(w.get::<Reaction>(e).unwrap().phase(), Phase::Routine);
    assert_eq!(released(&app, e), [true; 4]);
    assert!(planar(w.get::<Mover>(e).unwrap().loco.position, home()) <= 0.5, "home again");
}
