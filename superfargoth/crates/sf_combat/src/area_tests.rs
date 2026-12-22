use glam::Vec3;
use sf_action::CharacterId;
use sf_coords::WorldPos;

use super::{Reach, clear, lifted, reach};
use crate::projectile::Target;
use crate::shape::HurtShape;

fn at(v: Vec3) -> WorldPos {
    WorldPos::ORIGIN.offset(v)
}

/// 1.8 m tall, body radius 0.8 x 0.3 = 0.24 m.
fn body(id: u64, feet: Vec3) -> Target {
    Target { id: CharacterId(id), feet: at(feet), prev_feet: at(feet), yaw: 0.0, hurt: HurtShape::from_capsule(0.3, 1.8), evading: false }
}

/// Chest height over the origin.
fn centre() -> WorldPos {
    at(Vec3::Y)
}

fn ids(targets: &[Target], out: &[Reach]) -> Vec<u64> {
    out.iter().map(|r| targets[r.index].id.0).collect()
}

fn open(targets: &[Target], radius: f32) -> Vec<u64> {
    ids(targets, &reach(centre(), radius, targets, None, 32, |_| true))
}

#[test]
fn two_of_three_are_in_reach() {
    let targets = [body(3, Vec3::X * 2.0), body(1, Vec3::Z * -2.5), body(2, Vec3::X * -4.0)];
    assert_eq!(open(&targets, 3.0), [1, 3]);
}

#[test]
fn the_edge_is_the_hurt_shapes_not_the_feets() {
    let there = [body(1, Vec3::X * 3.0)];
    let out = reach(centre(), 2.77, &there, None, 32, |_| true);
    assert_eq!(out.len(), 1, "its feet are 3.16 m away, its side 2.76");
    assert!((out[0].distance - 2.76).abs() < 1e-4, "{}", out[0].distance);
    assert!(open(&there, 2.75).is_empty());
    // Overhead: the head's top is at 0.93 x 1.8 + 0.12 = 1.794 m, the capsule's at 1.8 m.
    let above = |radius| reach(at(Vec3::Y * 4.0), radius, &[body(1, Vec3::ZERO)], None, 32, |_| true).len();
    assert_eq!((above(2.21), above(2.19)), (1, 0));
    // A bigger body at the same feet is nearer.
    let big = Target { hurt: HurtShape::from_capsule(1.0, 3.0), ..there[0] };
    assert_eq!(open(&[big], 2.75), [1]);
    assert!(reach(centre(), 0.5, &[body(1, Vec3::ZERO)], None, 32, |_| true)[0].distance <= 0.0, "inside it");
}

#[test]
fn the_body_it_struck_and_a_dodging_one_are_left_out() {
    let mut targets = [body(1, Vec3::X), body(2, Vec3::Z), body(3, -Vec3::X)];
    targets[1].evading = true;
    let out = reach(centre(), 3.0, &targets, Some(CharacterId(1)), 32, |_| true);
    assert_eq!(ids(&targets, &out), [3]);
}

#[test]
fn past_the_cap_the_nearest_stay_and_the_order_is_by_id_whatever_the_input() {
    let mut targets = [body(4, Vec3::X * 1.0), body(3, Vec3::X * 4.0), body(2, Vec3::X * -2.0), body(9, Vec3::Z * 3.0), body(5, Vec3::Z * -3.0)];
    for _ in 0..targets.len() {
        targets.rotate_left(1);
        let mut rays = 0;
        let out = reach(centre(), 9.0, &targets, None, 3, |_| {
            rays += 1;
            true
        });
        assert_eq!((ids(&targets, &out), rays), (vec![2, 4, 5], 3), "5 and 9 are as far: the lower id");
        assert_eq!(open(&targets, 9.0), [2, 3, 4, 5, 9]);
    }
}

/// How far a ray gets in front of a box, as a host's probe says it.
fn boxed(min: Vec3, max: Vec3) -> impl Fn(WorldPos, Vec3, f32) -> Option<f32> {
    move |from, dir, len| {
        let from = WorldPos::ORIGIN.delta_f32(from);
        let (a, b) = ((min - from) / dir, (max - from) / dir);
        let (enter, leave) = (a.min(b).max_element().max(0.0), a.max(b).min_element());
        (enter <= leave && enter <= len).then_some(enter)
    }
}

#[test]
fn a_wall_shields_and_the_surface_it_went_off_on_does_not() {
    let floor = boxed(Vec3::new(-50.0, -1.0, -50.0), Vec3::new(50.0, 0.0, 50.0));
    let wall = boxed(Vec3::new(1.0, 0.0, -50.0), Vec3::new(1.2, 5.0, 50.0));
    let world = |from: WorldPos, dir: Vec3, len: f32| floor(from, dir, len).into_iter().chain(wall(from, dir, len)).min_by(f32::total_cmp);
    let targets = [body(1, Vec3::X * 2.0), body(2, Vec3::X * -2.0)];
    // Exactly on the floor, then exactly on the wall: unlifted, the surface itself would answer.
    for (centre, normal) in [(at(Vec3::ZERO), Vec3::Y), (at(Vec3::new(1.0, 1.0, 0.0)), -Vec3::X)] {
        assert!(!clear(centre, at(Vec3::new(-2.0, 0.9, 0.0)), world), "touching");
        let from = lifted(centre, normal, 0.3, |f, d, l| world(f.offset(normal * 1e-3), d, l));
        assert!((centre.delta_f32(from) - normal * 0.3).length() < 1e-5);
        let out = reach(centre, 4.0, &targets, None, 32, |core| clear(from, core, world));
        assert_eq!(ids(&targets, &out), [2], "{normal}");
        let out = reach(centre, 4.0, &targets, None, 32, |_| true);
        assert_eq!(ids(&targets, &out), [1, 2], "both are within its radius");
    }
}

#[test]
fn a_lift_stays_under_a_low_ceiling() {
    let ceiling = boxed(Vec3::new(-5.0, 0.2, -5.0), Vec3::new(5.0, 1.0, 5.0));
    let from = lifted(at(Vec3::ZERO), Vec3::Y, 0.3, &ceiling);
    assert!((WorldPos::ORIGIN.delta_f32(from).y - 0.1).abs() < 1e-6, "half way to it");
    assert_eq!(lifted(at(Vec3::ZERO), Vec3::Y, 0.0, &ceiling), at(Vec3::ZERO));
}
