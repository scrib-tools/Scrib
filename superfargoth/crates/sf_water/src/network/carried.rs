//! Water handed from one grid to the next: levels by fine cell, and what passes each fine edge. A face that is there again
//! goes on as it was; averaged over the cells instead, every new grid started with a wrong push and crept back to rest.

use glam::DVec2;

use super::falls::Edge;
use super::flow::{DRY, Flow};
use super::grid::{Cell, Grid, Map, Node};

/// A face takes at most this many times the speed the water passed its place with.
const FASTER: f64 = 2.0; // tunables: const (maths: only a start; the next step finds the speed)

#[derive(Default)]
pub(super) struct Carried {
    pub level: Map<Node, f64>,
    /// World XZ: where falling water is thrown.
    pub current: Map<Node, DVec2>,
    pub passing: Map<Edge, Pass>,
}

/// Water over a fine edge, along its axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pass {
    /// m³/s for each metre of the edge.
    by_metre: f64,
    speed: f64,
    place: Place,
}

/// What an edge was part of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// A face between cells of these two sizes.
    Between(u8, u8),
    Fall,
    /// The inside of a cell.
    Inside,
}

fn node(axis: usize, along: i32, across: i32) -> Node {
    if axis == 0 { (along, across) } else { (across, along) }
}

/// The fine edges between two cells that touch, `b` on the +axis side, on a lattice `by` times as fine as theirs.
fn edges(a: &Cell, b: &Cell, axis: usize, by: i32) -> impl Iterator<Item = Edge> {
    let parts = |c: &Cell| if axis == 0 { c.node } else { (c.node.1, c.node.0) };
    let along = parts(b).0 * (by << b.level) - 1;
    let finer = if a.level < b.level { a } else { b };
    let size = by << finer.level;
    let across = parts(finer).1 * size;
    (across..across + size).map(move |t| (node(axis, along, t), axis))
}

/// What passes the edges of `flow`, on a lattice `by` times as fine as its grid's. Inside a cell the flow goes over evenly
/// from one side to the other, so no part of it has to rise or fall.
pub(super) fn passing(flow: &Flow<'_>, by: i32) -> Map<Edge, Pass> {
    let grid = flow.grid;
    let mut out: Map<Edge, Pass> = Map::default();
    let pass = |f: usize, place| Pass { by_metre: flow.discharge[f] / grid.faces[f].width, speed: flow.speed[f], place };
    for (f, face) in grid.faces.iter().enumerate().filter(|(_, face)| face.fall.is_none()) {
        let (a, b) = (&grid.cells[face.a as usize], &grid.cells[face.b as usize]);
        // A finer lattice has no face that was there before.
        let place = if by == 1 { Place::Between(a.level, b.level) } else { Place::Inside };
        out.extend(edges(a, b, face.axis, by).map(|e| (e, pass(f, place))));
    }
    if by == 1 {
        out.extend(grid.falls.iter().map(|&(edge, f, _)| (edge, pass(f, Place::Fall))));
    }
    for c in grid.cells.iter().filter(|c| by << c.level > 1) {
        let size = by << c.level;
        let low = (c.node.0 * size, c.node.1 * size);
        for axis in 0..2 {
            let (along, across) = if axis == 0 { low } else { (low.1, low.0) };
            for t in across..across + size {
                let beside = |at: i32| out.get(&(node(axis, at, t), axis)).map_or((0.0, 0.0), |p| (p.by_metre, p.speed));
                let (from, to) = (beside(along - 1), beside(along + size - 1));
                for i in 1..size {
                    let share = f64::from(i) / f64::from(size);
                    let mix = |a: f64, b: f64| a + (b - a) * share;
                    out.insert((node(axis, along + i - 1, t), axis), Pass { by_metre: mix(from.0, to.0), speed: mix(from.1, to.1), place: Place::Inside });
                }
            }
        }
    }
    out
}

/// Levels by cell, speeds and discharges by face of earlier water on a new grid.
pub(super) fn laid(grid: &Grid, carried: &Carried) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let levels: Vec<f64> = grid
        .cells
        .iter()
        .map(|c| {
            let size = 1_i32 << c.level;
            let nodes = (0..size * size).map(|k| (c.node.0 * size + k % size, c.node.1 * size + k / size));
            let (sum, wet) = nodes.filter_map(|n| carried.level.get(&n)).fold((0.0, 0.0), |(sum, wet), l| (sum + l, wet + 1.0));
            c.held.unwrap_or(if wet > 0.0 { (sum / wet).max(c.bed) } else { c.bed })
        })
        .collect();
    let mut falls: Map<usize, Edge> = Map::default();
    falls.extend(grid.falls.iter().map(|&(edge, f, _)| (f, edge)));
    let (speeds, discharges) = grid
        .faces
        .iter()
        .enumerate()
        .map(|(f, face)| {
            let (a, b) = (&grid.cells[face.a as usize], &grid.cells[face.b as usize]);
            let (mut sum, mut most, mut count, mut same) = (0.0, 0.0_f64, 0.0, None);
            let place = if face.fall.is_some() { Place::Fall } else { Place::Between(a.level, b.level) };
            let mut add = |edge: Edge| {
                count += 1.0;
                if let Some(p) = carried.passing.get(&edge) {
                    (sum, most) = (sum + p.by_metre, most.max(p.speed.abs()));
                    same = Some(*p).filter(|p| p.place == place);
                }
            };
            match falls.get(&f) {
                Some(&edge) => add(edge),
                None => edges(a, b, face.axis, 1).for_each(&mut add),
            }
            let by_metre = sum / count;
            let up = face.ends()[face.fall.unwrap_or(usize::from(by_metre < 0.0))];
            let depth = levels[up] - face.sill;
            if by_metre == 0.0 || depth <= DRY {
                return (0.0, 0.0);
            }
            if let Some(same) = same {
                return (same.speed, same.by_metre * face.width);
            }
            let speed = (by_metre / depth).clamp(-FASTER * most, FASTER * most);
            (speed, speed * depth * face.width)
        })
        .unzip();
    (levels, speeds, discharges)
}

