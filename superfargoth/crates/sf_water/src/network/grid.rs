//! The cells a network is solved on: found by pouring water in at the inflows, fine beside dry ground and in narrow
//! water, coarser the further a place is from any shore. One rule for rivers and lakes, no kind of water is named.

use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap, HashSet, VecDeque};
use std::hash::{BuildHasherDefault, Hasher};

use glam::DVec2;

use serde::{Deserialize, Serialize};

use super::falls::{self, Cut, Edge, Kept};
use super::save::GroundTile;
use super::{Inflow, NetworkError, NetworkInput, NetworkSettings, Pool};

/// Fine cells water may run ahead between two grids.
const REACH: u32 = 8; // tunables: const (maths: more only saves rebuilding the grid)
/// Widest lateral spread of the first guess, in guessed depths.
const GUESS_WIDTH: f64 = 8.0; // tunables: const (maths: first guess only, the solve widens or drains it)
/// Bed relief a coarse cell may hide, as a share of the water over it.
const RELIEF: f64 = 0.5; // tunables: const (maths: above it the cell's mean bed misstates its section)
const GRAVITY: f64 = 9.81; // tunables: const (physics)
/// Looks for falls before the cells are laid: water that lands on new ground may fall again.
const FALLS: u32 = 4; // tunables: const (maths: the next grid goes on where this one stops)

/// A square of the lattice: its place counted in squares of its own size.
pub(super) type Node = (i32, i32);
pub(super) type Map<K, V> = HashMap<K, V, BuildHasherDefault<Mix>>;
pub(super) type Set<K> = HashSet<K, BuildHasherDefault<Mix>>;

/// A fast hash for the integer keys. Never iterate one of these maps where the order shows in the result.
#[derive(Default)]
pub(super) struct Mix(u64);

impl Hasher for Mix {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 29)
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(26) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn write_i32(&mut self, v: i32) {
        self.write_u64(u64::from(v.cast_unsigned()));
    }
    fn write_u8(&mut self, v: u8) {
        self.write_u64(u64::from(v));
    }
}

/// The ground at the middle of a cell, NaN where the world ends. The solver reads it here and nowhere else.
pub(super) fn height(ground: &dyn Fn(DVec2) -> Option<f64>, node: Node, cell: f64) -> f64 {
    let p = (DVec2::new(f64::from(node.0), f64::from(node.1)) + 0.5) * cell;
    ground(p).filter(|b| b.is_finite()).unwrap_or(f64::NAN)
}

/// What [`pour`] left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Dropped {
    /// By its place in the input.
    Inflow(usize),
    Pool,
}

/// The ground on the fine lattice, read once per cell, or on one of twice, four times... the cell ([`Self::set_step`]).
pub(super) struct Ground<'a> {
    pub input: &'a NetworkInput<'a>,
    /// The cell in use: the fine one, doubled `step` times.
    pub cell: f64,
    fine: f64,
    step: u8,
    /// By fine node, whatever the step: all the ground there is to compare a kept water by.
    seen: Map<Node, f64>,
    /// Beds of the coarse nodes in use, made of `seen`.
    coarse: Map<Node, f64>,
    /// Inflows that bring no water, by their place in the list, and why ([`pour`]).
    pub dropped: Vec<(Dropped, NetworkError)>,
}

impl<'a> Ground<'a> {
    pub fn new(input: &'a NetworkInput<'a>, cell: f64) -> Self {
        Self { input, cell, fine: cell, step: 0, seen: Map::default(), coarse: Map::default(), dropped: Vec::new() }
    }

    /// From here on a cell is the fine one doubled `step` times, and so is every node asked for.
    #[cfg_attr(not(test), allow(dead_code))] // the coarse start, next
    pub fn set_step(&mut self, step: u8) {
        self.cell = self.fine * f64::from(1 << step);
        self.step = step;
        self.coarse.clear();
    }

    /// Centre of a square of 2^`level` fine cells.
    pub fn centre(&self, node: Node, level: u8) -> DVec2 {
        (DVec2::new(f64::from(node.0), f64::from(node.1)) + 0.5) * self.cell * f64::from(1 << level)
    }

    #[allow(clippy::cast_possible_truncation)]
    pub fn node(&self, p: DVec2) -> Node {
        ((p.x / self.cell).floor() as i32, (p.y / self.cell).floor() as i32)
    }

