//! Where the water leaves the ground (RF-6 "Cuts", FL-6): the edges of cells it falls over, the places it lands at, and
//! the falls as the rest of the game reads them.
//!
//! *Where:* an edge between two cells is cut where the ground goes down over it by more than `water.fall.min_grade`, the
//! way down from there goes on as steeply, and the water in front stands more than `water.fall.min_drop_m` over the water
//! (or the ground) at its end. A shelf at the bottom of a lake has the same water over both its sides: no fall. A lip
//! that a rock parts, or one that fades into a ramp, is cut edge by edge, as far as it is steep.
//!
//! *How much:* a free overfall is a control: the edge is a section of least energy, so what passes it is given by the depth
//! there alone and nothing below is felt above (Rouse 1936, "Discharge characteristics of the free overfall", Civil
//! Engineering 6(4), abstract read). In shallow water that is the critical state: the water leaves at the speed of its own
//! waves, q = h sqrt(g h). Water that arrives faster than its waves leaves at its own speed. The real depth right at the
//! edge is a fixed share lower (same source): streamlines bend there, which no shallow-water scheme knows.

use std::collections::VecDeque;

use glam::DVec2;
use serde::{Deserialize, Serialize};

use super::grid::{Grid, Ground, Map, Node, Set};
use super::{Network, NetworkSample, NetworkSettings};

const GRAVITY: f64 = 9.81; // tunables: const (physics)
/// Cells a lip's direction is taken over, each way.
const ALONG: i32 = 2; // tunables: const (maths: the stairs of a slanted lip even out over a few cells)

/// The edge between a fine cell and the next one up an axis.
pub(super) type Edge = (Node, usize);

pub(super) fn up_axis((x, y): Node, axis: usize) -> Node {
    if axis == 0 { (x + 1, y) } else { (x, y + 1) }
}

/// An edge the water falls over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Cut {
    /// The water comes from the cell further up the axis.
    pub back: bool,
    /// Where it lands; `None`: nothing is near that could fall.
    pub landing: Option<Node>,
    /// The lip's own length along this edge, as a share of it: the stairs of a slanted lip are longer than the lip.
    pub width: f64,
}

/// What is remembered of the falls from one grid to the next.
#[derive(Clone, Debug, Default)]
pub(super) struct Kept {
    /// Edges that fall: they go on until they are drowned.
    pub falling: Set<Edge>,
    /// Edges whose fall the water below has filled up: never cut again.
    pub drowned: Set<Edge>,
    /// Cells that got wet where a grid ended: until the water rests, every later grid goes on round them. So none asks
    /// twice, whatever its water does meanwhile, and the grids come to an end.
    pub reached: Set<Node>,
}

/// The surface the way down is read on: the water's, the ground's where it is dry.
fn surface(ground: &mut Ground<'_>, water: &Map<Node, f64>, n: Node) -> Option<f64> {
    let bed = ground.bed(n)?;
    Some(water.get(&n).map_or(bed, |w| w.max(bed)))
}

/// The steep way down from `from`, its end last: the first place that is not followed by one `grade` lower.
fn down(ground: &mut Ground<'_>, water: &Map<Node, f64>, from: Node, grade: f64) -> Vec<Node> {
    let mut way = vec![from];
    let mut at = from;
    loop {
        let (Some(bed), Some(top)) = (ground.bed(at), surface(ground, water, at)) else { return way };
        let mut best: Option<(f64, Node)> = None;
        for (i, j) in (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j))).filter(|&d| d != (0, 0)) {
            let n = (at.0 + i, at.1 + j);
            let (Some(b), Some(t)) = (ground.bed(n), surface(ground, water, n)) else { continue };
            let run = ground.cell * f64::from(i * i + j * j).sqrt();
            let steep = (bed - b).min(top - t) / run;
            if steep >= grade && best.is_none_or(|(s, _)| steep > s) {
                best = Some((steep, n));
            }
        }
        let Some((_, n)) = best else { return way };
        way.push(n);
        at = n;
    }
}

/// Whether the ground falls away from `lip` over `next`: water guessed on one side says nothing of the other.
pub(super) fn cliff(ground: &mut Ground<'_>, lip: Node, next: Node, settings: &NetworkSettings) -> bool {
    let (Some(top), Some(bed)) = (ground.bed(lip), ground.bed(next)) else { return false };
    if top - bed < settings.fall_grade * ground.cell {
        return false;
    }
    let way = down(ground, &Map::default(), next, settings.fall_grade);
    ground.bed(way[way.len() - 1]).is_some_and(|foot| top - foot >= settings.fall_drop_m)
}

