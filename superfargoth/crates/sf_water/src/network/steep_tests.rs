//! The drawn surface of a narrow brook down a steep, winding bed ("RF-6b Steep water"): does the ground show through it, how
//! rough is it in the turns, does a piece of it lie alone.

#![allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // lattice points

use std::collections::{BTreeMap, BTreeSet};

use glam::{DVec2, Vec3};

use super::super::{Area, Inflow, Network, NetworkInput, NetworkSettings, Outlet};
use super::NetworkMesh;

/// Spacing the surfaces are compared at.
const STEP: f64 = 0.125;

/// A brook down a hill: how steep along its course, how wide its bed, how far it swings to each side.
#[derive(Clone, Copy)]
struct Brook {
    grade: f64,
    width: f64,
    swing: f64,
    turned: f64,
}

const LENGTH: f64 = 24.0;
const WAVE: f64 = 16.0;

impl Brook {
    /// Its course, every quarter of a metre: place, way so far, how sharply it turns there (1/m).
    fn course(&self) -> Vec<(DVec2, f64, f64)> {
        let (mut way, mut last) = (0.0, None::<DVec2>);
        let k = std::f64::consts::TAU / WAVE;
        (-8..=(LENGTH * 4.0) as i32 + 8)
            .map(|i| {
                let x = f64::from(i) * 0.25;
                let p = DVec2::new(x, self.swing * (x * k).sin());
                way += last.map_or(0.0, |l| l.distance(p));
                last = Some(p);
                let (d, dd) = (self.swing * k * (x * k).cos(), -self.swing * k * k * (x * k).sin());
                (DVec2::from_angle(self.turned).rotate(p), way, (dd / (1.0 + d * d).powf(1.5)).abs())
            })
            .collect()
    }

    /// Ground as terrain has it: heights every half metre, straight between them.
    fn ground(self) -> impl Fn(DVec2) -> Option<f64> + Sync {
        let course = self.course();
        let long = course[course.len() - 1].1 / (LENGTH + 4.0);
        let height = move |p: DVec2| {
            let (d, way) = course.windows(2).map(|w| {
                let along = w[1].0 - w[0].0;
                let t = ((p - w[0].0).dot(along) / along.length_squared()).clamp(0.0, 1.0);
                (p.distance(w[0].0 + along * t), w[0].1 + (w[1].1 - w[0].1) * t)
            }).min_by(|a, b| a.0.total_cmp(&b.0)).expect("a course");
            let half = self.width * 0.5;
            let bed = -self.grade * way + if d < half { 0.12 * (d / half).powi(2) } else { 0.12 + (d - half) * 0.7 };
            let x = DVec2::from_angle(-self.turned).rotate(p).x;
            bed.min(-self.grade * (x + 2.0) * long + 1.2)
        };
        let texels = std::sync::Mutex::new(std::collections::HashMap::<(i32, i32), f64>::new());
        move |p| {
            let q = DVec2::from_angle(-self.turned).rotate(p);
            if q.x < -4.0 || q.x > LENGTH + 4.0 || q.y.abs() > 8.0 {
                return None;
            }
            let at = p / 0.5;
            let (low, t) = (at.floor(), at - at.floor());
            let h = |i: i32, j: i32| *texels.lock().unwrap().entry((low.x as i32 + i, low.y as i32 + j)).or_insert_with(|| height((low + DVec2::new(f64::from(i), f64::from(j))) * 0.5));
            Some((h(0, 0) * (1.0 - t.x) + h(1, 0) * t.x) * (1.0 - t.y) + (h(0, 1) * (1.0 - t.x) + h(1, 1) * t.x) * t.y)
        }
    }

    fn solve(self, ground: &(dyn Fn(DVec2) -> Option<f64> + Sync), cell_m: f64) -> Network {
        let course = self.course();
        let end = |from: usize, to: usize, half_width: f64| Area::Band { from: course[from].0, to: course[to].0, half_width };
        let n = course.len();
        let inflows = [Inflow { area: end(6, 8, self.width * 0.4), discharge: 0.5 }];
        let outlets = [Outlet { area: end(n - 5, n - 1, 4.0), level: None }];
        let set = NetworkSettings { cell_m, threads: 8, steps: 600, ..NetworkSettings::default() };
        Network::solve(&NetworkInput { ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &set).expect("a way out")
    }
}

/// Pieces of a set of lattice points, largest first.
fn pieces(points: &BTreeSet<(i32, i32)>) -> Vec<Vec<(i32, i32)>> {
    let mut left = points.clone();
    let mut out = Vec::new();
    while let Some(first) = left.pop_first() {
        let (mut piece, mut next) = (vec![first], 0);
        while next < piece.len() {
            let (x, y) = piece[next];
            next += 1;
            let found: Vec<_> = (-1..=1).flat_map(|j| (-1..=1).map(move |i| (x + i, y + j))).filter(|n| left.remove(n)).collect();
            piece.extend(found);
        }
        out.push(piece);
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.len()));
    out
}

/// `ground` drawn with a height every `spacing` metres.
fn every(ground: &impl Fn(DVec2) -> Option<f64>, spacing: f64, p: DVec2) -> Option<f64> {
    let (low, t) = ((p / spacing).floor(), p / spacing - (p / spacing).floor());
    let h = |x: f64, y: f64| ground((low + DVec2::new(x, y)) * spacing);
    Some((h(0.0, 0.0)? * (1.0 - t.x) + h(1.0, 0.0)? * t.x) * (1.0 - t.y) + (h(0.0, 1.0)? * (1.0 - t.x) + h(1.0, 1.0)? * t.x) * t.y)
}

