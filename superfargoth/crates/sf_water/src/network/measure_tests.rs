//! Printed numbers, no limits. The bed of a real river: `NETWORK_RIVER` names a file as `dump_shipped_river`
//! (`worldgen_water_tests.rs`) writes it; skipped when it is missing. `NETWORK_FLOW`: its m³/s, `NETWORK_CELLS`: cell sizes.

use std::time::Instant;

use glam::DVec2;

use super::{Area, Inflow, Network, NetworkInput, NetworkSettings, Outlet};

/// Numbers from the environment, separated by commas.
fn numbers(name: &str, or: &[f64]) -> Vec<f64> {
    std::env::var(name).map_or_else(|_| or.to_vec(), |v| v.split(',').map(|n| n.trim().parse().expect("a number")).collect())
}

fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, usize::from).min(8)
}

#[test]
#[ignore = "measurement: a real river's bed at rest, beside RF-1's numbers"]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
fn measure_real_river() {
    let path = std::env::var("NETWORK_RIVER").unwrap_or_else(|_| "C:/cargo-target/scrib/water/odai.json".into());
    let Ok(text) = std::fs::read_to_string(&path) else { return println!("SKIPPED: no {path}") };
    let file: serde_json::Value = serde_json::from_str(&text).expect("json");
    let number = |v: &serde_json::Value| v.as_f64().unwrap_or(f64::NAN);
    let (w, h, texel) = (number(&file["width"]) as usize, number(&file["height"]) as usize, number(&file["texel"]));
    let origin = DVec2::new(number(&file["origin"][0]), number(&file["origin"][1]));
    let bed: Vec<f64> = file["depth"].as_array().expect("depth").iter().map(|d| -number(d)).collect();
    let points: Vec<[f64; 4]> = file["points"].as_array().expect("points").iter().map(|p| [0, 1, 2, 3].map(|i| number(&p[i]))).collect();
    let ground = |p: DVec2| {
        let at = (p - origin) / texel;
        let low = at.floor();
        if low.x < 0.0 || low.y < 0.0 || low.x as usize + 1 >= w || low.y as usize + 1 >= h {
            return None;
        }
        let (i, t) = (low.y as usize * w + low.x as usize, at - low);
        Some((bed[i] * (1.0 - t.x) + bed[i + 1] * t.x) * (1.0 - t.y) + (bed[i + w] * (1.0 - t.x) + bed[i + w + 1] * t.x) * t.y)
    };
    let place = |i: usize| DVec2::new(points[i][0], points[i][1]);
    let inflows = [Inflow { area: Area::Disc { centre: place(2), radius: 8.0 }, discharge: numbers("NETWORK_FLOW", &[19.0])[0] }];
    let outlets = [Outlet { area: Area::Disc { centre: place(points.len() - 1) + DVec2::new(-10.0, 30.0), radius: 45.0 }, level: Some(0.0) }];
    for cell_m in numbers("NETWORK_CELLS", &[2.0, 1.0]) {
        let t = Instant::now();
        let set = NetworkSettings { cell_m, threads: threads(), ..NetworkSettings::default() };
        let water = Network::solve(&NetworkInput { ground: &ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &set).expect("a way out");
        let wet: Vec<_> = water.cells().filter(|c| c.water.depth > set.film_m).collect();
        println!("RIVER cell {cell_m}: {:.1} s, {} cells, {} wet, {} falls, {:?}", t.elapsed().as_secs_f64(), water.cells().count(), wet.len(), water.falls().len(), water.rest);
        // Away from the hand-drawn river by more than its width: water that left the bed.
        let off = |p: DVec2| points.iter().map(|r| p.distance(DVec2::new(r[0], r[1])) - r[2]).fold(f64::MAX, f64::min);
        let outside: Vec<_> = wet.iter().filter(|c| off(c.centre) > 5.0).collect();
        let area: f64 = outside.iter().map(|c| c.size * c.size).sum();
        println!("  wet {:.0} m2, off the river {area:.0} m2", wet.iter().map(|c| c.size * c.size).sum::<f64>());
        for c in outside.iter().step_by(outside.len().div_ceil(6).max(1)) {
            println!("    off at {:.0} {:.0}, depth {:.2}, {:.0} m away", c.centre.x, c.centre.y, c.water.depth, off(c.centre));
        }
        for i in (4..points.len() - 8).step_by(9) {
            let (at, along) = (place(i), (place(i + 1) - place(i - 1)).normalize());
            let reach = along.perp() * (points[i][2] * 0.5 + 12.0);
            let samples: Vec<_> = (-20..=20).filter_map(|k| water.sample(at + reach * f64::from(k) / 20.0)).filter(|s| s.depth > 0.1).collect();
            let most = |f: &dyn Fn(&super::NetworkSample) -> f64| samples.iter().map(f).fold(0.0, f64::max);
            let mean = samples.iter().map(|s| s.current.length()).sum::<f64>() / samples.len().max(1) as f64;
            println!("  {i:3} {:5.0} {:5.0} Q {:6.2} level {:.3} (drawn {:.3}) depth {:.1} speed mean {mean:.2} max {:.2} agitation {:.3}", at.x, at.y, -water.through(at - reach, at + reach), samples.first().map_or(f64::NAN, |s| s.level), points[i][3], most(&|s| s.depth), most(&|s| s.current.length()), most(&|s| s.agitation));
        }
    }
}

#[test]
#[ignore = "measurement: time to rest of a 500 m lake with 2 km of 8 m river"]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn measure_lake_and_river() {
    let course = |x: f64| 40.0 * (x / 130.0).sin();
    let ground = |p: DVec2| {
        let lake = p.length_squared() / 5000.0 - 12.5;
        let river = -0.002 * (p.x.abs() - 250.0) * p.x.signum() - if p.x > 0.0 { 1.2 } else { 1.0 } + ((p.y - course(p.x)).abs() - 4.0).max(0.0) * 0.8;
        (p.x.abs() < 1250.0 && p.y.abs() < 300.0).then(|| lake.min(if p.x.abs() > 200.0 { river } else { f64::MAX }).min(8.0))
    };
    let inflows = [Inflow { area: Area::Disc { centre: DVec2::new(-1240.0, course(-1240.0)), radius: 4.0 }, discharge: 6.0 }];
    let outlets = [Outlet { area: Area::Band { from: DVec2::new(1246.0, -60.0), to: DVec2::new(1246.0, 60.0), half_width: 3.5 }, level: None }];
    for threads in numbers("NETWORK_THREADS", &[8.0]).into_iter().map(|t| t as usize) {
        let t = Instant::now();
        let water = Network::solve(&NetworkInput { ground: &ground, inflows: &inflows, outlets: &outlets, pools: &[] }, &NetworkSettings { threads, ..NetworkSettings::default() }).expect("a way out");
        let seconds = t.elapsed().as_secs_f64();
        let through = [-1000.0, -400.0, 0.0, 400.0, 1000.0].map(|x| -water.through(DVec2::new(x, -299.0), DVec2::new(x, 299.0)));
        println!("LAKE {threads} threads: {seconds:.1} s, {} cells, {:?}, lake {:?}, through {through:.3?}", water.cells().count(), water.rest, water.sample(DVec2::ZERO));
    }
}
