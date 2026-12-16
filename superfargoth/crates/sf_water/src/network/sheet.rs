//! The falling water itself (RF-6d): one sheet of triangles for each unbroken piece of a [`Fall`], from the lip's own mesh
//! vertices down to the water at the foot.
//!
//! Each corner of the lip sends one column down: water in free flight from the lip's speed, and where the ground is in the way,
//! water that slides on it under gravity and the river bed's own friction (Manning, as the network) until the ground falls away
//! again. The surface drawn is the outer one, the water's thickness over the rock; thickness = flow per metre / speed, so the sheet
//! thins as it speeds up. Strands and holes are the material's: only where the lip carries less than [`FALL_MIN_FLOW`] there is no
//! sheet at all. Every vertex knows how long its water has been falling: a pattern laid out by that time moves at the water's speed.

use glam::{DVec2, DVec3};
use sf_tunables::{Def, Group, Lifetime, Scope, Source, Unit, def};

use super::{Fall, LipPoint, NetworkSample};

const GRAVITY: f64 = 9.81; // tunables: const (physics)
/// Step of a column's flight, seconds.
const STEP_S: f64 = 1.0 / 120.0; // tunables: const (maths: the integrator's step)
/// Steps a column has at most: 20 s.
const STEPS: usize = 2400; // tunables: const (capacity)
/// Corners each way a lip's line and speed are evened out over: the stairs of a slanted lip.
const ALONG: usize = 2; // tunables: const (maths: as the falls' own)
/// Seconds the stairs are gone after.
const EVEN_S: f64 = 0.25; // tunables: const (maths: the stairs, under half a cell, go slower than the water does)
/// How far under the water at the foot the sheet ends, metres.
const UNDER_M: f64 = 0.15; // tunables: const (maths: more than the pool's surface and its mesh differ by)
/// Rows of one sheet.
const ROWS: (usize, usize) = (5, 33); // tunables: const (capacity)
/// Share of its width a sheet may lose on the way down by its sides running together.
const NARROW: f64 = 0.6; // tunables: const (maths: columns never cross)

/// `water.fall.min_flow`: [`SheetSettings::min_flow`].
pub const FALL_MIN_FLOW: Def<f64> = def!("water.fall.min_flow" = 0.01_f64)
    .range(0.0, 1.0)
    .help("Waterfalls: a part of the lip that carries less water than this, m3/s for each metre, has no sheet")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

/// `water.fall.row_m`: [`SheetSettings::row_m`].
pub const FALL_ROW_M: Def<f64> = def!("water.fall.row_m" = 0.35_f64)
    .range(0.1, 5.0)
    .unit(Unit::Meters)
    .help("Waterfalls: height of one row of the sheet's triangles (smaller = rounder over the lip and the rocks)")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .lifetime(Lifetime::Restart)
    .group(Group::Water);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetSettings {
    /// Flow per metre of lip under which nothing is drawn, m²/s.
    pub min_flow: f64,
    /// Length of a row, metres.
    pub row_m: f64,
    /// Roughness of the rock ([`super::NetworkSettings::manning`]).
    pub manning: f64,
}

impl Default for SheetSettings {
    fn default() -> Self {
        Self { min_flow: FALL_MIN_FLOW.default_value(), row_m: FALL_ROW_M.default_value(), manning: super::NETWORK_MANNING_N.default_value() }
    }
}

/// One column of a sheet, for what makes spray, foam and sound: world places.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FallColumn {
    pub lip: DVec3,
    /// On the receiving water's surface, or the ground where it is dry.
    pub foot: DVec3,
    /// Depth of the receiving water.
    pub foot_depth: f64,
    /// Lip that belongs to it, metres.
    pub width: f64,
    /// m³/s for each metre of lip.
    pub unit_discharge: f64,
    /// Seconds from the lip to the foot.
    pub time: f64,
    /// Velocity at the foot, m/s.
    pub landing: DVec3,
    /// Share of the way it slid on rock.
    pub on_rock: f64,
}

/// One unbroken sheet. Vertices row by row, `columns.len()` to a row, the first row on the lip; XZ around an origin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FallSheet {
    pub positions: Vec<[f32; 3]>,
    /// Out of the fall; up at the lip, as the river's.
    pub normals: Vec<[f32; 3]>,
    /// The water's horizontal velocity, XZ m/s.
    pub flow: Vec<[f32; 2]>,
    /// (Metres along the lip, seconds since the lip, metres since the lip, metres left to the foot.)
    pub fall: Vec<[f32; 4]>,
    /// (Flow per metre of width here m²/s, speed m/s, metres from the nearer side, 1 = on rock.)
    pub sheet: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
    pub columns: Vec<FallColumn>,
    /// Means over what falls, as [`Fall`]'s.
    pub drop: f64,
    pub discharge: f64,
}

