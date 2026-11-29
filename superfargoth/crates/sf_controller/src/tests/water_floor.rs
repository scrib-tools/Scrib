//! WW-1: a water floor (`Locomotion::water_floor`, swimming.md "Water Walking") holds a walker
//! on the surface, follows a moving surface, lands a fall, loses to higher ground, and lifts a
//! body under it to the surface when the way up is clear. The flat world's ground is at 0.

use super::*;

/// The water surface in these tests, m: 5 m over the flat ground.
const SURFACE: f64 = 5.0;

fn floor_at(height: f64) -> WaterFloor {
    WaterFloor { height, normal: Vec3::Y, surface: SurfaceId(9) }
}

/// Steps `loco` `frames` times, the host writing the floor `floor(i)` before step `i`.
fn run(world: &World, loco: &mut Locomotion, intent: LocomotionIntent, frames: usize, mut floor: impl FnMut(usize) -> Option<WaterFloor>, mut each: impl FnMut(usize, &Locomotion)) {
    let params = MoverParams::default();
    let mut mover = KinematicMover::new();
    for i in 0..frames {
        loco.water_floor = floor(i);
        mover.step(MoveInput { loco: &mut *loco, intent, params: &params, root: RootMotion::default() }, world, DT);
        each(i, loco);
    }
}

#[allow(clippy::cast_possible_truncation)]
fn y(height: f64) -> f32 {
    height as f32
}

#[test]
fn a_floor_holds_a_walker_on_the_surface() {
    let world = World::new();
    let mut loco = Locomotion::new(p(0.0, y(SURFACE), 0.0), 0.0);
    run(&world, &mut loco, toward(Vec3::new(1.5, 0.0, 0.0)), 120, |_| Some(floor_at(SURFACE)), |i, l| {
        let at = xyz(l.position);
        assert!((at.y - y(SURFACE)).abs() < 1e-4, "step {i}: feet at {at}");
        assert_eq!(l.grounded.map(|g| g.surface), Some(SurfaceId(9)), "step {i}: stands on the water");
    });
    assert!(xyz(loco.position).x > 1.5, "walked on: {}", xyz(loco.position));
}

#[test]
fn a_still_body_follows_a_moving_floor() {
    let world = World::new();
    let wave = |i: usize| SURFACE + 0.1 * (f64::from(u32::try_from(i).unwrap()) * 0.05).sin();
    let mut loco = Locomotion::new(p(0.0, y(SURFACE), 0.0), 0.0);
    run(&world, &mut loco, LocomotionIntent::IDLE, 240, |i| Some(floor_at(wave(i))), |i, l| {
        let at = xyz(l.position).y;
        assert!((at - y(wave(i))).abs() < 1e-4, "step {i}: feet at {at}, water at {}", wave(i));
    });
}

#[test]
fn a_fall_lands_on_the_floor() {
    let world = World::new();
    let mut loco = Locomotion::new(p(0.0, y(SURFACE) + 3.0, 0.0), 0.0);
    run(&world, &mut loco, LocomotionIntent::IDLE, 120, |_| Some(floor_at(SURFACE)), |i, l| {
        assert!(xyz(l.position).y > y(SURFACE) - 1e-4, "step {i}: fell through to {}", xyz(l.position));
    });
    assert!((xyz(loco.position).y - y(SURFACE)).abs() < 1e-4, "landed at {}", xyz(loco.position));
    assert!(loco.grounded.is_some());
    assert!(loco.vertical_speed.abs() < 1e-6);
}

#[test]
fn higher_ground_beats_the_floor() {
    let mut world = World::new();
    world.add_box(Vec3::new(-3.0, 0.0, -3.0), Vec3::new(3.0, y(SURFACE) + 0.2, 3.0));
    let mut loco = Locomotion::new(p(0.0, y(SURFACE) + 0.2, 0.0), 0.0);
    run(&world, &mut loco, LocomotionIntent::IDLE, 30, |_| Some(floor_at(SURFACE)), |_, _| {});
    assert!((xyz(loco.position).y - (y(SURFACE) + 0.2)).abs() < 1e-3, "on the bank: {}", xyz(loco.position));
    assert_eq!(loco.grounded.map(|g| g.surface), Some(SurfaceId(3)), "the bank's surface, not the water's");
}

