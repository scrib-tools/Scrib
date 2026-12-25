//! Made-up pieces of a body hung in a level (spec `docs/specs/test-levels.md`, "Part 2", `body_parts`), to see skin, eyes and hair answer to
//! light without a person. The looks are the host's; their names are opaque here. Unlike an object's the surfaces are smooth.

use std::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

use crate::MeshData;

/// One piece at one place.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyPartPlace {
    pub form: BodyForm,
    /// The host's name of the look.
    pub look: String,
    /// Its middle.
    pub at: Vec3,
    /// Degrees about +y; at 0 an eye looks to +z and a disc faces it.
    #[serde(default)]
    pub yaw: f32,
    /// sRGB, under the look; an eye's look has its own colours.
    #[serde(default = "white")]
    pub color: Vec3,
}

// tunables: const (format default; the level file sets its own)
fn white() -> Vec3 {
    Vec3::ONE
}

/// Metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BodyForm {
    /// `v` runs from the top down, so hair falls from its crown.
    Ball { radius: f32 },
    /// An eyeball with its clear bulge at the front; the texture's middle is the front, one step of it 3.62 radii, as on the ready-made human.
    Eye { radius: f32 },
    /// A hanging strand with round ends, `v` along it.
    Lock { radius: f32, length: f32 },
    /// A thin round leaf, such as an ear: `thick` in its middle.
    Disc { radius: f32, thick: f32 },
}

// tunables: const (smoothness of a test mesh)
const ROWS: u16 = 48;
const AROUND: u16 = 64;

/// Of an eye's radius: one step of its texture, how far the bulge stands out, and how wide it is. The real model's eye, 43.4 mm for one step
/// on a ball of 12 mm (`docs/research/realdata/5-human-model.md`). // tunables: const (measured shape)
const EYE_STEP: f32 = 3.62;
const EYE_BULGE: f32 = 0.146;
const EYE_BULGE_WIDE: f32 = 0.5;

impl BodyPartPlace {
    pub(crate) fn problem(&self) -> Option<String> {
        let above = |v: f32| v.is_finite() && v > 0.0;
        let sizes = match self.form {
            BodyForm::Ball { radius } | BodyForm::Eye { radius } => above(radius),
            BodyForm::Lock { radius, length } => above(radius) && above(length) && length >= 2.0 * radius,
            BodyForm::Disc { radius, thick } => above(radius) && above(thick),
        };
        if self.look.trim().is_empty() {
            Some("body part: empty look".into())
        } else if !(self.at.is_finite() && self.yaw.is_finite() && self.color.is_finite()) {
            Some(format!("body part {:?}: place, yaw or colour not finite", self.look))
        } else if !sizes {
            Some(format!("body part {:?}: sizes must be > 0, a lock at least as long as wide", self.look))
        } else {
            None
        }
    }
}

impl BodyForm {
    /// Smooth, about its middle.
    #[must_use]
    pub fn mesh(&self) -> MeshData {
        let share = |i: u16| f32::from(i) / f32::from(ROWS);
        // From the top down: distance from the axis, place along it.
        let ball = |r: f32, high: f32| (0..=ROWS).map(move |i| Vec2::new(r * (PI * share(i)).sin(), high * (PI * share(i)).cos()));
        match *self {
            Self::Ball { radius } => turned(&ball(radius, radius).collect::<Vec<_>>(), false, None),
            Self::Disc { radius, thick } => turned(&ball(radius, 0.5 * thick).collect::<Vec<_>>(), true, None),
            Self::Lock { radius, length } => {
                let straight = 0.5 * length - radius;
                let profile: Vec<Vec2> = ball(radius, radius).enumerate().map(|(i, p)| p + Vec2::Y * if i <= usize::from(ROWS / 2) { straight } else { -straight }).collect();
                turned(&profile, false, None)
            }
            Self::Eye { radius } => {
                let out = |p: Vec2| (1.0 - (p.x / (EYE_BULGE_WIDE * radius)).powi(2)).max(0.0).powi(2);
                let profile: Vec<Vec2> = ball(radius, radius).map(|p| if p.y > 0.0 { p + Vec2::Y * EYE_BULGE * radius * out(p) } else { p }).collect();
                turned(&profile, true, Some(PI / EYE_STEP))
            }
        }
    }
}

