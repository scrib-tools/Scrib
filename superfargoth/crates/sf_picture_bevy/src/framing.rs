//! Where a model stands so that it fills the picture. The camera never moves: it looks along -Z, upright, and the
//! model is turned, scaled to radius 1 and set in front of it. So the lights keep their place in the picture whatever
//! the view, and a ring and a tower are drawn with the same numbers.

use bevy_math::{Affine3A, EulerRot, Quat, Vec3};

use crate::view::Shot;

/// Free depth between the camera's near plane and the model, in model radii.
const NEAR_GAP: f32 = 0.05; // tunables: const (geometry: keeps the camera out of a model seen end on)

/// A model's place in front of the camera (at the origin, looking along -Z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Framing {
    /// Model space to camera space: turned, scaled, moved.
    pub model: Affine3A,
    pub near: f32,
    pub far: f32,
}

/// Frames the model whose bounds' corners are `points`. `None` when they enclose nothing (no point, one point, or a
/// value that is not a number).
///
/// Per axis, with `k` the half width of the usable picture at distance 1, a point `(x, z)` fits when
/// `|x - c| <= k (d - z)`: so `d + c/k >= max(x/k + z)` and `d - c/k >= max(z - x/k)`. The smallest `d` is the mean of
/// the two. The axis that needs the larger `d` decides it; then each axis is centred for itself.
pub(crate) fn frame(points: &[Vec3], shot: &Shot) -> Option<Framing> {
    let turn = Quat::from_euler(EulerRot::ZXY, shot.roll_deg.to_radians(), shot.pitch_deg.to_radians(), shot.yaw_deg.to_radians());
    let turned: Vec<Vec3> = points.iter().map(|p| turn * *p).collect();
    let (min, max) = turned.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let centre = (min + max) / 2.0;
    let radius = turned.iter().map(|p| p.distance(centre)).fold(0.0, f32::max);
    if !(radius.is_finite() && radius > 0.0 && centre.is_finite()) {
        return None;
    }
    let half = (shot.fov_deg.to_radians() / 2.0).tan() * (1.0 - 2.0 * shot.margin);
    #[allow(clippy::cast_precision_loss)] // picture sizes are far below 2^23
    let k = [half * shot.size.x as f32 / shot.size.y as f32, half];
    let (mut right, mut left) = ([f32::NEG_INFINITY; 2], [f32::NEG_INFINITY; 2]);
    let (mut nearest, mut farthest) = (f32::NEG_INFINITY, f32::INFINITY);
    for p in &turned {
        let p = (*p - centre) / radius;
        for (axis, v) in [p.x, p.y].into_iter().enumerate() {
            right[axis] = right[axis].max(v / k[axis] + p.z);
            left[axis] = left[axis].max(p.z - v / k[axis]);
        }
        nearest = nearest.max(p.z);
        farthest = farthest.min(p.z);
    }
    let distance = f32::max(f32::midpoint(right[0], left[0]), f32::midpoint(right[1], left[1])).max(nearest + NEAR_GAP);
    let flat: Vec<Vec3> = turned.iter().map(|p| (*p - centre) / radius).collect();
    let offset = -centre / radius - Vec3::new(middle(&flat, 0, distance), middle(&flat, 1, distance), distance);
    Some(Framing {
        model: Affine3A::from_scale_rotation_translation(Vec3::splat(radius.recip()), turn, offset),
        near: (distance - nearest) / 2.0,
        far: distance - farthest + 1.0,
    })
}

/// Where the camera aims along `axis` so that what it sees of `points` from `distance` reaches equally far to both
/// sides. Perspective makes near points count more, so it is not the middle of the bounds; found by halving.
fn middle(points: &[Vec3], axis: usize, distance: f32) -> f32 {
    let (mut low, mut high) = (-1.0f32, 1.0f32);
    for _ in 0..24 {
        let aim = f32::midpoint(low, high);
        let (least, most) = points
            .iter()
            .map(|p| (p[axis] - aim) / (distance - p.z))
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
        if least + most > 0.0 { low = aim } else { high = aim }
    }
    f32::midpoint(low, high)
}

#[cfg(test)]
mod tests {
    use bevy_math::{UVec2, Vec2};

    use super::*;

    /// A 90 degree lens with no margin: the picture's half width is 1 at distance 1.
    fn shot(yaw: f32, pitch: f32, roll: f32) -> Shot {
        Shot { yaw_deg: yaw, pitch_deg: pitch, roll_deg: roll, margin: 0.0, fov_deg: 90.0, size: UVec2::splat(64), ..Shot::test() }
    }

    fn corners(half: Vec3) -> Vec<Vec3> {
        (0..8).map(|i| Vec3::new([-1.0, 1.0][i & 1], [-1.0, 1.0][(i >> 1) & 1], [-1.0, 1.0][(i >> 2) & 1]) * half).collect()
    }

