//! RF-6 "Cuts": falls on synthetic channels.

use std::collections::HashSet;

use glam::DVec2;

use super::{Area, Inflow, Network, NetworkInput, NetworkSettings, Outlet, Pool};

const G: f64 = 9.81;
const WIDTH: f64 = 8.0;
pub(super) const Q: f64 = 6.0;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn band(x: f64, half_width: f64) -> Area {
    Area::Band { from: v(x, -30.0), to: v(x, 30.0), half_width }
}

/// A channel along +x that goes down `step` at x = 40, with a rock on the lip where `rock`.
pub(super) fn stepped(step: f64, rock: bool) -> impl Fn(DVec2) -> Option<f64> + Sync {
    move |p: DVec2| {
        let bed = -0.003 * p.x - if p.x > 40.0 { step } else { 0.0 };
        let bank = (p.y.abs() - WIDTH * 0.5).max(0.0) * 4.0;
        let rock = if rock && p.distance(v(39.0, 1.0)) < 1.6 { 3.0 } else { 0.0 };
        (p.x > 0.0 && p.x < 90.0 && p.y.abs() < 20.0).then_some(bed + bank + rock)
    }
}

pub(super) fn solve(ground: &(dyn Fn(DVec2) -> Option<f64> + Sync), outlet: Option<f64>) -> Network {
    let inflows = [Inflow { area: Area::Band { from: v(4.0, -3.0), to: v(4.0, 3.0), half_width: 2.0 }, discharge: Q }];
    let outlets = [Outlet { area: band(88.0, 2.5), level: outlet }];
    let set = NetworkSettings { cell_m: 0.5, ..NetworkSettings::default() };
    let water = Network::solve(&NetworkInput { ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &set).expect("a way out");
    println!("{:?}", water.rest);
    for f in water.falls() {
        println!("  fall of {:.3} m3/s, {:.2} m, {} points, first {:?} -> {:?}", f.discharge, f.drop, f.lip.len(), f.lip[0], f.foot[0]);
    }
    assert!(water.rest.settled);
    water
}

fn close(a: f64, b: f64, share: f64, what: &str) {
    assert!((a - b).abs() <= share * b.abs(), "{what}: {a} against {b}");
}

#[test]
fn the_same_water_above_in_the_fall_and_below() {
    let ground = stepped(3.0, false);
    let water = solve(&ground, None);
    let [fall] = water.falls() else { panic!("one fall, not {}", water.falls().len()) };
    let section = |x: f64| -water.through(v(x, -19.0), v(x, 19.0));
    for (what, q) in [("above", section(20.0)), ("fall", fall.discharge), ("below", section(70.0)), ("out", water.rest.outflow[0])] {
        close(q, Q, 1e-5, what);
    }
    close(fall.lip.iter().map(|l| l.width * l.unit_discharge).sum(), Q, 1e-5, "the lip's points");
    close(fall.lip.iter().map(|l| l.width).sum(), WIDTH, 0.15, "the lip's length");
    assert_eq!(fall.lip.len(), fall.foot.len());
    // At the edge the water stands at its critical depth.
    let middle = fall.lip.iter().min_by(|a, b| a.at.y.abs().total_cmp(&b.at.y.abs())).unwrap();
    close(middle.depth, (middle.unit_discharge.powi(2) / G).cbrt(), 0.02, "critical depth");
    close(middle.velocity.length() * middle.depth, middle.unit_discharge, 1e-9, "speed");
    assert!((middle.at.x - 40.0).abs() < 1e-9 && middle.velocity.x > 1.0 && fall.drop > 2.5 && fall.drop < 3.5);
    for (l, f) in fall.lip.iter().zip(&fall.foot) {
        assert!(f.at.x > l.at.x && f.level < l.level - 2.0, "{l:?} {f:?}");
    }

    // Nothing hangs in the air: each side of the edge has its own water, in the query and in the mesh.
    for k in 0..60 {
        let p = v(39.0 + f64::from(k) * 0.05, 0.1);
        let Some(s) = water.sample(p) else { continue };
        assert!(if p.x < 40.0 { s.level > -0.3 } else { s.level < -2.0 }, "{p} {s:?}");
    }
    let mesh = water.mesh(&ground, DVec2::ZERO);
    for t in mesh.indices.as_chunks::<3>().0 {
        let y = t.map(|i| mesh.positions[i as usize]);
        if y.iter().all(|p| p[2].abs() < 3.5) {
            let [low, high] = [f32::min, f32::max].map(|f| y.iter().map(|p| p[1]).reduce(f).unwrap());
            assert!(high - low < 0.5, "stretched: {y:?}");
        }
    }
}

#[test]
fn a_low_step_is_no_fall_and_a_drowned_one_neither() {
    let water = solve(&stepped(1.5, false), None);
    assert!(water.falls().is_empty());
    close(water.rest.outflow[0], Q, 0.01, "out");
    // The same 3 m step with the water below up over the lip.
    let water = solve(&stepped(3.0, false), Some(0.6));
    assert!(water.falls().is_empty());
    close(water.rest.outflow[0], Q, 0.01, "out");
    let (above, below) = (water.sample(v(35.0, 0.0)).unwrap().level, water.sample(v(45.0, 0.0)).unwrap().level);
    assert!((above - below).abs() < 0.2, "{above} {below}");
}

#[test]
fn a_rock_on_the_lip_parts_the_fall() {
    let water = solve(&stepped(3.0, true), None);
    let falls = water.falls();
    assert_eq!(falls.len(), 2);
    close(falls.iter().map(|f| f.discharge).sum(), Q, 1e-5, "both parts");
    let side = |f: &super::Fall| f.lip.iter().map(|l| l.at.y.partial_cmp(&1.0)).collect::<HashSet<_>>().len();
    assert!(falls.iter().all(|f| side(f) == 1 && f.discharge > 0.3), "one on each side of the rock");
}

#[test]
fn a_slanted_lip_is_as_long_as_it_is() {
    // The edge runs at 45 degrees across the channel.
    let ground = |p: DVec2| stepped(0.0, false)(p).map(|b| b - if p.x + p.y > 40.0 { 3.0 } else { 0.0 });
    let water = solve(&ground, None);
    close(water.falls().iter().map(|f| f.discharge).sum(), Q, 1e-5, "falls");
    close(water.falls().iter().flat_map(|f| &f.lip).map(|l| l.width).sum(), WIDTH * 2.0_f64.sqrt(), 0.15, "length");
}

#[test]
fn a_still_lake_over_a_dry_cliff_does_not_leak() {
    // A bowl, its rim 1 m over the water, and 10 m down behind the rim; a shelf that drops 4 m under water.
    let ground = |p: DVec2| {
        let r = p.length();
        Some(if r < 12.0 { -6.0 } else if r < 20.0 { -2.0 } else if r < 23.0 { 1.0 } else { -10.0 })
    };
    let set = NetworkSettings { cell_m: 0.5, ..NetworkSettings::default() };
    let water = Network::solve(&NetworkInput { ground: &ground, inflows: &[], outlets: &[], pools: &[Pool { at: DVec2::ZERO, level: 0.0 }] }, &set).expect("a lake");
    assert!(water.rest.settled && water.falls().is_empty());
    for c in water.cells() {
        assert!(c.centre.length() < 20.0 || c.water.depth == 0.0, "{c:?}");
        assert!(c.centre.length() > 20.0 || (c.water.level.abs() < 1e-9 && c.water.current.length() < 1e-12), "{c:?}");
    }
}

/// Water that comes thinner than the film, down steep ground: `discharge` from a pond at the top into what lies at x = 20.
fn trickle(ground: &(dyn Fn(DVec2) -> Option<f64> + Sync), discharge: f64) -> Network {
    let inflows = [Inflow { area: Area::Disc { centre: v(5.0, 0.0), radius: 2.0 }, discharge }];
    let outlets = [Outlet { area: band(46.0, 2.5), level: None }];
    let set = NetworkSettings { steps: 600, ..NetworkSettings::default() };
    let water = Network::solve(&NetworkInput { ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &set).expect("a way out");
    println!("{:?}", water.rest);
    assert!(water.rest.settled, "{:?}", water.rest);
    close(water.rest.outflow[0], discharge, 1e-3, "what leaves");
    water
}

/// Such water was taken for dry ground, and the pool it fills was emptied at every new grid: a new one each 4 steps, for ever.
#[test]
fn a_pool_fed_by_a_film_fills_and_the_water_rests() {
    let ground = |p: DVec2| {
        let bed = if p.x < 9.0 { 4.0 } else if p.x < 10.0 { 4.2 } else if p.x < 20.0 { 4.2 - 0.4 * (p.x - 10.0) } else if p.x < 30.0 { -1.0 } else { 0.2 - 0.01 * (p.x - 30.0) };
        (p.x > 0.0 && p.x < 49.0 && p.y.abs() < 12.0).then(|| bed + (p.y.abs() - 4.0).max(0.0) * 4.0)
    };
    let water = trickle(&ground, 0.1);
    assert!(water.sample(v(25.0, 0.0)).expect("a pool").depth > 1.1);
    assert!(water.cells().filter(|c| c.centre.x > 13.0 && c.centre.x < 18.0).all(|c| c.water.depth < 0.02), "only a film feeds it");
}

/// A ragged cliff: pits and knobs of `rough` metres on its edge and face, water slops into them and out again.
fn ragged(rough: f64) -> impl Fn(DVec2) -> Option<f64> + Sync {
    move |p: DVec2| {
        let bed = if p.x < 18.0 { 8.2 - 0.02 * p.x } else { (7.84 - 1.2 * (p.x - 18.0)).max(0.5 - 0.01 * p.x) };
        let near = (1.0 - (p.x - 20.5).abs() / 5.0).max(0.0);
        let knobs = rough * near * (p.x * 2.1 + 0.4).sin() * (p.y * 1.7 + 0.9).sin();
        (p.x > 0.0 && p.x < 49.0 && p.y.abs() < 12.0).then(|| bed + knobs + (p.y.abs() - 4.0).max(0.0) * 4.0)
    }
}

#[test]
fn a_ragged_fall_comes_to_rest_with_all_its_water() {
    for (rough, discharge) in [(1.4, 1.0), (2.0, 0.1), (2.0, 1.0)] {
        trickle(&ragged(rough), discharge);
    }
}

/// On the Odai's cliff the same wet cells asked for a new grid for ever: films dropped and back, water taken for falling.
#[test]
fn a_cell_that_once_asked_for_more_ground_is_never_an_edge_again() {
    let ground = ragged(1.4);
    let input = NetworkInput { ground: &ground, inflows: &[], outlets: &[], pools: &[] };
    let set = NetworkSettings::default();
    // Water on the shelf only; the cells asked for lie down the cliff's face, where no water is left.
    let mut ground = super::grid::Ground::new(&input, set.cell_m);
    let mut grid = |reached: &[(i32, i32)]| {
        let mut water = super::grid::Map::default();
        water.insert((10, 0), 8.3);
        let kept = super::falls::Kept { reached: reached.iter().copied().collect(), ..Default::default() };
        super::grid::Grid::new(&mut ground, &mut water, &super::grid::Map::default(), &kept, &set)
    };
    let asked = [(23, 0), (24, 1), (25, -2)];
    assert!(grid(&[]).find(asked[0], 8).is_none());
    let grid = grid(&asked);
    for n in asked {
        assert!(!grid.cells[grid.find(n, 8).expect("a cell") as usize].rim, "{n:?}");
    }
}