#[derive(Clone, Copy, Default)]
struct Point {
    at: DVec3,
    velocity: DVec3,
    time: f64,
    way: f64,
    rock: f64,
}

/// A piece of lip and the (level, depth) of the water it falls into.
type Piece = (LipPoint, (f64, f64));

/// A corner of the lip as its column leaves it.
#[derive(Clone, Copy)]
struct Start {
    at: DVec3,
    /// From the corner to the evened-out lip.
    even: DVec2,
    velocity: DVec2,
    unit: f64,
    foot: (f64, f64),
}

impl Fall {
    /// The sheets of this fall over `ground` (the function the network was solved on) into `water` (the network's
    /// [`super::Network::sample`]), around `origin`.
    #[must_use]
    pub fn sheets(&self, ground: &dyn Fn(DVec2) -> Option<f64>, water: &dyn Fn(DVec2) -> Option<NetworkSample>, origin: DVec2, settings: &SheetSettings) -> Vec<FallSheet> {
        let mut runs: Vec<Vec<Piece>> = Vec::new();
        let mut open = false;
        for (l, f) in self.lip.iter().zip(&self.foot) {
            if l.unit_discharge < settings.min_flow {
                open = false;
                continue;
            }
            match runs.last_mut().filter(|r| open && r.last().is_some_and(|(b, _)| b.edge[1] == l.edge[0])) {
                Some(run) => run.push((*l, (f.level, f.depth))),
                None => runs.push(vec![(*l, (f.level, f.depth))]),
            }
            open = true;
        }
        runs.into_iter().map(|run| sheet(run, ground, water, origin, settings)).collect()
    }
}

/// The columns' starts, in an order that has the sheet's front outside.
#[allow(clippy::cast_precision_loss)]
fn starts(run: &mut [Piece]) -> Vec<Start> {
    let flow: DVec2 = run.iter().map(|(l, _)| l.velocity * l.unit_discharge).sum();
    if (run[run.len() - 1].0.edge[1].at - run[0].0.edge[0].at).perp_dot(flow) > 0.0 {
        run.reverse();
        for (l, _) in run.iter_mut() {
            l.edge.reverse();
        }
    }
    let edges: Vec<_> = std::iter::once(run[0].0.edge[0]).chain(run.iter().map(|(l, _)| l.edge[1])).collect();
    let last = edges.len() - 1;
    let mut starts: Vec<Start> = (0..=last)
        .map(|k| {
            let m = ALONG.min(k).min(last - k);
            let line = edges[k - m..=k + m].iter().map(|e| e.at).sum::<DVec2>() / (2 * m + 1) as f64;
            let near = &run[k.saturating_sub(ALONG)..(k + ALONG).min(last)];
            let width: f64 = near.iter().map(|(l, _)| l.width).sum();
            let amount: f64 = near.iter().map(|(l, _)| l.width * l.unit_discharge).sum();
            let mean = |f: &dyn Fn(&Piece) -> f64| near.iter().map(|p| f(p) * p.0.width * p.0.unit_discharge).sum::<f64>() / amount;
            Start {
                at: DVec3::new(edges[k].at.x, edges[k].level, edges[k].at.y),
                even: line - edges[k].at,
                velocity: DVec2::new(mean(&|p| p.0.velocity.x), mean(&|p| p.0.velocity.y)),
                unit: amount / width,
                foot: (mean(&|p| p.1.0), mean(&|p| p.1.1)),
            }
        })
        .collect();
    // Neighbours that would meet on the way down, or leave along the lip, share their speed until they do not.
    for _ in 0..64 {
        let crossing = starts.windows(2).any(|w| {
            let side = (w[1].at + DVec3::new(w[1].even.x, 0.0, w[1].even.y) - w[0].at - DVec3::new(w[0].even.x, 0.0, w[0].even.y)).to_array();
            let side = DVec2::new(side[0], side[2]);
            let time = (2.0 * (w[0].at.y - w[0].foot.0).max(0.0) / GRAVITY).sqrt();
            (w[1].velocity - w[0].velocity).dot(side) * time < -NARROW * side.length_squared() || w.iter().any(|s| side.perp_dot(s.velocity) >= 0.0)
        });
        if !crossing {
            break;
        }
        let before: Vec<DVec2> = starts.iter().map(|s| s.velocity).collect();
        for (k, s) in starts.iter_mut().enumerate() {
            s.velocity = (before[k.saturating_sub(1)] + 2.0 * before[k] + before[(k + 1).min(last)]) * 0.25;
        }
    }
    starts
}

