//! [`PhysicsWorld::ride`]: the rider keeps its place, pushes nobody, is still seen, and costs by the host that moves.

use std::f32::consts::FRAC_PI_2;

use glam::{Quat, Vec3};
use sf_controller::{GroundProbe, ProbeQuery};
use sf_coords::{WorldPos, WorldTransform};

use crate::tests::{at, ground};
use crate::{BodyDesc, BodyId, BodyKind, Layer, PhysicsParams, PhysicsWorld, Place, ShapeRef};

/// How far a rider may part from its place, m.
const SLIP: f32 = 1e-3;

fn base() -> WorldPos {
    WorldPos::ORIGIN.offset(Vec3::new(5.0, 1.0, -3.0))
}

/// A world with a floor whose top is 1 m under [`base`].
fn world() -> PhysicsWorld {
    let mut w = PhysicsWorld::new(base(), PhysicsParams::default());
    ground(&mut w, base().offset(Vec3::NEG_Y));
    w
}

/// A leaf 1 m wide (+z of its origin), kinematic.
fn leaf(w: &mut PhysicsWorld, pos: WorldPos) -> BodyId {
    w.insert(&BodyDesc::new(BodyKind::Kinematic, at(pos), ShapeRef::Box(Vec3::new(0.05, 0.9, 1.0)), Layer::STATIC))
}

fn needle(w: &mut PhysicsWorld, pos: WorldPos) -> BodyId {
    w.insert(&BodyDesc::held(at(pos), ShapeRef::Box(Vec3::new(0.3, 0.02, 0.02)), Layer::DEBRIS, Some(0.1)))
}

/// A needle that rides `host` at `off` from it.
fn rider(w: &mut PhysicsWorld, host: BodyId, off: Vec3) -> (BodyId, Place) {
    let pose = w.pose(host).unwrap();
    let id = needle(w, pose.pos.offset(off));
    let place = Place::of(&w.pose(id).unwrap(), &pose);
    assert!(w.ride(id, host, place));
    (id, place)
}

fn slip(w: &PhysicsWorld, rider: BodyId, host: BodyId, place: Place, alpha: f32) -> f32 {
    let want = place.on(&w.pose_at(host, alpha).unwrap());
    let is = w.pose_at(rider, alpha).unwrap();
    want.pos.delta_f32(is.pos).length() + want.rotation.angle_between(is.rotation)
}

#[test]
fn it_keeps_its_place_in_a_door_that_swings() {
    let mut w = world();
    let door = leaf(&mut w, base());
    let (id, place) = rider(&mut w, door, Vec3::new(0.2, 0.3, 0.8));
    let from = w.pose(id).unwrap();
    for i in 1..=60_u8 {
        let turned = WorldTransform { rotation: Quat::from_rotation_y(FRAC_PI_2 * f32::from(i) / 60.0), ..at(base()) };
        assert!(w.set_kinematic_target(door, turned));
        w.step();
        for alpha in [0.0, 0.4, 1.0] {
            assert!(slip(&w, id, door, place, alpha) < SLIP, "tick {i}");
        }
    }
    assert!(from.pos.delta_f32(w.pose(id).unwrap().pos).length() > 1.0);
    // A teleport of the host takes it along at once.
    assert!(w.set_pose(door, at(base().offset(Vec3::Y))));
    assert!(slip(&w, id, door, place, 1.0) < SLIP);
}

#[test]
fn it_goes_with_a_pushed_box_and_never_pushes_it() {
    let push = |with: bool| {
        let mut w = world();
        let desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, at(base().offset(Vec3::NEG_Y * 0.7)), ShapeRef::Box(Vec3::splat(0.3)), Layer::PROP);
        let crate_ = w.insert(&BodyDesc { mass: Some(20.0), ..desc });
        // Half inside the box and well into the floor's reach.
        let stuck = with.then(|| rider(&mut w, crate_, Vec3::new(0.4, -0.25, 0.0)));
        w.apply_impulse(crate_, Vec3::new(60.0, 0.0, 10.0), None);
        for _ in 0..120 {
            w.step();
            if let Some((id, place)) = stuck {
                assert!(slip(&w, id, crate_, place, 0.5) < SLIP);
            }
        }
        w.pose(crate_).unwrap()
    };
    let (alone, stuck) = (push(false), push(true));
    assert!(alone.pos.delta_f32(base()).x.abs() > 0.3, "the box moved");
    assert!(alone.pos.delta_f32(stuck.pos).length() < 1e-4, "it moved the same way with something in it");
}

