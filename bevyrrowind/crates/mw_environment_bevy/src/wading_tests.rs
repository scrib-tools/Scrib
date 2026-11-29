//! WD-1b: wading through the host's swim systems (swimming.md "Wading"): a mover walking at a fixed
//! intent on a flat floor in a flooded interior's pool gets `Locomotion::water_drag` from the swim
//! rule each tick and walks slower the deeper the water; a swimmer gets no drag, and a body that
//! leaves the water has it cleared. Ticks are 1/60 s; each floor is a static slab.

use std::time::Duration;

use bevy_app::App;
use bevy_ecs::entity::Entity;
use bevy_time::{Fixed, Time, TimePlugin, TimeUpdateStrategy};
use glam::{DVec3, Vec3};
use sf_controller_bevy::{LocomotionIntent, MoveIntent, Mover, MoverMode, MoverParams, SfControllerPlugin};
use sf_coords::{WorldPos, WorldTransform};
use sf_physics_bevy::Physics;
use sf_physics_bevy::sf_physics::{BodyDesc, Layer, ShapeRef};
use sf_tunables_bevy::TunablesPlugin;
use sf_water::SwimParams;
use sf_world_bevy::ActiveWorldspace;

use super::add;
use crate::water::Water;

const HZ: f64 = 60.0;
/// The pool's level, world Y.
const LEVEL: f64 = 2.0;
/// The walker's intended speed, m/s (along +Z).
const SPEED: f32 = 2.0;

/// The controller, a flooded interior at [`LEVEL`] as the active worldspace with a flat floor
/// `depth` m under the surface (none for `None`), and the swim systems.
fn pool(depth: Option<f64>) -> App {
    let frame = Duration::from_secs_f64(1.0 / HZ);
    #[allow(clippy::cast_possible_truncation)]
    let (room, world) = crate::water::flooded_interior("wading pool", LEVEL as f32);
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
        .insert_resource(Time::<Fixed>::from_duration(frame))
        .add_plugins(SfControllerPlugin::<Physics>::default())
        .init_resource::<Physics>()
        .insert_resource(ActiveWorldspace(Some(room.clone())))
        .insert_resource(Water { world, time: 0.0 });
    add(&mut app, None);
    if let Some(depth) = depth {
        // A slab 0.2 m thick, its top `depth` under the surface, 200 m across.
        let slab = WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(0.0, LEVEL - depth - 0.1, 0.0)));
        let mut physics = app.world_mut().resource_mut::<Physics>();
        physics.insert(&room, &BodyDesc::fixed(slab, ShapeRef::Box(Vec3::new(100.0, 0.1, 100.0)), Layer::STATIC));
        physics.worlds.set_active(Some(room.clone()));
        // No physics plugin steps here: refresh the queries so the casts see the slab.
        physics.world_mut(&room).expect("the room's world").refresh_queries();
    }
    app
}

fn walking() -> MoveIntent {
    MoveIntent(LocomotionIntent { desired_velocity: Vec3::new(0.0, 0.0, SPEED), ..LocomotionIntent::IDLE })
}

fn spawn(app: &mut App, feet_y: f64, mode: MoverMode, intent: MoveIntent) -> Entity {
    let mut mover = Mover::new(WorldPos::from_f64(DVec3::new(0.0, feet_y, -40.0)), 0.0, MoverParams::default(), WorldPos::ORIGIN);
    mover.loco.mode = mode;
    app.world_mut().spawn((mover, intent)).id()
}

fn mover(app: &App, e: Entity) -> &Mover {
    app.world().get::<Mover>(e).expect("the mover")
}

fn at(app: &App, e: Entity) -> Vec3 {
    mover(app, e).loco.position.to_f64().as_vec3()
}

/// Walks on a floor `depth` m under the surface for 1.5 s: (settled horizontal speed over the
/// last 0.5 s, the drag the host wrote, the mode).
fn wade(depth: f64) -> (f32, f32, MoverMode) {
    let mut app = pool(Some(depth));
    let e = spawn(&mut app, LEVEL - depth, MoverMode::Ground, walking());
    for _ in 0..60 {
        app.update();
    }
    let from = at(&app, e);
    for _ in 0..30 {
        app.update();
    }
    let moved = at(&app, e) - from;
    let loco = &mover(&app, e).loco;
    (Vec3::new(moved.x, 0.0, moved.z).length() * 2.0, loco.water_drag, loco.mode)
}