/// Every edge among `fine` the water would fall over. Water on the way down is taken out of `water` (it is in the air),
/// and the places it lands at are put in.
pub(super) fn cuts(ground: &mut Ground<'_>, water: &mut Map<Node, f64>, current: &Map<Node, DVec2>, fine: &[Node], kept: &Kept, settings: &NetworkSettings) -> Map<Edge, Cut> {
    let grade = settings.fall_grade;
    let mut found: Vec<(Edge, bool, Node, Vec<Node>)> = Vec::new();
    for &low in fine {
        for axis in 0..2 {
            let (edge, high) = ((low, axis), up_axis(low, axis));
            let (Some(a), Some(b)) = (ground.bed(low), ground.bed(high)) else { continue };
            if (a - b).abs() < grade * ground.cell || kept.drowned.contains(&edge) || ground.held(low).is_some() || ground.held(high).is_some() {
                continue;
            }
            let back = b > a;
            let (lip, next) = if back { (high, low) } else { (low, high) };
            let way = down(ground, water, next, grade);
            let (Some(top), Some(foot)) = (surface(ground, water, lip), surface(ground, water, way[way.len() - 1])) else { continue };
            let over = top - surface(ground, water, next).unwrap_or(top);
            if kept.falling.contains(&edge) || (over >= grade * ground.cell && top - foot >= settings.fall_drop_m) {
                found.push((edge, back, lip, way));
            }
        }
    }
    let mut air: Set<Node> = Set::default();
    for (.., lip, way) in &found {
        if water.contains_key(lip) {
            air.extend(&way[..way.len() - 1]);
        }
    }
    water.retain(|n, _| !air.contains(n));

    // Which way the lips face: out over each edge, evened out over the edges near it.
    let mut facing: Map<Node, DVec2> = Map::default();
    for ((_, axis), back, lip, _) in &found {
        facing.entry(*lip).or_default()[*axis] += if *back { -1.0 } else { 1.0 };
    }
    let mut cuts = Map::default();
    for (edge, back, lip, way) in found {
        let near = (-ALONG..=ALONG).flat_map(|j| (-ALONG..=ALONG).map(move |i| (lip.0 + i, lip.1 + j)));
        let out: DVec2 = near.filter_map(|n| facing.get(&n)).sum();
        let width = if out == DVec2::ZERO { 1.0 } else { out.normalize()[edge.1].abs().max(0.1) };
        let beside = kept.reached.contains(&lip) || (-1..=1).any(|j| (-1..=1).any(|i| water.contains_key(&(lip.0 + i, lip.1 + j))));
        let mut landing = beside.then(|| way[way.len() - 1]);
        if let Some(&level) = water.get(&lip) {
            let speed = current.get(&lip).copied().unwrap_or_default();
            landing = thrown(ground, water, lip, level, speed, grade).or(landing);
            if let Some(n) = landing
                && let Some(bed) = ground.bed(n)
                && ground.held(n).is_none()
            {
                water.entry(n).or_insert(bed + 2.0 * settings.film_m);
            }
        }
        cuts.insert(edge, Cut { back, landing, width });
    }
    cuts
}

/// Where water leaving `lip` with `speed` comes down, then the steep ground under that place to its end.
fn thrown(ground: &mut Ground<'_>, water: &Map<Node, f64>, lip: Node, level: f64, speed: DVec2, grade: f64) -> Option<Node> {
    let (from, fast) = (ground.centre(lip, 0), speed.length());
    if fast < 1e-3 {
        return None;
    }
    let mut run = ground.cell;
    loop {
        let n = ground.node(from + speed / fast * run);
        let high = level - 0.5 * GRAVITY * (run / fast).powi(2);
        if n != lip && high <= surface(ground, water, n)? {
            // Ground as high as the lip is no landing: the edge faces another way than the current.
            return (surface(ground, water, n)? < ground.bed(lip)?).then(|| down(ground, water, n, grade)).and_then(|way| way.last().copied());
        }
        run += 0.5 * ground.cell;
    }
}

/// A place along a fall's lip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LipPoint {
    /// On the edge the water leaves the ground at, world XZ.
    pub at: DVec2,
    /// The lip's length that belongs to this point, metres.
    pub width: f64,
    /// The water's surface and its depth, as it leaves.
    pub level: f64,
    pub depth: f64,
    /// Its speed, world XZ, m/s.
    pub velocity: DVec2,
    /// m³/s for each metre of lip.
    pub unit_discharge: f64,
    /// The two ends of its piece of lip, in order along the lip: vertices of the water's own mesh, so what falls starts exactly
    /// where the river ends.
    pub edge: [LipEdge; 2],
}

/// A corner of the water's surface on the lip.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LipEdge {
    pub at: DVec2,
    pub level: f64,
}