    /// `None` where the world ends. A coarse cell has the mean bed of its fine ones, as a big cell of a grid does, and lies
    /// outside the world where most of them do. The ground itself is only ever asked at the fine middles: what stands in the
    /// water was made for cells of that size, and a kept water is compared there.
    pub fn bed(&mut self, node: Node) -> Option<f64> {
        let (ground, cell, step) = (self.input.ground, self.fine, self.step);
        let mut fine = |node: Node| *self.seen.entry(node).or_insert_with(|| height(ground, node, cell));
        let bed = if step == 0 {
            fine(node)
        } else {
            *self.coarse.entry(node).or_insert_with(|| {
                let size = 1_i32 << step;
                let beds = (0..size * size).map(|k| fine((node.0 * size + k % size, node.1 * size + k / size))).filter(|b| !b.is_nan());
                let (sum, count) = beds.fold((0.0, 0), |(sum, count), b| (sum + b, count + 1));
                if 2 * count < size * size { f64::NAN } else { sum / f64::from(count) }
            })
        };
        Some(bed).filter(|b| !b.is_nan())
    }

    /// Where the ground was looked at: what the water depends on.
    pub fn tiles(&self) -> Vec<GroundTile> {
        GroundTile::of(self.fine, self.seen.keys())
    }

    /// The level water is held at in `node` by an outlet.
    pub fn held(&mut self, node: Node) -> Option<f64> {
        let p = self.centre(node, 0);
        let outlet = self.input.outlets.iter().find(|o| o.area.contains(p))?;
        let bed = self.bed(node)?;
        match outlet.level {
            Some(level) => (bed < level).then_some(level),
            None => Some(bed),
        }
    }

    /// Fine cells whose centre lies in `area`, the one under its middle at least.
    pub fn nodes_in(&mut self, area: &super::Area) -> Vec<Node> {
        let (lo, hi) = area.bounds();
        let (a, b) = (self.node(lo), self.node(hi));
        let mut nodes: Vec<Node> = (a.1..=b.1).flat_map(|y| (a.0..=b.0).map(move |x| (x, y))).filter(|&n| area.contains(self.centre(n, 0)) && self.bed(n).is_some()).collect();
        if nodes.is_empty() {
            nodes.extend(Some(self.node(lo.midpoint(hi))).filter(|&n| self.bed(n).is_some()));
        }
        nodes
    }
}

