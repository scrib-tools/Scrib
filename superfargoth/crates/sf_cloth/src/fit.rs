//! Cloth space for a piece of a model ([`fit`]): which flat sheet its vertices lie on, and where on it each of them is.

use glam::{DMat3, DVec3, Vec3};

/// The flat sheet a piece of a model lies on, in the model's own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClothFit {
    /// The upper left corner seen from the front, (0, 0) in cloth space.
    pub corner: Vec3,
    /// Unit axes: along the width, along the drop, out of the front.
    pub across: Vec3,
    pub down: Vec3,
    pub normal: Vec3,
    /// Width and drop, in the model's units.
    pub size: (f32, f32),
    /// The farthest a vertex is off the sheet.
    pub off: f32,
}

impl ClothFit {
    /// The sheet of a made mesh ([`crate::ClothMesh`]).
    #[must_use]
    pub fn made(size_m: (f32, f32)) -> Self {
        Self { corner: Vec3::ZERO, across: Vec3::X, down: Vec3::NEG_Y, normal: Vec3::Z, size: size_m, off: 0.0 }
    }

    /// The same sheet seen from behind: left is right.
    #[must_use]
    pub fn turned(self) -> Self {
        Self { corner: self.corner + self.across * self.size.0, across: -self.across, normal: -self.normal, ..self }
    }

    /// A point of the model in cloth space (`u`, `v`, distance off the sheet).
    #[must_use]
    pub fn place(&self, point: Vec3) -> [f32; 3] {
        let d = point - self.corner;
        [d.dot(self.across) / self.size.0, d.dot(self.down) / self.size.1, d.dot(self.normal)]
    }
}

/// The farthest off its sheet a vertex may be, as a share of the shorter side: more is no sheet.
const THICKEST: f64 = 0.5; // tunables: const (a check: told from a solid thing)

/// Fits a flat sheet through `positions`, and gives each its place in cloth space (`u`, `v`, distance off the sheet towards the
/// front). `top` points roughly to the side that is the cloth's top, `front` roughly to where its front looks; both in the model's
/// space, so the record's `held` side means the same as on a made mesh; up to about 45° off will do. A cloth that isn't roughly flat and rectangular as modelled
/// is not for this: what is curved comes out as distance off the sheet and moves along with it.
pub fn fit(positions: &[[f32; 3]], top: Vec3, front: Vec3) -> Result<(ClothFit, Vec<[f32; 3]>), String> {
    let points: Vec<DVec3> = positions.iter().map(|p| Vec3::from(*p).as_dvec3()).collect();
    if points.len() < 3 || points.iter().any(|p| !p.is_finite()) {
        return Err(format!("{} vertices, or some that are no numbers: no cloth", points.len()));
    }
    #[expect(clippy::cast_precision_loss, reason = "a count")]
    let share = 1.0 / points.len() as f64;
    let middle = points.iter().sum::<DVec3>() * share;
    let mut spread = DMat3::ZERO;
    for d in points.iter().map(|p| *p - middle) {
        spread += DMat3::from_cols(d * d.x, d * d.y, d * d.z) * share;
    }
    // The direction it is thinnest in: inverse iteration, which goes there by the ratio of the spreads at each step.
    let size2 = spread.x_axis.x + spread.y_axis.y + spread.z_axis.z;
    let inverse = (spread + DMat3::from_diagonal(DVec3::splat(size2.max(1e-12) * 1e-6))).inverse();
    let mut normal = (front.as_dvec3().normalize_or_zero() + DVec3::new(0.013, 0.017, 0.019)).normalize_or(DVec3::Z);
    for _ in 0..32 {
        normal = (inverse * normal).normalize_or(normal);
    }
    let front = front.as_dvec3();
    if normal.dot(front).abs() < 1e-3 * front.length() || front == DVec3::ZERO {
        return Err("the front given lies along the cloth, so it can't be told which side is which".into());
    }
    normal *= normal.dot(front).signum();
    let top = top.as_dvec3().normalize_or_zero();
    let up = top - normal * top.dot(normal);
    if up.length() < 0.1 {
        return Err("the top given points out of the cloth, not along it".into());
    }
    // The smallest rectangle around it, turned to the quarter in which its top lies nearest to the one given.
    let up = up.normalize();
    let aside = normal.cross(up);
    let around = |degrees: f64| {
        let (sin, cos) = degrees.to_radians().sin_cos();
        let down = -(up * cos + aside * sin);
        let across = normal.cross(down);
        let (mut min, mut max) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for d in points.iter().map(|p| *p - middle) {
            let at = DVec3::new(d.dot(across), d.dot(down), d.dot(normal));
            (min, max) = (min.min(at), max.max(at));
        }
        (across, down, min, max)
    };
    let mut best = (0.0, f64::INFINITY);
    for (from, step) in [(0.0, 1.0), (0.0, 0.02)] {
        let from = from + best.0;
        for i in -50..=50 {
            let degrees = from + f64::from(i) * step;
            let (.., min, max) = around(degrees);
            let area = (max.x - min.x) * (max.y - min.y);
            // Of two as small, the one turned less.
            if area < best.1 * (1.0 - 1e-6) || (area <= best.1 * (1.0 + 1e-6) && degrees.abs() < f64::abs(best.0)) {
                best = (degrees, area);
            }
        }
    }
    let (across, down, min, max) = around(best.0);
    let size = max - min;
    let off = max.z.max(-min.z);
    if size.x.min(size.y) < 1e-6 || off > THICKEST * size.x.min(size.y) {
        return Err(format!("{:.3} by {:.3} and {:.3} thick: no sheet", size.x, size.y, size.z));
    }
    let corner = middle + across * min.x + down * min.y;
    let cloth = points
        .iter()
        .map(|p| {
            let d = *p - corner;
            DVec3::new(d.dot(across) / size.x, d.dot(down) / size.y, d.dot(normal)).as_vec3().to_array()
        })
        .collect();
    #[expect(clippy::cast_possible_truncation, reason = "a model's size")]
    let sheet = ClothFit {
        corner: corner.as_vec3(),
        across: across.as_vec3(),
        down: down.as_vec3(),
        normal: normal.as_vec3(),
        size: (size.x as f32, size.y as f32),
        off: off as f32,
    };
    Ok((sheet, cloth))
}
