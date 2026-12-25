use glam::Vec3;
use sf_action::CharacterId;
use sf_coords::WorldPos;

use super::{Field, Looks, Strike, Struck, balls, strike};
use crate::projectile::Target;
use crate::shape::HurtShape;

const LOOKS: Looks = Looks { max: 32, los: true, lift_m: 0.3 };
const ME: CharacterId = CharacterId(1);

fn at(v: Vec3) -> WorldPos {
    WorldPos::ORIGIN.offset(v)
}

/// 1.8 m tall, body radius 0.24 m.
fn body(id: u64, feet: Vec3) -> Target {
    Target { id: CharacterId(id), feet: at(feet), prev_feet: at(feet), yaw: 0.0, hurt: HurtShape::from_capsule(0.3, 1.8), evading: false }
}

/// From chest height over the origin along +Z.
fn sent(field: Field) -> Strike {
    Strike { field, from: at(Vec3::Y), dir: Vec3::Z, grow_m: 0.0, owner: ME, spares_owner: true }
}

/// A wall across `z` and a floor at 0.
fn world(z: f32) -> impl Fn(WorldPos, Vec3, f32) -> Option<(f32, Vec3)> {
    move |from, dir, len| {
        let from = WorldPos::ORIGIN.delta_f32(from);
        let wall = ((z - from.z) / dir.z, Vec3::Z * -dir.z.signum());
        let floor = (from.y / -dir.y, Vec3::Y);
        [wall, floor].into_iter().filter(|(d, _)| d.is_finite() && (0.0..=len).contains(d)).min_by(|a, b| a.0.total_cmp(&b.0))
    }
}

fn ids(targets: &[Target], out: &Struck) -> Vec<u64> {
    out.reached.iter().map(|r| targets[r.index].id.0).collect()
}

fn hit(s: &Strike, targets: &[Target], wall: f32) -> Vec<u64> {
    ids(targets, &strike(s, targets, LOOKS, world(wall)))
}

#[test]
fn around_strikes_every_side_but_its_owner_and_nobody_behind_a_wall() {
    let who = [body(1, Vec3::ZERO), body(2, Vec3::X * 3.0), body(3, Vec3::Z * -3.0), body(4, Vec3::Z * 3.0), body(5, Vec3::X * 3.5)];
    let s = sent(Field::Around { radius_m: 3.0 });
    assert_eq!(hit(&s, &who, 9.0), [2, 3, 4]);
    assert_eq!(hit(&s, &who, 2.0), [2, 3], "a wall 2 m ahead");
    assert_eq!(hit(&Strike { spares_owner: false, ..s }, &who, 2.0), [1, 2, 3]);
    let out = strike(&Strike { grow_m: 1.0, ..s }, &who, LOOKS, world(9.0));
    assert_eq!(ids(&who, &out), [2, 3, 4, 5]);
    assert!((out.reached[3].distance - 0.26).abs() < 1e-3, "by how much it had to grow: {}", out.reached[3].distance);
}

#[test]
fn a_cone_strikes_in_front_only_by_the_side_of_a_body() {
    let s = sent(Field::Cone { angle_deg: 60.0, length_m: 5.0 });
    // At 4 m the cone's edge is 2.31 m to the side; 0.24 m of body still reach in.
    let who = [body(2, Vec3::Z * 4.0), body(3, Vec3::new(2.5, 0.0, 4.0)), body(4, Vec3::new(2.9, 0.0, 4.0)), body(5, Vec3::Z * -1.0), body(6, Vec3::Z * 5.5), body(7, Vec3::X * 0.2)];
    assert_eq!(hit(&s, &who, 99.0), [2, 3, 7], "7 touches the caster");
    assert_eq!(hit(&Strike { grow_m: 1.0, ..s }, &who, 99.0), [2, 3, 6, 7]);
    assert_eq!(hit(&s, &who, 3.0), [7]);
}

#[test]
fn a_beam_goes_through_bodies_and_ends_at_the_wall() {
    let who = [body(2, Vec3::Z * 3.0), body(3, Vec3::Z * 6.0), body(4, Vec3::new(1.0, 0.0, 4.0)), body(5, Vec3::Z * 9.0)];
    let s = sent(Field::Beam { length_m: 12.0, radius_m: 0.2 });
    assert_eq!(hit(&s, &who, 7.0), [2, 3]);
    let out = strike(&s, &who, LOOKS, world(7.0));
    assert!((out.from.delta_f32(out.to) - Vec3::Z * 7.0).length() < 1e-4);
    assert_eq!(hit(&Strike { grow_m: 0.7, ..s }, &who, 7.0), [2, 3, 4]);
    // Right before the wall it ends at.
    assert_eq!(hit(&s, &who, 6.3), [2, 3]);
}

#[test]
fn a_point_is_the_first_body_the_wall_or_the_ground_under_the_end() {
    let s = sent(Field::AtPoint { range_m: 10.0, radius_m: 2.0 });
    let first = [body(2, Vec3::Z * 5.0), body(3, Vec3::new(1.5, 0.0, 5.0)), body(4, Vec3::Z * 9.0)];
    assert_eq!(hit(&s, &first, 99.0), [2, 3]);
    let beside = [body(2, Vec3::new(1.5, 0.0, 6.0)), body(3, Vec3::new(1.5, 0.0, 8.0))];
    assert_eq!(hit(&s, &beside, 7.0), [2], "on the wall, on this side of it");
    let out = strike(&s, &[], LOOKS, world(99.0));
    assert!((WorldPos::ORIGIN.delta_f32(out.from) - Vec3::Z * 10.0).length() < 1e-3, "on the floor");
    // Over the heads: the owner in it is struck when they are not spared.
    let down = Strike { dir: Vec3::new(0.0, -1.0, 1.0).normalize(), spares_owner: false, ..s };
    assert_eq!(hit(&down, &[body(1, Vec3::ZERO)], 99.0), [1]);
}

#[test]
fn the_cap_keeps_the_nearest_and_a_dodge_is_spared() {
    let mut who = [body(2, Vec3::Z * 4.0), body(3, Vec3::Z * 2.0), body(4, Vec3::Z * 3.0)];
    let s = sent(Field::Beam { length_m: 12.0, radius_m: 0.2 });
    let capped = |who: &[Target]| ids(who, &strike(&s, who, Looks { max: 2, ..LOOKS }, world(99.0)));
    assert_eq!(capped(&who), [3, 4]);
    who[1].evading = true;
    assert_eq!(capped(&who), [2, 4]);
}

#[test]
fn the_balls_lie_in_the_shape_up_to_the_wall() {
    let beam = Strike { grow_m: 0.5, ..sent(Field::Beam { length_m: 12.0, radius_m: 0.5 }) };
    let row = balls(&beam, &strike(&beam, &[], LOOKS, world(6.0)), 2.0);
    assert_eq!(row.len(), 3);
    assert!(row.iter().all(|(_, r)| (r - 1.0).abs() < 1e-6));
    assert!((at(Vec3::Y).delta_f32(row[2].0) - Vec3::Z * 6.0).length() < 1e-4);
    let cone = sent(Field::Cone { angle_deg: 60.0, length_m: 4.0 });
    let row = balls(&cone, &strike(&cone, &[], LOOKS, world(99.0)), 2.0);
    assert!((row[0].1 - 1.0).abs() < 1e-4 && (row[1].1 - 2.0).abs() < 1e-4, "{row:?}");
    let round = sent(Field::Around { radius_m: 3.0 });
    assert_eq!(balls(&round, &strike(&round, &[], LOOKS, world(99.0)), 2.0), [(round.from, 3.0)]);
}
