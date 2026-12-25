//! WG-G1: a small made-up world bakes to the same bytes on any thread count and to others for another seed, reads
//! back as a guide the terrain opens, keeps its sea, and changes with a line of text; the shipped recipes hold.

use super::*;

pub(super) const GEOLOGY: &str = r#"
[[unit]]
name = "hard"
hardness = 0.9
k = 0.4
layered = true
bed_m = [4.0, 12.0]
soft_bed_share = 0.2
dip_mode = "surface"
repose_hard_deg = 70.0
repose_soft_deg = 34.0
outcrop = true
[[unit]]
name = "soft"
hardness = 0.3
k = 2.0
layered = false
dip_mode = "surface"
repose_hard_deg = 40.0
repose_soft_deg = 32.0
outcrop = false
[shares]
hard = 0.5
soft = 0.5
"#;

pub(super) const RECIPE: &str = r#"
format = 1
name = "Small Sound"
seed = 5
extent_m = [1600, 1600]
spacing_m = 16
sea_level_m = 0
geology = "rocks.toml"
start_m = [300, 0]
[values]
"world.margin_m" = 300
"world.young_steps" = 80
"geology.unit_cell_m" = 500
"cliffs.scarp_amp_m" = 5
"cliffs.shelf_amp_m" = 5
[ground]
relief_m = 200
[coast]
sea = [[[-3000, -3000], [-500, -3000], [-500, 3000], [-3000, 3000]]]
[[trough]]
name = "sound"
points = [[-700, 0, -60, 150], [400, 100, -10, 100]]
wall_m = 150
"#;

fn bake(name: &str, recipe: &str, seed: u64, threads: usize) -> (PathBuf, WorldReport) {
    let dir = std::env::temp_dir().join(format!("sf_world_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("small.toml"), recipe).unwrap();
    std::fs::write(dir.join("rocks.toml"), GEOLOGY).unwrap();
    let req = WorldRequest { recipe: dir.join("small.toml"), seed: Some(seed), out: dir.join("out"), sets: Vec::new(), bare: false };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
    (dir.join("out"), pool.install(|| run_world(&req)).unwrap())
}

#[test]
fn same_seed_same_files_on_any_thread_count() {
    let (dir, one) = bake("t1", RECIPE, 5, 1);
    assert_eq!(one.hash, bake("t2", RECIPE, 5, 2).1.hash);
    assert_eq!(one.hash, bake("t4", RECIPE, 5, 4).1.hash);
    assert_ne!(one.hash, bake("s6", RECIPE, 6, 4).1.hash);
    let tiles = crate::tiles::GuideTiles::open(&dir, sf_world::WorldspaceId::new("small")).unwrap();
    let g = tiles.guide();
    assert_eq!((g.w, g.h), (101, 101));
    // The drawn sea is sea and the sound reaches inland; the land has relief, and slopes that are neither flat nor wall.
    // (The sound wanders off its line, so any sample of the column 0 m east may be its floor.)
    assert!(g.heights[50 * 101 + 5] < 0.0 && (0..101).any(|y| g.heights[y * 101 + 50] < 0.0));
    let s = &one.stats;
    assert!(s.land_share > 0.5 && s.land_share < 0.95, "{s:?}");
    assert!(s.height_m[2] > 80.0 && s.height_m[2] < 500.0, "{s:?}");
    assert!(s.slope_deg[1] > 3.0 && s.slope_deg[1] < 45.0, "{s:?}");
    assert_eq!(s.rock_shares.len(), 2);
}

#[test]
fn a_region_line_changes_the_world() {
    let more = format!(
        "{RECIPE}\n[[region]]\nname = \"Low East\"\npolygon = [[300, -900], [900, -900], [900, 900], [300, 900]]\nblend_m = 200\nrelief_m = 40\nrocks = {{ soft = 1 }}\n"
    );
    let (a, b) = (bake("r0", RECIPE, 5, 4).1, bake("r1", &more, 5, 4).1);
    assert_ne!(a.hash, b.hash);
    assert!(b.stats.rock_shares["soft"] > a.stats.rock_shares["soft"]);
    assert!(b.stats.height_m[1] < a.stats.height_m[1], "{:?} {:?}", b.stats.height_m, a.stats.height_m);
}

#[test]
fn a_trough_is_a_power_law_and_a_bed_keeps_the_order_of_heights() {
    let text = RECIPE.replace("[ground]", "\"world.trough_wobble\" = 0\n\"world.trough_bar_m\" = 0\n[ground]")
        + "\n[[bed]]\nname = \"cap\"\ntop_m = 120\ncliff_m = 40\n";
    let r = WorldRecipe::parse_toml(&text).unwrap();
    let v = WorldValues::from_declared(&r.declared("world", declared_defaults(), &[]).unwrap());
    let sk = Sketch { recipe: &r, v: &v, seed: 1 };
    // At the inner end: floor -10 m, half width 100 m, wall 150 m, exponent 2.
    for (d, z) in [(0.0, -10.0), (50.0, 27.5), (100.0, 140.0)] {
        assert!((sk.trough_m([400.0 + d, 100.0]) - z).abs() < 1.0, "{d}: {}", sk.trough_m([400.0 + d, 100.0]));
    }
    let cut: Vec<f64> = (1..400).map(|h| sk.bedded_m([0.0, 0.0], f64::from(h))).collect();
    assert!(cut.windows(2).all(|w| w[1] >= w[0]));
    let steepest = cut.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    assert!((3.0..5.0).contains(&steepest), "{steepest}");
}

#[test]
fn a_bed_beside_the_sea_keeps_the_order_of_heights_and_the_land_dry() {
    // The bed's top lies lower than its cliff is high, so the cliff would reach under the sea.
    let text = format!("{RECIPE}\n[[bed]]\nname = \"low cap\"\ntop_m = 16\ncliff_m = 40\n");
    let r = WorldRecipe::parse_toml(&text).unwrap();
    let v = WorldValues::from_declared(&r.declared("world", declared_defaults(), &[]).unwrap());
    let sk = Sketch { recipe: &r, v: &v, seed: 1 };
    let cut: Vec<f64> = (1..800).map(|h| sk.bedded_m([0.0, 0.0], f64::from(h) * 0.25)).collect();
    assert!(cut.windows(2).all(|w| w[1] >= w[0]));
    assert!(cut[0] > 0.0, "{}", cut[0]);
}

#[test]
fn shipped_recipes_hold() {
    let dir = sf_base::FRAMEWORK.dir().unwrap().join("framework/worldgen/worlds");
    let mut n = 0;
    for e in std::fs::read_dir(&dir).unwrap() {
        let path = e.unwrap().path();
        if path.to_string_lossy().ends_with(".world.toml") {
            let r = WorldRecipe::parse_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let table = GeologyTable::from_toml(&std::fs::read_to_string(dir.join(&r.geology)).unwrap()).unwrap();
            let known = |s: &BTreeMap<String, f64>| s.keys().all(|k| table.units.iter().any(|u| &u.name == k));
            assert!(known(&r.ground.rocks) && r.region.iter().all(|g| known(&g.look.rocks)), "{}", r.name);
            n += 1;
        }
    }
    assert!(n >= 3, "{n} worlds");
}
