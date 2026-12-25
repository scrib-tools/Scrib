//! How long a knocked-down body lies, and which way up fits how it lies (knockdown.md "Design").

use std::f32::consts::PI;

use glam::{Quat, Vec3};

/// How long a body lies once it has come to rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DownTime {
    /// After the lightest fall, s.
    pub least: f32,
    /// More for each 100 N s of the blow, s.
    pub per_100: f32,
    /// Never longer than this, s.
    pub most: f32,
    /// Share by which one body differs from the next.
    pub variation: f32,
}

impl DownTime {
    /// Seconds down after a blow of `impulse` N s; the same `seed` always gives the same.
    #[must_use]
    pub fn secs(&self, impulse: f32, seed: u64) -> f32 {
        let secs = (self.least + self.per_100 * impulse.max(0.0) / 100.0).min(self.most).max(0.0);
        // The top bits of a multiplied seed: neighbouring entities differ.
        let top = u16::try_from(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 48).unwrap_or_default();
        let share = f32::from(top) / f32::from(u16::MAX);
        secs * (1.0 + self.variation * (2.0 * share - 1.0)).max(0.0)
    }
}

/// World up in the body's own frame: how it lies, whatever way it heads.
#[must_use]
pub fn tilt(rotation: Quat) -> Vec3 {
    rotation.inverse() * Vec3::Y
}

/// The way up whose first pose (`ways`: the root body's rotation in it) lies most like `body`, and the angle left, rad.
/// The first way wins when it is within `first_margin` rad of the nearest. `None`: no ways.
#[must_use]
pub fn nearest_way(body: Quat, ways: impl IntoIterator<Item = Quat>, first_margin: f32) -> Option<(usize, f32)> {
    let up = tilt(body);
    let angles: Vec<f32> = ways.into_iter().map(|w| tilt(w).angle_between(up)).collect();
    let nearest = angles.iter().copied().enumerate().min_by(|a, b| a.1.total_cmp(&b.1))?;
    Some(if angles[0] <= nearest.1 + first_margin { (0, angles[0]) } else { nearest })
}

/// Whether half a turn about its spine (the body's long axis in its own frame) brings `body` nearer to `way`.
#[must_use]
pub fn rolls_over(body: Quat, way: Quat, spine: Vec3) -> bool {
    let turned = body * Quat::from_axis_angle(spine.try_normalize().unwrap_or(Vec3::Y), PI);
    tilt(turned).angle_between(tilt(way)) < tilt(body).angle_between(tilt(way))
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::*;

    /// A body with its spine along Y and its face to +Z, laid on its back, face or side, heading `yaw`.
    fn lying(roll: f32, yaw: f32) -> Quat {
        Quat::from_rotation_y(yaw) * Quat::from_rotation_x(-FRAC_PI_2) * Quat::from_rotation_y(roll)
    }

    #[test]
    fn a_body_gets_up_from_the_side_it_lies_on() {
        let ways = [lying(0.0, 0.0), lying(PI, 0.0), lying(FRAC_PI_2, 0.0), lying(-FRAC_PI_2, 0.0)];
        for (i, roll) in [0.0, PI, FRAC_PI_2, -FRAC_PI_2].into_iter().enumerate() {
            for yaw in [0.0, 1.0, 3.0, -2.0] {
                let (way, left) = nearest_way(lying(roll + 0.2, yaw), ways, 0.0).unwrap();
                assert_eq!(way, i, "roll {roll}, heading {yaw}");
                assert!((left - 0.2).abs() < 1e-3);
            }
        }
        assert_eq!(nearest_way(Quat::IDENTITY, [], 0.0), None);
    }

    #[test]
    fn the_first_way_wins_only_within_its_margin() {
        let ways = [lying(0.0, 0.0), lying(1.0, 0.0)];
        assert_eq!(nearest_way(lying(0.6, 0.0), ways, 0.3).unwrap().0, 0);
        assert_eq!(nearest_way(lying(0.6, 0.0), ways, 0.1).unwrap().0, 1);
    }

    #[test]
    fn nobody_is_rolled_over_who_lies_right() {
        let (back, face) = (lying(0.0, 0.0), lying(PI, 0.7));
        assert!(rolls_over(face, back, Vec3::Y));
        assert!(!rolls_over(face, lying(PI, 0.0), Vec3::Y));
        assert!(!rolls_over(lying(0.3, 2.0), back, Vec3::Y));
    }

    #[test]
    fn a_harder_blow_keeps_a_body_down_longer_up_to_the_most() {
        let t = DownTime { least: 0.4, per_100: 0.6, most: 3.0, variation: 0.0 };
        assert!((t.secs(0.0, 1) - 0.4).abs() < 1e-6);
        assert!((t.secs(200.0, 1) - 1.6).abs() < 1e-6);
        assert!((t.secs(9000.0, 1) - 3.0).abs() < 1e-6);
        let v = DownTime { variation: 0.2, ..t };
        let all: Vec<f32> = (0..50).map(|s| v.secs(200.0, s)).collect();
        assert!(all.iter().all(|s| (1.28..=1.92).contains(s)), "{all:?}");
        assert!(all.iter().any(|s| *s < 1.5) && all.iter().any(|s| *s > 1.7), "a crowd doesn't rise as one: {all:?}");
    }
}
