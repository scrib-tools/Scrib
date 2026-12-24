//! A water started on coarse cells against the same water started cold.

use glam::DVec2;

use sf_tunables::presets::{RecordValue, TunableRecord, apply_mod_values};

use super::made_river::River;
use super::grid::{self, Ground};
use super::{Area, Begin, Inflow, Network, NetworkInput, NetworkSettings, Outlet, coarse};

/// How far two solves of one water are apart. Levels and currents where both are wet, by area.
#[derive(Debug)]
#[allow(dead_code)] // printed
struct Apart {
    /// Median, 99 % and the worst, metres; where the worst is.
    level: [f64; 3],
    worst_at: DVec2,
    /// Of the wet area, as a share.
    area: f64,
    /// Water only the first has, and only the second: m², its middle, its greatest depth.
    only: [(f64, DVec2, f64); 2],
    /// Median and 99 % where the water is deeper than 0.1 m, m/s.
    current: [f64; 2],
    /// Falls over 0.05 m³/s: of each two, the discharges' ratio less one, the drops' and the lips' distance, metres. `None`: not as many.
    falls: Option<Vec<[f64; 3]>>,
}

fn apart(a: &Network, b: &Network) -> Apart {
    let (mut level, mut current, mut worst_at) = (Vec::new(), Vec::new(), DVec2::ZERO);
    let wet = |n: &Network| n.grid.cells.iter().zip(&n.water).filter(|(_, w)| w.depth > n.film).map(|(c, _)| c.size * c.size).sum::<f64>();
    for (c, w) in a.grid.cells.iter().zip(&a.water).filter(|(_, w)| w.depth > a.film) {
        let size = 1_i32 << c.level;
        for k in 0..size * size {
            let Some(other) = b.grid.find((c.node.0 * size + k % size, c.node.1 * size + k / size), 16).map(|i| b.water[i as usize]).filter(|o| o.depth > b.film) else { continue };
            let off = (w.level - other.level).abs();
            if level.iter().all(|l| *l < off) {
                worst_at = c.centre;
            }
            level.push(off);
            if w.depth.min(other.depth) > 0.1 {
                current.push(w.current.distance(other.current));
            }
        }
    }
    let only = |a: &Network, b: &Network| {
        let dry = |c: &grid::Cell| b.grid.find((c.node.0 << c.level, c.node.1 << c.level), 16).is_none_or(|i| b.water[i as usize].depth <= b.film);
        let (mut area, mut middle, mut deepest) = (0.0, DVec2::ZERO, 0.0_f64);
        for (c, w) in a.grid.cells.iter().zip(&a.water).filter(|(c, w)| w.depth > a.film && dry(c)) {
            area += c.size * c.size;
            middle += c.centre * c.size * c.size;
            deepest = deepest.max(w.depth);
        }
        (area, middle / f64::max(area, 1.0), deepest)
    };
    let of = |values: &mut Vec<f64>, percent: usize| {
        values.sort_unstable_by(f64::total_cmp);
        values[(values.len() - 1) * percent / 100]
    };
    let big = |n: &Network| {
        let middle = |f: &super::Fall| f.lip[f.lip.len() / 2].at;
        let mut falls: Vec<_> = n.falls().iter().filter(|f| f.discharge > 0.05).map(|f| (middle(f), f.discharge, f.drop)).collect();
        falls.sort_unstable_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)));
        falls
    };
    let (ours, theirs) = (big(a), big(b));
    Apart {
        level: [of(&mut level, 50), of(&mut level, 99), of(&mut level, 100)],
        worst_at,
        only: [only(a, b), only(b, a)],
        area: (wet(a) / wet(b) - 1.0).abs(),
        current: [of(&mut current, 50), of(&mut current, 99)],
        falls: (ours.len() == theirs.len()).then(|| ours.iter().zip(&theirs).map(|(a, b)| [(a.1 / b.1 - 1.0).abs(), (a.2 - b.2).abs(), a.0.distance(b.0)]).collect()),
    }
}

