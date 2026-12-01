//! `AI15b` on walkers, headless over the drive harness's floor and navmesh: a guard hostile to a target it is
//! Alerted to walks to ring range of the last known position and stands facing it, pinned at tier 2; once the
//! hostility is gone it walks back to its post and its routine resumes; a Searching target is searched (the search
//! layer runs the Search method), and a hostility forgotten after `ai.combat.forget_s` ends the fight while the
//! search plays out to its ttl.

use bevy_app::App;
use sf_ai::{AwarenessBand, CombatMethod, HostileReason, Pin};
use sf_ai_bevy::{AiCombat, AiCombatConfig, AiConcernPlugin, AiHostilities, AiPerceptClock, AiPin};
use sf_controller_bevy::Mover;
use sf_ids::ActorKey;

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