#[test]
fn it_stops_nothing_and_is_seen() {
    let mut w = world();
    let door = leaf(&mut w, base());
    let (id, _) = rider(&mut w, door, Vec3::new(0.5, 0.0, 0.0));
    let ball = w.insert(&BodyDesc::new(
        BodyKind::Dynamic { asleep: false },
        at(base().offset(Vec3::new(0.5, 0.5, 0.0))),
        ShapeRef::Sphere(0.1),
        Layer::PROP,
    ));
    for _ in 0..60 {
        w.step();
    }
    assert!(w.pose(ball).unwrap().pos.delta_f32(base()).y > 0.8, "it fell past");
    let ray = ProbeQuery::ray(base().offset(Vec3::new(0.7, 1.0, 0.0)), Vec3::NEG_Y, 3.0);
    let seen = w.probe(Layer::DEBRIS).cast(&ray).map(|(b, _)| b);
    assert_eq!(seen, Some(id));
    assert!(w.probe(Layer::WORLD).probe_one(ray).is_some_and(|h| h.distance > 1.5), "feet pass it");
}

#[test]
fn a_host_at_rest_costs_nothing_and_one_that_moves_only_its_own() {
    let mut w = world();
    let doors = [leaf(&mut w, base()), leaf(&mut w, base().offset(Vec3::X * 4.0))];
    for (door, n) in doors.iter().zip([3_u8, 5]) {
        for i in 0..n {
            rider(&mut w, *door, Vec3::new(0.2, 0.1 * f32::from(i), 0.5));
        }
    }
    w.step();
    let start = w.rides_moved();
    for _ in 0..50 {
        w.step();
    }
    assert_eq!(w.rides_moved(), start, "both are at rest");
    for i in 1..=10_u8 {
        w.set_kinematic_target(doors[0], WorldTransform { rotation: Quat::from_rotation_y(0.01 * f32::from(i)), ..at(base()) });
        w.step();
    }
    assert_eq!(w.rides_moved(), start + 30, "three of eight, ten ticks");
}

#[test]
fn it_ends_with_a_release_and_with_the_host() {
    let mut w = world();
    let door = leaf(&mut w, base());
    let (a, _) = rider(&mut w, door, Vec3::new(0.5, 0.0, 0.0));
    let (b, _) = rider(&mut w, door, Vec3::new(0.5, 0.3, 0.6));
    assert_eq!((w.host(a), w.riders(door)), (Some(door), &[a, b][..]));
    assert!(w.release(a));
    assert_eq!((w.host(a), w.riders(door)), (None, &[b][..]));
    let before = w.pose(b).unwrap();
    assert!(w.remove(door));
    assert_eq!((w.host(b), w.kind(b)), (None, Some(BodyKind::Held)));
    for _ in 0..180 {
        w.step();
    }
    assert_eq!(w.pose(b).unwrap(), before, "held where it was");
    let lies = w.pose(a).unwrap().pos.delta_f32(base()).y;
    assert!((0.9..1.0).contains(&lies), "the released one lies on the floor: {lies}");
}

#[test]
fn what_cannot_ride_does_not() {
    let mut w = world();
    let door = leaf(&mut w, base());
    let (a, place) = rider(&mut w, door, Vec3::X * 0.5);
    let b = needle(&mut w, base().offset(Vec3::Y));
    assert!(!w.ride(b, a, place), "on a rider");
    assert!(!w.ride(b, b, place), "on itself");
    assert!(!w.ride(door, b, place), "not a held body");
    assert!(w.ride(b, door, place));
    w.remove(a);
    assert_eq!(w.riders(door), &[b]);
    assert!(!w.ride(b, a, place), "on what is gone");
    assert_eq!(w.host(b), Some(door));
}
