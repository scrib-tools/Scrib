//! Canopy shares of overlapping species: the pin of a file without `scatter.dominance` and `rank`, and what the two do.

use super::*;
use crate::scatter_calib;
use crate::scatter_fields::FieldSample;
use crate::scatter_stand::StandRules;

const SEED: u64 = 55;
const TARGET_PER_HA: f64 = 200.0;
/// The warm end of the strip, m, and the map.
const EAST_M: f64 = 2048.0;
const BOUNDS: [f64; 4] = [0.0, 0.0, EAST_M, 1024.0];

/// Two trees that overlap from 2 to 8 C, and a fern below them.
const TREES: &str = r#"
[params]
"scatter.stand_clearing_threshold" = { v = 0.0, unit = "ratio", min = 0, max = 1, source = "Guess" }
"scatter.calib_area_ha" = { v = 100, unit = "ha", min = 10, max = 2000, source = "Guess" }
#params
[columns]
background_fraction = { unit = "ratio", min = 0, max = 0.5, source = "Guess" }
hat_temperature_c = { unit = "C", min = -40, max = 40, source = "Guess" }
#columns
[classes."wood"]
stems_per_ha = { v = 200, unit = "1/ha", min = 0, max = 2000, source = "Guess" }
[[species]]
name = "cold tree"
layer = "canopy"
size_law = "reverse_j"
hat_temperature_c = [-9, -5, 2, 8]
#cold
[[species]]
name = "warm tree"
layer = "canopy"
size_law = "weibull"
background_fraction = 0.1
hat_temperature_c = [2, 8, 20, 30]
#warm
[[species]]
name = "fern"
layer = "ground"
size_law = "reverse_j"
hat_temperature_c = [0, 5, 20, 30]
"#;

/// 0 C in the west to 10 C in the east, one class.
struct Strip(Vec<String>);

impl Fields for Strip {
    fn sample(&self, x: f64, _: f64) -> FieldSample {
        FieldSample {
            temperature_c: 10.0 * x / EAST_M,
            precipitation_mm: 800.0,
            moisture: 0.5,
            class: Some(0),
            slope_deg: 0.0,
            aspect_deg: 0.0,
            altitude_m: 100.0,
            curvature: 0.0,
            water_distance_m: 1000.0,
        }
    }

    fn class_names(&self) -> &[String] {
        &self.0
    }
}

/// The plants of `file` after its calibration, over `tiles` (the whole map when `None`).
fn grown(file: &SpeciesFile, tiles: Option<&[(i32, i32)]>) -> Vec<Candidate> {
    let fields = Strip(vec!["wood".to_owned()]);
    let suit: Vec<Suitability> = file.species.iter().map(|s| Suitability::new(s, fields.class_names())).collect();
    let water = WaterMask::default();
    let excluded = |x: f64, y: f64| !in_rect([x, y], BOUNDS);
    let none = CanopyTargets::uncalibrated(file, fields.class_names());
    let mut rules = CandidateRules {
        file,
        suitability: &suit,
        seed: SEED,
        tile_m: 256.0,
        prior: &|_, _, _| 1.0,
        water: &water,
        height: &|_, _| 10.0,
        rocks: None,
        canopy: &none,
    };
    let stand = StandRules { values: &file.values, seed: SEED, canopy: &suit[..2] };
    let census = scatter_calib::census(&rules, &stand, &fields, &excluded, BOUNDS);
    let targets = scatter_calib::calibrate(&rules, &stand, &fields, &excluded, &census).targets();
    rules.canopy = &targets;
    let all = rules.tiles(BOUNDS);
    rules.run_tiles(&fields, &stand, &excluded, tiles.unwrap_or(&all)).plants
}

/// Plants (key, place, size, crown) in thousandths, hashed, as the rocks' digest is and for the same reason (BG-399).
fn plants_digest(plants: &[Candidate]) -> String {
    let mut h = blake3::Hasher::new();
    for c in plants {
        h.update(format!("{:?} {}", c.key, c.tiebreak).as_bytes());
        for v in [c.pos[0], c.pos[1], c.size_m, c.crown_m] {
            #[allow(clippy::cast_possible_truncation)] // metres of a fixture
            h.update(&((v * 1e3).round() as i64).to_le_bytes());
        }
    }
    h.finalize().to_hex()[..16].to_owned()
}

fn count(plants: &[Candidate], species: u32, x: [f64; 2]) -> usize {
    plants.iter().filter(|c| c.key.species == species && c.pos[0] >= x[0] && c.pos[0] < x[1]).count()
}

/// A file with neither value: the plants as they were before those existed (recorded on the code of 2026-12-24 before
/// the change).
#[test]
fn plants_without_dominance_are_as_before_it() {
    let plants = grown(&SpeciesFile::parse_toml(TREES).unwrap(), None);
    let n = [0, 1, 2].map(|s| count(&plants, s, [0.0, EAST_M]));
    println!("{n:?} plants, {:.0} trees/ha of {TARGET_PER_HA}", (n[0] + n[1]) as f64 / (EAST_M * 1024.0 / M2_PER_HA));
    assert_eq!((n, plants_digest(&plants).as_str()), ([21290, 19832, 6664], "e49d45ab5f65315d"));
}

/// The text of a file is part of every bake's inputs hash: one that uses nothing newer reads as it did on 2026-12-24,
/// or its bakes are stale for no reason.
#[test]
fn an_old_file_keeps_its_text_in_the_inputs_hash() {
    let rocks = r#"
size_min_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
size_max_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
[rocks.outcrop]
size_min_m = 1
size_max_m = 20
[rock_units.basalt]
outcrop = [{ kind = "class", class = "block", weight = 1 }, { kind = "model", model = "a", axis_m = 2, scale_min = 0.5, scale_max = 2, weight = 1 }]
"#;
    let f = SpeciesFile::parse_toml(&TREES.replace("#columns", rocks)).unwrap();
    let text = format!("{f:?}");
    assert_eq!(&blake3::hash(text.as_bytes()).to_hex()[..16], "afbc201eba86d677", "{} bytes", text.len());
}
