//! What runs while nobody fights, flees, notices or stands at a link (`crate::rest`): counted by each system's last run.

use std::collections::BTreeMap;

use bevy::time::Time;
use bevy_app::{App, FixedUpdate};
use bevy_ecs::change_detection::Tick;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_ai::{LogicalState, Tier, TierCaps};
use sf_combat_bevy::npc::NpcEngage;
use sf_controller_bevy::Held;
use sf_ids::{ActorKey, GameInstant};
use sf_world::{Location, WorldspaceId};

use crate::fighter_tests::action_body;
use crate::logical::AiLogicalStats;
use crate::sight_tests::{PLAYER, Walls, app as sight_app, mover, observer, step, target, wpos};
use crate::{
    AiActorStates, AiAllocPlugin, AiAllocSettings, AiAwareness, AiCombat, AiConcernPlugin, AiDamaged, AiEngaged, AiFleeRequest, AiHostilities, AiLogical, AiLogicalBody,
    AiLogicalPlugin, AiPersonalSpace, AiPin, AiTier, end_fight,
};

const PEOPLE: u32 = 20;
const FAR: Vec3 = Vec3::new(0.0, 0.0, -400.0);

/// The systems by type: a system's name is not in a build without Bevy's `debug`.
macro_rules! known {
    ($($m:ident::$f:ident $(::<$g:ty>)?),* $(,)?) => {
        [$((stringify!($f), IntoSystem::into_system(crate::$m::$f$(::<$g>)?).system_type())),*]
    };
}

fn runs(app: &App) -> BTreeMap<&'static str, Tick> {
    let known = known![
        sight::begin_tick, sight::resolve_profiles, sight::queue_sight, sight::cast_rays::<Walls>, sight::apply_sight,
        light::sample_light::<Walls>, hearing::hear_noise, damage::apply_damage, concerns::raise_concerns::<Walls>, loiter::track_loiter,
        personal_space::track_personal_space, actor_concerns::raise_actor_concerns::<Walls>, combat::answer_hits, combat::tick_hostilities,
        flight::start_flights, combat::decide_combat, flight::run_flights, fighter::wary_fighters, fighter::engage_fighters,
        fighter::stand_down, fighter::walk_fighters, chase::chase_targets, glance::track_glances, barks::cue_notices,
        link_cross::end_crossings, link_cross::begin_crossings, link_cross::cross_links, alloc::allocate_tiers, logical::hold_logical,
        logical::release_bodies,
    ];
    let schedule = app.get_schedule(FixedUpdate).expect("a schedule");
    let systems: Vec<_> = schedule.systems().expect("built").map(|(_, s)| (s.system_type(), s.get_last_run())).collect();
    known.into_iter().map(|(name, id)| (name, systems.iter().find(|(t, _)| *t == id).expect(name).1)).collect()
}

/// The systems that ran during `ticks` ticks.
fn ran(app: &mut App, ticks: usize) -> Vec<&'static str> {
    let before = runs(app);
    (0..ticks).for_each(|_| step(app));
    let after = runs(app);
    println!("sf_ai_bevy FixedUpdate: {} systems", after.len());
    after.into_iter().filter(|(n, t)| before[n] != *t).map(|(n, _)| n).collect()
}

fn person(i: u32) -> ActorKey {
    ActorKey(100 + u128::from(i))
}

/// A town nobody disturbs: people awake, as many held at tier 0, a player out of everybody's sight.
fn quiet() -> (App, Vec<Entity>, Entity) {
    let mut app = sight_app(60.0);
    app.init_resource::<Time>().init_resource::<sf_action_bevy::ActionTick>();
    app.add_plugins((
        AiConcernPlugin::<Walls>::default(),
        AiAllocPlugin { timings: false },
        AiLogicalPlugin { timings: false },
        crate::link_cross::LinkCrossPlugin,
    ));
    app.world_mut().resource_mut::<AiAllocSettings>().set_caps(TierCaps { full: 8, reduced: 8 });
    let people = (0..PEOPLE).map(|i| observer(&mut app, person(i).0, Vec3::new(f32::from(u16::try_from(i).unwrap()) * 3.0, 0.0, 0.0))).collect();
    for i in 0..PEOPLE {
        let key = person(1000 + i);
        let at = Vec3::new(f32::from(u16::try_from(i).unwrap()) * 3.0, 0.0, 900.0);
        app.world_mut().spawn((crate::AiActor(key), mover(at, 0.0), AiLogicalBody));
        let state = LogicalState::new(Location::new(WorldspaceId::new("town"), wpos(at)), GameInstant::ZERO);
        app.world_mut().resource_mut::<AiLogical>().insert(key, state);
    }
    let player = target(&mut app, FAR);
    app.world_mut().entity_mut(player).insert((AiActorStates::default(), AiPersonalSpace));
    (0..5).for_each(|_| step(&mut app));
    (app, people, player)
}

