//! `AI15c` headless tests for [`crate::fighter`]: a promoted NPC (an action body, no mover) hit by the player keeps
//! perceiving, its combat drive engages, and the glue names the player's character in its `NpcEngage` with a steer to
//! the standoff C6 asks for (the ring radius before C6 spoke), slowing inside `ai.combat.arrive_m`; the drive dropping
//! removes only what the glue wrote. A walker asks to be promoted only inside its ring radius. The store override of
//! `ai.combat.arrive_m` changes the steer.

// Exact assertions on purpose (the steer is plain arithmetic on the positions handed in).
#![allow(clippy::float_cmp)]

use bevy::MinimalPlugins;
use bevy_app::App;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat::npc::NpcIntent;
use sf_combat_bevy::npc::{FighterIntent, NpcEngage, NpcLook, NpcSteer};
use sf_controller::{GroundHit, MoverParams, SurfaceId};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{AgentClassId, NavError};
use sf_nav_bevy::NavCorridor;
use sf_world::{Location, WorldspaceId};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::link_cross::LinkCrossSettings;
use crate::sight_tests::{CHEST, EYE, HEAD, PLAYER, Walls, app as sight_app, mover, step, wpos};
use crate::{AiActor, AiCombat, AiConcernPlugin, AiDamaged, AiEngaged, AiFighterConfig, AiHostilities, AiObserver, AiSightPlugin, Perceivable};

/// The player's character id.
const PLAYER_ID: CharacterId = CharacterId(1);

/// An action character's components at `at` facing +Z, as a promoted fighter or the player carries them.
pub(crate) fn action_body(id: u64, at: Vec3) -> (ActionBody, ActionCharacter) {
    let body = ActionBody::new(mover(at, 0.0).loco, MoverParams::default(), WorldPos::ORIGIN);
    (body, ActionCharacter::new(CharacterId(id), ActionState::new(RuleKey::of("loco")), CharacterParams::default()))
}

fn app() -> App {
    let mut app = sight_app(60.0);
    app.add_plugins(AiConcernPlugin::<Walls>::default());
    app
}

/// The player as an action character at `at`.
fn player(app: &mut App, at: Vec3) -> Entity {
    app.world_mut().spawn((Perceivable { target: PLAYER, chest_m: CHEST, head_m: HEAD }, action_body(PLAYER_ID.0, at))).id()
}

/// A promoted NPC (no mover) at the origin facing +Z.
fn fighter(app: &mut App, key: u128) -> Entity {
    app.world_mut().spawn((AiActor(ActorKey(key)), AiObserver { eye_m: EYE }, action_body(100, Vec3::ZERO))).id()
}

fn hit(app: &mut App, victim: Entity, by: Entity) {
    app.world_mut().write_message(AiDamaged { victim, by: Some(by), at: wpos(Vec3::ZERO), harm: 0.2 });
}

fn steps(app: &mut App, n: usize) {
    for _ in 0..n {
        step(app);
    }
}

#[test]
fn a_hit_fighter_engages_the_player_steers_to_its_standoff_and_lets_go_when_the_drive_drops() {
    let mut app = app();
    let npc = fighter(&mut app, 1);
    let target = player(&mut app, Vec3::new(0.0, 0.0, 4.0));
    step(&mut app);
    hit(&mut app, npc, target);
    steps(&mut app, 30);
    let w = app.world();
    let fight = *w.get::<AiCombat>(npc).expect("a fighter without a mover still decides");
    assert_eq!(fight.target.target, PLAYER);
    assert_eq!(w.get::<NpcEngage>(npc), Some(&NpcEngage { target: Some(PLAYER_ID) }), "the player's character");
    assert!(w.get::<AiEngaged>(npc).is_some());
    // Before C6 spoke: the ring radius off the player, on the line to the NPC; 3 m away, a full stick.
    assert_eq!(fight.ring_m, 1.0);
    assert_eq!(w.get::<NpcSteer>(npc), Some(&NpcSteer { to: wpos(Vec3::new(0.0, 0.0, 3.0)), gait: 1.0 }));

    // C6 waits at 2.5 m; the NPC stands 0.1 m short of it: the arrival slows the stick to 0.1 / arrive_m.
    app.world_mut().entity_mut(npc).insert(FighterIntent(Some(NpcIntent::Wait { ring_m: 2.5 })));
    app.world_mut().get_mut::<ActionBody>(npc).unwrap().loco.position = wpos(Vec3::new(0.0, 0.0, 1.4));
    step(&mut app);
    let arrive_m = app.world().resource::<AiFighterConfig>().arrive_m;
    let steer = *app.world().get::<NpcSteer>(npc).unwrap();
    assert_eq!(steer.to, wpos(Vec3::new(0.0, 0.0, 1.5)));
    assert!((steer.gait - 0.1 / arrive_m).abs() < 1e-4, "{steer:?}");

    let _ = app.world_mut().resource_mut::<AiHostilities>().remove(ActorKey(1));
    steps(&mut app, 2);
    let w = app.world();
    assert!(w.get::<AiCombat>(npc).is_none());
    assert!(w.get::<NpcEngage>(npc).is_none() && w.get::<NpcSteer>(npc).is_none() && w.get::<AiEngaged>(npc).is_none());
}

