//! Broken level files (`sf_damage`), and what is worked out of the ones that parse.

use sf_damage::Broken;

use crate::Level;

const GOOD: &str = r#"(
    name: "yard",
    cameras: [(name: "front", eye: (0.0, 2.0, 8.0), target: (0.0, 1.0, 0.0))],
    spawns: [(name: "start", at: (0.0, 0.0, 2.0))],
    objects: [(name: "step", shape: Stairs(width: 2.0, steps: 4, rise: 0.2, run: 0.3), at: (3.0, 0.0, 0.0))],
    repeat: [(name: "post", count: (4, 3), spacing: (5.0, 5.0), objects: [(shape: Box(size: (1.0, 2.0, 1.0)), at: (0.0, 0.0, 0.0))])],
    land: (size: (40.0, 40.0), height: 0.0, cell: 2.0,
        waves: [(up: 1.0, length: 30.0, toward: 45.0)], rough: (0.1, 3.0),
        shapes: [Hollow(at: (0.0, 0.0), radius: 5.0, floor: -2.0, bank: 0.5)],
        rocks: [(at: (4.0, 4.0), up: 1.0, half: (1.0, 2.0))],
        scatter: (per_ha: 50.0, scale: (0.8, 1.2), species: [(name: "fir", height: 9.0, crown: 3.0, albedo: (0.1, 0.2, 0.1), side_to_top: 2.0, share: 1.0)])),
)"#;

fn read(bytes: &[u8]) -> Result<(), String> {
    let level = Level::parse(std::str::from_utf8(bytes).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let _ = level.bounds();
    level.objects.iter().take(20).for_each(|o| drop(o.shape.mesh()));
    if let Some(land) = &level.land {
        drop(land.mesh());
        land.rocks.iter().for_each(|r| drop(land.rock_mesh(r)));
        land.scatter.iter().for_each(|s| assert!(s.pick(0.5) < s.species.len()));
    }
    Ok(())
}

fn run(cases: u64, seed: u64) {
    // A short line may ask for many copies: within the limits of the format.
    Broken::new("sf_level").seed(seed).cases(cases).memory(1 << 30, 256).text(GOOD, read);
}

#[test]
fn a_broken_level_is_an_error() {
    run(1200, 1);
}

#[test]
#[ignore = "measurement: the long run over broken levels, minutes"]
fn long_run() {
    run(50_000, 2);
}