fn assert_whole(river: River, water: &Network) {
    assert!(water.rest.settled, "{:?}", water.rest);
    for (a, b, due) in river.sections() {
        assert!((water.through(a, b) - due).abs() < 1e-5 * 4.0, "{} for {due} at {a:?}", water.through(a, b));
    }
    assert!((water.rest.outflow[0] - 4.0).abs() < 1e-5 * 4.0);
}

/// The 99 % current's limit, m/s: 5 cm/s, or 1.5 times what the cold solve differs from itself by at courant 0.6 or with a first
/// step of 20 s, if that is more. Measured on 0.5 m cells before any coarse start ran on this ground: 4.40 and 0.26 cm/s on
/// 350 m, 1.98 and 2.43 cm/s on 1000 m.
fn fast_limit(river: River) -> f64 {
    if river.length < 500.0 { 1.5 * 0.0440 } else { 0.05 }
}

/// The limits of `river-plan.md` section 6 that `apart` misses.
fn missed(apart: &Apart, cell_m: f64, fast: f64) -> Vec<&'static str> {
    let falls = apart.falls.as_ref().is_some_and(|falls| falls.iter().all(|f| f[0] < 0.01 && f[1] < 0.05 && f[2] <= 1.5 * cell_m));
    [
        ("level, median 2 mm", apart.level[0] <= 0.002),
        ("level, 99 % 1 cm", apart.level[1] <= 0.01),
        ("wet area 1 %", apart.area < 0.01),
        ("current, median 1 cm/s", apart.current[0] <= 0.01),
        ("current, 99 %", apart.current[1] <= fast),
        ("falls", falls),
    ]
    .into_iter()
    .filter_map(|(name, held)| (!held).then_some(name))
    .collect()
}

fn assert_same(apart: &Apart, cell_m: f64) {
    let missed = missed(apart, cell_m, 0.066);
    assert!(missed.is_empty(), "{missed:?}: {apart:?}");
}

#[test]
fn a_coarse_start_comes_to_the_same_water() {
    let river = River { length: 150.0 };
    let run = |coarse_starts| river.solve(&NetworkSettings { coarse_starts, threads: 2, ..NetworkSettings::default() }).expect("a way out");
    let cold = run(0);
    assert_whole(river, &cold);
    assert_eq!(cold.rest.coarse_steps, 0);
    let warm = run(1);
    assert_whole(river, &warm);
    println!("cold {} steps, warm {} after {} coarse ones, {:?}", cold.rest.steps, warm.rest.steps, warm.rest.coarse_steps, apart(&warm, &cold));
    assert!(warm.rest.coarse_steps > 0 && warm.rest.steps < cold.rest.steps);
    assert_same(&apart(&warm, &cold), 1.0);
}

