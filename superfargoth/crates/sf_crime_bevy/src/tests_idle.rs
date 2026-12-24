//! What runs in the host while nobody commits a crime (`crate::rest`): counted by each system's last run.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::prelude::*;
use sf_ids::PlayerId;

use crate::tests_reports::{GUARD, app, jur, place_in, steal_by, tick};
use crate::{ArrestRequest, CrimeConcerns, CrimeDecayClock, CrimePlayer, CrimeView, JailRequest, LockAction, LockRequest, ObjectBroken, OffenceAttempted};

/// The host's systems by type: a system's name is not in a build without Bevy's `debug`.
macro_rules! known {
    ($($m:ident::$f:ident),* $(,)?) => {
        [$((stringify!($f), IntoSystem::into_system(crate::$m::$f).system_type())),*]
    };
}

fn runs(app: &App) -> BTreeMap<String, Tick> {
    let known = known![
        host::judge_focus, save::adopt_held_law, host::apply_locks, challenge::open_sessions, challenge::step_sessions,
        host::file_broken, host::apply_takes, say::say_reactions, walk_report::walk_reports, pursuit::carry_reports, reports::file_assessed,
        reports::advance_reports, arrest::advance_arrests, decay::decay_bounties, pursuit::apply_reactions,
        pursuit::apply_law_fights, pursuit::pursue, pursuit::seek_wanted, concern::update_concerns, jail::advance_jail,
        host::mirror_lock_tags, host::mirror_key_tags,
    ];
    let schedule = app.get_schedule(FixedUpdate).expect("a schedule");
    let systems: Vec<_> = schedule.systems().expect("built").map(|(_, s)| (s.system_type(), s.get_last_run())).collect();
    let run = |id| systems.iter().find(|(t, _)| *t == id).expect("in the schedule").1;
    known.into_iter().map(|(name, id)| (name.to_owned(), run(id))).collect()
}

/// The systems that ran during `ticks` ticks.
fn ran(app: &mut App, ticks: usize) -> Vec<String> {
    let before = runs(app);
    (0..ticks).for_each(|_| tick(app));
    let after = runs(app);
    println!("sf_crime_bevy FixedUpdate: {} systems", after.len());
    after.iter().filter(|(n, t)| before[*n] != **t).map(|(n, _)| n.clone()).collect()
}

/// A quiet town: whatever the start woke has settled.
fn quiet() -> App {
    let mut app = app(vec![(GUARD, 1.0)]);
    app.world_mut().resource_mut::<CrimeView>().bounties.clear();
    let place = place_in("a");
    let player = CrimePlayer { id: PlayerId::HOST, key: sf_ids::PlayerKey(1), handle: sf_script_bevy::PLAYER, exterior: place.pos, place };
    app.world_mut().resource_mut::<CrimeView>().players = vec![player];
    (0..5).for_each(|_| {
        app.update();
        tick(&mut app);
    });
    app
}

#[test]
fn a_hundred_quiet_ticks_run_only_the_focus_judge() {
    let mut app = quiet();
    let ran = ran(&mut app, 100);
    println!("ran at rest: {ran:?}");
    assert_eq!(ran, ["judge_focus"]);
}

#[test]
fn each_first_cause_after_a_rest_is_handled_on_its_tick() {
    let has = |ran: &[String], names: &[&str]| assert!(names.iter().all(|n| ran.iter().any(|r| r == n)), "{names:?} in {ran:?}");
    let woke = |cause: fn(&mut App)| {
        let mut app = quiet();
        (0..100).for_each(|_| tick(&mut app));
        cause(&mut app);
        let r = ran(&mut app, 1);
        (app, r)
    };
    let (_, r) = woke(|a| {
        let action = LockAction::Force { object: sf_world::PlacementId(1), damage: 1 };
        a.world_mut().write_message(LockRequest { player: PlayerId::HOST, action });
    });
    has(&r, &["apply_locks"]);
    // A broken thing reaches the law too: the stage wakes for it.
    let (_, r) = woke(|a| {
        let culprit = sf_interaction::UserKey::Player(sf_ids::PlayerKey(1));
        a.world_mut().write_message(ObjectBroken { object: sf_world::PlacementId(1), culprit, value: 40 });
    });
    has(&r, &["file_broken"]);
    let (_, r) = woke(|a| {
        a.world_mut().write_message(ArrestRequest::Dismiss { player: PlayerId::HOST });
    });
    has(&r, &["advance_arrests"]);
    let (_, r) = woke(|a| {
        a.world_mut().write_message(JailRequest::Begin { player: PlayerId::HOST, place: None });
    });
    has(&r, &["advance_jail"]);
    // A day passed: the clock follows on that tick, and goods cool.
    let (app, r) = woke(|a| a.world_mut().resource_mut::<CrimeView>().day += 3);
    has(&r, &["decay_bounties", "apply_takes"]);
    assert_eq!(app.world().resource::<CrimeDecayClock>().last_day, Some(app.world().resource::<CrimeView>().day));
    // A script's bounty concerns everybody on that tick, and no longer on the tick it is gone.
    let (mut app, _) = woke(|a| {
        let mut view = a.world_mut().resource_mut::<CrimeView>();
        view.current.insert(PlayerId::HOST, jur("a"));
        view.bounties.insert((PlayerId::HOST, jur("a")), 50);
    });
    assert!(app.world().resource::<CrimeConcerns>().concerning(PlayerId::HOST));
    app.world_mut().resource_mut::<CrimeView>().bounties.clear();
    tick(&mut app);
    assert!(!app.world().resource::<CrimeConcerns>().concerning(PlayerId::HOST));
    // A theft in front of a guard is filed, reported and advanced on one tick.
    let mut app = quiet();
    (0..100).for_each(|_| tick(&mut app));
    let before = runs(&app);
    steal_by(&mut app, &[PlayerId::HOST], "a");
    if app.world().resource::<Messages<OffenceAttempted>>().is_empty() {
        tick(&mut app);
    }
    let after = runs(&app);
    for name in ["file_assessed", "advance_reports", "update_concerns"] {
        assert!(after.iter().any(|(n, t)| n.ends_with(name) && before[n] != *t), "{name}");
    }
}