/// BG-323: the target it fights falls, still in plain sight: it lets go of the body and does not take the fight up again, and
/// one that would fight on sight does not begin. Once the target is up again the fight goes on.
#[test]
fn nobody_fights_a_target_that_has_fallen() {
    let mut app = app();
    let npc = fighter(&mut app, 1);
    let other = fighter(&mut app, 2);
    let target = player(&mut app, Vec3::new(0.0, 0.0, 4.0));
    step(&mut app);
    hit(&mut app, npc, target);
    steps(&mut app, 30);
    assert!(app.world().get::<AiCombat>(npc).is_some(), "it fights");

    app.world_mut().entity_mut(target).insert(sf_combat_bevy::Combatant::new(crate::link_cross_tests::dead()));
    app.world_mut().entity_mut(other).insert(crate::AiFightsOnSight(PLAYER));
    hit(&mut app, npc, target);
    for i in 0..60 {
        step(&mut app);
        assert!(i == 0 || app.world().get::<AiCombat>(npc).is_none(), "it fights a body at tick {i}");
    }
    let w = app.world();
    // It may still look at what it noticed there ([`AiWary`]), engaged with nobody.
    assert!(w.get::<NpcEngage>(npc).is_none_or(|e| e.target.is_none()) && w.get::<AiEngaged>(npc).is_none(), "its body stands down too");
    assert!(!w.resource::<AiHostilities>().hostile(ActorKey(2), PLAYER), "nobody new turns on a body");

    app.world_mut().entity_mut(target).remove::<sf_combat_bevy::Combatant>();
    steps(&mut app, 30);
    assert!(app.world().get::<AiCombat>(npc).is_some(), "the enemy is up again");
}

/// Combat counts a fighter as a foe from its first target on; the module takes that back once nobody is its enemy.
#[test]
fn a_fighter_is_a_foe_until_it_is_hostile_to_nobody() {
    let foe = |spawned: bool| {
        let mut app = app();
        let npc = fighter(&mut app, 1);
        let mut combatant = crate::link_cross_tests::dead();
        combatant.hostile = spawned;
        app.world_mut().entity_mut(npc).insert(sf_combat_bevy::Combatant::new(combatant));
        let target = player(&mut app, Vec3::new(0.0, 0.0, 4.0));
        step(&mut app);
        hit(&mut app, npc, target);
        steps(&mut app, 30);
        assert!(app.world().get::<NpcEngage>(npc).is_some_and(|g| g.target.is_some()));
        // Combat's own step (`sf_combat_bevy::npc`).
        app.world_mut().get_mut::<sf_combat_bevy::Combatant>(npc).unwrap().fighter.hostile = true;
        let is = |app: &App| app.world().get::<sf_combat_bevy::Combatant>(npc).unwrap().fighter.hostile;

        *app.world_mut().get_mut::<crate::AiAwareness>(npc).unwrap() = crate::AiAwareness::default();
        step(&mut app);
        step(&mut app);
        assert!(app.world().get::<AiCombat>(npc).is_none() && is(&app), "it lost sight of the player and remembers the fight");
        let _ = app.world_mut().resource_mut::<AiHostilities>().remove(ActorKey(1));
        steps(&mut app, 3);
        is(&app)
    };
    assert!(!foe(false), "the fight is over");
    assert!(foe(true), "spawned as a foe: not this module's to clear");
}