    /// The model's box in the picture, -1 to 1 from edge to edge, and the distance of its middle.
    fn pictured(points: &[Vec3], shot: &Shot) -> (Vec2, Vec2, f32) {
        let f = frame(points, shot).expect("framed");
        let t = (shot.fov_deg.to_radians() / 2.0).tan();
        let on = |p: &Vec3| {
            let p = f.model.transform_point3(*p);
            assert!(-p.z > f.near && -p.z < f.far, "{p} outside {}..{}", f.near, f.far);
            Vec2::new(p.x, p.y) / (-p.z * t)
        };
        let (lo, hi) = points.iter().map(on).fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)));
        (lo, hi, -f.model.transform_point3(Vec3::ZERO).z)
    }

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 1.0e-5, "{a} is not {b}");
    }

    #[test]
    fn a_long_thin_model_fills_the_width_and_with_roll_the_diagonal() {
        let rod = corners(Vec3::new(1.0, 0.0, 0.0));
        let (lo, hi, distance) = pictured(&rod, &shot(0.0, 0.0, 0.0));
        near(lo.x, -1.0);
        near(hi.x, 1.0);
        near(lo.y, 0.0);
        near(hi.y, 0.0);
        near(distance, 1.0);
        // Rolled by 45 degrees it reaches corner to corner, and the camera comes closer by the root of two.
        let (lo, hi, distance) = pictured(&rod, &shot(0.0, 0.0, 45.0));
        near(lo.x, -1.0);
        near(lo.y, -1.0);
        near(hi.x, 1.0);
        near(hi.y, 1.0);
        near(distance, 0.5_f32.sqrt());
        // Counter-clockwise: its right end goes up.
        let f = frame(&rod, &shot(0.0, 0.0, 45.0)).expect("framed");
        assert!(f.model.transform_point3(Vec3::X).y > 0.5);
    }

    #[test]
    fn a_flat_model_seen_from_above_fills_the_larger_side_and_stays_centred() {
        let plate = corners(Vec3::new(1.0, 0.0, 1.0));
        // From straight above: a square, its half side root of a half of its radius.
        let (lo, hi, distance) = pictured(&plate, &shot(0.0, 90.0, 0.0));
        near(lo.x, -1.0);
        near(lo.y, -1.0);
        near(hi.x, 1.0);
        near(hi.y, 1.0);
        near(distance, 0.5_f32.sqrt());
        // From 30 degrees up: the near edge decides the width, and the height is centred for itself.
        let (lo, hi, distance) = pictured(&plate, &shot(0.0, 30.0, 0.0));
        near(lo.x, -1.0);
        near(hi.x, 1.0);
        near(lo.y, -hi.y);
        near(distance, 0.5_f32.sqrt() * (1.0 + 30.0_f32.to_radians().cos()));
        // Rolled, it is as centred as before.
        let (lo, hi, _) = pictured(&plate, &shot(0.0, 30.0, 30.0));
        near(lo.x, -hi.x);
        near(lo.y, -hi.y);
        near(hi.x.max(hi.y), 1.0);
    }

    #[test]
    fn a_tiny_model_is_framed_as_a_huge_one_with_the_same_numbers() {
        let cube = |half: f32| corners(Vec3::splat(half));
        for s in [shot(0.0, 0.0, 0.0), shot(0.0, 0.0, 20.0)] {
            let tiny = pictured(&cube(0.001), &s);
            let huge = pictured(&cube(1000.0), &s);
            near(tiny.0.x, huge.0.x);
            near(tiny.1.y, huge.1.y);
            near(tiny.2, huge.2);
            near(tiny.1.x, 1.0);
        }
        // Half side 1/root 3, seen from the front: the near face decides.
        near(pictured(&cube(0.001), &shot(0.0, 0.0, 0.0)).2, 2.0 / 3.0_f32.sqrt());
    }

    #[test]
    fn the_margin_stays_free_and_a_wide_picture_is_filled_by_its_own_sides() {
        let off = |p: &Vec3| *p + Vec3::new(7.0, -3.0, 2.0);
        let cube: Vec<Vec3> = corners(Vec3::ONE).iter().map(off).collect();
        let (lo, hi, _) = pictured(&cube, &Shot { margin: 0.1, fov_deg: 20.0, ..shot(35.0, 25.0, 0.0) });
        near(f32::max(hi.x, hi.y), 0.8);
        near(lo.x, -hi.x);
        near(lo.y, -hi.y);
        // Twice as wide as high: x in units of the half height runs to 2.
        let (lo, hi, _) = pictured(&corners(Vec3::new(2.0, 1.0, 0.0)), &Shot { size: UVec2::new(128, 64), ..shot(0.0, 0.0, 0.0) });
        near(lo.x, -2.0);
        near(hi.y, 1.0);
    }

    #[test]
    fn nothing_to_see_is_no_framing() {
        assert_eq!(frame(&[], &shot(0.0, 0.0, 0.0)), None);
        assert_eq!(frame(&[Vec3::ONE; 8], &shot(0.0, 0.0, 0.0)), None);
        assert_eq!(frame(&[Vec3::ZERO, Vec3::NAN], &shot(0.0, 0.0, 0.0)), None);
        // A rod seen end on has no width: the camera still stays outside it.
        let rod = corners(Vec3::new(0.0, 0.0, 1.0));
        let f = frame(&rod, &shot(0.0, 0.0, 0.0)).expect("framed");
        assert!(f.near > 0.0);
    }
}
