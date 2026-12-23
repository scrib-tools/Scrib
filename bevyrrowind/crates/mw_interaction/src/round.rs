//! The pieces of a round thing (`round:` in a class's `pieces`, [`crate::break_class::Round`]): staves around, ends made of boards
//! and hoops about them, cut from the bounds as [`crate::debris::shell_pieces`] cuts a box (BG-526).
//!
//! - **Outline**: the polygon of `sides` corners on the ellipse the bounds' `x` and `z` give; `y` is up. Every depth below is
//!   measured inwards from its sides and mitred at its corners, so neighbours meet in a plane and no two pieces overlap.
//! - **Hoops**: the outermost layer, `count` of them at equal distances over the height, each broken into `parts` bent arcs.
//! - **Staves**: one a side, the whole height, behind the hoops.
//! - **Ends**: the bottom, and the top with `lid`: the outline inside the staves, sawn into `ends` boards along `z`.
//! - **Gaps**: `gap_m` between any two pieces, as for a box.
//!
//! The piece count is what the record asks for: `mw.interact.debris.pieces_max` trims strips, and here are none.

use glam::{Vec2, Vec3};

use crate::break_class::{PieceOf, Pieces, Round};
use crate::debris::ShellPiece;
use crate::tunables::DebrisParams;

/// An upright convex prism, part of a [`ShellPiece`].
#[derive(Clone, Debug, PartialEq)]
pub struct Prism {
    /// Its corners in plan (`x`, `z`) in order, from the piece's centre, m.
    pub plan: Vec<Vec2>,
    /// Half its height, m; the piece's centre is at half height.
    pub half_y: f32,
}

impl Prism {
    /// Its 8 or more corners: the lower ring, then the upper.
    #[must_use]
    pub fn corners(&self) -> Vec<Vec3> {
        [-self.half_y, self.half_y].iter().flat_map(|&y| self.plan.iter().map(move |p| Vec3::new(p.x, y, p.y))).collect()
    }
}

/// The outline's corner and the way inwards at each (length: how far a corner moves for a depth of 1).
struct Outline(Vec<(Vec2, Vec2)>);

impl Outline {
    // At most 32 sides: exact in f32.
    #[allow(clippy::cast_precision_loss)]
    fn new(sides: usize, half: Vec2) -> Self {
        let corner = |i: usize| half * Vec2::from_angle(std::f32::consts::TAU * (i % sides) as f32 / sides as f32);
        let inwards = |i: usize| (corner(i + 1) - corner(i)).perp().normalize_or_zero();
        Self(
            (0..sides)
                .map(|i| {
                    let (a, b) = (inwards(i + sides - 1), inwards(i));
                    let way = (a + b).normalize_or_zero();
                    (corner(i), way / way.dot(b).max(f32::EPSILON))
                })
                .collect(),
        )
    }

    fn at(&self, corner: usize, depth: f32) -> Vec2 {
        let (p, way) = self.0[corner % self.0.len()];
        p + way * depth
    }

    /// The least distance from the middle to a side.
    fn reach(&self) -> f32 {
        (0..self.0.len()).map(|i| self.at(i, 0.0).midpoint(self.at(i + 1, 0.0)).length()).fold(f32::INFINITY, f32::min)
    }

    /// Side `i` between two depths, shortened by `trim` at its two ends; `None` when nothing is left.
    fn side(&self, i: usize, depth: [f32; 2], trim: [f32; 2]) -> Option<Vec<Vec2>> {
        let [outer, inner] = depth.map(|d| (self.at(i, d), self.at(i + 1, d)));
        let along = (outer.1 - outer.0).normalize_or_zero();
        ((inner.1 - inner.0).dot(along) > trim[0] + trim[1])
            .then(|| vec![outer.0 + along * trim[0], outer.1 - along * trim[1], inner.1 - along * trim[1], inner.0 + along * trim[0]])
    }
}

/// What of the convex `plan` lies on the side of `x = at` that `keep` (1 or -1) points to.
fn sawn(plan: &[Vec2], at: f32, keep: f32) -> Vec<Vec2> {
    let mut out = Vec::with_capacity(plan.len() + 1);
    for (i, &a) in plan.iter().enumerate() {
        let b = plan[(i + 1) % plan.len()];
        let (da, db) = ((a.x - at) * keep, (b.x - at) * keep);
        if da >= 0.0 {
            out.push(a);
        }
        if da * db < 0.0 {
            out.push(a.lerp(b, da / (da - db)));
        }
    }
    out
}