#[test]
fn ai_near_says_whom_a_fighter_noticed_and_fights() {
    let mut app = app();
    let npc = fighter(&mut app, 1);
    let target = player(&mut app, Vec3::new(0.0, 0.0, 4.0));
    step(&mut app);
    hit(&mut app, npc, target);
    steps(&mut app, 30);
    let lines = crate::console::near_lines(app.world_mut(), 10.0);
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(["4.00 m", "Alerted 1.00", "fight Engage", "CharacterId(1)"].iter().all(|w| lines[0].contains(w)), "{lines:?}");
    let none = crate::console::near_lines(app.world_mut(), 1.0);
    assert!(none.len() == 1 && none[0].starts_with("no actor"), "{none:?}");
}

#[test]
fn a_walker_asks_to_be_promoted_only_inside_its_ring() {
    let mut app = app();
    let npc = app.world_mut().spawn((AiActor(ActorKey(1)), AiObserver { eye_m: EYE }, mover(Vec3::ZERO, 0.0))).id();
    let target = player(&mut app, Vec3::new(0.0, 0.0, 4.0));
    step(&mut app);
    hit(&mut app, npc, target);
    steps(&mut app, 30);
    assert!(app.world().get::<AiCombat>(npc).is_some());
    assert!(app.world().get::<NpcEngage>(npc).is_none(), "4 m off a 1 m ring: the walkers walk it there");
    app.world_mut().get_mut::<sf_controller_bevy::Mover>(npc).unwrap().loco.position = wpos(Vec3::new(0.0, 0.0, 3.2));
    steps(&mut app, 30);
    let w = app.world();
    assert_eq!(w.get::<NpcEngage>(npc), Some(&NpcEngage { target: Some(PLAYER_ID) }), "inside the ring: promote me");
    assert!(w.get::<NpcSteer>(npc).is_none(), "a walker is never steered");
}

/// A walker with no way to its target asks from anywhere, so a fighter's ways and its backing off cover it too.
#[test]
fn a_walker_with_no_way_to_its_target_asks_to_be_promoted_from_afar() {
    for (on, failed, asks) in [(true, true, true), (false, true, false), (true, false, false)] {
        let mut app = app();
        app.insert_resource(LinkCrossSettings { fighters: on, ..LinkCrossSettings::default() });
        let nav = NavCorridor::new(ActorKey(1), AgentClassId(0), WorldspaceId::new("yard"), 2.0);
        let npc = app.world_mut().spawn((AiActor(ActorKey(1)), AiObserver { eye_m: EYE }, mover(Vec3::ZERO, 0.0), nav)).id();
        let to = Vec3::new(0.0, 0.0, 6.0);
        let target = player(&mut app, to);
        app.world_mut().get_mut::<ActionBody>(target).unwrap().loco.grounded = Some(GroundHit::new(wpos(to), Vec3::Y, 0.0, SurfaceId(0)));
        step(&mut app);
        hit(&mut app, npc, target);
        steps(&mut app, 30);
        assert!(app.world().get::<NpcEngage>(npc).is_none());
        let fight = *app.world().get::<AiCombat>(npc).unwrap();
        let mut nav = app.world_mut().get_mut::<NavCorridor>(npc).unwrap();
        // The answer to another errand is none to this one.
        nav.set_goal(Location::new(WorldspaceId::new("yard"), wpos(Vec3::new(30.0, 0.0, 0.0))));
        nav.failed = Some(NavError::GoalOffMesh);
        steps(&mut app, 2);
        assert!(app.world().get::<NpcEngage>(npc).is_none());
        let mut nav = app.world_mut().get_mut::<NavCorridor>(npc).unwrap();
        nav.set_goal(Location::new(WorldspaceId::new("yard"), fight.goal));
        nav.failed = failed.then_some(NavError::GoalOffMesh);
        steps(&mut app, 2);
        assert_eq!(app.world().get::<NpcEngage>(npc).is_some(), asks, "switch {on}, failed {failed}");
    }
}

