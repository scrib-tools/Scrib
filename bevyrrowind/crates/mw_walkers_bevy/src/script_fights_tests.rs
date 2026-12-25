//! [`crate::script_fights`] on the directive drive's harness ([`super::directive_drive_tests`]: the real systems on the fixed
//! tick over a flat 40 m room) with sight, hostility and the player as a body to see.

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_math::Vec3;
use mw_ai::packages::NOWHERE;
use mw_game_core::player::{HOST_KEY, PlayerBody};
use sf_action::{CharacterId, MovesetKey};
use sf_action_bevy::ActionBody;
use sf_ai::{AwarenessBand, CombatMethod, HostileReason, PerceptTarget};
use sf_ai_bevy::{AiAwareness, AiCombat, AiConcernPlugin, AiHostilities, Perceivable, PerceivablePose};
use sf_combat::{Defense, Fighter, HurtShape, Offense, Pool, PoiseSpec, Tier, Vitals, WeaponShape};
use sf_combat_bevy::Combatant;
use sf_controller::Locomotion;
use sf_controller_bevy::{Mover, MoverParams};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_sky_bevy::GameClock;
use sf_world_bevy::ActiveWorldspace;
use tes3::esp::{AiFollowPackage, AiPackage, FixedString};

use super::directive_drive_tests::{HZ, spawn, stack};
use super::drive_tests::{Floor, SPEED, home, nav_ws};
use super::search_tests::{app as search_app, spawn_stationary_at};
use crate::physics::Dead;
use crate::reaction::Reaction;
use crate::script_ai::{AiPackageKind, AiRuns, ScriptAiPush};
use crate::script_fights::ScriptFight;

const PLAYER: PerceptTarget = PerceptTarget::Player(HOST_KEY);
const FOE: ActorKey = ActorKey(3);
const OTHER: ActorKey = ActorKey(4);

/// The room with the player 6 m east of the post.
fn room() -> (App, Entity) {
    let mut app = search_app(false);
    app.add_plugins(AiConcernPlugin::<Floor>::default());
    app.insert_resource(GameClock::default()).insert_resource(ActiveWorldspace(Some(nav_ws())));
    crate::fight_sight::add(&mut app);
    crate::script_fights::add(&mut app);
    let at = home().offset(Vec3::new(6.0, 0.0, 0.0));
    let player = app
        .world_mut()
        .spawn((
            PlayerBody,
            ActionBody::new(Locomotion::new(at, 0.0), MoverParams::default(), WorldPos::ORIGIN),
            Perceivable { target: PLAYER, chest_m: 1.2, head_m: 1.6 },
            PerceivablePose { feet: at, velocity: Vec3::ZERO },
        ))
        .id();
    (app, player)
}

fn run(app: &mut App, secs: usize) {
    for _ in 0..secs * HZ {
        app.update();
    }
}

fn start(app: &mut App, actor: ActorKey, target: PerceptTarget) {
    app.world_mut().write_message(ScriptFight::Start { actor, target });
}

fn foes(app: &App, actor: ActorKey) -> Vec<(PerceptTarget, HostileReason, u64)> {
    app.world().resource::<AiHostilities>().get(actor).map_or_else(Vec::new, |h| h.iter().map(|h| (h.target, h.reason, h.since_tick)).collect())
}

fn band(app: &App, e: Entity) -> AwarenessBand {
    app.world().get::<AiAwareness>(e).unwrap().0.band(PLAYER)
}

/// Someone who looks away and has noticed nothing attacks the moment a script says so, and goes at the player.
#[test]
fn told_to_fight_an_unaware_actor_engages_at_once() {
    let (mut app, _) = room();
    let e = spawn_stationary_at(&mut app, home(), -std::f32::consts::FRAC_PI_2, FOE.0);
    app.world_mut().entity_mut(e).remove::<sf_ai_bevy::AiWatchful>();
    run(&mut app, 1);
    assert_eq!(band(&app, e), AwarenessBand::Unaware);
    start(&mut app, FOE, PLAYER);
    app.update();
    app.update();
    let fight = *app.world().get::<AiCombat>(e).expect("in a fight");
    assert_eq!((fight.target.target, fight.method), (PLAYER, CombatMethod::Engage));
    run(&mut app, 6);
    assert!(app.world().get::<AiCombat>(e).is_some(), "it turned, sees the player and keeps at it");
    let east = home().delta_f32(app.world().get::<Mover>(e).unwrap().loco.position).x.abs();
    assert!(east > 2.0, "went for the player, {east} m");
}

/// A script that repeats the order every tick keeps the one fight it started; `StopCombat` ends it and leaves no search.
#[test]
fn a_repeated_order_is_one_fight_and_a_stop_ends_it() {
    let (mut app, _) = room();
    let e = spawn_stationary_at(&mut app, home(), 0.0, FOE.0);
    app.world_mut().entity_mut(e).remove::<sf_ai_bevy::AiWatchful>();
    run(&mut app, 1);
    start(&mut app, FOE, PLAYER);
    app.update();
    app.update();
    let first = foes(&app, FOE);
    assert_eq!(first.iter().map(|f| (f.0, f.1)).collect::<Vec<_>>(), [(PLAYER, HostileReason::Script)]);
    for _ in 0..3 * HZ {
        start(&mut app, FOE, PLAYER);
        app.update();
    }
    assert_eq!(foes(&app, FOE), first, "the same fight, never restarted");
    assert_eq!(app.world().get::<Reaction>(e).unwrap().stats.fights, 1);

    app.world_mut().write_message(ScriptFight::Stop { actor: FOE });
    app.update();
    app.update();
    assert!(foes(&app, FOE).is_empty());
    assert!(app.world().get::<AiCombat>(e).is_none());
    assert!(band(&app, e) < AwarenessBand::Searching, "it doesn't search for whom it was told to leave alone");
    // The orders of one tick hold in the order they came.
    app.world_mut().write_message(ScriptFight::Stop { actor: FOE });
    start(&mut app, FOE, PLAYER);
    app.update();
    app.update();
    assert_eq!(foes(&app, FOE).len(), 1, "stop, then start");
    start(&mut app, FOE, PLAYER);
    app.world_mut().write_message(ScriptFight::Stop { actor: FOE });
    app.update();
    app.update();
    assert!(foes(&app, FOE).is_empty(), "start, then stop");
}