fn area(plan: &[Vec2]) -> f32 {
    plan.iter().zip(plan.iter().cycle().skip(1)).map(|(a, b)| a.perp_dot(*b)).sum::<f32>().abs() * 0.5
}

/// The piece of these plans between two heights, its centre the middle of its bounds.
fn piece(plans: Vec<Vec<Vec2>>, y: [f32; 2], of: PieceOf, density: f32) -> Option<ShellPiece> {
    let plans: Vec<_> = plans.into_iter().filter(|p| p.len() > 2 && area(p) > 0.0).collect();
    let points = || plans.iter().flatten().copied();
    let (lo, hi) = (points().reduce(Vec2::min)?, points().reduce(Vec2::max)?);
    let (middle, half, half_y) = ((lo + hi) * 0.5, (hi - lo) * 0.5, (y[1] - y[0]) * 0.5);
    let mass = density * plans.iter().map(|p| area(p)).sum::<f32>() * half_y * 2.0;
    (half_y > 0.0).then(|| ShellPiece {
        half: Vec3::new(half.x, half_y, half.y),
        local: Vec3::new(middle.x, y[0] + half_y, middle.y),
        mass,
        of,
        prisms: plans.into_iter().map(|p| Prism { plan: p.into_iter().map(|c| c - middle).collect(), half_y }).collect(),
    })
}

/// The pieces of a round thing in bounds of half extents `half`: staves in order around, the boards of the bottom and the top, then
/// the hoops from below (module docs).
#[must_use]
// Counts are at most 32: exact in f32.
#[allow(clippy::cast_precision_loss)]
pub fn round_pieces(half: Vec3, cut: Pieces, round: Round, p: &DebrisParams) -> Vec<ShellPiece> {
    let half = half.abs();
    let sides = usize::from(round.sides).max(3);
    let outline = Outline::new(sides, Vec2::new(half.x, half.z));
    let m = p.material(cut.of);
    // A thing too small for its walls keeps half its reach hollow.
    let room = outline.reach() * 0.5;
    let hoop = round.hoops.map(|h| (h, p.material(h.of)));
    let hoop_m = hoop.map_or(0.0, |(_, m)| m.wall_m.min(room * 0.5));
    let outer = if hoop.is_some() { hoop_m + p.gap_m } else { 0.0 };
    let inner = (outer + m.wall_m).min(room.max(outer));
    let mut out = Vec::new();
    for i in 0..sides {
        let stave = outline.side(i, [outer, inner], [p.gap_m; 2]);
        out.extend(piece(stave.into_iter().collect(), [-half.y, half.y], cut.of, m.density_kg_m3));
    }
    let disc: Vec<Vec2> = (0..sides).map(|i| outline.at(i, inner + p.gap_m)).collect();
    let (left, right) = disc.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |(l, r), c| (l.min(c.x), r.max(c.x)));
    let board = m.wall_m.min(half.y);
    let boards = round.ends.max(1);
    let step = (right - left) / f32::from(boards);
    for y in [Some([-half.y, board - half.y]), cut.lid.then_some([half.y - board, half.y])].into_iter().flatten() {
        for k in 0..boards {
            let from = left + step * f32::from(k) + if k > 0 { p.gap_m } else { 0.0 };
            let to = left + step * f32::from(k + 1) - if k + 1 < boards { p.gap_m } else { 0.0 };
            if from < to {
                out.extend(piece(vec![sawn(&sawn(&disc, from, 1.0), to, -1.0)], y, cut.of, m.density_kg_m3));
            }
        }
    }
    let Some((h, metal)) = hoop else { return out };
    let parts = usize::from(h.parts).clamp(1, sides);
    let tall = (h.width_m * 0.5).min(half.y / f32::from(h.count.max(1)));
    for k in 0..h.count {
        let y = half.y * (2.0 * f32::from(k + 1) / f32::from(h.count + 1) - 1.0);
        for part in 0..parts {
            let (from, to) = (part * sides / parts, (part + 1) * sides / parts);
            let arc = (from..to).filter_map(|i| {
                let trim = [i == from, i + 1 == to].map(|end| if end { p.gap_m } else { 0.0 });
                outline.side(i, [0.0, hoop_m], trim)
            });
            out.extend(piece(arc.collect(), [y - tall, y + tall], h.of, metal.density_kg_m3));
        }
    }
    out
}