/// The way one column's water takes; its last point is where the sheet ends.
#[allow(clippy::cast_precision_loss)]
fn fly(start: &Start, ground: &dyn Fn(DVec2) -> Option<f64>, water: &dyn Fn(DVec2) -> Option<NetworkSample>, settings: &SheetSettings) -> (Vec<Point>, FallColumn) {
    const REACH: f64 = 0.25; // tunables: const (maths: the ground's slope is read over half a metre)
    let flat = |p: DVec3| DVec2::new(p.x, p.z);
    let lip = start.at.y;
    let mut free = start.at;
    let mut p = Point { at: start.at, velocity: DVec3::new(start.velocity.x, 0.0, start.velocity.y), ..Point::default() };
    let mut way = vec![p];
    let (mut level, mut depth) = start.foot;
    for step in 1..=STEPS {
        p.time = step as f64 * STEP_S;
        free += p.velocity * STEP_S - DVec3::Y * (0.5 * GRAVITY * STEP_S * STEP_S);
        p.velocity.y -= GRAVITY * STEP_S;
        let gone = (p.time / EVEN_S).min(1.0);
        let even = start.even * gone * gone * (3.0 - 2.0 * gone);
        let shift = DVec3::new(even.x, 0.0, even.y);
        let mut at = free + shift;
        let speed = p.velocity.length().max(0.05);
        let thick = (start.unit / speed).min(lip - level) * (p.time / 0.1).min(1.0);
        p.rock = 0.0;
        if let Some(under) = ground(flat(at)) {
            let slope = [DVec2::X, DVec2::Y].map(|a| {
                let (low, high) = (ground(flat(at) - a * REACH).unwrap_or(under), ground(flat(at) + a * REACH).unwrap_or(under));
                (high - low) / (2.0 * REACH)
            });
            let out = DVec3::new(-slope[0], 1.0, -slope[1]).normalize();
            let clear = (at.y - under) * out.y;
            if clear < thick {
                at += out * (thick - clear);
                free = at - shift;
                p.velocity -= out * p.velocity.dot(out).min(0.0);
                let drag = GRAVITY * (settings.manning * speed).powi(2) / thick.max(0.005).powf(4.0 / 3.0);
                p.velocity *= 1.0 - (drag * STEP_S / speed).min(0.5);
                p.rock = 1.0;
            }
        }
        if let Some(w) = water(flat(at)).filter(|w| w.depth > 0.0 && w.level < f64::midpoint(lip, start.foot.0)) {
            (level, depth) = (w.level, w.depth);
        }
        p.way += at.distance(p.at);
        p.at = at;
        way.push(p);
        let stuck = p.rock > 0.0 && p.velocity.length() < 0.2;
        if at.y <= level - UNDER_M || stuck || (p.rock > 0.0 && at.y <= level + 0.5 * thick) || step == STEPS {
            break;
        }
    }
    let end = way.len() - 1;
    let foot = way.iter().find(|q| q.at.y <= level).unwrap_or(&way[end]);
    let column = FallColumn {
        lip: start.at,
        foot: DVec3::new(foot.at.x, level, foot.at.z),
        foot_depth: depth,
        unit_discharge: start.unit,
        time: foot.time,
        landing: foot.velocity,
        on_rock: way.iter().map(|q| q.rock).sum::<f64>() / way.len() as f64,
        width: 0.0,
    };
    way[end].at.y = way[end].at.y.min(level - UNDER_M.min(depth));
    (way, column)
}