#[test]
fn a_wader_slows_by_depth() {
    let params = SwimParams::default();
    let height = MoverParams::default().height;
    let (dry, dry_drag, _) = wade(-0.5);
    assert!((dry - SPEED).abs() < 0.1, "dry walker {dry} m/s");
    assert_eq!(dry_drag.to_bits(), 0, "no drag out of the water");
    let mut last = dry;
    for depth in [0.2, 0.5, 0.8, 1.0] {
        let (speed, drag, mode) = wade(depth);
        assert_eq!(mode, MoverMode::Ground, "wades at {depth} m");
        assert!(speed.is_finite() && drag.is_finite(), "{depth} m: {speed} {drag}");
        assert!(speed <= last + 1e-3, "{depth} m: {speed} m/s, faster than {last} shallower");
        assert!(speed >= params.wade.min_factor * dry - 0.05, "{depth} m: {speed} m/s under the floor");
        #[allow(clippy::cast_possible_truncation)]
        let expect = 1.0 - sf_water::swim::wade_factor(depth as f32 / height, &params);
        assert!((drag - expect).abs() < 0.02, "{depth} m: drag {drag}, rule {expect}");
        last = speed;
    }
    assert!(last < 0.8 * dry, "at 1 m it wades clearly slower: {last} vs {dry}");
}

#[test]
fn a_swimmer_gets_no_drag_and_leaving_clears_it() {
    // A swimmer 1 m under the surface of a pool with no floor.
    let mut app = pool(None);
    let e = spawn(&mut app, LEVEL - 1.5, MoverMode::Swim { surface: 1.5 }, walking());
    for _ in 0..10 {
        app.update();
    }
    assert!(matches!(mover(&app, e).loco.mode, MoverMode::Swim { .. }));
    assert_eq!(mover(&app, e).loco.water_drag.to_bits(), 0, "a swimmer has its own stroke speed");

    // A wader lifted out of the water (dry above the level): the next tick clears its drag.
    let mut app = pool(Some(0.8));
    let e = spawn(&mut app, LEVEL - 0.8, MoverMode::Ground, MoveIntent(LocomotionIntent::IDLE));
    for _ in 0..5 {
        app.update();
    }
    assert!(mover(&app, e).loco.water_drag > 0.0, "wading drag set");
    app.world_mut().get_mut::<Mover>(e).expect("the mover").loco.position = WorldPos::from_f64(DVec3::new(0.0, LEVEL + 5.0, -40.0));
    app.update();
    assert_eq!(mover(&app, e).loco.water_drag.to_bits(), 0, "out of the water: drag cleared");
}

/// Prints a walker's settled speed by immersed share of its height, and on both sides of the
/// swim entry (look and feel: numbers, not limits).
#[test]
#[ignore = "measurement: wading speed by depth"]
fn wading_speed_by_depth() {
    let height = f64::from(MoverParams::default().height);
    let enter = f64::from(SwimParams::default().enter_fraction);
    let (dry, _, _) = wade(-0.5);
    println!("dry: {dry:.3} m/s");
    for share in [0.25, 0.5, enter - 0.02, enter + 0.02, 0.75, 0.9] {
        let (speed, drag, mode) = wade(share * height);
        println!("share {share:.2} ({:.2} m): {speed:.3} m/s ({:.2} of dry), drag {drag:.3}, {mode:?}", share * height, speed / dry);
    }
}

/// WD-2 reachability: the player's body is an `ActionBody` (`swim_bodies`), not a `Mover`: one
/// wading 0.8 m deep gets the rule's drag, a flying one none.
#[test]
fn the_players_body_gets_the_drag() {
    use sf_action_bevy::ActionBody;
    use sf_controller_bevy::Locomotion;
    let mut app = pool(Some(0.8));
    let body = |mode: MoverMode| {
        let feet = WorldPos::from_f64(DVec3::new(0.0, LEVEL - 0.8, -40.0));
        let mut body = ActionBody::new(Locomotion::new(feet, 0.0), MoverParams::default(), WorldPos::ORIGIN);
        body.loco.mode = mode;
        body
    };
    let wading = app.world_mut().spawn(body(MoverMode::Ground)).id();
    let flying = app.world_mut().spawn(body(MoverMode::Fly { hover: None })).id();
    for _ in 0..3 {
        app.update();
    }
    let drag = |e: Entity| app.world().get::<ActionBody>(e).expect("the body").loco.water_drag;
    let expect = 1.0 - sf_water::swim::wade_factor(0.8 / MoverParams::default().height, &SwimParams::default());
    assert!((drag(wading) - expect).abs() < 0.02, "player wading drag {} vs rule {expect}", drag(wading));
    assert_eq!(drag(flying).to_bits(), 0, "a flyer gets none");
}
