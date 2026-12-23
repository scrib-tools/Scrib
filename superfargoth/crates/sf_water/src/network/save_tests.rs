//! A saved network: the same water as the solved one, solved again when what it came from changes, never a panic.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use glam::DVec2;

use super::save::{Answer, NetworkJob, folder, solve_or_load};
use super::{Area, Inflow, NetworkError, NetworkSettings, Outlet, SheetSettings};

/// A river over a step of 6 m, so that there is a fall to keep; `bump`: metres of ground more at one place in the river.
fn height(p: DVec2, bump: f64) -> Option<f64> {
    let bed = if p.x < 40.0 { 6.0 - 0.003 * p.x } else if p.x < 60.0 { -1.5 } else { -0.003 * (p.x - 60.0) };
    let bump = if p.distance(DVec2::new(20.0, 0.0)) < 1.5 { bump } else { 0.0 };
    (p.x > 0.0 && p.x < 100.0).then(|| bed + bump + (p.y.abs() - 6.0).max(0.0) * 4.0)
}

fn job() -> NetworkJob {
    let line = |x: f64, half: f64, half_width: f64| Area::Band { from: DVec2::new(x, -half), to: DVec2::new(x, half), half_width };
    NetworkJob {
        ground: Arc::new(|p| height(p, 0.0)),
        inflows: vec![Inflow { area: line(4.0, 5.0, 3.0), discharge: 6.0 }],
        outlets: vec![Outlet { area: line(98.0, 20.0, 2.5), level: None }],
        pools: Vec::new(),
        settings: NetworkSettings::default(),
    }
}

fn run(job: &NetworkJob, folder: &Path) -> Answer {
    let answer = solve_or_load(job, folder);
    println!("loaded {}, trouble {:?}", answer.loaded, answer.trouble);
    answer
}

fn files(of: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(of).expect("a folder").flat_map(|e| { let p = e.expect("an entry").path(); if p.is_dir() { files(&p) } else { vec![p] } }).collect()
}

#[test]
fn a_loaded_network_answers_as_the_solved_one() {
    let dir = tempfile::tempdir().expect("a folder");
    let job = job();
    let (first, second) = (run(&job, dir.path()), run(&job, dir.path()));
    assert_eq!((first.loaded, second.loaded, &second.trouble), (false, true, &None));
    let (a, b) = (first.network.expect("water"), second.network.expect("water"));
    let same = a == b;
    assert!(same, "every cell, face, cut and fall");
    assert!(a.falls().len() == 1 && a.falls() == b.falls());
    let ground = |p: DVec2| height(p, 0.0);
    assert!(a.mesh(&ground, DVec2::ZERO) == b.mesh(&ground, DVec2::ZERO), "the mesh");
    let sheets = |n: &super::Network| n.falls().iter().flat_map(|f| f.sheets(&ground, &|p| n.sample(p), DVec2::ZERO, &SheetSettings { min_flow: 0.001, row_m: 0.5, manning: 0.035 })).collect::<Vec<_>>();
    assert!(!sheets(&a).is_empty() && sheets(&a) == sheets(&b), "the sheets");
    let mut wet = 0;
    for k in 0..20_000 {
        let p = DVec2::new(f64::from(k % 200) * 0.503, f64::from(k / 200) * 0.197 - 9.8);
        wet += usize::from(a.sample(p).is_some());
        assert!(a.sample(p) == b.sample(p), "{p}");
    }
    assert!(wet > 5000, "{wet}");
    let across = (DVec2::new(70.0, -20.0), DVec2::new(70.0, 20.0));
    assert_eq!(a.through(across.0, across.1).to_bits(), b.through(across.0, across.1).to_bits());
}