#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::needless_pass_by_value)]
fn sheet(mut run: Vec<Piece>, ground: &dyn Fn(DVec2) -> Option<f64>, water: &dyn Fn(DVec2) -> Option<NetworkSample>, origin: DVec2, settings: &SheetSettings) -> FallSheet {
    let starts = starts(&mut run);
    let across: Vec<f64> = starts.iter().scan((None, 0.0), |(before, sum), s| {
        let at = DVec2::new(s.at.x, s.at.z) + s.even;
        *sum += before.replace(at).map_or(0.0, |b: DVec2| b.distance(at));
        Some(*sum)
    }).collect();
    let (count, whole) = (starts.len(), across[starts.len() - 1]);
    let mut out = FallSheet::default();
    let mut ways = Vec::with_capacity(count);
    for (k, start) in starts.iter().enumerate() {
        let (way, mut column) = fly(start, ground, water, settings);
        column.width = 0.5 * (across[(k + 1).min(count - 1)] - across[k.saturating_sub(1)]);
        out.columns.push(column);
        ways.push(way);
    }
    out.discharge = out.columns.iter().map(|c| c.width * c.unit_discharge).sum();
    out.drop = out.columns.iter().map(|c| c.width * c.unit_discharge * (c.lip.y - c.foot.y)).sum::<f64>() / out.discharge;
    let longest = ways.iter().map(|w| w[w.len() - 1].way).fold(0.0, f64::max);
    let rows = ((longest / settings.row_m.max(0.01)).ceil() as usize + 1).clamp(ROWS.0, ROWS.1);
    // Rows closer together where the sheet bends over the lip.
    let mut grid: Vec<Vec<Point>> = (0..rows)
        .map(|r| {
            let share = (r as f64 / (rows - 1) as f64).powf(1.5);
            ways.iter().map(|way| {
                let want = share * way[way.len() - 1].way;
                let b = way.partition_point(|p| p.way < want).clamp(1, way.len() - 1);
                let (from, to) = (way[b - 1], way[b]);
                let t = if r + 1 == rows { 1.0 } else { ((want - from.way) / (to.way - from.way).max(1e-9)).clamp(0.0, 1.0) };
                let mix = |a: f64, b: f64| a + (b - a) * t;
                Point { at: from.at.lerp(to.at, t), velocity: from.velocity.lerp(to.velocity, t), time: mix(from.time, to.time), way: want, rock: mix(from.rock, to.rock) }
            }).collect()
        })
        .collect();
    // Sides the banks push in never pass their neighbours: from the middle out, each column keeps a part of its place.
    let flat = |p: DVec3| DVec2::new(p.x, p.z);
    for row in grid.iter_mut().skip(1) {
        let middle = count / 2;
        for (k, from) in (middle + 1..count).map(|k| (k, k - 1)).chain((0..middle).rev().map(|k| (k, k + 1))) {
            let side = flat(starts[k].at) + starts[k].even - flat(starts[from].at) - starts[from].even;
            let short = (1.0 - NARROW) * 0.5 - flat(row[k].at - row[from].at).dot(side) / side.length_squared().max(1e-9);
            if short > 0.0 {
                row[k].at += DVec3::new(side.x, 0.0, side.y) * short;
            }
        }
    }
    // Patterns of two falls side by side are not the same.
    let seed = (starts[0].at.x * 7.31 + starts[0].at.z * 3.17).rem_euclid(256.0);
    for (r, row) in grid.iter().enumerate() {
        for (k, p) in row.iter().enumerate() {
            let (left, right) = (k.saturating_sub(1), (k + 1).min(count - 1));
            let side = row[right].at - row[left].at;
            let down = grid[(r + 1).min(rows - 1)][k].at - grid[r.saturating_sub(1)][k].at;
            let normal = if r == 0 { DVec3::Y } else { side.cross(down).normalize_or(DVec3::Y) };
            let wide = DVec2::new(side.x, side.z).length() / (across[right] - across[left]).max(1e-6);
            let at = DVec3::new(p.at.x - origin.x, p.at.y, p.at.z - origin.y);
            out.positions.push(at.as_vec3().to_array());
            out.normals.push(normal.as_vec3().to_array());
            out.flow.push([p.velocity.x as f32, p.velocity.z as f32]);
            out.fall.push([(seed + across[k]) as f32, p.time as f32, p.way as f32, (ways[k][ways[k].len() - 1].way - p.way) as f32]);
            out.sheet.push([(starts[k].unit / wide.clamp(0.25, 4.0)) as f32, p.velocity.length() as f32, across[k].min(whole - across[k]) as f32, p.rock as f32]);
            if r + 1 < rows && k + 1 < count {
                let a = u32::try_from(r * count + k).unwrap_or(0);
                let n = u32::try_from(count).unwrap_or(0);
                out.indices.extend([a, a + 1, a + n, a + 1, a + n + 1, a + n]);
            }
        }
    }
    out
}
