//! Broken effect files (`sf_damage`), and what is worked out of the ones that pass the check.

use sf_damage::Broken;
use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::{Emission, Library, MAX_CAPACITY, register_kinds};

const GOOD: &str = r#"[define(kind: "sf.fx.effect", id: "puff", value: (max_distance_m: 60, emitters: [(
  spawn: Burst(40), shape: Cone(radius: 0.1, angle_deg: 35), speed: (1.0, 4.0), life_s: (0.4, 0.9), gravity: 0.3, drag: 1.5,
  size_m: [(0.0, 0.06), (1.0, 0.0)], color: [(0.0, (1.0, 0.8, 0.4, 1.0)), (1.0, (0.9, 0.2, 0.0, 0.0))],
  light: Glow(nits: 600, on_screen: 1.0), facing: Velocity, stretch_s: 0.02, capacity: 64,
), (
  spawn: Rate(40), shape: Aimed(half: (0.1, 0.0, 0.1), tilt_deg: (-10, 10), turn_deg: (0, 180)), life_s: (0.5, 1.5), speed: (0.5, 1.0),
  pull: (0.0, 1.0, 0.0), texture: Some("a.png"), flipbook: Some((columns: 4, rows: 4, per_s: 12)), capacity: 30,
  size_m: [(0, 0.1)], color: [(0, (1, 1, 1, 1))],
)]))]"#;

fn read(bytes: &[u8]) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let mut db = RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let done = apply_record_file(&mut db, source, text, RecordFormat::Ron).map_err(|e| e.to_string())?;
    let mut library = Library::default();
    let refused = library.refill(&db);
    for e in library.iter().flat_map(|(_, def)| &def.emitters) {
        let mut going = Emission::default();
        for _ in 0..8 {
            going.tick(e, 1.0, 0.1, 0.5);
            assert!(going.alive() <= e.capacity && e.capacity <= MAX_CAPACITY);
        }
        assert!(e.most() <= e.capacity && !e.steady().is_nan());
        let _ = (e.flies_m(), e.falls_m(), e.shape.reach_m(), e.widest_m());
        assert!(e.flipbook.as_ref().is_none_or(|f| f.columns * f.rows * 2 > 0));
    }
    match done.errors.iter().map(ToString::to_string).chain(refused).next() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

fn run(cases: u64, seed: u64) {
    Broken::new("sf_fx").seed(seed).cases(cases).text(GOOD, read);
}

#[test]
fn a_broken_effect_is_an_error() {
    run(1200, 1);
}

#[test]
fn a_flipbook_has_so_many_frames_at_most() {
    let read = |rows: &str| read(GOOD.replace("rows: 4", rows).as_bytes());
    read("rows: 256").unwrap();
    assert!(read("rows: 4294967295").unwrap_err().contains("flipbook"));
}

#[test]
#[ignore = "measurement: the long run over broken effects, minutes"]
fn long_run() {
    run(50_000, 2);
}
