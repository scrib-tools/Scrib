//! The parkour lab (`levels/parkour-lab.ron`, owner check MOVE-PK) offers what its brief asks: the level's own bodies, the player's
//! move rules and mover, one sprint down each lane with the press at the place the brief names. No install.

use std::sync::Arc;
use std::time::Duration;

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::world_serialization::WorldAsset;
use sf_action::{ActionClass, ActionState, CharacterId, CharacterParams, Command, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, SfActionPlugin};
use sf_controller::Locomotion;
use sf_coords::WorldPos;
use sf_physics_bevy::Physics;
use sf_scenekit_bevy::sf_scenekit::Kit;
use sf_world_bevy::{ActiveWorldspace, WorldspaceRegistry};

use super::{ActiveLevel, LevelSetup, worldspace};

const LEVEL: &str = "parkour-lab";

/// Sprints north; presses the class once the body is this far (z) or, for a drop, this near the ground in the air.
#[derive(Resource, Clone, Copy)]
struct Plan {
    class: ActionClass,
    z: f32,
    below: f32,
    pressed: Option<u32>,
}

fn sprint(tick: Res<ActionTick>, mut plan: ResMut<Plan>, mut bodies: Query<(&mut ActionCharacter, &ActionBody)>) {
    for (mut c, body) in &mut bodies {
        let feet = WorldPos::ORIGIN.delta_f32(body.loco.position);
        let mut cmd = Command::empty(tick.0);
        cmd.stick = Vec2::NEG_Y;
        cmd.buttons.held.insert(ActionClass::Sprint);
        if plan.pressed.is_none() && feet.z < plan.z && feet.y < plan.below {
            plan.pressed = Some(tick.0.0);
            cmd.buttons.pressed.insert(plan.class);
        }
        if plan.pressed.is_some_and(|t| tick.0.0 < t + 8) {
            cmd.buttons.held.insert(plan.class);
        }
        c.command = cmd;
    }
}

/// The feet each tick and the move that played, from a spawn of the level.
fn run(spawn: &str, class: ActionClass, z: f32, below: f32, on: bool) -> Vec<(Vec3, RuleKey)> {
    let level = crate::level::find(LEVEL).expect("the level loads").1;
    let ws = worldspace(LEVEL);
    let at = level.spawn(spawn).expect(spawn).at;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), SfActionPlugin::<Physics>::default()))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .init_asset::<Image>()
        .init_asset::<WorldAsset>()
        .init_resource::<WorldspaceRegistry>()
        .init_resource::<Physics>()
        .init_resource::<sf_controller_bevy::Surfaces>()
        .insert_resource(ActiveWorldspace(Some(ws.clone())))
        .insert_resource(mw_player_bevy::rules(&[], None))
        .insert_resource(Plan { class, z, below, pressed: None })
        .insert_resource(ActiveLevel(LevelSetup {
            level: Arc::new(level),
            worldspace: ws.clone(),
            actors: Arc::from(Vec::new()),
            placed: Vec::new(),
            solids: Vec::new(),
            texture_lab: None,
            rock_lab: None,
            camera: String::new(),
        }))
        .add_systems(Startup, super::spawn)
        .add_systems(FixedUpdate, sprint.in_set(ActionSystems::Command));
    app.update();
    let mut physics = app.world_mut().resource_mut::<Physics>();
    physics.worlds.set_active(Some(ws));
    physics.worlds.active_world_mut().expect("the level's bodies").refresh_queries();
    let mover = mw_player_bevy::feel::mover_params();
    let mut params = CharacterParams { gravity: mover.gravity, ..CharacterParams::default() };
    params.freerun.enabled = on;
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("loco")), params);
    let body = ActionBody::new(Locomotion::new(WorldPos::from_f64(at.as_dvec3()), std::f32::consts::PI), mover, WorldPos::ORIGIN);
    let e = app.world_mut().spawn((character, body, Transform::default())).id();
    (0..460)
        .map(|_| {
            app.update();
            let feet = WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(e).unwrap().loco.position);
            (feet, app.world().get::<ActionCharacter>(e).unwrap().state.mov)
        })
        .collect()
}