#[test]
fn what_the_water_came_from_is_compared() {
    let dir = tempfile::tempdir().expect("a folder");
    let folder = dir.path();
    let base = job();
    assert!(!run(&base, folder).loaded);
    // The same water by another number of threads, and ground changed where the water never looked.
    let looked = Arc::new(AtomicU64::new(0));
    let count = looked.clone();
    let far = NetworkJob {
        ground: Arc::new(move |p| { count.fetch_add(1, Ordering::Relaxed); if p.y > 300.0 { Some(-50.0) } else { height(p, 0.0) } }),
        settings: NetworkSettings { threads: 3, ..base.settings },
        ..base.clone()
    };
    assert!(run(&far, folder).loaded);
    println!("{} heights read to compare", looked.load(Ordering::Relaxed));
    let stone = NetworkJob { ground: Arc::new(|p| height(p, 0.001)), ..base.clone() };
    let changes = [
        ("the ground by 1 mm", stone),
        ("a setting", NetworkJob { settings: NetworkSettings { manning: 0.036, ..base.settings }, ..base.clone() }),
        ("a spring", NetworkJob { inflows: vec![Inflow { discharge: 6.5, ..base.inflows[0] }], ..base.clone() }),
        ("a drain", NetworkJob { outlets: vec![Outlet { level: Some(-0.1), ..base.outlets[0] }], ..base.clone() }),
    ];
    for (what, job) in &changes {
        assert!(!run(job, folder).loaded, "{what} is not noticed");
        assert!(run(job, folder).loaded, "{what} is not kept");
        let objects = files(&folder.join("objects"));
        assert_eq!(objects.len(), 1, "the water before it is gone");
    }
}

#[test]
fn damaged_files_are_solved_again() {
    let dir = tempfile::tempdir().expect("a folder");
    let folder = dir.path();
    let job = job();
    let good = run(&job, folder).network.expect("water");
    let saved = files(folder);
    assert!(saved.len() >= 3, "{saved:?}");
    for file in &saved {
        let whole = std::fs::read(file).expect("a file");
        for damage in 0..4 {
            let mut bytes = whole.clone();
            match damage {
                0 => bytes.clear(),
                1 => bytes.truncate(bytes.len() / 2),
                2 => { let at = bytes.len() / 2; bytes[at] ^= 0x40 }
                _ => bytes = vec![0xff; 64],
            }
            std::fs::write(file, bytes).expect("written");
            println!("{} {damage}", file.display());
            let same = run(&job, folder).network.as_ref() == Ok(&good);
            assert!(same);
            let after = run(&job, folder);
            assert!(after.loaded && after.trouble.is_none() && after.network.as_ref() == Ok(&good), "kept again");
        }
    }
    // No folder to be had: the water all the same.
    let blocked = saved[0].join("under a file");
    let answer = run(&job, &blocked);
    assert!(!answer.loaded && answer.trouble.is_some() && answer.network.as_ref() == Ok(&good));
}

#[test]
fn a_network_without_a_way_out_is_told_from_disk_too() {
    let dir = tempfile::tempdir().expect("a folder");
    let job = NetworkJob { outlets: Vec::new(), ..job() };
    for loaded in [false, true] {
        let answer = run(&job, dir.path());
        // Its ground never ends: the search stops at its limit.
        assert_eq!((answer.loaded, matches!(answer.network, Err(NetworkError::SearchLimit(_)))), (loaded, true));
    }
}

#[test]
fn any_name_has_a_folder_of_its_own_inside_the_root() {
    let dir = tempfile::tempdir().expect("a folder");
    let long = "x".repeat(400);
    let names = ["river-lab", "River-Lab", "river lab", "river/lab", "..", "../..", "", ".", "C:\\Windows", "/etc", "CON", "nul.ron", "a ", "a.", "b:c*?\"<>|", "\u{6771}\u{4eac}", "\0", &long];
    let mut seen = std::collections::HashSet::new();
    for name in names {
        let folder = folder(dir.path(), name);
        assert_eq!(folder.parent(), Some(dir.path()), "{name:?}");
        std::fs::create_dir(&folder).unwrap_or_else(|e| panic!("{name:?}: {e}"));
        assert!(seen.insert(folder.to_string_lossy().to_lowercase()), "{name:?} shares a folder");
    }
}

/// What is in the key of a kept water is declared as baked: a value set where no bake reads it would leave the water behind.
#[test]
fn every_setting_in_the_key_is_declared_as_baked() {
    let mut store = sf_tunables::Tunables::default();
    let _ = NetworkSettings::of(&mut store, |_| ());
    assert_eq!(store.len(), 14, "every setting but the threads");
    let other: Vec<&str> = store.iter().map(|(_, t)| t).filter(|t| t.meta().lifetime != sf_tunables::Lifetime::Bake).map(sf_tunables::Tunable::name).collect();
    assert_eq!(other, Vec::<&str>::new());
}
