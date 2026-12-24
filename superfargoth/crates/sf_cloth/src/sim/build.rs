//! What a cloth is made of before it moves: its grid, what holds it, and the constraints between its points.

use glam::{Vec2, Vec3};

use super::SimSettings;
use crate::bend::held_back;
use crate::params::AIR_KG_M3;
use crate::{ClothKind, ClothParams, Edge};

/// Fewest cells along a side: below it nothing can bend.
const MIN_CELLS: usize = 4; // tunables: const (a bent sheet needs a few)

pub(super) fn float(n: usize) -> f32 {
    #[expect(clippy::cast_precision_loss, reason = "a few hundred at most")]
    let n = n as f32;
    n
}

fn index(n: usize) -> u16 {
    u16::try_from(n).expect("at most MAX_PARTICLES")
}

/// Two points a fixed length apart. `soft`: compliance, m/N.
#[derive(Clone, Copy, Debug)]
pub(super) struct Link {
    pub a: u16,
    pub b: u16,
    pub rest_m: f32,
    pub soft: f32,
    /// How much of a stretch each end takes when it is pulled after the end that is nearer to the hold.
    pub follow: (f32, f32),
}

/// Three points in a line that want to stay one. `soft`: compliance, m/N.
#[derive(Clone, Copy, Debug)]
pub(super) struct Curve {
    pub at: [u16; 3],
    pub soft: f32,
}

/// A point never farther from a held one than the cloth between them is long.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tether {
    pub point: u16,
    pub to: u16,
    pub most_m: f32,
}

/// A piece of the sheet the air presses on.
#[derive(Clone, Copy, Debug)]
pub(super) struct Face {
    pub at: [u16; 3],
    /// Its area flat, m².
    pub area_m2: f32,
    /// Sine and cosine of the far shape's three waves in its middle at phase 0, how much of a wave is grown there included.
    pub wave_sin: Vec3,
    pub wave_cos: Vec3,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Sheet {
    /// Points across and down.
    pub points: [usize; 2],
    pub uv: Vec<Vec2>,
    /// 1 over the mass of each point (1/kg); 0 = held.
    pub lightness: Vec<f32>,
    /// 1 over the area of the faces around each point (1/m²).
    pub around: Vec<f32>,
    pub faces: Vec<Face>,
    /// From what holds the cloth outwards.
    pub links: Vec<Link>,
    pub slants: Vec<Link>,
    pub curves: Vec<Curve>,
    pub tethers: Vec<Tether>,
    /// The longer way between two neighbours (m).
    pub spacing_m: f32,
    /// Force of the air over weight · g, per (m/s)², times g: speed gained a second. Broadside on and along the sheet.
    pub grip: Vec2,
    /// Which way the far shape's waves press: +1 towards the front, -1.
    pub wave_way: f32,
}

/// Cells across and down: as near to square as `most` points and the wanted spacing allow.
pub(super) fn cells(size: Vec2, spacing_m: f32, most: usize) -> [usize; 2] {
    // (w q + 1)(h q + 1) = most, q cells a metre.
    let (area, sum) = (size.x * size.y, size.x + size.y);
    let q = (((sum * sum + 4.0 * area * float(most - 1)).sqrt() - sum) / (2.0 * area)).min(1.0 / spacing_m);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "capped by `most`")]
    let count = |length: f32, other: usize| ((length * q + 1e-3) as usize).clamp(MIN_CELLS, most / (other + 1) - 1);
    if size.x < size.y {
        let across = count(size.x, MIN_CELLS);
        [across, count(size.y, across)]
    } else {
        let down = count(size.y, MIN_CELLS);
        [count(size.x, down), down]
    }
}