/// A combatant without health, as the player's body is after a deadly blow.
pub(super) fn corpse() -> Combatant {
    Combatant::new(Fighter {
        id: CharacterId(1),
        moveset: MovesetKey::of("none"),
        vitals: Vitals { health: Pool { cur: 0.0, max: 100.0 }, ..Vitals::default() },
        weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Z, radius: 0.05 },
        hurt: HurtShape::from_capsule(0.3, 1.8),
        offense: Offense { attack: 0.0 },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
        hostile: false,
        min_tier: Tier::Small,
        poise: PoiseSpec::default(),
    })
}

/// The dead, the absent and oneself are nobody to fight.
#[test]
fn the_dead_and_the_absent_stay_out() {
    let (mut app, player) = room();
    spawn_stationary_at(&mut app, home(), 0.0, FOE.0);
    let other = spawn_stationary_at(&mut app, home().offset(Vec3::new(-3.0, 0.0, 0.0)), 0.0, OTHER.0);
    app.world_mut().entity_mut(other).insert(Dead);
    start(&mut app, FOE, PerceptTarget::Actor(OTHER));
    start(&mut app, OTHER, PLAYER);
    start(&mut app, FOE, PerceptTarget::Actor(FOE));
    start(&mut app, FOE, PerceptTarget::Actor(ActorKey(99)));
    start(&mut app, ActorKey(99), PLAYER);
    app.update();
    app.update();
    assert!(app.world().resource::<AiHostilities>().is_empty());

    app.world_mut().entity_mut(player).insert(corpse());
    start(&mut app, FOE, PLAYER);
    app.update();
    app.update();
    assert!(app.world().resource::<AiHostilities>().is_empty(), "the player is dead");
    app.world_mut().entity_mut(player).remove::<Combatant>();
    start(&mut app, FOE, PLAYER);
    app.update();
    app.update();
    assert!(app.world().resource::<AiHostilities>().hostile(FOE, PLAYER), "and back");
}

/// `StopCombat` on one ends the fight on both sides.
#[test]
fn a_stop_ends_the_others_side_too() {
    let (mut app, _) = room();
    spawn_stationary_at(&mut app, home(), 0.0, FOE.0);
    spawn_stationary_at(&mut app, home().offset(Vec3::new(-3.0, 0.0, 0.0)), 0.0, OTHER.0);
    start(&mut app, FOE, PerceptTarget::Actor(OTHER));
    start(&mut app, OTHER, PerceptTarget::Actor(FOE));
    start(&mut app, OTHER, PLAYER);
    app.update();
    app.update();
    assert_eq!((foes(&app, FOE).len(), foes(&app, OTHER).len()), (1, 2));
    app.world_mut().write_message(ScriptFight::Stop { actor: FOE });
    app.update();
    app.update();
    assert!(foes(&app, FOE).is_empty());
    assert_eq!(foes(&app, OTHER).iter().map(|f| f.0).collect::<Vec<_>>(), [PLAYER], "its other fight goes on");
}

/// Someone who follows the player and is told to fight them fights; told to stop, they follow on.
#[test]
fn a_follower_fights_when_told_and_follows_on_after_the_stop() {
    let (mut app, player) = room();
    let (e, _) = spawn(&mut app, FOE.0, Vec::new());
    app.world_mut().entity_mut(e).insert((crate::sight::observer(MoverParams::default().height), Reaction::new(SPEED)));
    let follow = AiFollowPackage {
        location: [NOWHERE; 3],
        duration: 0,
        target: FixedString("player".to_owned()),
        reset: 0,
        cell: String::new(),
    };
    app.world_mut().write_message(ScriptAiPush { actor: FOE, package: AiPackage::Follow(follow) });
    run(&mut app, 5);
    let follows = |app: &App| app.world().resource::<AiRuns>().get(FOE).last == Some(AiPackageKind::Follow);
    assert!(follows(&app));
    start(&mut app, FOE, PLAYER);
    run(&mut app, 2);
    assert_eq!(app.world().get::<AiCombat>(e).map(|c| c.target.target), Some(PLAYER), "the fight wins over the follow");
    assert_eq!(stack(&app, FOE.0).len(), 1, "the follow waits under it");

    app.world_mut().write_message(ScriptFight::Stop { actor: FOE });
    app.update();
    let to = home().offset(Vec3::new(-10.0, 0.0, 0.0));
    app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.position = to;
    app.world_mut().get_mut::<PerceivablePose>(player).unwrap().feet = to;
    run(&mut app, 12);
    assert!(app.world().get::<AiCombat>(e).is_none() && follows(&app));
    let gap = to.delta_f32(app.world().get::<Mover>(e).unwrap().loco.position).with_y(0.0).length();
    assert!(gap < 5.0, "came along again, {gap} m away");
}