fn sides((x, y): Node) -> [Node; 4] {
    [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
}

/// Depth of a discharge in a channel about as wide as deep, flowing at its critical speed: sizes the first guess.
pub(super) fn guess_depth(discharge: f64) -> f64 {
    (discharge * discharge / GRAVITY).powf(0.2).max(0.05)
}

/// The first guess of the water: from each inflow the lowest ground is followed, hollows filled to their brim, until an
/// outlet or water found before. Fine cell -> level. An inflow without a way out, a pool that never ends: left out ([`Ground::dropped`]); an error
/// only when no water is left.
pub(super) fn pour(ground: &mut Ground<'_>, settings: &NetworkSettings) -> Result<Map<Node, f64>, NetworkError> {
    let mut water: Map<Node, f64> = Map::default();
    let input = ground.input;
    for pool in input.pools {
        match stand(ground, &water, pool, settings) {
            Ok(own) => water.extend(own),
            Err(why) => ground.dropped.push((Dropped::Pool, why)),
        }
    }
    for (i, inflow) in input.inflows.iter().enumerate() {
        if let Err(why) = follow(ground, &mut water, inflow, settings) {
            ground.dropped.push((Dropped::Inflow(i), why));
        }
    }
    match ground.dropped.first() {
        Some((_, why)) if water.is_empty() => Err(*why),
        _ => Ok(water),
    }
}

/// The cells one pool covers that `water` does not have yet.
fn stand(ground: &mut Ground<'_>, water: &Map<Node, f64>, pool: &Pool, settings: &NetworkSettings) -> Result<Map<Node, f64>, NetworkError> {
    let start = ground.node(pool.at);
    if ground.bed(start).is_none() {
        return Err(NetworkError::NoGround(pool.at));
    }
    let mut own: Map<Node, f64> = Map::default();
    let mut queue = VecDeque::from([start]);
    while let Some(n) = queue.pop_front() {
        if own.contains_key(&n) || water.contains_key(&n) || ground.bed(n).is_none_or(|b| b >= pool.level) {
            continue;
        }
        if own.len() >= settings.search_cells as usize {
            return Err(NetworkError::SearchLimit(pool.at));
        }
        own.insert(n, pool.level);
        queue.extend(sides(n));
    }
    Ok(own)
}

/// The way of one inflow's water, added to `water`.
fn follow(ground: &mut Ground<'_>, water: &mut Map<Node, f64>, inflow: &Inflow, settings: &NetworkSettings) -> Result<(), NetworkError> {
    let nodes = ground.nodes_in(&inflow.area);
    let at = inflow.area.middle();
    let start = nodes.iter().copied().min_by(|&a, &b| ground.bed(a).unwrap_or(f64::MAX).total_cmp(&ground.bed(b).unwrap_or(f64::MAX))).ok_or(NetworkError::NoGround(at))?;
    let mut found: Map<Node, f64> = Map::default();
    let mut queue = BinaryHeap::from([Reverse((Height(ground.bed(start).unwrap_or(0.0)), start))]);
    let mut queued: Set<Node> = Set::from_iter([start]);
    let end = loop {
        let Some(Reverse((Height(bed), n))) = queue.pop() else { return Err(NetworkError::NoWayOut(at)) };
        if found.len() >= settings.search_cells as usize {
            return Err(NetworkError::SearchLimit(at));
        }
        found.insert(n, bed);
        if let Some(level) = water.get(&n).copied().or_else(|| ground.held(n)) {
            break (n, level);
        }
        for s in sides(n) {
            if let Some(b) = ground.bed(s).filter(|_| queued.insert(s)) {
                queue.push(Reverse((Height(b), s)));
            }
        }
    };
    // Back from the way out: a place stands at least as high as the highest ground between.
    let depth = guess_depth(inflow.discharge);
    let mut queue = BinaryHeap::from([Reverse((Height(end.1), end.0))]);
    let mut wet: Vec<(Node, f64)> = Vec::new();
    found.remove(&end.0);
    while let Some(Reverse((Height(level), n))) = queue.pop() {
        wet.push((n, level + depth));
        for s in sides(n) {
            if let Some(bed) = found.remove(&s) {
                queue.push(Reverse((Height(level.max(bed)), s)));
            }
        }
    }
    spread(ground, water, wet, count(GUESS_WIDTH * depth / ground.cell), settings);
    Ok(())
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn count(x: f64) -> u32 {
    x.ceil().max(1.0) as u32
}

/// Widens `from` (fine cell, level) sideways over the ground below each level, `reach` cells at most, over no cliff.
fn spread(ground: &mut Ground<'_>, water: &mut Map<Node, f64>, from: Vec<(Node, f64)>, reach: u32, settings: &NetworkSettings) {
    let mut queue: VecDeque<(Node, f64, u32)> = from.into_iter().map(|(n, level)| (n, level, reach)).collect();
    while let Some((n, level, left)) = queue.pop_front() {
        if water.contains_key(&n) || ground.bed(n).is_none_or(|b| b >= level) {
            continue;
        }
        let held = ground.held(n);
        water.insert(n, held.unwrap_or(level));
        if left > 0 && held.is_none() {
            for s in sides(n) {
                if !water.contains_key(&s) && !falls::cliff(ground, n, s, settings) {
                    queue.push_back((s, level, left - 1));
                }
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Height(f64);
impl Eq for Height {}
impl PartialOrd for Height {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Height {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Cell {
    pub node: Node,
    pub level: u8,
    pub size: f64,
    pub centre: DVec2,
    pub bed: f64,
    /// The level an outlet holds it at.
    pub held: Option<f64>,
    /// Ground goes on beside it where the grid ends: once wet, the grid must grow.
    pub rim: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Face {
    /// The flow is counted from `a` to `b`, `b` on the +axis side.
    pub a: u32,
    pub b: u32,
    pub axis: usize,
    pub width: f64,
    /// Between the two centres, along the axis.
    pub distance: f64,
    pub sill: f64,
    /// The water falls: which end it leaves (0 = `a`), the other is where it lands, however far.
    pub fall: Option<usize>,
}

impl Face {
    pub fn ends(&self) -> [usize; 2] {
        [self.a as usize, self.b as usize]
    }

    /// Whether the water lands in `cell` here.
    pub fn lands_in(&self, cell: usize) -> bool {
        self.fall.is_some_and(|up| self.ends()[up] != cell)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Grid {
    pub cell: f64,
    pub cells: Vec<Cell>,
    pub faces: Vec<Face>,
    /// Faces and the cells behind them, by cell.
    pub face_at: Vec<u32>,
    pub face_of: Vec<u32>,
    pub neighbour: Vec<u32>,
    /// By size and place; not saved, see [`Self::reindex`].
    #[serde(skip)]
    pub index: Map<(u8, Node), u32>,
    /// The faces that fall: the edge the water goes over, the face, the node it lands at.
    pub falls: Vec<(Edge, usize, Node)>,
}

/// The coarsest square each fine cell may be part of, by level: which squares of a level are allowed.
fn allowed(ground: &mut Ground<'_>, water: &Map<Node, f64>, sharp: &Set<Node>, settings: &NetworkSettings) -> Vec<Set<Node>> {
    struct Square {
        count: u32,
        low: f64,
        high: f64,
        depth: f64,
    }
    let mut finer: Map<Node, Square> = Map::default();
    for (&n, &level) in water {
        let Some(bed) = ground.bed(n) else { continue };
        if level - bed > settings.film_m && ground.held(n).is_none() && !sharp.contains(&n) {
            finer.insert(n, Square { count: 4, low: bed, high: bed, depth: level - bed });
        }
    }
    let mut levels = vec![Set::default()];
    for _ in 1..=settings.coarser {
        let mut squares: Map<Node, Square> = Map::default();
        for (&(x, y), s) in finer.iter().filter(|(_, s)| s.count == 4) {
            let into = squares.entry((x >> 1, y >> 1)).or_insert(Square { count: 0, low: f64::MAX, high: f64::MIN, depth: f64::MAX });
            *into = Square { count: into.count + 1, low: into.low.min(s.low), high: into.high.max(s.high), depth: into.depth.min(s.depth) };
        }
        // Wet all round, `to_shore` squares far.
        let mut inside: Set<Node> = squares.iter().filter(|(_, s)| s.count == 4).map(|(&n, _)| n).collect();
        for _ in 0..settings.to_shore {
            let keep = |&(x, y): &Node| (-1..=1).all(|j| (-1..=1).all(|i| inside.contains(&(x + i, y + j))));
            inside = inside.iter().copied().filter(keep).collect();
        }
        inside.retain(|n| squares[n].high - squares[n].low <= RELIEF * squares[n].depth);
        levels.push(inside);
        finer = squares;
    }
    levels
}

/// The fine cells round `water` and the dry ground next to it, by (y, x).
fn around(ground: &mut Ground<'_>, water: &Map<Node, f64>, settings: &NetworkSettings) -> BTreeSet<(i32, i32)> {
    // Sorted: the cells' order must not depend on a map's.
    let mut fine: BTreeSet<(i32, i32)> = BTreeSet::new();
    let mut front: Vec<(Node, f64)> = Vec::new();
    for (&n, &level) in water {
        if ground.held(n).is_some() {
            continue;
        }
        for (i, j) in (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j))) {
            let s = (n.0 + i, n.1 + j);
            if !water.contains_key(&s) && ground.bed(s).is_some_and(|b| b < level) && !falls::cliff(ground, n, s, settings) {
                front.push((s, level));
            }
            fine.insert((s.1, s.0));
        }
    }
    front.sort_unstable_by_key(|&((x, y), level)| (Reverse(Height(level)), y, x));
    let mut ahead = Map::default();
    spread(ground, &mut ahead, front, REACH, settings);
    for &(x, y) in ahead.keys() {
        if ground.held((x, y)).is_none() {
            fine.extend((-1..=1).flat_map(|j| (-1..=1).map(move |i| (y + j, x + i))));
        }
    }
    fine
}

impl Grid {
    /// The grid for `water` (fine cell -> level) and the dry ground next to it. `current` and `kept`: for the falls.
    #[allow(clippy::cast_possible_truncation)]
    pub fn new(ground: &mut Ground<'_>, water: &mut Map<Node, f64>, current: &Map<Node, DVec2>, kept: &Kept, settings: &NetworkSettings) -> Self {
        let (mut fine, mut cuts) = (BTreeSet::new(), Map::default());
        for _ in 0..FALLS {
            fine = around(ground, water, settings);
            fine.extend(kept.reached.iter().flat_map(|&(x, y)| (-1..=1).flat_map(move |j| (-1..=1).map(move |i| (y + j, x + i)))));
            let nodes: Vec<Node> = fine.iter().map(|&(y, x)| (x, y)).collect();
            let wet: Set<Node> = water.keys().copied().collect();
            cuts = falls::cuts(ground, water, current, &nodes, kept, settings);
            if water.len() == wet.len() && water.keys().all(|n| wet.contains(n)) {
                break;
            }
        }
        let (mut sharp, mut walls): (Set<Node>, Set<Node>) = Default::default();
        for (&(low, axis), cut) in &cuts {
            let high = falls::up_axis(low, axis);
            sharp.extend([low, high]);
            if let Some((x, y)) = cut.landing {
                fine.insert((y, x));
            } else {
                walls.insert(if cut.back { high } else { low });
            }
        }
        let allowed = allowed(ground, water, &sharp, settings);

        let mut cells: Vec<Cell> = Vec::new();
        let mut index: Map<(u8, Node), u32> = Map::default();
        for &(y, x) in &fine {
            let Some(bed) = ground.bed((x, y)) else { continue };
            let level = (1..allowed.len()).rev().find(|&l| allowed[l].contains(&(x >> l, y >> l))).unwrap_or(0) as u8;
            let node = (x >> level, y >> level);
            if level > 0 {
                let (i, size) = (cells.len() as u32, 1_i32 << level);
                if index.contains_key(&(level, node)) {
                    continue;
                }
                index.insert((level, node), i);
                let beds = (0..size * size).filter_map(|k| ground.bed((node.0 * size + k % size, node.1 * size + k / size)));
                let bed = beds.sum::<f64>() / f64::from(size * size);
                cells.push(Cell { node, level, size: ground.cell * f64::from(size), centre: ground.centre(node, level), bed, held: None, rim: false });
            } else {
                index.insert((0, node), cells.len() as u32);
                let held = ground.held(node);
                let rim = held.is_none() && (walls.contains(&node) || sides(node).iter().any(|s| !fine.contains(&(s.1, s.0)) && ground.bed(*s).is_some()));
                cells.push(Cell { node, level, size: ground.cell, centre: ground.centre(node, 0), bed, held, rim });
            }
        }
        let (faces, falls) = faces(&cells, &index, allowed.len() as u8, &cuts);
        let mut face_at = vec![0_u32; cells.len() + 1];
        for f in &faces {
            face_at[f.a as usize + 1] += 1;
            face_at[f.b as usize + 1] += 1;
        }
        for i in 0..cells.len() {
            face_at[i + 1] += face_at[i];
        }
        let mut next = face_at.clone();
        let mut face_of = vec![0; 2 * faces.len()];
        let mut neighbour = face_of.clone();
        for (i, f) in faces.iter().enumerate() {
            for (own, other) in [(f.a, f.b), (f.b, f.a)] {
                let at = &mut next[own as usize];
                face_of[*at as usize] = i as u32;
                neighbour[*at as usize] = other;
                *at += 1;
            }
        }
        Self { cell: ground.cell, cells, faces, face_at, face_of, neighbour, index, falls }
    }

    /// Adds the cells an outlet holds that no face leads to, and gives their (level, bed).
    #[allow(clippy::cast_possible_truncation)]
    pub fn fill_outlets(&mut self, ground: &mut Ground<'_>) -> impl Iterator<Item = (f64, f64)> {
        let first = self.cells.len();
        for outlet in ground.input.outlets.iter().filter(|o| o.level.is_some()) {
            for node in ground.nodes_in(&outlet.area) {
                let (Some(level), Some(bed)) = (ground.held(node), ground.bed(node)) else { continue };
                if self.find(node, 16).is_none() {
                    self.index.insert((0, node), self.cells.len() as u32);
                    self.cells.push(Cell { node, level: 0, size: ground.cell, centre: ground.centre(node, 0), bed, held: Some(level), rim: false });
                }
            }
        }
        self.cells[first..].iter().map(|c| (c.held.unwrap_or(c.bed), c.bed))
    }

    /// Finds the cells again after a load.
    #[allow(clippy::cast_possible_truncation)]
    pub fn reindex(&mut self) {
        self.index = self.cells.iter().enumerate().map(|(i, c)| ((c.level, c.node), i as u32)).collect();
    }

    pub fn span(&self, cell: usize) -> std::ops::Range<usize> {
        self.face_at[cell] as usize..self.face_at[cell + 1] as usize
    }

    /// The cell a fine node lies in.
    pub fn find(&self, (x, y): Node, levels: u8) -> Option<u32> {
        (0..=levels).find_map(|l| self.index.get(&(l, (x >> l, y >> l))).copied())
    }

    /// `values` by fine cell, where `keep`.
    pub fn refine<T: Copy>(&self, values: &[T], keep: impl Fn(usize) -> bool) -> Map<Node, T> {
        let mut out = Map::default();
        for (i, c) in self.cells.iter().enumerate().filter(|(i, _)| keep(*i)) {
            let size = 1_i32 << c.level;
            for k in 0..size * size {
                out.insert((c.node.0 * size + k % size, c.node.1 * size + k / size), values[i]);
            }
        }
        out
    }
}

/// Every pair of cells that touch, found from the finer one (from the lower side where they are equal); where the water
/// falls over the edge between them, the lip and the place it lands at instead.
#[allow(clippy::cast_possible_truncation)]
fn faces(cells: &[Cell], index: &Map<(u8, Node), u32>, levels: u8, cuts: &Map<Edge, Cut>) -> (Vec<Face>, Vec<(Edge, usize, Node)>) {
    let mut faces = Vec::with_capacity(cells.len() * 2);
    let mut falls = Vec::new();
    for (i, c) in cells.iter().enumerate() {
        for (axis, up) in [(0, true), (1, true), (0, false), (1, false)] {
            let step = if up { 1 } else { -1 };
            let beside = if axis == 0 { (c.node.0 + step, c.node.1) } else { (c.node.0, c.node.1 + step) };
            let found = (c.level..levels).find_map(|l| {
                let by = l - c.level;
                index.get(&(l, (beside.0 >> by, beside.1 >> by))).map(|&j| (l, j))
            });
            let Some((level, j)) = found.filter(|&(l, _)| l > c.level || up) else { continue };
            debug_assert!(level >= c.level);
            let other = &cells[j as usize];
            if c.held.is_some() && other.held.is_some() {
                continue;
            }
            let (a, b) = if up { (i as u32, j) } else { (j, i as u32) };
            if let Some(cut) = cuts.get(&(c.node, axis)).filter(|_| up && level == 0) {
                let lip = if cut.back { b } else { a };
                let landing = cut.landing.and_then(|n| (0..levels).find_map(|l| index.get(&(l, (n.0 >> l, n.1 >> l))).map(|&at| (n, at))));
                if let Some((node, at)) = landing.filter(|l| l.1 != lip) {
                    let (a, b) = if cut.back { (at, lip) } else { (lip, at) };
                    falls.push(((c.node, axis), faces.len(), node));
                    faces.push(Face { a, b, axis, width: c.size * cut.width, distance: c.size, sill: cells[lip as usize].bed, fall: Some(usize::from(cut.back)) });
                }
                continue;
            }
            faces.push(Face { a, b, axis, width: c.size, distance: f64::midpoint(c.size, other.size), sill: c.bed.max(other.bed), fall: None });
        }
    }
    (faces, falls)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coarse_bed_is_the_mean_of_its_fine_ones_and_reads_the_ground_nowhere_else() {
        // The world ends at x = 3.
        let asked = std::sync::Mutex::new(Vec::new());
        let ground = |p: DVec2| {
            asked.lock().unwrap().push(p);
            (p.x < 3.0).then_some(p.x + 10.0 * p.y)
        };
        let input = NetworkInput { ground: &ground, inflows: &[], outlets: &[], pools: &[] };
        let mut fine = Ground::new(&input, 0.5);
        let mut coarse = Ground::new(&input, 0.5);
        for step in [1_u8, 2] {
            coarse.set_step(step);
            let size = 1_i32 << step;
            for n in [(0, 0), (1, -1), (-2, 3), (2, 0), (3, 0)] {
                let beds: Vec<f64> = (0..size * size).filter_map(|k| fine.bed((n.0 * size + k % size, n.1 * size + k / size))).collect();
                let count = i32::try_from(beds.len()).unwrap();
                let want = (2 * count >= size * size).then(|| beds.iter().sum::<f64>() / f64::from(count));
                let got = coarse.bed(n);
                assert!(got.is_some() == want.is_some() && got.zip(want).is_none_or(|(a, b)| (a - b).abs() < 1e-12), "step {step} at {n:?}: {got:?} for {want:?}");
            }
            assert_eq!(coarse.centre((0, 0), 0), DVec2::splat(0.25 * f64::from(size)));
        }
        let tiles = |g: &Ground<'_>| g.tiles();
        assert_eq!(tiles(&coarse), tiles(&fine), "the kept water is compared on the fine lattice");
        coarse.set_step(0);
        assert_eq!(coarse.bed((3, 1)), fine.bed((3, 1)));
        let middles = asked.lock().unwrap().iter().all(|p| ((p.x - 0.25) * 2.0).fract() == 0.0 && ((p.y - 0.25) * 2.0).fract() == 0.0);
        assert!(middles, "only at the middles of fine cells");
    }
}