impl Sheet {
    pub fn new(kind: &ClothKind, params: &ClothParams, settings: &SimSettings) -> Self {
        let size = Vec2::new(params.size.x, params.size.y);
        let cells = cells(size, settings.spacing_m, settings.particles());
        let points = [cells[0] + 1, cells[1] + 1];
        let id = |i: usize, j: usize| j * points[0] + i;
        let grid = || (0..points[1]).flat_map(|j| (0..points[0]).map(move |i| (i, j)));
        let uv: Vec<Vec2> = grid().map(|(i, j)| Vec2::new(float(i) / float(cells[0]), float(j) / float(cells[1]))).collect();
        // The sheet as long as it is made: flat, a tight one as deep as the wind can press it.
        let made: Vec<Vec3> = uv.iter().map(|at| (*at * size).extend(params.force.z * params.tight.y * held_back(params, *at))).collect();

        let (held, anchors) = hold(kind, &uv, size);
        // How far each point is from what holds it.
        let out: Vec<f32> = anchors.iter().map(|a| a.iter().map(|a| a.1).fold(f32::MAX, f32::min)).collect();

        let mut faces = Vec::with_capacity(2 * cells[0] * cells[1]);
        for j in 0..cells[1] {
            for i in 0..cells[0] {
                let corners = [id(i, j), id(i, j + 1), id(i + 1, j), id(i + 1, j + 1)];
                // The diagonal changes from cell to cell, so that none leads.
                let two = if (i + j) % 2 == 0 {
                    [[corners[0], corners[1], corners[2]], [corners[2], corners[1], corners[3]]]
                } else {
                    [[corners[0], corners[1], corners[3]], [corners[0], corners[3], corners[2]]]
                };
                faces.extend(two.map(|at| face(at, &uv, &made, params)));
            }
        }
        let mut around = vec![0.0f32; uv.len()];
        for face in &faces {
            for at in face.at {
                around[usize::from(at)] += face.area_m2;
            }
        }
        let lightness = around.iter().zip(&held).map(|(area, held)| if *held { 0.0 } else { 3.0 / (area * kind.weight_kg_m2) }).collect();
        for area in &mut around {
            *area = 1.0 / *area;
        }

        // From soft to stiff evenly in the exponent: the two are many powers of ten apart.
        let between = |soft: f32, stiff: f32| soft.powf(1.0 - kind.stiffness) * stiff.powf(kind.stiffness);
        let link = |a: usize, b: usize, soft: f32| {
            let follow = match (held[a], held[b]) {
                (true, true) => (0.0, 0.0),
                (true, false) => (0.0, 1.0),
                (false, true) => (1.0, 0.0),
                // Held all round there is no way out from the hold to follow.
                _ if params.size.z > 1.5 => (0.5, 0.5),
                _ if (out[a] - out[b]).abs() < 1e-4 => (0.5, 0.5),
                _ if out[a] < out[b] => (0.0, 1.0),
                _ => (1.0, 0.0),
            };
            Link { a: index(a), b: index(b), rest_m: made[a].distance(made[b]), soft, follow }
        };
        let (shear, bend) = (between(settings.shear_soft, settings.shear_stiff), between(settings.bend_soft, settings.bend_stiff));
        let mut sheet = Self {
            points,
            lightness,
            around,
            faces,
            spacing_m: (size.x / float(cells[0])).max(size.y / float(cells[1])),
            ..Self::default()
        };
        for (i, j) in grid() {
            let [w, h] = cells;
            if i < w {
                sheet.links.push(link(id(i, j), id(i + 1, j), 0.0));
            }
            if j < h {
                sheet.links.push(link(id(i, j), id(i, j + 1), 0.0));
            }
            if i < w && j < h {
                // Two diagonals of stiffness k in a square cell sheared by an angle hold k · angle² · area, half of it is the shear modulus'.
                sheet.slants.push(link(id(i, j), id(i + 1, j + 1), 1.0 / shear));
                sheet.slants.push(link(id(i + 1, j), id(i, j + 1), 1.0 / shear));
            }
            // Bending energy of a strip as wide as it is long: 1/2 · B · (how far the middle is off the line / length²)² · length².
            let long = |a: usize, b: usize| made[a].distance_squared(made[b]);
            if i + 2 <= w {
                let at = [id(i, j), id(i + 1, j), id(i + 2, j)];
                sheet.curves.push(Curve { at: at.map(index), soft: long(at[0], at[1]) / bend });
            }
            if j + 2 <= h {
                let at = [id(i, j), id(i, j + 1), id(i, j + 2)];
                sheet.curves.push(Curve { at: at.map(index), soft: long(at[0], at[1]) / bend });
            }
        }
        // From the hold outwards one pass carries the pull through the whole cloth; of what is equally far, first what lies across.
        let near = |link: &Link| {
            let (a, b) = (out[usize::from(link.a)], out[usize::from(link.b)]);
            2.0 * a.max(b) + if (a - b).abs() < 1e-4 { -1e-3 } else { 0.0 }
        };
        sheet.links.sort_by(|a, b| near(a).total_cmp(&near(b)));
        // A billowed way is longer than the flat one by at most what its longest link is.
        let longer = sheet.links.iter().map(|l| l.rest_m / metres(uv[usize::from(l.a)] - uv[usize::from(l.b)], size)).fold(1.0, f32::max);
        for (point, anchors) in anchors.iter().enumerate().filter(|(i, _)| !held[*i]) {
            let most = |far: f32| far * longer * (1.0 + settings.stretch);
            sheet.tethers.extend(anchors.iter().map(|(to, far)| Tether { point: index(point), to: index(*to), most_m: most(*far) }));
        }
        let from_side = params.size.z < 0.5;
        // The kind's grip is the one its far shape is balanced with: along the wind for a flag, across the sheet for the others.
        let grips = if from_side {
            Vec2::new(settings.broadside_grip.max(kind.air_grip), kind.air_grip)
        } else {
            Vec2::new(kind.air_grip, kind.air_grip * params.crest.w)
        };
        sheet.grip = grips * (0.5 * AIR_KG_M3 / kind.weight_kg_m2);
        sheet.wave_way = if from_side && params.size.w < 0.5 { -1.0 } else { 1.0 };
        sheet.uv = uv;
        sheet
    }
}