fn quantile(mut v: Vec<f64>, q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(((v.len().max(1) - 1) as f64 * q) as usize).copied().unwrap_or(0.0)
}

fn at(mesh: &NetworkMesh, v: u32) -> Vec3 {
    Vec3::from(mesh.positions[v as usize])
}

#[test]
#[ignore = "measurement: steep winding brooks, the drawn surface against the drawn ground and a solve on cells half as wide"]
#[allow(clippy::too_many_lines)]
fn measure_steep_brooks() {
    for (grade, width, swing, turned) in [(0.15, 1.8, 3.0, 0.5), (0.3, 1.8, 3.0, 0.5), (0.3, 3.0, 3.0, 0.5), (0.3, 1.0, 3.0, 0.5)] {
        let brook = Brook { grade, width, swing, turned };
        let ground = brook.ground();
        let begun = std::time::Instant::now();
        let water = brook.solve(&ground, 0.5);
        let solved = begun.elapsed().as_secs_f64();
        let fine = brook.solve(&ground, 0.25);
        println!("STEEP grade {grade} width {width}: rest {} {} in {solved:.1} s, fine {} {} in {:.1} s", water.rest.settled, water.rest.steps, fine.rest.settled, fine.rest.steps, begun.elapsed().as_secs_f64() - solved);
        println!("STEEP   {} and {} cells, {} and {} grids, {} and {} falls, out {:.3?} and {:.3?}", water.cells().count(), fine.cells().count(), water.rest.grids, fine.rest.grids, water.falls().len(), fine.falls().len(), water.rest.outflow, fine.rest.outflow);
        let mesh = water.mesh(&ground, DVec2::ZERO);
        let drawn = mesh.raster(STEP);
        let course = brook.course();
        // The ground as it is drawn near, then beyond 48 m and 96 m (`CdlodSettings::lod0_range`).
        for spacing in [0.5, 1.0, 2.0] {
        let ground = |p: DVec2| every(&ground, spacing, p);
        let on_way = |p: DVec2| course.iter().min_by(|a, b| a.0.distance(p).total_cmp(&b.0.distance(p))).map(|c| (c.1, c.2)).expect("a course");
        let inner = |p: DVec2| (5.0..course[course.len() - 1].1 - 6.0).contains(&on_way(p).0);
        let place = |k: &(i32, i32)| DVec2::new(f64::from(k.0), f64::from(k.1)) * STEP;
        // Where the finer water stands 5 cm deep or more, the drawn one should cover the ground.
        let (mut all, mut through, mut bare, mut off) = (0, Vec::new(), 0, Vec::new());
        for c in fine.cells().filter(|c| c.water.depth > 0.05 && inner(c.centre)) {
            let key = ((c.centre.x / STEP).round() as i32, (c.centre.y / STEP).round() as i32);
            let Some((g, s)) = ground(place(&key)).zip(fine.sample(place(&key))) else { continue };
            all += 1;
            let Some(y) = drawn.get(&key) else { bare += 1; continue };
            if *y < g { through.push(g - y); }
            off.push(y - s.level);
        }
        let seen: BTreeSet<(i32, i32)> = drawn.iter().filter(|(k, y)| inner(place(k)) && ground(place(k)).is_some_and(|g| **y > g)).map(|(k, _)| *k).collect();
        let wide = seen.iter().filter(|k| fine.sample(place(k)).is_none_or(|s| s.depth < 0.01)).count();
        // The fold between two triangles that share an edge, in bends and in straights.
        let mut sides: BTreeMap<(u32, u32), Vec<Vec3>> = BTreeMap::new();
        for t in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|v| at(&mesh, v));
            let middle = ((a + b + c) / 3.0).as_dvec3();
            let flat = DVec2::new(middle.x, middle.z);
            if ground(flat).is_some_and(|g| g < middle.y) && inner(flat) {
                for (i, j) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    sides.entry((i.min(j), i.max(j))).or_default().push((b - a).cross(c - a).normalize());
                }
            }
        }
        let (mut bend, mut straight) = (Vec::new(), Vec::new());
        for ((a, _), n) in sides.iter().filter(|(_, n)| n.len() == 2) {
            let p = at(&mesh, *a).as_dvec3();
            let angle = f64::from(n[0].dot(n[1]).clamp(-1.0, 1.0).acos()).to_degrees();
            if on_way(DVec2::new(p.x, p.z)).1 > 0.15 { bend.push(angle) } else { straight.push(angle) }
        }
        let m2 = |n: usize| n as f64 * STEP * STEP;
        let q = |v: &Vec<f64>, at: f64| quantile(v.clone(), at);
        println!("STEEP   ground every {spacing} m: ground through {:.1} % (median {:.3}, 95 % {:.3}, most {:.3} m), no mesh {:.1} %, too wide {:.1} of {:.1} m2; level off median {:.3}, 5 % {:.3}, 95 % {:.3}", 100.0 * through.len() as f64 / f64::from(all), q(&through, 0.5), q(&through, 0.95), q(&through, 1.0), 100.0 * f64::from(bare) / f64::from(all), m2(wide), m2(seen.len()), q(&off, 0.5), q(&off, 0.05), q(&off, 0.95));
        println!("STEEP   fold in bends {:.1} / {:.1} (median / 95 %), straights {:.1} / {:.1} degrees; {} pieces, largest {:.2?} m2", q(&bend, 0.5), q(&bend, 0.95), q(&straight, 0.5), q(&straight, 0.95), pieces(&seen).len(), pieces(&seen).iter().take(4).map(|p| m2(p.len())).collect::<Vec<_>>());
        }
    }
}
