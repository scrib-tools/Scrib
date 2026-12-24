//! Debris cut from a broken object's own bounds (interaction-adapter.md "Host fills" 3, `IN1d1`).
//! Vanilla ships no debris models, so, the Source engine's way (generic gibs when a model has none
//! of its own), each breakable base gets a set sized to its model: [`debris_set`] names it
//! (`mw_debris:<base>`, the id [`crate::destructible_def`] puts on the removing stage), and
//! [`shell_pieces`] cuts it. Pure; the shell (`IN1d2`) captures the bounds in model space and turns
//! each [`ShellPiece`] into a box body (`DebrisPieceDef`).
//!
//! - **Shell, not volume**: breakables are hollow. Faces in fixed order `-x, +x, -z, +z, -y`, then
//!   `+y` (the lid) for `Crate` and `Barrel`; y is up (the object frame).
//! - **Walls** are `wall_m` thick (at most half the bounds' depth on that axis) and tile the shell
//!   box-joint style, without overlap: x walls span the full y and z extents, z walls lie between
//!   the x walls, y walls between both.
//! - **Strips**: each face is cut along its longer side (ties: the first axis of x, y, z) into
//!   `k = max(1, round(long / piece_m))` strips; cloth keeps whole faces (scraps). Past
//!   `pieces_max` the face with most strips loses one (ties: face order), never below one per face.
//! - **Gaps**: each strip is inset by `gap_m` on its cut sides and on the sides where it meets
//!   another wall (never through its thickness), so no two boxes touch at spawn (the physics engine
//!   pushes overlapping bodies apart violently).
//! - **Round**: a class with `round:` is cut into staves, ends and hoops instead ([`crate::round`]).
//! - **Mass** = the material's density x the box's volume (the shell clamps it by its physics params).

use glam::Vec3;
use sf_records::RecordId;

use crate::break_class::{PieceOf, Pieces};
use crate::round::{Prism, round_pieces};
use crate::tunables::DebrisParams;

/// One debris piece in the object's frame (model space): a box, or the prisms in it.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellPiece {
    /// The box's (or the prisms' bounds') half extents, m.
    pub half: Vec3,
    /// The box's centre in the object frame, m.
    pub local: Vec3,
    /// Its mass, kg.
    pub mass: f32,
    pub of: PieceOf,
    /// A piece of a round thing: its convex parts, joined, about `local`. Empty: it is the box.
    pub prisms: Vec<Prism>,
}

/// The debris set id of a breakable base: `mw_debris:<base id>` (lowercase, as `RecordId`s are).
#[must_use]
pub fn debris_set(base: &RecordId) -> RecordId {
    RecordId::from(format!("mw_debris:{}", base.as_str()))
}

/// A face of the bounds: the axis it is normal to (0 x, 1 y, 2 z) and its side.
#[derive(Clone, Copy)]
struct Face {
    axis: usize,
    positive: bool,
}

/// The faces in cut order (module docs, "Shell, not volume"); the last is the lid.
const FACES: [Face; 6] = [
    Face { axis: 0, positive: false },
    Face { axis: 0, positive: true },
    Face { axis: 2, positive: false },
    Face { axis: 2, positive: true },
    Face { axis: 1, positive: false },
    Face { axis: 1, positive: true },
];

/// A face's wall before the strips: its box and which in-plane axes end on a joint with another
/// wall (inset there).
struct Wall {
    min: [f32; 3],
    max: [f32; 3],
    joint: [bool; 3],
    /// The axis its strips are cut along.
    long: usize,
}

impl Wall {
    fn of(face: Face, half: [f32; 3], wall: [f32; 3]) -> Self {
        let a = face.axis;
        let mut min = half.map(|h| -h);
        let mut max = half;
        let mut joint = [false; 3];
        // z walls lie between the x walls; y walls between the x and the z walls.
        let between: &[usize] = match a {
            0 => &[],
            2 => &[0],
            _ => &[0, 2],
        };
        for &b in between {
            min[b] += wall[b];
            max[b] -= wall[b];
            joint[b] = true;
        }
        if face.positive {
            min[a] = half[a] - wall[a];
        } else {
            max[a] = -half[a] + wall[a];
        }
        let (p, q) = match a {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let long = if max[q] - min[q] > max[p] - min[p] { q } else { p };
        Self { min, max, joint, long }
    }

    fn length(&self) -> f32 {
        self.max[self.long] - self.min[self.long]
    }
}

/// At most this many strips per face (a capacity: keeps the cast exact, never reached by furniture).
const STRIPS_CAP: f32 = 1024.0; // tunables: const (capacity guard for the cast, not a feel value)

/// `max(1, round(length / piece_m))`, at most [`STRIPS_CAP`]; furniture lengths over `piece_m` stay far
/// inside `u32`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn strip_count(length: f32, piece_m: f32) -> u32 {
    (length / piece_m).round().clamp(1.0, STRIPS_CAP) as u32
}

/// The debris of a broken object cut as `cut`, whose bounds have half extents `half` (centred on the
/// object's origin), in face order, strips in order along each face (module docs).
#[must_use]
// Strip counts are at most 1024: exact in f32.
#[allow(clippy::cast_precision_loss)]
pub fn shell_pieces(half: Vec3, cut: Pieces, p: &DebrisParams) -> Vec<ShellPiece> {
    if let Some(round) = cut.round {
        return round_pieces(half, cut, round, p);
    }
    let m = p.material(cut.of);
    let half = half.abs().to_array();
    let wall = half.map(|h| m.wall_m.min(h));
    let faces = if cut.lid { &FACES[..] } else { &FACES[..5] };
    let walls: Vec<Wall> = faces.iter().map(|&f| Wall::of(f, half, wall)).collect();
    let mut strips: Vec<u32> = walls
        .iter()
        .map(|w| if !cut.strips || p.piece_m <= 0.0 { 1 } else { strip_count(w.length(), p.piece_m) })
        .collect();
    while strips.iter().sum::<u32>() > p.pieces_max {
        let most = strips.iter().copied().max().unwrap_or(1);
        if most <= 1 {
            break;
        }
        if let Some(k) = strips.iter_mut().find(|k| **k == most) {
            *k -= 1;
        }
    }
    let mut out = Vec::with_capacity(strips.iter().sum::<u32>() as usize);
    for (w, &k) in walls.iter().zip(&strips) {
        let step = w.length() / k as f32;
        for i in 0..k {
            let (mut min, mut max) = (w.min, w.max);
            for b in 0..3 {
                if b == w.long {
                    min[b] = w.min[b] + step * i as f32;
                    max[b] = if i + 1 == k { w.max[b] } else { w.min[b] + step * (i + 1) as f32 };
                    if i > 0 || w.joint[b] {
                        min[b] += p.gap_m;
                    }
                    if i + 1 < k || w.joint[b] {
                        max[b] -= p.gap_m;
                    }
                } else if w.joint[b] {
                    min[b] += p.gap_m;
                    max[b] -= p.gap_m;
                }
            }
            let (min, max) = (Vec3::from_array(min), Vec3::from_array(max));
            let size = max - min;
            if size.min_element() <= 0.0 {
                continue;
            }
            out.push(ShellPiece {
                half: size * 0.5,
                local: (min + max) * 0.5,
                mass: m.density_kg_m3 * size.x * size.y * size.z,
                of: cut.of,
                prisms: Vec::new(),
            });
        }
    }
    out
}
