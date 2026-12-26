//! Which level plane a sloping water mirrors in (`water-river-flow.md` RF-6 "Tiles and the mirror"). Screen-space planar
//! reflections ([`crate::sspr`]) know one plane a frame; a river that drops has none. It takes the level of the
//! water near the camera, most of all ahead of it, and a pixel too far from it keeps the environment's image
//! ([`mirror_share`]). Both are functions of place alone, so nothing jumps while the camera moves and no tile shows an edge.

use std::collections::BTreeMap;

use glam::{Vec2, Vec3, Vec3Swizzles};

/// How fast a place counts less with its distance: its size on the screen (1 / distance squared, less again at a glance) times the
/// square of how far an image slips for a metre of error (2 / distance).
const FADE: f64 = 5.0; // tunables: const (maths: the exponents above)
/// How a place counts by its angle to the view: ((1 + cos) / 2) to this power. Broad, so that a turn of the head slides the plane.
const VIEW: i32 = 4; // tunables: const (maths: a quarter at 65 degrees)
/// What water right behind the camera counts.
const BEHIND: f64 = 0.02; // tunables: const (maths: above nothing, so that no place's share ends at an angle)
/// A tile that could add less than this share of what is known already is not read.
const NEGLIGIBLE: f64 = 1e-5; // tunables: const (maths: times a drop of 20 m it is a fifth of a millimetre)

/// The water of one square: the mean of its places and levels, and how much there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelPoint {
    pub at: Vec3,
    /// Square metres.
    pub area: f32,
}

#[derive(Clone, Debug, PartialEq)]
struct LevelTile {
    lo: Vec3,
    hi: Vec3,
    area: f32,
    points: Vec<LevelPoint>,
}

/// The levels of one connected water, around its own origin: what its mirror plane is made from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WaterLevels {
    /// A square's side, metres.
    square: f32,
    tiles: Vec<LevelTile>,
}

impl WaterLevels {
    /// Pieces of water (place, area) gathered into squares of `square` metres, 16 x 16 a tile; levels a metre apart stay apart.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)] // whole squares
    pub fn gather(pieces: impl IntoIterator<Item = LevelPoint>, square: f32) -> Self {
        let mut squares: BTreeMap<[i32; 3], (Vec3, f32)> = BTreeMap::new();
        for p in pieces.into_iter().filter(|p| p.area > 0.0) {
            let k = [p.at.x / square, p.at.z / square, p.at.y].map(|v| v.floor() as i32);
            let (sum, area) = squares.entry(k).or_default();
            *sum += p.at * p.area;
            *area += p.area;
        }
        let mut tiles: BTreeMap<[i32; 2], Vec<LevelPoint>> = BTreeMap::new();
        for ([x, z, _], (sum, area)) in squares {
            tiles.entry([x.div_euclid(16), z.div_euclid(16)]).or_default().push(LevelPoint { at: sum / area, area });
        }
        let tiles = tiles.into_values().map(|points| LevelTile {
            lo: points.iter().fold(Vec3::MAX, |m, p| m.min(p.at)),
            hi: points.iter().fold(Vec3::MIN, |m, p| m.max(p.at)),
            area: points.iter().map(|p| p.area).sum(),
            points,
        });
        Self { square, tiles: tiles.collect() }
    }

    /// The box of all of it.
    #[must_use]
    pub fn bounds(&self) -> Option<[Vec3; 2]> {
        let edge = 0.5 * Vec3::new(self.square, 0.0, self.square);
        self.tiles.iter().map(|t| [t.lo - edge, t.hi + edge]).reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
    }

    /// A square's side, metres.
    #[must_use]
    pub fn square(&self) -> f32 {
        self.square
    }

    /// Hands `each` the places of the tiles that come within `reach` metres of `at` (from its origin), level with it.
    pub fn points_near(&self, at: Vec3, reach: f32, mut each: impl FnMut(Vec3)) {
        for t in &self.tiles {
            if at.xz().distance(at.xz().clamp(t.lo.xz(), t.hi.xz())) <= reach {
                t.points.iter().for_each(|p| each(p.at));
            }
        }
    }

    #[must_use]
    pub fn points(&self) -> usize {
        self.tiles.iter().map(|t| t.points.len()).sum()
    }
}

/// The plane a sloping water mirrors in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MirrorPlane {
    pub level: f32,
    /// From the camera to the nearest of the water below it, as [`crate::sspr::nearest_plane`] measures it.
    pub distance: f32,
}

/// The plane for a camera at `eye` looking along `forward` over `waters` (each with its origin's place); `None`: no water below it.
///
/// One mean of their levels, weighted by distance and view. The weight never ends at an edge (the eye's height, the view's rim) and is
/// as wide as its squares, so the plane goes down a slope as evenly as the camera. Past a fall it goes from the upper water to the
/// lower in a few metres of way; in between neither keeps its image ([`mirror_share`]).
#[must_use]
#[allow(clippy::cast_possible_truncation)]
pub fn mirror_plane(eye: Vec3, forward: Vec3, waters: &[(&WaterLevels, Vec3)]) -> Option<MirrorPlane> {
    let mut near: Vec<(f32, &LevelTile, Vec3, f32)> = waters
        .iter()
        .flat_map(|(w, from)| w.tiles.iter().map(move |t| (t, *from, w.square)))
        .map(|(t, from, square)| {
            let e = eye - from;
            (e.distance(e.clamp(t.lo, t.hi)), t, from, square)
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut sum, mut all, mut distance) = (0.0_f64, 0.0_f64, f32::MAX);
    for (d, tile, from, square) in near {
        let (half, soft) = (0.5 * square, f64::from(square * square));
        let most = f64::from(tile.area) * (f64::from(d * d) + soft).powf(-0.5 * FADE);
        if most < NEGLIGIBLE * all && d - half > distance {
            continue;
        }
        for p in &tile.points {
            let to = p.at + from - eye;
            if to.y < 0.0 {
                let aside = (to.xz().abs() - Vec2::splat(half)).max(Vec2::ZERO);
                distance = distance.min(aside.extend(to.y).length());
            }
            let far = f64::from(to.length_squared()) + soft;
            let ahead = (0.5 + 0.5 * f64::from(forward.dot(to)) / far.sqrt()).powi(VIEW).max(BEHIND);
            let w = f64::from(p.area) * far.powf(-0.5 * FADE) * ahead;
            sum += w * f64::from(to.y);
            all += w;
        }
    }
    // (Beside a fall the mean can lie over the eye: nothing seen keeps its image then, but a plane lies below its camera.)
    let below = (sum / all).min(-2.0 * f64::from(crate::sspr::MIN_HEIGHT));
    (distance < f32::MAX).then(|| MirrorPlane { level: (f64::from(eye.y) + below) as f32, distance })
}

/// How much of the mirror image a place `off` metres above or below the plane keeps at `distance` from the camera: all while the
/// image slips by less than `tolerance` radians, none from three times that. `water_common.wesl` has the same.
#[must_use]
pub fn mirror_share(off: f32, distance: f32, tolerance: f32) -> f32 {
    let t = ((2.0 * off.abs() / distance.max(1e-3) - tolerance) / (2.0 * tolerance)).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
#[path = "mirror_tests.rs"]
mod tests;