/// How long a way in cloth space is on the flat sheet (m).
fn metres(way: Vec2, size: Vec2) -> f32 {
    (way * size).length()
}

/// Which points are held, and for every point the held ones that keep it (the nearest on each edge, every single one) with how far
/// they are, flat.
fn hold(kind: &ClothKind, uv: &[Vec2], size: Vec2) -> (Vec<bool>, Vec<Vec<(usize, f32)>>) {
    let on = |edge: Edge, at: Vec2| match edge {
        Edge::Left => at.x <= 0.0,
        Edge::Right => at.x >= 1.0,
        Edge::Top => at.y <= 0.0,
        Edge::Bottom => at.y >= 1.0,
    };
    let nearest = |to: Vec2, among: &dyn Fn(Vec2) -> bool| {
        let far = |i: usize| metres(uv[i] - to, size);
        (0..uv.len()).filter(|i| among(uv[*i])).map(|i| (i, far(i))).min_by(|a, b| a.1.total_cmp(&b.1)).expect("a grid has points")
    };
    // A single held point is the grid's nearest one.
    let singles: Vec<usize> = kind.held.points.iter().map(|&(u, v)| nearest(Vec2::new(u, v), &|_| true).0).collect();
    let held = uv.iter().enumerate().map(|(i, at)| singles.contains(&i) || kind.held.edges.iter().any(|e| on(*e, *at))).collect();
    let anchors = uv
        .iter()
        .map(|at| {
            let edges = kind.held.edges.iter().map(|e| nearest(*at, &|p| on(*e, p)));
            edges.chain(singles.iter().map(|i| (*i, metres(uv[*i] - *at, size)))).collect()
        })
        .collect();
    (held, anchors)
}

fn face(at: [usize; 3], uv: &[Vec2], made: &[Vec3], params: &ClothParams) -> Face {
    let [a, b, c] = at.map(|i| made[i].truncate());
    let middle = (uv[at[0]] + uv[at[1]] + uv[at[2]]) / 3.0;
    let (way, grown) = crate::bend::wave_way(params, middle);
    let phase = params.waves.truncate() * (way * std::f32::consts::TAU);
    Face {
        at: at.map(index),
        area_m2: 0.5 * (b - a).perp_dot(c - a).abs(),
        wave_sin: phase.map(f32::sin) * grown,
        wave_cos: phase.map(f32::cos) * grown,
    }
}