/// A brook as wide as a cell beside a closed hollow behind a quay as thick as one: on the coarse cells both are smeared.
#[test]
fn a_coarse_start_floods_nothing_behind_a_thin_quay() {
    let ground = |p: DVec2| {
        let brook = -0.01 * p.x + ((p.y - 0.5).abs() - 0.5).max(0.0) * 2.0;
        let hollow = if p.y > 4.0 && p.y < 12.0 && (p.x - 60.0).abs() < 10.0 { -2.5 } else { f64::MAX };
        let quay = if p.y > 3.0 && p.y < 4.0 { 3.0 } else { f64::MIN };
        (p.x > 0.0 && p.x < 120.0).then(|| brook.min(3.0).min(hollow).max(quay))
    };
    let inflows = [Inflow { area: Area::Disc { centre: DVec2::new(3.0, 0.5), radius: 1.0 }, discharge: 0.3 }];
    let outlets = [Outlet { area: Area::Band { from: DVec2::new(118.0, -10.0), to: DVec2::new(118.0, 10.0), half_width: 2.0 }, level: None }];
    let run = |coarse_starts| Network::solve(&NetworkInput { ground: &ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &NetworkSettings { coarse_starts, ..NetworkSettings::default() }).expect("a way out");
    let (cold, warm) = (run(0), run(1));
    println!("cold {} steps, warm {} after {}, {:?}", cold.rest.steps, warm.rest.steps, warm.rest.coarse_steps, apart(&warm, &cold));
    assert!(warm.rest.settled && warm.rest.coarse_steps > 0, "{:?}", warm.rest);
    assert!(warm.cells().filter(|c| c.centre.y > 4.0).all(|c| c.water.depth == 0.0), "the hollow stays dry");
    assert_same(&apart(&warm, &cold), 1.0);
}

/// An outlet too narrow for coarse cells to part the water at: no coarse start, and the cold one to the bit.
#[test]
fn a_coarse_start_that_cannot_be_right_is_not_made() {
    let ground = |p: DVec2| (p.x > 0.0 && p.x < 60.0).then(|| -0.002 * p.x + (p.y.abs() - 4.0).max(0.0) * 2.0);
    let inflows = [Inflow { area: Area::Disc { centre: DVec2::new(4.0, 0.0), radius: 2.0 }, discharge: 2.0 }];
    let outlets = [Outlet { area: Area::Band { from: DVec2::new(57.5, -10.0), to: DVec2::new(57.5, 10.0), half_width: 1.0 }, level: None }];
    let run = |coarse_starts| Network::solve(&NetworkInput { ground: &ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &NetworkSettings { coarse_starts, ..NetworkSettings::default() }).expect("a way out");
    let (cold, asked) = (run(0), run(1));
    assert_eq!(asked.rest.coarse_steps, 0);
    assert!(cold.water == asked.water && cold.discharge == asked.discharge);
}

/// The tunable reaches the solve.
#[test]
fn a_files_coarse_starts_are_taken() {
    let river = River { length: 60.0 };
    let steps = |starts: u32| {
        let set = NetworkSettings::of(&mut sf_tunables::Tunables::default(), |t| {
            let rows = [("water.network.coarse_starts", TunableRecord { value: RecordValue::Int(starts.into()), source: String::new(), at: String::new() })];
            drop(apply_mod_values(t, rows.iter().map(|(k, r)| (*k, r, "a file"))));
        });
        river.solve(&NetworkSettings { steps: 1, ..set }).expect("a way out").rest.coarse_steps
    };
    assert_eq!((steps(0), steps(1)), (0, 1));
}

/// Numbers from the environment, separated by commas; none if it is empty.
fn numbers(name: &str, or: &[f64]) -> Vec<f64> {
    std::env::var(name).map_or_else(|_| or.to_vec(), |v| v.split(',').filter(|n| !n.trim().is_empty()).map(|n| n.trim().parse().expect("a number")).collect())
}

/// The river begun as `settings` say, and run on as `on` says, from what `change` makes of the beginning.
fn run_on(river: River, settings: &NetworkSettings, on: &NetworkSettings, change: impl FnOnce(&mut Begin) + Send) -> Network {
    let (inflows, outlets, bed) = (River::inflows(), river.outlets(), |p| river.ground(p));
    let input = NetworkInput { ground: &bed, inflows: &inflows, outlets: &outlets, pools: &[] };
    let solve = || {
        let mut ground = Ground::new(&input, settings.cell_m);
        let water = grid::pour(&mut ground, settings).expect("a way out");
        let (mut begin, coarse_steps) = coarse::start(&mut ground, water, settings);
        change(&mut begin);
        Network::run_from(&mut ground, begin, coarse_steps, on)
    };
    rayon::ThreadPoolBuilder::new().num_threads(settings.threads).build().expect("threads").install(solve)
}

/// The noise of the cold solve against itself, then each coarse start; all against the cold water, and against the cold water
/// run on to a rest ten times as strict, which tells whose fault a difference is. `NETWORK_LENGTH`, `NETWORK_CELLS`;
/// `NETWORK_STARTS`: the coarse ones, empty for the noise alone.
#[test]
#[ignore = "measurement: how far the starts of a made-up river end apart"]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn measure_starts_apart() {
    let (river, cell_m) = (River { length: numbers("NETWORK_LENGTH", &[350.0])[0] }, numbers("NETWORK_CELLS", &[0.5])[0]);
    let set = NetworkSettings { cell_m, threads: 4, steps: 20_000, coarse_starts: 0, ..NetworkSettings::default() };
    let strictly = |set: NetworkSettings| NetworkSettings { rest_m_per_min: 0.1 * set.rest_m_per_min, rest_share: 0.999, ..set };
    let run = |set: NetworkSettings| {
        let clock = std::time::Instant::now();
        (river.solve(&set).expect("a way out"), clock.elapsed().as_secs_f64())
    };
    let (cold, strict) = (run(set), run(strictly(set)));
    let tell = |name: &str, (other, seconds): &(Network, f64)| {
        let off = river.sections().map(|(a, b, due)| (other.through(a, b) - due).abs()).into_iter().fold(0.0, f64::max);
        println!("APART {name}: {seconds:.1} s, settled {}, {} steps after {} coarse, sections off by {off:.1e}", other.rest.settled, other.rest.steps, other.rest.coarse_steps);
        for (from, against) in [("cold", &cold.0), ("strict", &strict.0)] {
            let apart = apart(other, against);
            println!("APART   from {from}: {apart:.5?}, misses {:?}", missed(&apart, cell_m, fast_limit(river)));
        }
    };
    tell("cold", &cold);
    tell("cold, strict", &strict);
    tell("cold, courant 0.6", &run(NetworkSettings { courant: 0.6, ..set }));
    tell("cold, courant 0.8", &run(NetworkSettings { courant: 0.8, ..set }));
    tell("cold, first step 20 s", &(run_on(river, &set, &set, |begin| begin.seconds = 20.0), 0.0));
    for coarse_starts in numbers("NETWORK_STARTS", &[1.0, 2.0]).into_iter().map(|n| n as u32) {
        let set = NetworkSettings { coarse_starts, ..set };
        tell(&format!("{coarse_starts} coarse"), &run(set));
        tell(&format!("{coarse_starts} coarse, strict"), &run(strictly(set)));
    }
}

/// How the water goes on moving on its first fine grid after a coarse start, and after the cold one: cut off after so many
/// steps, against the same start run to the strict rest. Watched from the first step on, without `calm`: a coarse start's windows
/// then end at these steps (its first grid lasts 16). `NETWORK_LENGTH`, `NETWORK_STARTS`, `NETWORK_STEPS`.
#[test]
#[ignore = "measurement: how a made-up river drifts to its rest"]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn measure_drift_to_rest() {
    let river = River { length: numbers("NETWORK_LENGTH", &[350.0])[0] };
    for coarse_starts in numbers("NETWORK_STARTS", &[0.0, 1.0, 2.0]).into_iter().map(|n| n as u32) {
        let set = NetworkSettings { cell_m: 0.5, threads: 4, coarse_starts, rest_m_per_min: 0.001, rest_share: 0.999, steps: 20_000, ..NetworkSettings::default() };
        let rest = run_on(river, &set, &set, |begin| begin.calm = 0);
        println!("DRIFT {coarse_starts} coarse, strict rest after {} steps, {} grids", rest.rest.steps, rest.rest.grids);
        for steps in numbers("NETWORK_STEPS", &[66.0, 111.0, 178.0, 278.0, 428.0]).into_iter().map(|n| n as u32) {
            let water = run_on(river, &set, &NetworkSettings { steps, ..set }, |begin| begin.calm = 0);
            let apart = apart(&water, &rest);
            println!("DRIFT   {steps} steps after {} coarse: current {:.4?}, level {:.5?}", water.rest.coarse_steps, apart.current, apart.level);
        }
    }
}