#[test]
fn a_steep_wave_is_still_walkable() {
    let world = World::new();
    let steep = Quat::from_rotation_z(60f32.to_radians()) * Vec3::Y;
    let mut loco = Locomotion::new(p(0.0, y(SURFACE), 0.0), 0.0);
    run(&world, &mut loco, LocomotionIntent::IDLE, 60, |_| Some(WaterFloor { normal: steep, ..floor_at(SURFACE) }), |_, _| {});
    assert_eq!(loco.grounded.map(|g| g.normal), Some(Vec3::Y), "an unwalkable crest stands as flat");
    assert_eq!(loco.slide, Vec3::ZERO, "no slide off the wave");
    assert!((xyz(loco.position) - Vec3::new(0.0, y(SURFACE), 0.0)).length() < 1e-4, "stayed put: {}", xyz(loco.position));
}

#[test]
fn a_swimmer_is_lifted_when_clear() {
    let world = World::new();
    let mut loco = Locomotion::new(p(0.0, 2.0, 0.0), 0.0);
    loco.mode = MoverMode::Swim { surface: 3.0 };
    run(&world, &mut loco, LocomotionIntent::IDLE, 1, |_| Some(floor_at(SURFACE)), |_, _| {});
    assert!((xyz(loco.position).y - y(SURFACE)).abs() < 1e-4, "lifted to {}", xyz(loco.position));
    assert_eq!(loco.grounded.map(|g| g.surface), Some(SurfaceId(9)));
    assert_eq!(loco.mode, MoverMode::Swim { surface: 3.0 }, "the mover never writes the mode");
}

#[test]
fn a_blocked_lift_stays_under() {
    let mut world = World::new();
    // A ceiling 1 m over the swimmer's head (feet 2 m, 1.8 m tall), reaching above the water.
    world.add_box(Vec3::new(-3.0, 4.8, -3.0), Vec3::new(3.0, y(SURFACE) + 1.0, 3.0));
    let mut loco = Locomotion::new(p(0.0, 2.0, 0.0), 0.0);
    let params = MoverParams::default();
    let mut mover = KinematicMover::new();
    for i in 0..60 {
        loco.mode = MoverMode::Swim { surface: y(SURFACE) - xyz(loco.position).y };
        loco.water_floor = Some(floor_at(SURFACE));
        mover.step(MoveInput { loco: &mut loco, intent: LocomotionIntent::IDLE, params: &params, root: RootMotion::default() }, &world, DT);
        assert!(xyz(loco.position).y < 4.8 - params.height + 1e-3, "step {i}: through the ceiling to {}", xyz(loco.position));
        assert!(loco.grounded.is_none(), "step {i}: not on the water");
    }
}

#[test]
fn a_wader_is_lifted_from_the_bottom() {
    let world = World::new();
    let mut loco = Locomotion::new(p(0.0, 0.0, 0.0), 0.0);
    run(&world, &mut loco, LocomotionIntent::IDLE, 1, |_| Some(floor_at(1.0)), |_, _| {});
    assert!((xyz(loco.position).y - 1.0).abs() < 1e-4, "lifted to {}", xyz(loco.position));
    assert_eq!(loco.grounded.map(|g| g.surface), Some(SurfaceId(9)));
}

#[test]
fn no_floor_drops_into_the_water() {
    let world = World::new();
    let mut loco = Locomotion::new(p(0.0, y(SURFACE), 0.0), 0.0);
    run(&world, &mut loco, LocomotionIntent::IDLE, 60, |i| (i < 30).then(|| floor_at(SURFACE)), |_, _| {});
    assert!(xyz(loco.position).y < y(SURFACE) - 0.5, "fell to {}", xyz(loco.position));
    assert!(loco.grounded.is_none(), "still falling");
}

#[test]
fn the_floor_is_not_saved() {
    let mut loco = Locomotion::new(p(0.5, 0.0, -2.0), 0.3);
    loco.water_floor = Some(floor_at(SURFACE));
    let bytes = postcard::to_allocvec(&loco).unwrap();
    let back = postcard::from_bytes::<Locomotion>(&bytes).unwrap();
    assert_eq!(back, Locomotion { water_floor: None, on_water: false, ..loco });
}
