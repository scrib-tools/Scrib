//! The one change of place, turn and size along three axes that carries many points best.

use glam::{Mat3, Vec3};

#[derive(Clone, Copy, Debug)]
pub(super) struct Affine {
    turn: Mat3,
    from: Vec3,
    to: Vec3,
}

impl Affine {
    /// Least squares over pairs of before and after. A flat piece keeps its thickness.
    #[allow(clippy::cast_precision_loss)]
    pub fn fit(pairs: impl Iterator<Item = (Vec3, Vec3)> + Clone) -> Self {
        let count = pairs.clone().count().max(1) as f32;
        let (from, to) = pairs.clone().fold((Vec3::ZERO, Vec3::ZERO), |(a, b), (p, q)| (a + p, b + q));
        let (from, to) = (from / count, to / count);
        let (mut spread, mut moved) = (Mat3::ZERO, Mat3::ZERO);
        for (p, q) in pairs {
            let (p, change) = (p - from, (q - to) - (p - from));
            spread += outer(p, p);
            moved += outer(change, p);
        }
        // What the points say nothing about (across a flat plate) does not change.
        let size = (spread.x_axis.x + spread.y_axis.y + spread.z_axis.z).max(f32::MIN_POSITIVE);
        let spread = spread + Mat3::from_diagonal(Vec3::splat(size * 1e-4));
        Self { turn: Mat3::IDENTITY + moved * spread.inverse(), from, to }
    }

    pub fn point(&self, p: Vec3) -> Vec3 {
        self.to + self.turn * (p - self.from)
    }
}

/// `a` times the row `b`.
fn outer(a: Vec3, b: Vec3) -> Mat3 {
    Mat3::from_cols(a * b.x, a * b.y, a * b.z)
}