/// `profile` turned round the axis, +y or `forward` +z. The texture goes around and along, or with `flat` out from its middle, so far to the
/// last row.
fn turned(profile: &[Vec2], forward: bool, flat: Option<f32>) -> MeshData {
    let mut mesh = MeshData::default();
    let last = profile.len() - 1;
    let place = |v: Vec3| if forward { Vec3::new(v.x, -v.z, v.y) } else { v };
    let length: f32 = profile.windows(2).map(|p| p[0].distance(p[1])).sum();
    let mut along = 0.0;
    for (i, p) in profile.iter().enumerate() {
        // Beyond an end the profile comes back on the other side of the axis.
        let mirrored = |p: Vec2| Vec2::new(-p.x, p.y);
        let before = if i == 0 { mirrored(profile[1]) } else { profile[i - 1] };
        let after = if i == last { mirrored(profile[last - 1]) } else { profile[i + 1] };
        let normal = Vec2::new(before.y - after.y, after.x - before.x).normalize_or(Vec2::Y);
        if i > 0 {
            along += p.distance(profile[i - 1]);
        }
        let v = along / length;
        for j in 0..=AROUND {
            let share = f32::from(j) / f32::from(AROUND);
            let (sin, cos) = (share * TAU).sin_cos();
            mesh.positions.push(place(Vec3::new(p.x * cos, p.y, -p.x * sin)).to_array());
            mesh.normals.push(place(Vec3::new(normal.x * cos, normal.y, -normal.x * sin)).to_array());
            mesh.uvs.push(match flat {
                // Of `place`: x is `cos`, y is `sin`.
                Some(far) => {
                    #[allow(clippy::cast_precision_loss)] // a few dozen rows
                    let out = far * i as f32 / last as f32;
                    [0.5 + out * cos, 0.5 + out * sin]
                }
                None => [share, v],
            });
        }
    }
    let row = u32::from(AROUND) + 1;
    for i in 0..u32::try_from(last).expect("a few dozen rows") {
        for j in 0..u32::from(AROUND) {
            let a = i * row + j;
            mesh.indices.extend([a, a + row, a + row + 1, a, a + row + 1, a + 1]);
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_form_is_closed_smooth_and_faces_outward() {
        let forms = [BodyForm::Ball { radius: 0.1 }, BodyForm::Eye { radius: 0.012 }, BodyForm::Lock { radius: 0.03, length: 0.4 }, BodyForm::Disc { radius: 0.03, thick: 0.004 }];
        for form in forms {
            let mesh = form.mesh();
            let at = |i: u32| Vec3::from_array(mesh.positions[i as usize]);
            let mut volume = 0.0;
            for t in mesh.triangles() {
                let [a, b, c] = t.map(at);
                let face = (b - a).cross(c - a);
                volume += a.dot(b.cross(c)) / 6.0;
                // The poles' rows have triangles without a surface.
                if face.length() > 1e-9 {
                    let outward: Vec3 = t.iter().map(|&i| Vec3::from_array(mesh.normals[i as usize])).sum();
                    assert!(face.dot(outward) > 0.0, "{form:?}: inside out at {a}");
                }
            }
            assert!(mesh.normals.iter().all(|n| (Vec3::from_array(*n).length() - 1.0).abs() < 1e-3), "{form:?}");
            let (lo, hi) = mesh.bounds();
            let size = hi - lo;
            assert!(volume > 0.4 * size.x * size.y * size.z && volume < size.x * size.y * size.z, "{form:?}: {volume}");
        }
    }

    /// The front of the eye is the texture's middle, and the rim of the iris lies as far behind it as on the real model.
    #[test]
    fn an_eye_is_the_real_models() {
        let m = BodyForm::Eye { radius: 12.0 }.mesh();
        let front = m.positions.iter().zip(&m.uvs).max_by(|a, b| a.0[2].total_cmp(&b.0[2])).unwrap();
        assert!((front.1[0] - 0.5).abs() < 1e-4 && (front.1[1] - 0.5).abs() < 1e-4);
        let out = |uv: &[f32; 2]| Vec2::new(uv[0] - 0.5, uv[1] - 0.5).length();
        let rim = m.positions.iter().zip(&m.uvs).min_by(|a, b| (out(a.1) - 0.122).abs().total_cmp(&(out(b.1) - 0.122).abs())).unwrap();
        let (r, behind) = (Vec2::new(rim.0[0], rim.0[1]).length(), front.0[2] - rim.0[2]);
        assert!((r - 5.23).abs() < 0.4 && (behind - 2.95).abs() < 0.4, "radius {r}, {behind} behind the front");
        // `u` grows with x and `v` with y, on both sides of the ball.
        for (p, uv) in m.positions.iter().zip(&m.uvs) {
            assert!(p[0] * (uv[0] - 0.5) > -1e-3 && p[1] * (uv[1] - 0.5) > -1e-3);
        }
    }
}