#[test]
fn a_hundred_quiet_ticks_run_only_the_clock_the_tiers_and_the_looks() {
    let (mut app, people, _) = quiet();
    let tick = |app: &App, e: Entity| app.world().entity(e).get_ref::<AiAwareness>().unwrap().last_changed();
    let meters: Vec<_> = people.iter().map(|&e| tick(&app, e)).collect();
    let ran = ran(&mut app, 100);
    println!("ran at rest: {ran:?}");
    assert_eq!(
        ran,
        [
            "allocate_tiers", "apply_sight", "begin_crossings", "begin_tick", "hold_logical", "queue_sight", "sample_light",
            "track_personal_space"
        ]
    );
    assert_eq!(people.iter().map(|&e| tick(&app, e)).collect::<Vec<_>>(), meters, "a meter that knows nobody is not written");
    assert!(!app.world().resource::<AiLogicalStats>().walked, "the held bodies are not looked at");
}

#[test]
fn each_first_cause_after_a_rest_is_handled_on_its_tick() {
    let woke = |cause: &dyn Fn(&mut App, Entity, Entity), names: &[&str]| {
        let (mut app, people, player) = quiet();
        (0..100).for_each(|_| step(&mut app));
        cause(&mut app, people[0], player);
        let r = ran(&mut app, 1);
        assert!(names.iter().all(|n| r.contains(n)), "{names:?} in {r:?}");
        (app, people[0], player)
    };
    let (app, victim, _) = woke(
        &|a, victim, by| {
            a.world_mut().write_message(AiDamaged { victim, by: Some(by), at: wpos(FAR), harm: 0.2 });
        },
        &["apply_damage", "answer_hits", "decide_combat"],
    );
    assert!(app.world().get::<AiAwareness>(victim).unwrap().0.get(PLAYER).is_some(), "it knows who struck it");
    let _ = woke(
        &|a, _, _| {
            let (cfg, now) = (a.world().resource::<crate::AiCombatConfig>().0, a.world().resource::<crate::AiPerceptClock>().clock());
            a.world_mut().resource_mut::<AiHostilities>().entry(person(0)).hit(PLAYER, 0.5, now, &cfg);
        },
        &["tick_hostilities", "decide_combat"],
    );
    let (app, victim, _) = woke(
        &|a, victim, _| {
            a.world_mut().resource_mut::<crate::flight::AiFlightConfig>().enabled = true;
            a.world_mut().write_message(AiFleeRequest { victim, actor: person(0), from: Some(PLAYER), at: Some(wpos(FAR)) });
        },
        &["start_flights", "run_flights", "engage_fighters"],
    );
    assert!(app.world().get::<crate::AiFlight>(victim).is_some());
    // Whom a walk leaves is let go on that tick.
    let (app, walker, _) = woke(
        &|a, e, _| {
            a.world_mut().entity_mut(e).insert((sf_controller_bevy::MoveIntent::default(), crate::fighter::AiWalking, NpcEngage { target: None }));
        },
        &["walk_fighters"],
    );
    assert!(app.world().get::<NpcEngage>(walker).is_none());
    let _ = woke(&|a, _, player| a.world_mut().get_mut::<AiActorStates>(player).unwrap().0.push(crate::ACTOR_SNEAKING), &["raise_actor_concerns"]);
}

/// The systems a blow at a fighter wakes.
const FIGHT: [&str; 4] = ["answer_hits", "chase_targets", "decide_combat", "engage_fighters"];