#[test]
fn the_arrive_radius_binds_from_the_store_and_changes_the_steer() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin));
    app.init_resource::<Walls>();
    app.add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
    app.update();
    assert_eq!(*app.world().resource::<AiFighterConfig>(), AiFighterConfig::default());
    app.world_mut().write_message(SetTunable::new("ai.combat.arrive_m", "0.2", SetBy::Console));
    app.update();
    assert_eq!(app.world().resource::<AiFighterConfig>().arrive_m, 0.2);
    let npc = fighter(&mut app, 1);
    let target = player(&mut app, Vec3::new(0.0, 0.0, 4.0));
    step(&mut app);
    hit(&mut app, npc, target);
    steps(&mut app, 30);
    app.world_mut().entity_mut(npc).insert(FighterIntent(Some(NpcIntent::Close { to_m: 2.5 })));
    app.world_mut().get_mut::<ActionBody>(npc).unwrap().loco.position = wpos(Vec3::new(0.0, 0.0, 1.4));
    step(&mut app);
    let steer = *app.world().get::<NpcSteer>(npc).unwrap();
    assert_eq!(steer.to, wpos(Vec3::new(0.0, 0.0, 1.5)));
    assert!((steer.gait - 0.5).abs() < 1e-4, "0.1 m over the overridden 0.2 m: {steer:?}");
}

/// What it looked at before a fight (a guard turning back to its post) does not turn it away in the fight.
#[test]
fn a_fight_ends_an_older_look() {
    let mut app = app();
    let npc = fighter(&mut app, 1);
    let target = player(&mut app, Vec3::new(0.0, 0.0, 4.0));
    step(&mut app);
    app.world_mut().entity_mut(npc).insert(NpcLook(wpos(Vec3::NEG_Z)));
    hit(&mut app, npc, target);
    steps(&mut app, 3);
    let w = app.world();
    assert!(w.get::<AiEngaged>(npc).is_some() && w.get::<NpcLook>(npc).is_none());
}

/// BG-419: a target that steps around a fighter (which only a brain in reach would turn) is still its target 60 s later;
/// with `ai.perception.keep_m` 0 the fight is over by then, with the target standing beside it.
#[test]
fn a_target_that_steps_behind_a_fighter_stays_its_target() {
    for (keep_m, kept) in [("5", true), ("0", false)] {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TunablesPlugin));
        app.init_resource::<Walls>();
        app.add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
        app.update();
        app.world_mut().write_message(SetTunable::new("ai.perception.keep_m", keep_m, SetBy::Console));
        app.update();
        let npc = fighter(&mut app, 1);
        let target = player(&mut app, Vec3::new(0.0, 0.0, 1.5));
        step(&mut app);
        hit(&mut app, npc, target);
        steps(&mut app, 30);
        assert!(app.world().get::<NpcEngage>(npc).is_some_and(|e| e.target == Some(PLAYER_ID)));
        app.world_mut().get_mut::<ActionBody>(target).unwrap().loco.position = wpos(Vec3::new(0.0, 0.0, -1.2));
        steps(&mut app, 3600);
        let engaged = app.world().get::<NpcEngage>(npc).is_some_and(|e| e.target == Some(PLAYER_ID));
        assert_eq!(engaged, kept, "keep_m {keep_m}: {:?}", app.world().get::<AiCombat>(npc));
    }
}

/// BG-428: a fighter without a fight that hears steps behind its back looks there; one that has no concern about them does not.
#[test]
fn a_fighter_with_its_back_turned_looks_to_the_steps_it_hears() {
    for watchful in [true, false] {
        let mut app = app();
        let npc = fighter(&mut app, 1);
        if watchful {
            app.world_mut().entity_mut(npc).insert(crate::AiWatchful);
        }
        let behind = wpos(Vec3::new(0.0, 0.0, -2.0));
        player(&mut app, Vec3::new(0.0, 0.0, -2.0));
        for _ in 0..60 {
            app.world_mut().write_message(crate::NoiseEvent {
                kind: sf_ai::NoiseKindId(0),
                at: behind,
                loudness_m: 12.0,
                source: Some(PLAYER),
                reveals_source: true,
                notify: None,
                space: None,
                tick: 0,
            });
            step(&mut app);
        }
        let w = app.world();
        assert_eq!(w.get::<NpcLook>(npc), watchful.then_some(&NpcLook(behind)), "watchful {watchful}");
        assert_eq!(w.get::<NpcEngage>(npc).is_some(), watchful);
        // Let the noise be forgotten: only what the reaction wrote goes.
        steps(&mut app, 60 * 90);
        let w = app.world();
        assert!(w.get::<NpcLook>(npc).is_none() && w.get::<NpcEngage>(npc).is_none() && w.get::<NpcSteer>(npc).is_none());
    }
}