#[cfg(test)]
mod tests {
    use super::super::grid::Face;
    use super::*;

    /// Two cells of 2 fine cells beside each other, then four of one, in a trough 2 cells wide.
    fn grid(levels: &[u8]) -> Grid {
        let mut cells = Vec::new();
        let mut x = 0;
        for &level in levels {
            let size = 1 << level;
            for y in 0..2 / size {
                cells.push(Cell { node: (x / size, y), level, size: f64::from(size), centre: DVec2::ZERO, bed: -1.0, held: None, rim: false });
            }
            x += size;
        }
        let mut faces = Vec::new();
        for (i, a) in cells.iter().enumerate() {
            for (j, b) in cells.iter().enumerate() {
                let (sa, sb) = (1 << a.level, 1 << b.level);
                let beside = (a.node.0 + 1) * sa == b.node.0 * sb && a.node.1 * sa < (b.node.1 + 1) * sb && b.node.1 * sb < (a.node.1 + 1) * sa;
                if beside {
                    faces.push(Face { a: u32::try_from(i).unwrap(), b: u32::try_from(j).unwrap(), axis: 0, width: f64::from(sa.min(sb)), distance: 1.0, sill: -1.0, fall: None });
                }
            }
        }
        let n = cells.len();
        Grid { cell: 1.0, cells, faces, face_at: vec![0; n + 1], face_of: Vec::new(), neighbour: Vec::new(), index: Map::default(), falls: Vec::new() }
    }

    fn flow(grid: &Grid) -> Flow<'_> {
        let mut flow = Flow::new(grid, (vec![0.0; grid.cells.len()], vec![0.0; grid.faces.len()], vec![0.0; grid.faces.len()]), vec![0.0; grid.cells.len()]);
        for (f, face) in grid.faces.iter().enumerate() {
            flow.speed[f] = 0.3 + 0.01 * f64::from(face.a);
            flow.discharge[f] = flow.speed[f] * face.width;
        }
        flow
    }

    fn carry(from: &Flow<'_>, by: i32) -> Carried {
        let level = (0..12 * by).flat_map(|x| (0..2 * by).map(move |y| ((x, y), 0.0))).collect();
        Carried { level, passing: passing(from, by), ..Carried::default() }
    }

    #[test]
    fn a_face_that_is_there_again_keeps_its_speed_to_the_bit() {
        let grid = grid(&[1, 1, 0, 0, 0]);
        let from = flow(&grid);
        let (_, speed, discharge) = laid(&grid, &carry(&from, 1));
        assert_eq!(speed, from.speed);
        assert_eq!(discharge, from.discharge);
    }

    #[test]
    fn cells_that_split_or_join_pass_as_much_water() {
        let (coarse, fine) = (grid(&[1, 1, 1]), grid(&[0, 0, 0, 0, 0, 0]));
        let through = |grid: &Grid, q: &[f64], x: i32| -> f64 {
            grid.faces.iter().zip(q).filter(|(f, _)| edges(&grid.cells[f.a as usize], &grid.cells[f.b as usize], 0, 1).any(|e| e.0.0 == x)).map(|(_, q)| q).sum()
        };
        let from = flow(&coarse);
        let split = laid(&fine, &carry(&from, 1)).2;
        for x in [1, 3] {
            assert!((through(&coarse, &from.discharge, x) - through(&fine, &split, x)).abs() < 1e-12, "at {x}");
        }
        assert!((through(&fine, &split, 2) - f64::midpoint(through(&fine, &split, 1), through(&fine, &split, 3))).abs() < 1e-12, "even inside a cell");
        let from = flow(&fine);
        let joined = laid(&coarse, &carry(&from, 1)).2;
        for x in [1, 3] {
            assert!((through(&fine, &from.discharge, x) - through(&coarse, &joined, x)).abs() < 1e-12, "at {x}");
        }
    }

    #[test]
    fn dry_places_get_no_speed() {
        let grid = grid(&[0, 0, 0]);
        let from = flow(&grid);
        let dry = Carried { level: Map::default(), ..carry(&from, 1) };
        assert!(laid(&grid, &dry).1.iter().all(|s| *s == 0.0));
    }
}