fn played(run: &[(Vec3, RuleKey)], rule: &str) -> usize {
    run.iter().filter(|s| s.1 == RuleKey::of(rule)).count()
}

/// The lowest the feet were between two places (z).
fn lowest(run: &[(Vec3, RuleKey)], from: f32, to: f32) -> f32 {
    run.iter().filter(|s| s.0.z < from && s.0.z > to).map(|s| s.0.y).fold(f32::INFINITY, f32::min)
}

#[test]
fn a_slide_goes_under_the_beam_and_standing_does_not() {
    let slid = run("slide", ActionClass::Sneak, 4.0, 9.0, true);
    assert!(played(&slid, "move.slide") > 10 && slid.last().unwrap().0.z < -4.0, "{:?}", slid.last());
    let stood = run("slide", ActionClass::Sneak, 4.0, 9.0, false);
    assert!(stood.iter().all(|s| s.0.z > 1.0), "off, nobody gets under it");
}

/// Each gap from its own edge; the widest needs the long jump.
#[test]
fn a_long_jump_clears_every_gap() {
    for (edge, far) in [(8.0, 5.0), (-4.0, -8.5), (-17.5, -23.0)] {
        // The gaps before this one are cleared by the same run only if it starts late: start on the platform before it.
        let r = run_from(edge, true);
        assert!(played(&r, "jump.long") > 10 && lowest(&r, edge, far) > 0.9, "gap at {edge}: lowest {}", lowest(&r, edge, far));
    }
    assert!(lowest(&run_from(-17.5, false), -17.5, -23.0) < 0.5, "a plain jump falls short of the widest");
}

/// The gap lane, jumping at `edge` alone; the gaps before it are walked over by jumps of their own in the game, here they are skipped:
/// the run starts on the platform that ends at `edge`.
fn run_from(edge: f32, on: bool) -> Vec<(Vec3, RuleKey)> {
    run(if edge > 0.0 { "gaps" } else if edge > -10.0 { "gaps-middle" } else { "gaps-last" }, ActionClass::Jump, edge + 0.35, 9.0, on)
}

#[test]
fn crouch_before_the_ground_rolls_out_of_the_drop() {
    let r = run("drop", ActionClass::Sneak, -1.2, 1.5, true);
    assert!(r.iter().any(|s| s.0.y > 3.9), "up the ramp");
    assert!(played(&r, "land.roll") > 10, "rolls out of 4 m");
}

#[test]
fn the_wall_carries_a_run_over_the_pit() {
    let r = run("wall", ActionClass::Jump, 4.35, 9.0, true);
    println!("{} ticks on the wall, lowest over the pit {}", played(&r, "wall.run"), lowest(&r, 4.0, -5.0));
    assert!(played(&r, "wall.run") > 20 && lowest(&r, 4.0, -5.0) > 0.9);
    let off = run("wall", ActionClass::Jump, 4.35, 9.0, false);
    assert!(played(&off, "wall.run") == 0 && lowest(&off, 4.0, -5.0) < 0.5, "off, the pit is too wide");
}

#[test]
fn the_panel_and_the_scene_reach_the_check() {
    let kit = Kit::parse(&mw_base::GAME.text("levels/parkour-lab.kit.ron")).expect("the kit parses");
    let catalog = mw_devtools_bevy::perf::tunables::catalog_store().expect("the catalog");
    kit.check_bindings(|t| catalog.id(t).is_some(), |_| false).expect("every row does something");
    assert!(kit.quick_keys().is_empty());
    assert_eq!(kit.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["MOVE-PK"]);
    assert!(super::kit::find(LEVEL).is_ok_and(|k| k.is_some()), "found by its level's name");
    let scenes = mw_base::GAME.text("scenes.ron");
    let scene = scenes.split("(\n").find(|s| s.contains("level: \"parkour-lab\"")).expect("a scene opens the level");
    assert!(scene.contains("move.freerun.enabled=true") && scene.contains("checks: [\"MOVE-PK\"]"), "{scene}");
}