/// A fighter somebody struck, in its fight; hostilities are forgotten after a second.
fn fight() -> (App, Entity) {
    let (mut app, _, player) = quiet();
    app.world_mut().resource_mut::<crate::AiCombatConfig>().0.forget_s = 1.0;
    let npc = observer(&mut app, 7, Vec3::new(0.0, 0.0, 6.0));
    app.world_mut().entity_mut(npc).remove::<sf_controller_bevy::Mover>().insert(action_body(100, Vec3::new(0.0, 0.0, 6.0)));
    step(&mut app);
    app.world_mut().write_message(AiDamaged { victim: npc, by: Some(player), at: wpos(FAR), harm: 0.2 });
    let r = ran(&mut app, 5);
    assert!(FIGHT.iter().all(|n| r.contains(n)), "{FIGHT:?} in {r:?}");
    assert!(app.world().get::<AiCombat>(npc).is_some() && app.world().get::<AiEngaged>(npc).is_some(), "a fight");
    // The app's own frame does this; `step` is the fixed tick alone.
    app.world_mut().resource_mut::<Messages<AiDamaged>>().clear();
    (app, npc)
}

/// Whoever holds the corpse, and nobody.
#[test]
fn a_fight_its_fighter_died_in_rests_while_the_body_lies_there() {
    dies(true);
    dies(false);
}

fn dies(held: bool) {
    let (mut app, npc) = fight();
    let pin = *app.world().get::<AiPin>(npc).expect("pinned");
    end_fight(&mut app.world_mut().commands().entity(npc), Some(&pin));
    app.world_mut().entity_mut(npc).remove::<(ActionBody, ActionCharacter)>();
    if held {
        app.world_mut().entity_mut(npc).insert(Held);
    }
    // What it was hostile to is forgotten first.
    (0..100).for_each(|_| step(&mut app));
    let ran = ran(&mut app, 100);
    assert!(!FIGHT.iter().any(|n| ran.contains(n)), "over a corpse: {ran:?}");
    let e = app.world().entity(npc);
    assert!(e.contains::<AiCombat>() && !e.contains::<AiEngaged>() && !e.contains::<NpcEngage>() && !e.contains::<AiPin>());
}

/// Between two bodies (a fighter that becomes a walker again) somebody is alive: the fight waits for the next one.
#[test]
fn a_fighter_without_a_body_for_a_moment_fights_on() {
    let (mut app, npc) = fight();
    app.world_mut().entity_mut(npc).remove::<(ActionBody, ActionCharacter)>();
    (0..10).for_each(|_| step(&mut app));
    assert!(app.world().get::<AiCombat>(npc).is_some());
    app.world_mut().entity_mut(npc).insert(mover(Vec3::new(0.0, 0.0, 6.0), 0.0));
    let r = ran(&mut app, 1);
    assert!(["decide_combat", "engage_fighters"].iter().all(|n| r.contains(n)), "{r:?}");
}

#[test]
fn a_held_body_is_looked_at_when_it_comes_goes_or_is_granted_more() {
    let (mut app, _, player) = quiet();
    let walked = |app: &App| app.world().resource::<AiLogicalStats>().walked;
    let key = person(1000);
    (0..100).for_each(|_| step(&mut app));
    assert!(!walked(&app));
    // It leaves the store: the marker goes on that tick and its allocated tier comes back.
    let body = app.world_mut().query::<(Entity, &crate::AiActor)>().iter(app.world()).find(|(_, a)| a.0 == key).unwrap().0;
    let state = app.world_mut().resource_mut::<AiLogical>().remove(key).unwrap();
    step(&mut app);
    assert!(app.world().get::<AiLogicalBody>(body).is_none());
    // Marked and stored again after a rest: tier 0 at once.
    (0..100).for_each(|_| step(&mut app));
    app.world_mut().resource_mut::<AiLogical>().insert(key, state);
    app.world_mut().entity_mut(body).insert(AiLogicalBody);
    step(&mut app);
    assert!(walked(&app));
    assert_eq!(app.world().get::<AiTier>(body).unwrap().tier, Tier::Logical);
    // The player comes to it: it asks for a place and is looked at for as long as it waits.
    (0..100).for_each(|_| step(&mut app));
    assert!(!walked(&app));
    app.world_mut().get_mut::<sf_controller_bevy::Mover>(player).unwrap().loco.position = wpos(Vec3::new(0.0, 0.0, 899.0));
    (0..200).for_each(|_| step(&mut app));
    assert!(walked(&app));
    assert!(app.world().resource::<AiLogicalStats>().queued > 0);
    assert_eq!(app.world().get::<AiTier>(body).unwrap().tier, Tier::Logical);
}