/// "Walking on": the routine's intent is the steer (a run a full stick, a walk under the run threshold), a facing on the
/// spot the look; what it hears does not turn it; a fight takes the seam, and a walker is left with none of it.
#[test]
fn a_fighter_whose_routine_walks_it_is_steered_by_its_intent_until_it_fights() {
    use crate::{AiWalking, AiWalks, AiWary};
    use sf_controller::{Gait, LocomotionIntent};
    use sf_controller_bevy::MoveIntent;
    let mut app = app();
    let npc = fighter(&mut app, 1);
    app.world_mut().entity_mut(npc).insert(crate::AiWatchful);
    let ask = |app: &mut App, speed: f32, gait: Gait, facing: Option<f32>| {
        let intent = LocomotionIntent { desired_velocity: Vec3::X * speed, desired_facing: facing, gait, stop: None };
        app.world_mut().entity_mut(npc).insert((AiWalks, MoveIntent(intent)));
        app.world_mut().write_message(crate::NoiseEvent {
            kind: sf_ai::NoiseKindId(0),
            at: wpos(Vec3::new(0.0, 0.0, -2.0)),
            loudness_m: 12.0,
            source: Some(PLAYER),
            reveals_source: true,
            notify: None,
            space: None,
            tick: 0,
        });
        step(app);
    };
    let steer = |app: &App| app.world().get::<NpcSteer>(npc).copied();
    let threshold = CharacterParams::default().run_threshold;

    for _ in 0..30 {
        ask(&mut app, 4.0, Gait::Run, None);
    }
    assert_eq!(steer(&app), Some(NpcSteer { to: wpos(Vec3::X), gait: 1.0 }));
    assert!(app.world().get::<AiWary>(npc).is_none() && app.world().get::<NpcLook>(npc).is_none(), "steps behind it do not turn it");
    assert_eq!(app.world().get::<NpcEngage>(npc), Some(&NpcEngage { target: None }), "engaged with nobody");
    ask(&mut app, 1.0, Gait::Walk, None);
    let gait = steer(&app).expect("walks").gait;
    assert!(gait > 0.0 && gait < threshold, "a walk: {gait}");
    ask(&mut app, 0.0, Gait::Walk, Some(std::f32::consts::FRAC_PI_2));
    assert!(steer(&app).is_none(), "stands");
    let look = app.world().get::<NpcLook>(npc).expect("turns").0;
    assert!(wpos(Vec3::X).delta_f32(look).length() < 1e-4, "{look:?}");

    let target = player(&mut app, Vec3::new(0.0, 0.0, 4.0));
    ask(&mut app, 4.0, Gait::Run, None);
    hit(&mut app, npc, target);
    steps(&mut app, 30);
    let w = app.world();
    assert_eq!(w.get::<NpcEngage>(npc), Some(&NpcEngage { target: Some(PLAYER_ID) }), "the fight's");
    assert_eq!(steer(&app).map(|s| s.to), Some(wpos(Vec3::new(0.0, 0.0, 3.0))), "to the foe, not where it walked");
    assert!(w.get::<AiWalking>(npc).is_none());

    let _ = app.world_mut().resource_mut::<AiHostilities>().remove(ActorKey(1));
    steps(&mut app, 3);
    assert_eq!(steer(&app), Some(NpcSteer { to: wpos(Vec3::X), gait: 1.0 }), "walks on");
    app.world_mut().entity_mut(npc).remove::<(AiWalks, ActionCharacter)>();
    step(&mut app);
    let w = app.world();
    assert!(w.get::<NpcEngage>(npc).is_none() && w.get::<NpcSteer>(npc).is_none() && w.get::<AiWalking>(npc).is_none());
}

