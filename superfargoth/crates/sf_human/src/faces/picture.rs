//! Draws a head from a few sides on the processor: for a detector, for clicking points by hand, for the page. No light, no camera
//! distance: a pixel stands for one line through the head, so a point seen in a view has its place on the mesh.

use glam::{Quat, Vec2, Vec3};

use super::old::{Solid, bounds};
use super::{OldHead, ViewRule};

/// A drawn picture: red, green, blue (sRGB), rows from the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shot {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// How a view looks at a head: always the whole of it, a little air around.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Eye {
    turn: Quat,
    middle: Vec3,
    /// Pixels for each unit of the mesh.
    scale: f32,
    pub pixels: u32,
}

/// What a pixel shows.
pub(crate) type Seen = Option<(usize, Vec3)>;

impl Eye {
    #[expect(clippy::cast_precision_loss, reason = "a picture's size")]
    pub fn new(points: impl Iterator<Item = Vec3>, turn: f32, pixels: u32) -> Self {
        // tunables: const (the frame around a drawn head; both the drawing and the way back use it)
        const AIR: f32 = 1.15;
        let (low, high) = bounds(points);
        let size = (high - low).length().max(f32::MIN_POSITIVE);
        Self { turn: Quat::from_rotation_y(turn.to_radians()), middle: (low + high) / 2.0, scale: pixels as f32 / (size * AIR), pixels }
    }

    /// Right, down (pixels) and towards the eye.
    #[expect(clippy::cast_precision_loss, reason = "a picture's size")]
    fn project(&self, p: Vec3) -> Vec3 {
        let p = self.turn * (p - self.middle) * self.scale;
        let half = self.pixels as f32 / 2.0;
        Vec3::new(half + p.x, half - p.y, p.z)
    }

    /// The nearest triangle in each pixel, with shares of its corners.
    #[expect(clippy::many_single_char_names, reason = "a triangle")]
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss, reason = "clamped to the picture")]
    pub fn draw(&self, corners: &[Vec3], triangles: &[[usize; 3]]) -> Vec<Seen> {
        let size = self.pixels as usize;
        let mut depth = vec![f32::MIN; size * size];
        let mut out = vec![None; size * size];
        let flat: Vec<Vec3> = corners.iter().map(|&p| self.project(p)).collect();
        for (i, t) in triangles.iter().enumerate() {
            let p = t.map(|c| flat[c]);
            let [a, b, c] = p.map(Vec3::truncate);
            let whole = (b - a).perp_dot(c - a);
            // Down is positive here, so what faces the eye turns the other way.
            if whole >= 0.0 {
                continue;
            }
            let low = a.min(b).min(c).floor().max(Vec2::ZERO);
            let high = a.max(b).max(c).ceil().min(Vec2::splat(size as f32));
            for y in low.y as usize..high.y as usize {
                for x in low.x as usize..high.x as usize {
                    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let s = Vec3::new((b - at).perp_dot(c - at), (c - at).perp_dot(a - at), (a - at).perp_dot(b - at)) / whole;
                    let z = p[0].z * s.x + p[1].z * s.y + p[2].z * s.z;
                    if s.min_element() >= 0.0 && z > depth[y * size + x] {
                        depth[y * size + x] = z;
                        out[y * size + x] = Some((i, s));
                    }
                }
            }
        }
        out
    }

    /// The surface in one colour for each triangle and place on it, lit by [`Self::light`].
    pub fn lit(&self, corners: &[Vec3], normals: &[Vec3], triangles: &[[usize; 3]], colour: impl Fn(usize, Vec3) -> [f32; 3]) -> Shot {
        paint(&self.draw(corners, triangles), self.pixels, |t, s| {
            let [a, b, c] = triangles[t].map(|i| normals[i]);
            let light = self.light((a * s.x + b * s.y + c * s.z).normalize_or(Vec3::Z));
            colour(t, s).map(|c| c * light)
        })
    }

    /// The light of a surface that faces somewhere: from the eye and from above.
    pub fn light(&self, normal: Vec3) -> f32 {
        // tunables: const (the lamp of a drawing for the page and the tests, not of a game)
        const LAMP: Vec3 = Vec3::new(-0.36, 0.48, 0.8);
        0.15 + 0.85 * (self.turn * normal).dot(LAMP).max(0.0)
    }
}

/// Paints what was seen: `colour` gives linear light for a pixel's triangle and shares.
pub(crate) fn paint(seen: &[Seen], pixels: u32, colour: impl Fn(usize, Vec3) -> [f32; 3]) -> Shot {
    // tunables: const (the paper behind a drawn head)
    const PAPER: [u8; 3] = [54, 54, 56];
    let rgb = seen.iter().flat_map(|s| s.map_or(PAPER, |(t, shares)| colour(t, shares).map(to_srgb))).collect();
    Shot { width: pixels, height: pixels, rgb }
}

#[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped to a byte")]
fn to_srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

/// The old head as painted, without light: what a detector gets.
#[must_use]
pub fn view(old: &OldHead, rule: &ViewRule, pixels: u32) -> Shot {
    let solid = Solid::new(old);
    painted(&solid, old, &Eye::new(solid.corners.iter().copied(), rule.turn, pixels))
}

pub(super) fn painted(solid: &Solid, old: &OldHead, eye: &Eye) -> Shot {
    // tunables: const (a head without a picture is drawn grey)
    const GREY: [f32; 3] = [0.4; 3];
    paint(&eye.draw(&solid.corners, &solid.triangles), eye.pixels, |t, s| {
        old.picture.as_ref().map_or(GREY, |p| p.linear(solid.uv(&solid.hit(t, s))))
    })
}