/// Where the water of the [`LipPoint`] with the same index lands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FootPoint {
    pub at: DVec2,
    /// The receiving water's surface and depth; the ground and 0 where it lands on dry ground.
    pub level: f64,
    pub depth: f64,
}

/// Water in the air between two waters, or between two places of one: one unbroken piece of lip.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fall {
    /// In order along the lip.
    pub lip: Vec<LipPoint>,
    /// As many, in the same order.
    pub foot: Vec<FootPoint>,
    /// From the water at the lip to the water at the foot, the mean over what falls, metres.
    pub drop: f64,
    /// m³/s.
    pub discharge: f64,
}

/// The falls of a finished network: its flowing cuts, joined where they share a corner.
/// `corner` reads the water at a corner of the fine lattice as the fine cell beside it has it.
pub(super) fn falls(grid: &Grid, water: &[NetworkSample], discharge: &[f64], film: f64, corner: &dyn Fn(Node, Node) -> Option<NetworkSample>) -> Vec<Fall> {
    let mut at_corner: Map<Node, Vec<usize>> = Map::default();
    let mut edges: Vec<(usize, [Node; 2])> = Vec::new();
    for (f, face) in grid.faces.iter().enumerate() {
        let Some(up) = face.fall else { continue };
        let lip = face.ends()[up];
        if discharge[f] == 0.0 || water[lip].depth <= film {
            continue;
        }
        // The cell edge between the lip and the air: its two corners on the fine lattice.
        let (x, y) = grid.cells[lip].node;
        let ends = match (face.axis, up) {
            (0, 0) => [(x + 1, y), (x + 1, y + 1)],
            (0, _) => [(x, y), (x, y + 1)],
            (_, 0) => [(x, y + 1), (x + 1, y + 1)],
            _ => [(x, y), (x + 1, y)],
        };
        for c in ends {
            at_corner.entry(c).or_default().push(edges.len());
        }
        edges.push((f, ends));
    }
    let next = |from: usize, corner: Node, used: &[bool]| at_corner[&corner].iter().copied().find(|&e| e != from && !used[e]);
    let mut used = vec![false; edges.len()];
    let mut falls = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut line = VecDeque::from([start]);
        for end in 0..2 {
            let (mut at, mut shared) = (start, edges[start].1[end]);
            while let Some(e) = next(at, shared, &used) {
                used[e] = true;
                if end == 0 { line.push_front(e) } else { line.push_back(e) }
                let [a, b] = edges[e].1;
                (at, shared) = (e, if a == shared { b } else { a });
            }
        }
        falls.push(fall(grid, water, discharge, &line.into_iter().map(|e| edges[e]).collect::<Vec<_>>(), corner));
    }
    falls
}

fn fall(grid: &Grid, water: &[NetworkSample], discharge: &[f64], line: &[(usize, [Node; 2])], corner: &dyn Fn(Node, Node) -> Option<NetworkSample>) -> Fall {
    let place = |n: Node| DVec2::new(f64::from(n.0), f64::from(n.1)) * grid.cell;
    let mut out = Fall::default();
    for (i, &(f, [a, b])) in line.iter().enumerate() {
        // The end it shares with the next piece last, the one it shares with the piece before first.
        let has = |k: usize, n: Node| line.get(k).is_some_and(|l| l.1.contains(&n));
        let turned = if i + 1 < line.len() { has(i + 1, a) && !has(i + 1, b) } else { i > 0 && has(i - 1, b) && !has(i - 1, a) };
        let face = &grid.faces[f];
        let up = face.fall.unwrap_or(0);
        let (lip, foot) = (face.ends()[up], face.ends()[1 - up]);
        let (over, under) = (water[lip], water[foot]);
        let amount = discharge[f].abs();
        let mut away = DVec2::ZERO;
        away[face.axis] = discharge[f].signum();
        let unit = amount / face.width;
        // The way it leaves: the cell's own current where that goes over this edge, straight out where it does not.
        let way = if over.current.dot(away) > 0.0 { over.current.normalize() } else { away };
        let home = grid.cells[lip].node;
        let edge = if turned { [b, a] } else { [a, b] }.map(|n| LipEdge { at: place(n), level: corner(n, home).map_or(over.level, |w| w.level) });
        out.lip.push(LipPoint { edge, at: (place(a) + place(b)) * 0.5, width: face.width, level: over.level, depth: over.depth, velocity: way * unit / over.depth, unit_discharge: unit });
        out.foot.push(FootPoint { at: grid.cells[foot].centre, level: under.level, depth: under.depth });
        out.discharge += amount;
        out.drop += amount * (over.level - under.level);
    }
    out.drop /= out.discharge;
    out
}

impl Network {
    /// Every fall of this water, largest first.
    #[must_use]
    pub fn falls(&self) -> &[Fall] {
        &self.falls
    }
}