/// A flight takes the seam from the walk too: with no way to run (no navmesh here) it stands and looks at who it is
/// afraid of; the walk goes on when the flight is over.
#[test]
fn a_fighter_in_flight_is_not_walked_by_its_routine() {
    use crate::{AiFleeRequest, AiFlight, AiFlightConfig, AiWalking, AiWalks};
    use sf_controller::{Gait, LocomotionIntent};
    use sf_controller_bevy::MoveIntent;
    let mut app = app();
    app.world_mut().resource_mut::<AiFlightConfig>().enabled = true;
    let npc = fighter(&mut app, 1);
    let walk = LocomotionIntent { desired_velocity: Vec3::X * 4.0, desired_facing: None, gait: Gait::Run, stop: None };
    app.world_mut().entity_mut(npc).insert((AiWalks, MoveIntent(walk)));
    steps(&mut app, 2);
    let walks_on = Some(NpcSteer { to: wpos(Vec3::X), gait: 1.0 });
    assert_eq!(app.world().get::<NpcSteer>(npc).copied(), walks_on);

    let threat = wpos(Vec3::new(0.0, 0.0, 3.0));
    app.world_mut().write_message(AiFleeRequest { victim: npc, actor: ActorKey(1), from: Some(PLAYER), at: Some(threat) });
    steps(&mut app, 3);
    let w = app.world();
    assert!(w.get::<NpcSteer>(npc).is_none() && w.get::<AiWalking>(npc).is_none(), "not walked");
    assert_eq!(w.get::<NpcLook>(npc), Some(&NpcLook(threat)));

    app.world_mut().get_mut::<AiFlight>(npc).unwrap().over = true;
    steps(&mut app, 3);
    let w = app.world();
    assert_eq!((w.get::<NpcSteer>(npc).copied(), w.get::<NpcLook>(npc)), (walks_on, None), "walks on");
}

/// BG-476: two people a script sets on each other, or one struck by the other, keep each other in sight, and the walker that is
/// meant is asked to become a fighter too, so each finds the other's character. A bystander neither looks nor is asked.
#[test]
fn two_people_who_mean_to_fight_come_to_blows() {
    let mut app = app();
    let walker = |app: &mut App, key: u128, at: Vec3, yaw: f32| {
        app.world_mut().spawn((AiActor(ActorKey(key)), AiObserver { eye_m: EYE }, mover(at, yaw))).id()
    };
    let one = walker(&mut app, 1, Vec3::ZERO, 0.0);
    let two = walker(&mut app, 2, Vec3::new(0.0, 0.0, 0.8), std::f32::consts::PI);
    let bystander = walker(&mut app, 3, Vec3::new(2.0, 0.0, 0.0), 0.0);
    step(&mut app);
    hit(&mut app, one, two);
    // Longer than an unseen foe is remembered.
    steps(&mut app, 60 * 60);
    let w = app.world();
    assert_eq!(w.get::<AiCombat>(one).map(|f| f.target.target), Some(sf_ai::PerceptTarget::Actor(ActorKey(2))), "it still sees whom it fights");
    let marked = |e| w.get::<crate::AiChallenged>(e).is_some();
    assert_eq!([marked(one), marked(two), marked(bystander)], [false, true, false]);
    assert!(w.get::<crate::AiAwareness>(bystander).unwrap().0.at_rest(), "nobody else looks");

    // The host made it a fighter: the other finds its character.
    app.world_mut().entity_mut(two).remove::<sf_controller_bevy::Mover>().insert(action_body(102, Vec3::new(0.0, 0.0, 0.8)));
    steps(&mut app, 5);
    assert_eq!(app.world().get::<NpcEngage>(one), Some(&NpcEngage { target: Some(CharacterId(102)) }));

    let _ = app.world_mut().resource_mut::<AiHostilities>().remove(ActorKey(1));
    steps(&mut app, 3);
    assert!(app.world().get::<crate::AiChallenged>(two).is_none(), "the fight is over");
}
