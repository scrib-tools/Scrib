//! WD-1a: water slows a walker (`Locomotion::water_drag`, swimming.md "Wading"): the mover keeps
//! `1 - water_drag` of the intent's horizontal speed when walking, spares swimmers and a body on
//! its water floor, and the drag is never saved. The flat world's ground is at 0.

use super::*;

/// The intent's horizontal speed in these tests, m/s.
const SPEED: f32 = 2.0;

/// Settled horizontal speed over the last half second of `frames` steps, m/s. `setup` runs before
/// every step (the host's writes).
fn settled_speed(start: Vec3, frames: usize, mut setup: impl FnMut(&mut Locomotion)) -> f32 {
    let world = World::new();
    let params = MoverParams::default();
    let mut mover = KinematicMover::new();
    let mut loco = Locomotion::new(p(start.x, start.y, start.z), 0.0);
    let intent = toward(Vec3::new(0.0, 0.0, SPEED));
    let mut tail = Vec::new();
    for _ in 0..frames {
        setup(&mut loco);
        mover.step(MoveInput { loco: &mut loco, intent, params: &params, root: RootMotion::default() }, &world, DT);
        tail.push(xyz(loco.position));
    }
    let (a, b) = (tail[frames - 31], tail[frames - 1]);
    let d = Vec3::new(b.x - a.x, 0.0, b.z - a.z);
    d.length() / (30.0 * DT)
}

#[test]
fn water_drag_slows_a_walker() {
    let dry = settled_speed(Vec3::ZERO, 120, |l| l.water_drag = 0.0);
    let wading = settled_speed(Vec3::ZERO, 120, |l| l.water_drag = 0.5);
    assert!(dry.is_finite() && wading.is_finite(), "{dry} {wading}");
    assert!((dry - SPEED).abs() < 0.05, "dry speed {dry}");
    assert!((wading - 0.5 * dry).abs() < 0.05, "wading {wading} vs dry {dry}");
    // A drag past 1 (or NaN) never reverses or freezes the walker into NaN.
    let over = settled_speed(Vec3::ZERO, 120, |l| l.water_drag = 1.5);
    assert!(over.abs() < 1e-3, "{over}");
    let nan = settled_speed(Vec3::ZERO, 120, |l| l.water_drag = f32::NAN);
    assert!((nan - dry).abs() < 0.05, "{nan}");
}

#[test]
fn water_drag_spares_a_swimmer_and_a_water_walker() {
    let surface = 5.0_f32;
    let swim = |drag: f32| {
        settled_speed(Vec3::new(0.0, 1.0, 0.0), 120, move |l| {
            l.mode = MoverMode::Swim { surface: surface - xyz(l.position).y };
            l.water_drag = drag;
        })
    };
    let (still, dragged) = (swim(0.0), swim(0.5));
    assert!(still > 0.1 && (still - dragged).abs() < 1e-4, "swimmer {still} vs {dragged}");

    let floor = WaterFloor { height: f64::from(surface), normal: Vec3::Y, surface: SurfaceId(9) };
    let walk_on = |drag: f32| {
        settled_speed(Vec3::new(0.0, surface, 0.0), 120, move |l| {
            l.water_floor = Some(floor);
            l.water_drag = drag;
        })
    };
    let (still, dragged) = (walk_on(0.0), walk_on(0.5));
    assert!((still - SPEED).abs() < 0.05 && (still - dragged).abs() < 1e-3, "water walker {still} vs {dragged}");
}

#[test]
fn water_drag_is_not_saved() {
    let mut loco = Locomotion::new(p(0.5, 0.0, -2.0), 0.3);
    loco.slide = Vec3::new(0.0, 0.0, 0.5);
    loco.water_drag = 0.4;
    let bytes = postcard::to_allocvec(&loco).unwrap();
    let back = postcard::from_bytes::<Locomotion>(&bytes).unwrap();
    assert_eq!(back.water_drag, 0.0);
    assert_eq!(back, Locomotion { water_drag: 0.0, ..loco });
}
