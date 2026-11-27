//! BY-3: the side-effect-free impulse path (`docs/specs/buoyancy.md` "Build rows").

use glam::Vec3;
use sf_coords::{WorldPos, WorldTransform};

use crate::{BodyDesc, BodyId, BodyKind, Layer, PhysicsEvent, PhysicsParams, PhysicsWorld, ShapeRef};

const BOX: ShapeRef = ShapeRef::Box(Vec3::splat(0.25));

/// Gravity off: velocities change only by what the test applies.
fn world() -> PhysicsWorld {
    PhysicsWorld::new(WorldPos::ORIGIN, PhysicsParams { gravity: Vec3::ZERO, ..PhysicsParams::default() })
}

fn pose() -> WorldTransform {
    WorldTransform::from_pos(WorldPos::ORIGIN.offset(Vec3::Y * 2.0))
}

fn body(w: &mut PhysicsWorld, kind: BodyKind) -> BodyId {
    w.insert(&BodyDesc { mass: Some(10.0), ..BodyDesc::new(kind, pose(), BOX, Layer::PROP) })
}

/// A body inserted asleep, after the step that settles it.
fn asleep(w: &mut PhysicsWorld) -> BodyId {
    let id = body(w, BodyKind::Dynamic { asleep: true });
    w.step();
    assert_eq!(w.is_sleeping(id), Some(true));
    id
}

#[test]
fn awake_body_gets_impulse_over_mass() {
    let mut w = world();
    let id = body(&mut w, BodyKind::Dynamic { asleep: false });
    assert!(w.push_at(id, Vec3::new(0.0, 5.0, 2.0), pose().pos));
    w.step();
    let (v, spin) = w.velocity(id).unwrap();
    assert!(v.distance(Vec3::new(0.0, 0.5, 0.2)) < 1e-4, "dv {v}");
    assert!(spin.length() < 1e-4, "at the COM: no spin, {spin}");
    // Nothing persists: the next step adds nothing.
    w.step();
    assert!(w.velocity(id).unwrap().0.distance(v) < 1e-5);
}

#[test]
fn off_centre_push_spins() {
    let mut w = world();
    let id = body(&mut w, BodyKind::Dynamic { asleep: false });
    assert!(w.push_at(id, Vec3::Y * 5.0, pose().pos.offset(Vec3::X * 0.25)));
    let (_, spin) = w.velocity(id).unwrap();
    assert!(spin.z > 0.0 && spin.x.abs() < 1e-5 && spin.y.abs() < 1e-5, "+Y at +X turns about +Z: {spin}");
}

#[test]
fn sleeping_body_stores_nothing() {
    let mut w = world();
    let settling = body(&mut w, BodyKind::Dynamic { asleep: true });
    assert!(!w.push_at(settling, Vec3::Y * 50.0, pose().pos), "settling bodies are skipped");
    w.step();
    let id = settling;
    assert_eq!(w.is_sleeping(id), Some(true));
    let before = w.pose(id).unwrap().pos;
    assert!(!w.push_at(id, Vec3::Y * 50.0, before));
    assert!(!w.damp_angular(id, 0.5));
    w.step();
    assert_eq!(w.is_sleeping(id), Some(true));
    assert_eq!(w.pose(id).unwrap().pos, before);
    assert_eq!(w.velocity(id).unwrap(), (Vec3::ZERO, Vec3::ZERO));
    // Woken later: still at rest, no stored impulse.
    w.wake(id);
    w.step();
    assert_eq!(w.velocity(id).unwrap(), (Vec3::ZERO, Vec3::ZERO));
    assert_eq!(w.pose(id).unwrap().pos, before);
}

#[test]
fn held_body_stays_held() {
    let mut w = world();
    let id = w.insert(&BodyDesc::held(pose(), BOX, Layer::PROP, Some(10.0)));
    assert!(!w.push_at(id, Vec3::Y * 5.0, pose().pos));
    assert!(!w.put_to_sleep(id));
    w.step();
    assert_eq!(w.kind(id), Some(BodyKind::Held));
    assert_eq!(w.pose(id).unwrap().pos, pose().pos);
}

#[test]
fn push_leaves_undisturbed_alone() {
    let mut w = world();
    let id = asleep(&mut w);
    assert!(w.live(id).unwrap().undisturbed);
    // A quiet engine wake (no gameplay touch): awake but still undisturbed.
    let h = w.handle(id).unwrap();
    w.engine.wake_up(h, true);
    assert_eq!(w.is_sleeping(id), Some(false));
    assert!(w.push_at(id, Vec3::Y * 5.0, pose().pos));
    assert!(w.damp_angular(id, 0.5));
    assert!(w.live(id).unwrap().undisturbed, "push_at and damp_angular never disturb");
    assert!(w.velocity(id).unwrap().0.y > 0.0);
}

#[test]
fn damp_angular_scales_spin_never_adds() {
    let mut w = world();
    let id = body(&mut w, BodyKind::Dynamic { asleep: false });
    assert!(w.set_velocity(id, Vec3::ZERO, Vec3::Y * 2.0));
    assert!(w.damp_angular(id, 0.5));
    assert!((w.velocity(id).unwrap().1.y - 1.0).abs() < 1e-6);
    assert!(w.damp_angular(id, 3.0), "clamped to 1");
    assert!((w.velocity(id).unwrap().1.y - 1.0).abs() < 1e-6);
    assert!(!w.damp_angular(id, f32::NAN));
    assert!(!w.push_at(id, Vec3::NAN, pose().pos));
    assert!(w.velocity(id).unwrap().0.is_finite());
}

#[test]
fn put_to_sleep_sleeps_a_lone_body() {
    let mut w = world();
    let id = body(&mut w, BodyKind::Dynamic { asleep: false });
    assert!(w.set_velocity(id, Vec3::X, Vec3::Y));
    w.step();
    assert_eq!(w.awake_count(), 1);
    w.drain_events().for_each(drop);
    assert!(w.put_to_sleep(id));
    assert_eq!(w.is_sleeping(id), Some(true));
    assert_eq!(w.velocity(id).unwrap(), (Vec3::ZERO, Vec3::ZERO));
    w.step();
    assert!(w.drain_events().any(|e| matches!(e, PhysicsEvent::Slept(s) if s == id)), "Slept after the next step");
    assert_eq!(w.awake_count(), 0);
    assert_eq!(w.is_sleeping(id), Some(true));
    assert!(w.live(id).unwrap().undisturbed, "at rest it looks placed again");
}
