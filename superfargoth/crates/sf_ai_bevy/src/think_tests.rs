//! Headless tests of [`crate::think`]: off, none of the umbrella's sets runs and a fighter's command is empty; on, its fight
//! goes on and what happened meanwhile is not acted on. The walker over a real mesh is in `exec_tests`.

use bevy_app::{App, FixedPreUpdate, FixedUpdate};
use glam::{Vec2, Vec3};
use sf_action_bevy::ActionCharacter;
use sf_combat_bevy::npc::{FighterIntent, NpcBrain, NpcEngage, NpcFightSystems};
use sf_ids::ActorKey;
use sf_nav_bevy::NavSystems;

use crate::barks::AiBarkSystems;
use crate::fighter_tests::action_body;
use crate::glance::AiGlanceSystems;
use crate::sight_tests::{CHEST, EYE, HEAD, PLAYER, Walls, app as sight_app, wpos};
use crate::*;

#[derive(Resource, Default)]
struct Ran(usize);

fn app() -> App {
    let mut app = sight_app(60.0);
    if !app.is_plugin_added::<AiPlugin>() {
        app.add_plugins(AiPlugin::default());
    }
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    app
}

fn step(app: &mut App) {
    app.world_mut().run_schedule(FixedPreUpdate);
    app.world_mut().run_schedule(FixedUpdate);
}

fn run_ai(app: &mut App, on: bool) {
    app.world_mut().write_message(RunAi(on));
    step(app);
}

#[test]
fn off_none_of_the_umbrellas_sets_runs() {
    let mut app = app();
    app.init_resource::<Ran>();
    let count = |mut n: ResMut<Ran>| n.0 += 1;
    app.add_systems(FixedUpdate, (count.in_set(AiAllocSystems::Allocate), count.in_set(AiLogicalSystems::Step), count.in_set(AiLogicalSystems::Promote)));
    app.add_systems(FixedUpdate, (count.in_set(AiScheduleSystems::Edges), count.in_set(AiAmbientSystems::Edges), count.in_set(AiPerceptionSystems::Sight)));
    app.add_systems(FixedUpdate, (count.in_set(AiPerceptionSystems::Hearing), count.in_set(AiPerceptionSystems::Damage), count.in_set(AiConcernSystems)));
    app.add_systems(FixedUpdate, (count.in_set(AiDiscoverySystems), count.in_set(AiBarkSystems), count.in_set(AiGlanceSystems)));
    app.add_systems(FixedUpdate, (count.in_set(AiCombatSystems), count.in_set(AiFighterSystems), count.in_set(NavSystems::Corridor), count.in_set(NpcFightSystems)));
    step(&mut app);
    step(&mut app);
    let ran = app.world().resource::<Ran>().0;
    assert!(ran >= 16 && ran.is_multiple_of(16), "every set runs in play: {ran}");
    let clock = app.world().resource::<AiPerceptClock>().tick;
    run_ai(&mut app, false);
    for _ in 0..5 {
        step(&mut app);
    }
    assert_eq!(app.world().resource::<Ran>().0, ran);
    assert_eq!(app.world().resource::<AiPerceptClock>().tick, clock, "no perception timer goes on");
    run_ai(&mut app, true);
    assert_eq!(app.world().resource::<Ran>().0, ran + 16);
}

#[test]
fn a_fighter_stops_and_resumes_and_blows_from_meanwhile_are_forgotten() {
    let mut app = app();
    let (body, ch) = action_body(100, Vec3::ZERO);
    let npc = app.world_mut().spawn((AiActor(ActorKey(1)), AiObserver { eye_m: EYE }, body, ch)).id();
    let other = app.world_mut().spawn((AiActor(ActorKey(2)), AiObserver { eye_m: EYE }, action_body(101, Vec3::X * 2.0))).id();
    let player = app.world_mut().spawn((Perceivable { target: PLAYER, chest_m: CHEST, head_m: HEAD }, action_body(1, Vec3::Z * 4.0))).id();
    let hit = |app: &mut App, victim| {
        app.world_mut().write_message(AiDamaged { victim, by: Some(player), at: wpos(Vec3::ZERO), harm: 0.2 });
    };
    step(&mut app);
    hit(&mut app, npc);
    for _ in 0..30 {
        step(&mut app);
    }
    let engaged = *app.world().get::<NpcEngage>(npc).expect("it fights");
    assert!(engaged.target.is_some() && app.world().get::<NpcBrain>(npc).is_some());
    app.world_mut().get_mut::<ActionCharacter>(npc).unwrap().command.stick = Vec2::Y;
    app.world_mut().get_mut::<NpcBrain>(npc).unwrap().guard_ticks = 3;
    run_ai(&mut app, false);
    let w = app.world();
    assert_eq!(w.get::<ActionCharacter>(npc).unwrap().command.stick, Vec2::ZERO, "it stands and presses nothing");
    assert_eq!(w.get::<NpcBrain>(npc).unwrap().guard_ticks, 0);
    assert_eq!(w.get::<FighterIntent>(npc), Some(&FighterIntent(None)));
    hit(&mut app, other);
    step(&mut app);
    hit(&mut app, other);
    run_ai(&mut app, true);
    for _ in 0..30 {
        step(&mut app);
    }
    assert_eq!(app.world().get::<NpcEngage>(npc), Some(&engaged), "the same fight");
    assert!(app.world().get::<AiCombat>(npc).is_some());
    assert!(app.world().resource::<AiHostilities>().get(ActorKey(2)).is_none(), "nobody answers a blow from meanwhile");
    hit(&mut app, other);
    for _ in 0..3 {
        step(&mut app);
    }
    assert!(app.world().resource::<AiHostilities>().get(ActorKey(2)).is_some(), "a new one counts");
}
