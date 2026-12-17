//! RF-6a on synthetic ground: what must hold exactly at rest.

use glam::DVec2;

use super::{Area, Inflow, Network, NetworkError, NetworkInput, NetworkSettings, Outlet, Pool};

const G: f64 = 9.81;

fn settings() -> NetworkSettings {
    NetworkSettings::default()
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(x: f64, half: f64, half_width: f64) -> Area {
    Area::Band { from: v(x, -half), to: v(x, half), half_width }
}

fn solve(ground: &(dyn Fn(DVec2) -> Option<f64> + Sync), inflows: &[Inflow], outlets: &[Outlet], settings: &NetworkSettings) -> Network {
    let water = Network::solve(&NetworkInput { ground, inflows, outlets, pools: &[] }, settings).expect("a way out");
    println!("{:?}, {} cells", water.rest, water.cells().count());
    assert_sane(&water);
    water
}

fn assert_sane(water: &Network) {
    for c in water.cells() {
        let w = c.water;
        assert!(w.level.is_finite() && w.current.is_finite() && w.agitation.is_finite(), "{c:?}");
        assert!(w.depth >= 0.0, "{c:?}");
    }
}

fn assert_close(a: f64, b: f64, share: f64, what: &str) {
    assert!((a - b).abs() <= share * b.abs(), "{what}: {a} against {b}");
}

/// Flows along +x between `x` = 0 and `length`: `width` of bed, steep banks, walls at the ends.
fn channel(width: f64, slope: f64, length: f64) -> impl Fn(DVec2) -> Option<f64> + Sync {
    move |p: DVec2| (p.x > 0.0 && p.x < length).then(|| -slope * p.x + (p.y.abs() - width * 0.5).max(0.0) * 4.0)
}

/// Manning in a wide channel.
fn normal_depth(per_metre: f64, slope: f64, manning: f64) -> f64 {
    (per_metre * manning / slope.sqrt()).powf(0.6)
}

#[test]
fn a_still_lake_over_an_uneven_bed_stays_flat_and_still() {
    let ground = |p: DVec2| Some(p.length_squared() / 400.0 - 9.0 + (p.x * 0.31).sin() * (p.y * 0.23).cos() * 3.0);
    let level = 0.0;
    let water = Network::solve(&NetworkInput { ground: &ground, inflows: &[], outlets: &[], pools: &[Pool { at: DVec2::ZERO, level }] }, &settings()).expect("a lake");
    assert!(water.rest.settled, "{:?}", water.rest);
    let mut wet = 0;
    for c in water.cells().filter(|c| c.water.depth > 0.0) {
        wet += 1;
        assert!((c.water.level - level).abs() < 1e-12, "{c:?}");
        assert!(c.water.current.length() < 1e-12, "{c:?}");
    }
    assert!(wet > 300, "{wet}");
    assert!(water.cells().map(|c| c.size).fold(0.0, f64::max) > 1.0, "the middle is coarser");
}

/// The same lake with an outlet at its own level, started far from flat.
#[test]
fn a_disturbed_lake_comes_to_the_level_outside() {
    let ground = |p: DVec2| Some(p.length_squared() / 400.0 - 9.0);
    let outlet = [Outlet { area: Area::Disc { centre: v(50.0, 0.0), radius: 8.0 }, level: Some(0.0) }];
    let water = Network::solve(&NetworkInput { ground: &ground, inflows: &[], outlets: &outlet, pools: &[Pool { at: DVec2::ZERO, level: 1.5 }] }, &settings()).expect("a lake");
    println!("{:?}", water.rest);
    assert!(water.rest.settled);
    for c in water.cells().filter(|c| c.water.depth > 0.05) {
        assert!((c.water.level).abs() < 1e-3 && c.water.current.length() < 1e-2, "{c:?}");
    }
}

/// Water let in from outside starts from rest, so its speed is paid for by the drop. When it was not, a jet over a rock at the
/// sea's edge ran at 20 m/s and kept a whole river swinging.
#[test]
fn the_sea_gives_no_speed_for_nothing() {
    let ground = |p: DVec2| (p.x.abs() < 12.0 && p.y.abs() < 4.0).then_some(-3.0);
    let drop = 0.5;
    let outlets = [(-11.0, 0.0), (11.0, -drop)].map(|(x, level)| Outlet { area: line(x, 5.0, 1.0), level: Some(level) });
    let water = Network::solve(&NetworkInput { ground: &ground, inflows: &[], outlets: &outlets, pools: &[Pool { at: DVec2::ZERO, level: -drop }] }, &settings()).expect("a strait");
    let fastest = water.cells().map(|c| c.water.current.length()).fold(0.0, f64::max);
    println!("{:?}, fastest {fastest}", water.rest);
    assert!(water.rest.settled && water.through(v(0.0, 3.9), v(0.0, -3.9)) > 1.0, "{:?}", water.rest);
    assert!(fastest < (2.0 * G * drop).sqrt(), "{fastest}");
}

#[test]
fn a_uniform_channel_reaches_its_normal_depth_and_speed() {
    let (width, slope, discharge) = (20.0, 0.002, 20.0);
    let set = settings();
    let depth = normal_depth(discharge / width, slope, set.manning);
    let ground = channel(width, slope, 400.0);
    let (inflow, outlet) = ([Inflow { area: line(4.0, 9.0, 3.0), discharge }], [Outlet { area: line(398.0, 20.0, 2.5), level: Some(-slope * 396.0 + depth) }]);
    let water = solve(&ground, &inflow, &outlet, &set);
    assert!(water.rest.settled);
    let at = water.sample(v(250.0, 0.0)).expect("wet");
    println!("depth {} against {depth}, speed {} against {}", at.depth, at.current, discharge / width / depth);
    assert_close(at.depth, depth, 0.02, "depth");
    assert_close(at.current.x, discharge / width / depth, 0.02, "speed");
    for x in [40.0, 111.3, 250.0, 390.0] {
        assert_close(-water.through(v(x, -40.0), v(x, 40.0)), discharge, 1e-5, "section");
    }
    assert_close(water.rest.outflow[0], discharge, 1e-5, "outflow");
}

#[test]
fn dry_ground_stays_dry() {
    let ground = channel(12.0, 0.002, 200.0);
    let water = solve(&ground, &[Inflow { area: line(4.0, 5.0, 3.0), discharge: 5.0 }], &[Outlet { area: line(198.0, 20.0, 2.5), level: None }], &settings());
    for c in water.cells().filter(|c| c.centre.y.abs() > 8.0) {
        assert!(c.water.depth == 0.0 && c.water.current == DVec2::ZERO, "{c:?}");
    }
    assert!(water.sample(v(100.0, 9.0)).is_none());
}

#[test]
fn the_arms_round_an_island_carry_the_whole_river() {
    let ground = |p: DVec2| {
        let bank = (p.y.abs() - 12.0).max(0.0) * 4.0;
        let island = 4.0 - (p - v(100.0, 2.0)).length() * 0.5;
        (p.x > 0.0 && p.x < 220.0).then(|| (-0.002 * p.x + bank).max(-0.002 * p.x + island))
    };
    let water = solve(&ground, &[Inflow { area: line(4.0, 9.0, 3.0), discharge: 25.0 }], &[Outlet { area: line(218.0, 20.0, 2.5), level: Some(0.6) }], &settings());
    assert!(water.sample(v(100.0, 2.0)).is_none(), "the island is dry");
    let (south, north) = (-water.through(v(100.0, -30.0), v(100.0, 2.0)), -water.through(v(100.0, 2.0), v(100.0, 30.0)));
    println!("arms {south} + {north}");
    assert!(south > north && north > 0.0);
    assert_close(south + north, 25.0, 1e-5, "both arms");
}

/// A broad sill drains the lake: it stands where the outflow over the sill equals the inflow.
#[test]
fn a_lake_rests_at_the_level_its_outlet_needs() {
    let (sill, width, discharge) = (2.0, 10.0, 8.0);
    let ground = |p: DVec2| {
        let lake = p.length_squared() / 500.0 - 5.0;
        let canal = |from: f64, bed: f64| if p.x * from > 0.0 { bed + (p.y.abs() - width * 0.5).max(0.0) * 4.0 } else { f64::MAX };
        (p.x.abs() < 160.0).then(|| lake.min(canal(1.0, if p.x < 80.0 { sill } else { sill - (p.x - 80.0) * 0.1 })).min(canal(-1.0, 4.0 - p.x * 0.01)))
    };
    let inflow = [Inflow { area: line(-155.0, 4.0, 3.0), discharge }];
    let outlet = [Outlet { area: line(158.0, 20.0, 2.5), level: None }];
    let run = |cell_m: f64| solve(&ground, &inflow, &outlet, &NetworkSettings { cell_m, ..settings() });
    let water = run(1.0);
    let levels: Vec<f64> = [v(0.0, 0.0), v(-20.0, 15.0), v(10.0, -30.0), v(25.0, 20.0)].iter().map(|&p| water.sample(p).expect("lake").level).collect();
    let spread = levels.iter().copied().fold(f64::MIN, f64::max) - levels.iter().copied().fold(f64::MAX, f64::min);
    // Critical depth over the sill: the least head any channel needs; friction along the sill adds to it.
    let head = 1.5 * ((discharge / width).powi(2) / G).cbrt();
    println!("lake {levels:?}, least {}", sill + head);
    assert!(water.rest.settled);
    assert!(spread < 2e-3, "flat: {spread}");
    assert!(levels[0] > sill + head * 0.97 && levels[0] < sill + head * 1.4);
    // The shore stands at r = 62.2 m; the line has to end on dry ground.
    assert_close(-water.through(v(0.0, -75.0), v(0.0, 75.0)), discharge, 1e-5, "through the lake");
    let finer = run(0.5).sample(DVec2::ZERO).expect("lake").level;
    assert!((finer - levels[0]).abs() < 0.04, "finer cells agree: {finer}");
}

#[test]
fn a_side_river_adds_its_water() {
    let ground = |p: DVec2| {
        let trough = |off: f64, half: f64| (off.abs() - half).max(0.0) * 3.0;
        let main = -0.002 * p.x + trough(p.y, 8.0);
        let side = if p.y > 0.0 { -0.002 * 100.0 + 0.006 * p.y + trough(p.x - 100.0, 4.0) } else { f64::MAX };
        (p.x > 0.0 && p.x < 220.0 && p.y < 120.0).then(|| main.min(side))
    };
    let inflows = [Inflow { area: line(4.0, 6.0, 3.0), discharge: 12.0 }, Inflow { area: Area::Disc { centre: v(100.0, 115.0), radius: 4.0 }, discharge: 5.0 }];
    let water = solve(&ground, &inflows, &[Outlet { area: line(218.0, 20.0, 2.5), level: Some(0.4) }], &settings());
    assert!(water.rest.settled);
    assert_close(-water.through(v(60.0, -30.0), v(60.0, 30.0)), 12.0, 1e-5, "above");
    assert_close(water.through(v(80.0, 60.0), v(120.0, 60.0)).abs(), 5.0, 1e-5, "side");
    assert_close(-water.through(v(160.0, -30.0), v(160.0, 30.0)), 17.0, 1e-5, "below");
}

#[test]
fn the_threads_do_not_change_the_water() {
    let ground = |p: DVec2| (p.x > 0.0 && p.x < 300.0).then(|| -0.002 * p.x + (p.y.abs() - 25.0).max(0.0) + (p.x * 0.2).sin() * (p.y * 0.3).cos() * 0.4);
    let run = |threads| solve(&ground, &[Inflow { area: line(4.0, 20.0, 3.0), discharge: 40.0 }], &[Outlet { area: line(298.0, 40.0, 2.5), level: Some(0.4) }], &NetworkSettings { threads, ..settings() });
    let one = run(1);
    assert!(one.cells().count() > 5000, "enough cells to be split");
    for threads in [2, 5, 16] {
        assert!(run(threads) == one, "{threads} threads");
    }
}

#[test]
fn a_steep_step_gives_numbers() {
    // Down 6 m within a metre, a pool below, then on.
    let ground = |p: DVec2| {
        let bed = if p.x < 60.0 { 6.0 - 0.003 * p.x } else if p.x < 80.0 { -1.5 } else { -0.003 * (p.x - 80.0) };
        (p.x > 0.0 && p.x < 160.0).then(|| bed + (p.y.abs() - 6.0).max(0.0) * 4.0)
    };
    let water = solve(&ground, &[Inflow { area: line(4.0, 5.0, 3.0), discharge: 6.0 }], &[Outlet { area: line(158.0, 20.0, 2.5), level: None }], &settings());
    assert_close(water.rest.outflow[0], 6.0, 0.01, "outflow");
    let calm = water.sample(v(30.0, 0.0)).expect("above").agitation;
    // The step is a fall: its foot is where the water lands.
    let [fall] = water.falls() else { panic!("one fall, not {}", water.falls().len()) };
    let foot = water.sample(fall.foot[fall.foot.len() / 2].at).expect("foot").agitation;
    println!("agitation above {calm}, foot {foot}");
    assert!(foot > 2.0 * calm);
}

/// Goutal & Maurel (1997): a frictionless hump, fast over its top and back through a jump. Heights by Bernoulli.
#[test]
fn a_hump_is_passed_at_critical_depth() {
    let hump = |x: f64| (0.2 - 0.05 * (x - 10.0).powi(2)).max(0.0);
    let ground = |p: DVec2| (p.x > 0.0 && p.x < 25.0 && p.y.abs() < 1.0).then(|| hump(p.x));
    let set = NetworkSettings { cell_m: 0.1, coarser: 0, manning: 1e-4, film_m: 1e-3, steps: 4000, ..settings() };
    let inflow = [Inflow { area: line(0.3, 1.0, 0.25), discharge: 0.18 * 2.0 }];
    let water = solve(&ground, &inflow, &[Outlet { area: line(24.8, 1.0, 0.25), level: Some(0.33) }], &set);
    let critical = (0.18_f64.powi(2) / G).cbrt();
    let head = 0.2 + 1.5 * critical;
    for x in [3.0, 6.0, 10.0, 11.0] {
        let (bed, at) = (hump(x), water.sample(v(x, 0.05)).expect("wet"));
        // Depth with that head: the upper root before the top, the lower one behind it.
        let (mut lo, mut hi) = if x < 10.0 { (critical, head) } else { (critical, 0.01) };
        for _ in 0..60 {
            let mid = f64::midpoint(lo, hi);
            if mid + 0.18_f64.powi(2) / (2.0 * G * mid * mid) + bed > head {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        println!("x {x}: depth {} against {lo}", at.depth);
        assert_close(at.depth, lo, 0.05, "depth");
    }
}

/// A spring with no end in sight is told apart from one the ground closes round, and what fails leaves the rest of the water alone.
#[test]
fn a_failing_spring_or_pool_is_left_out_by_itself() {
    // A walled bowl round the origin, then a plain that never ends.
    let ground = |p: DVec2| Some(if p.length() < 30.0 { p.length_squared() / 100.0 } else if p.length() < 32.0 { 50.0 } else { 0.0 });
    let walled = |p: DVec2| (p.length() < 30.0).then(|| p.length_squared() / 100.0);
    let plain = DVec2::new(100.0, 0.0);
    let spring = |at| Inflow { area: Area::Disc { centre: at, radius: 2.0 }, discharge: 1.0 };
    let lake = Pool { at: DVec2::ZERO, level: 2.0 };
    let set = NetworkSettings { cell_m: 1.0, search_cells: 20_000, ..NetworkSettings::default() };
    let solve = |ground: &(dyn Fn(DVec2) -> Option<f64> + Sync), inflows: &[Inflow], pools: &[Pool]| Network::solve(&NetworkInput { ground, inflows, outlets: &[], pools }, &set);
    let endless = Pool { at: plain, level: 1.0 };
    let off = Pool { at: DVec2::new(40.0, 0.0), level: 1.0 };
    let some = solve(&ground, &[spring(plain)], &[endless, lake]).expect("the lake is left");
    assert_eq!(some.dropped, [NetworkError::SearchLimit(plain), NetworkError::SearchLimit(plain)]);
    assert!(some.sample(DVec2::ZERO).is_some_and(|s| (s.level - 2.0).abs() < 1e-6) && some.sample(plain).is_none());
    let mesh = some.mesh(&ground, DVec2::ZERO);
    assert!(mesh.positions.iter().flatten().chain(mesh.current.iter().flatten()).chain(&mesh.agitation).all(|v| v.is_finite()));
    assert_eq!(solve(&walled, &[spring(DVec2::ZERO)], &[]).err(), Some(NetworkError::NoWayOut(DVec2::ZERO)));
    assert_eq!(solve(&walled, &[], &[off, lake]).expect("the lake is left").dropped, [NetworkError::NoGround(off.at)]);
}
