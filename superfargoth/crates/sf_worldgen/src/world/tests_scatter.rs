//! WG-G1 part B: the rocks and plants of a small made-up world. One bake, then the checks on it: thread counts, water
//! and cleared ground, rocks, stems per class, clumps, and one more plant from one more table of text.

use super::*;
use crate::world::tests::{GEOLOGY, RECIPE};
use crate::world::{WorldReport, WorldRequest, run_world};
use std::path::PathBuf;

const SPECIES: &str = r#"
[params]
"scatter.calib_area_ha" = { v = 40, unit = "ha", min = 10, max = 2000, source = "Guess" }
"scatter.stand_wavelength_m" = { v = 120, unit = "m", min = 50, max = 1000, source = "Guess" }
[columns]
size_min_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
size_max_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
hat_slope_deg = { unit = "deg", min = 0, max = 90, source = "Guess" }
[[species]]
name = "tall one"
layer = "canopy"
size_law = "weibull"
size_min_m = 4
size_max_m = 14
hat_slope_deg = [0, 0, 45, 60]
[[species]]
name = "low one"
layer = "understorey"
size_law = "reverse_j"
size_min_m = 0.5
size_max_m = 2
[rocks.talus]
size_min_m = 0.4
size_max_m = 12
[rocks.outcrop]
size_min_m = 1
size_max_m = 12
[rocks.field]
size_min_m = 0.3
size_max_m = 3
[rock_units.hard]
talus = [{ kind = "class", class = "talus", weight = 1 }]
outcrop = [{ kind = "class", class = "block", weight = 1 }]
field = [{ kind = "class", class = "cobble", weight = 1 }]
[rock_units.soft]
talus = [{ kind = "class", class = "platy", weight = 1 }]
field = [{ kind = "class", class = "cobble", weight = 1 }]
"#;

fn bake_world(name: &str, species: &str, threads: usize) -> (PathBuf, WorldReport) {
    let dir = std::env::temp_dir().join(format!("sf_world_scatter_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let recipe = RECIPE.replace("geology = \"rocks.toml\"", "geology = \"rocks.toml\"\nspecies = \"plants.toml\"");
    for (n, t) in [("small.toml", recipe.as_str()), ("rocks.toml", GEOLOGY), ("plants.toml", species)] {
        std::fs::write(dir.join(n), t).unwrap();
    }
    let req = WorldRequest { recipe: dir.join("small.toml"), seed: None, out: dir.join("out"), sets: Vec::new(), bare: false };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
    (dir.join("out"), pool.install(|| run_world(&req)).unwrap())
}

/// Pairs closer than `r` over what an even spray of as many points on `land_m2` has.
fn pairs_over_even(pts: &[[f64; 2]], r: f64, land_m2: f64) -> f64 {
    let mut n = 0usize;
    for (i, a) in pts.iter().enumerate() {
        n += pts[i + 1..].iter().filter(|b| (a[0] - b[0]).hypot(a[1] - b[1]) < r).count();
    }
    n as f64 / (0.5 * (pts.len() as f64).powi(2) * std::f64::consts::PI * r * r / land_m2)
}

#[test]
fn a_small_world_holds_its_scatter_rules() {
    let (dir, one) = bake_world("t1", SPECIES, 1);
    for t in [2, 4] {
        assert_eq!(one.hash, bake_world(&format!("t{t}"), SPECIES, t).1.hash, "{t} threads");
    }
    let s = one.stats.scatter.as_ref().unwrap();
    println!("{}", summary(s));
    // An unchanged run reads the product; a stranger in the folder is not the world's.
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    assert!(rebake(&dir, None).unwrap().reused);
    let w: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("world.json")).unwrap()).unwrap();
    assert_eq!(w["hash"], one.hash);
    assert!(w["files"].get("notes.txt").is_none() && w["files"].get("scatter/plants.bin").is_some());

    // Trees per class: on target, or said to be short of it.
    for (n, c) in &s.classes {
        let near = (c.canopy_per_ha / c.target_per_ha - 1.0).abs() < 0.3;
        assert!(near || c.land_ha < 20.0 || s.warnings.iter().any(|w| w.starts_with(n.as_str())), "{n} {c:?}");
    }
    let ws = WorldScatter::load(&dir).unwrap();
    let won = &ws.won;
    let trees: Vec<[f64; 2]> = won.plants.iter().filter(|c| c.key.layer == Layer::Canopy).map(|c| c.pos).collect();
    assert!(trees.len() > 1000 && won.rocks.len() > 500, "{} {}", trees.len(), won.rocks.len());

    // Clumped: more near pairs than an even spray, beyond the crowns' own distance.
    let g = pairs_over_even(&trees, 20.0, s.land_ha * M2_PER_HA);
    println!("pairs within 20 m over an even spray: {g:.2}");
    assert!(g > 1.1, "{g}");

    // Nothing on the sea; no plant in a rock.
    assert!(won.plants.iter().map(|c| c.pos).chain(won.rocks.iter().map(|r| r.pos)).all(|p| ws.folder.height_m(p[0], p[1]) >= 0.0));
    for r in won.rocks.iter().filter(|r| r.size_m > 1.0) {
        assert!(won.plants.iter().all(|c| (c.pos[0] - r.pos[0]).hypot(c.pos[1] - r.pos[1]) >= r.size_m / 2.0));
    }

    // Talus: more blocks within 60 m of steep ground than beyond; the big ones lie further from their source.
    let steep: Vec<[f64; 2]> = (0..101 * 101)
        .map(|i| [f64::from(i % 101) * 16.0 - 800.0, 800.0 - f64::from(i / 101) * 16.0])
        .filter(|p| ws.folder.cliff(p[0], p[1]))
        .collect();
    let near = |p: [f64; 2]| steep.iter().any(|q| (p[0] - q[0]).hypot(p[1] - q[1]) < 60.0);
    let (mut land, mut talus) = ([0usize; 2], [0usize; 2]);
    for i in 0..100 * 100 {
        let p = [f64::from(i % 100) * 16.0 - 792.0, 792.0 - f64::from(i / 100) * 16.0];
        land[usize::from(near(p))] += usize::from(ws.folder.height_m(p[0], p[1]) > 0.3);
    }
    let fallen: Vec<&RockCandidate> = won.rocks.iter().filter(|r| r.key.context == RockContext::Talus).collect();
    for r in &fallen {
        talus[usize::from(near(r.pos))] += 1;
    }
    let d = [0, 1].map(|k| talus[k] as f64 / land[k].max(1) as f64);
    let run = |big: bool| {
        let v: Vec<f64> = fallen.iter().filter(|r| (r.size_m > 1.5) == big).map(|r| (r.pos[0] - r.source[0]).hypot(r.pos[1] - r.source[1])).collect();
        (v.iter().sum::<f64>() / v.len().max(1) as f64, v.len())
    };
    println!("talus per cell far {:.3} near {:.3}; run-out small {:?} big {:?}", d[0], d[1], run(false), run(true));
    assert!(d[1] > 3.0 * d[0] && run(true).0 > run(false).0);

    // Poses: on the ground, unit up axes, a library class each; the budget cuts.
    let all = Params { budget: f64::INFINITY, canopy_stems_per_ha_max: f64::INFINITY, ..Params::default() };
    let (plants, rocks, n) = ws.place(&all);
    assert_eq!((plants.len(), rocks.len()), (won.plants.len(), won.rocks.len()));
    assert_eq!((n.baked, n.inside), (n.kept, [0; 4]), "no budget, no focus");
    assert!(plants.iter().all(|p| (p.up.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-9 && p.pos[2] >= 0.0));

    // What the budget throws away, per group: the counts are those of the lists, all inside the full radius is kept.
    let few = Params { budget: 2000.0, focus: Some([0.0, 0.0]), full_radius_m: 100.0, canopy_stems_per_ha_max: f64::INFINITY, ..Params::default() };
    let (plants, rocks, cut) = ws.place(&few);
    println!("{cut:?}");
    let count = |l: Layer| plants.iter().filter(|p| p.key.layer == l).count();
    assert_eq!(cut.kept, [rocks.len(), count(Layer::Canopy), count(Layer::Understorey), count(Layer::Ground)]);
    assert_eq!((cut.baked, cut.baked[0], cut.baked[1]), (n.baked, won.rocks.len(), trees.len()));
    let near = |p: [f64; 2]| p[0].hypot(p[1]) <= 100.0;
    assert_eq!(cut.inside[0], won.rocks.iter().filter(|r| near(r.pos)).count());
    assert!(cut.inside[0] > 0 && cut.inside[0] < cut.kept[0] && cut.kept[0] < cut.baked[0]);

    // A lake, a river and cleared ground, added to the finished folder.
    let water = r#"{ "format": 1, "sea_level_m": 0, "lakes": [{ "level_m": 50, "outline": [[300, 300], [600, 300], [600, 600], [300, 600]] }],
        "rivers": [{ "points": [[0, -700, 20, 90], [700, -300, 30, 5]] }] }"#;
    std::fs::write(dir.join("water.json"), water).unwrap();
    let cleared = |x: f64, y: f64| (x - 500.0).hypot(y + 600.0) < 90.0;
    let before = won.plants.iter().filter(|c| cleared(c.pos[0], c.pos[1])).count();
    let ex = Exclusion { digest: b"clearing 1", contains: &cleared };
    assert!(!rebake(&dir, Some(&ex)).unwrap().reused);
    assert!(rebake(&dir, Some(&ex)).unwrap().reused);
    let ws = WorldScatter::load(&dir).unwrap();
    let (a, b) = ([0.0, -700.0], [700.0, -300.0]);
    for p in ws.won.plants.iter().map(|c| c.pos).chain(ws.won.rocks.iter().map(|r| r.pos)) {
        assert!(!(p[0] > 300.0 && p[0] < 600.0 && p[1] > 300.0 && p[1] < 600.0), "lake {p:?}");
        let t = (((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (700.0f64.powi(2) + 400.0f64.powi(2))).clamp(0.0, 1.0);
        let d = (p[0] - a[0] - t * (b[0] - a[0])).hypot(p[1] - a[1] - t * (b[1] - a[1]));
        assert!(d > 9.9 + 5.0 * t, "river {p:?}");
        assert!(!cleared(p[0], p[1]), "cleared {p:?}");
    }
    assert!(before > 0);
}

#[test]
fn one_more_table_of_text_is_one_more_plant() {
    let more = format!("{SPECIES}\n[[species]]\nname = \"blue thing\"\nlayer = \"ground\"\nsize_law = \"weibull\"\nsize_min_m = 0.3\nsize_max_m = 1\n");
    let s = bake_world("more", &more, 4).1.stats.scatter.unwrap();
    assert!(s.species["blue thing"] > 100, "{:?}", s.species);
}

#[test]
fn shipped_species_files_hold() {
    let base = sf_base::FRAMEWORK.dir().unwrap().join("framework");
    let classes = std::fs::read_to_string(base.join("rockgen/classes.toml")).unwrap();
    let known = |n: &str| classes.contains(&format!("name = \"{n}\""));
    for e in std::fs::read_dir(base.join("worldgen/worlds")).unwrap() {
        let path = e.unwrap().path();
        if !path.to_string_lossy().ends_with(".world.toml") {
            continue;
        }
        let r = crate::world::WorldRecipe::parse_toml(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let read = |n: &str| std::fs::read_to_string(path.with_file_name(n)).unwrap();
        let file = SpeciesFile::parse_toml(&read(r.species.as_ref().unwrap())).unwrap();
        let table = crate::geology::GeologyTable::from_toml(&read(&r.geology)).unwrap();
        for u in &table.units {
            let unit = &file.rock_units[&u.name];
            assert_eq!(u.outcrop, !unit.entries(RockContext::Outcrop).is_empty(), "{} {}", r.name, u.name);
            for regime in std::iter::once(None).chain(file.rock_regime_names.iter().map(|n| Some(n.as_str()))) {
                for c in [RockContext::Talus, RockContext::Outcrop, RockContext::Field] {
                    for e in unit.entries_in(c, regime) {
                        assert!(matches!(e, RockEntry::Class { class, .. } if known(class)), "{} {e:?}", r.name);
                    }
                }
            }
        }
        assert!(file.species.iter().filter(|s| s.layer == Layer::Canopy).count() >= 3);
    }
}

/// Models of made-up names: by weight and stable, sized and seated by their numbers, a rock's among its class; an
/// unknown one leaves the stand-in and the library rock; without a table everything is as before.
#[test]
fn a_games_models_take_plants_and_rocks_at_load() {
    use crate::world::models::{ModelFacts, ModelTable};
    let (dir, _) = bake_world("models", SPECIES, 4);
    let all = Params { budget: f64::INFINITY, canopy_stems_per_ha_max: f64::INFINITY, ..Params::default() };
    let load = || WorldScatter::load(&dir).unwrap();
    let plain = load();
    let s = plain.file().species.iter().position(|s| s.layer == Layer::Canopy).unwrap();
    let name = plain.file().species[s].name.clone();
    let table = |text: &str| toml::from_str::<ModelTable>(text).unwrap();
    let rows = table(&format!(
        "scale = [0.5, 2]\n[species]\n{name:?} = [{{ model = \"oak\", weight = 3 }}, {{ model = \"elm\" }}, {{ model = \"gone\" }}]\n[rocks]\nblock = [{{ model = \"crag\" }}, {{ model = \"gone\" }}]\n"
    ));
    // The oak is 10 m from foot to top and stands 1 m in the ground; the elm keeps its own range.
    let facts = |n: &str| {
        let f = ModelFacts { foot_m: -2.0, top_m: 8.0, reach_m: 3.0, axis_m: 10.0, lift_m: Some(1.0), scale: None };
        match n {
            "oak" => Some(f),
            "elm" => Some(ModelFacts { lift_m: None, scale: Some([1.0, 1.0]), ..f }),
            "crag" => Some(ModelFacts { axis_m: 4.0, scale: Some([0.1, 5.0]), ..f }),
            _ => None,
        }
    };
    let (ws, missing) = load().with_models(&rows, &facts).unwrap();
    assert_eq!(missing, ["gone"]);
    let ((was, rocks_were, n_was), (plants, rocks, n_now)) = (plain.place(&all), ws.place(&all));
    assert_eq!((plants.len(), rocks.len()), (was.len(), rocks_were.len()));
    assert!(was.iter().all(|p| p.model.is_none()) && rocks_were.iter().all(|r| matches!(r.mesh, RockMesh::Class { .. })));
    let mut n = [0usize; 2];
    for (p, w) in plants.iter().zip(&was) {
        let Some(m) = p.model else {
            assert!(p == w && p.species as usize != s);
            continue;
        };
        n[m.index as usize] += 1;
        let (stands, range, lift) = if m.index == 0 { (9.0, [0.5, 2.0], 1.0) } else { (10.0, [1.0, 1.0], 2.0) };
        assert!((m.scale - (p.size_m / stands).clamp(range[0], range[1])).abs() < 1e-9);
        assert!((p.pos[2] - w.pos[2] - lift * m.scale).abs() < 1e-9 && (p.crown_m - 3.0 * m.scale).abs() < 1e-9);
        assert_eq!((p.yaw_rad, p.up, p.key), (w.yaw_rad, w.up, w.key));
    }
    let share = n[0] as f64 / (n[0] + n[1]) as f64;
    assert!((share - 0.75).abs() < 0.05, "{n:?}");
    let mut crags = 0;
    for (r, w) in rocks.iter().zip(&rocks_were) {
        if let RockMesh::Model { model, scale } = &r.mesh {
            crags += 1;
            assert!(model == "crag" && (scale - r.size_m / 4.0).abs() < 1e-9 && r.key.context == RockContext::Outcrop);
            assert!((r.pos[2] - w.pos[2] - scale).abs() < 1e-9);
        }
    }
    assert!(crags > 0);
    assert_eq!(ws.place(&all), (plants, rocks, n_now), "the same again");
    // An empty table changes nothing, a wrong name is said.
    let (same, _) = load().with_models(&table("scale = [1, 1]"), &facts).unwrap();
    assert_eq!(same.place(&all), (was, rocks_were, n_was));
    for bad in ["[species]\nnobody = [{ model = \"oak\" }]", "[rocks]\nnothing = [{ model = \"oak\" }]"] {
        let e = load().with_models(&table(&format!("scale = [1, 1]\n{bad}")), &facts).err().unwrap().to_string();
        assert!(e.contains("nobody") || e.contains("nothing"), "{e}");
    }
}

/// Counts of baked folders, `SF_WORLDGEN_FOLDERS` (paths joined by `:`): what the load budget keeps rock by rock, by
/// groups and with the kept tiers; the leading rocks far from the start; the rock classes by distance to water; the
/// rocks per unit; the slopes under the leading outcrops.
#[test]
#[ignore = "measurement: rocks kept, far leading rocks, classes by distance to water, rocks per unit, of SF_WORLDGEN_FOLDERS"]
fn rocks_of_baked_folders() {
    for dir in std::env::var("SF_WORLDGEN_FOLDERS").unwrap().split(':').map(Path::new) {
        let mut ws = WorldScatter::load(dir).unwrap();
        let start = start_m(dir).unwrap().map(|s| [s[0], s[1]]).unwrap();
        let prm = Params { focus: Some(start), ..Params::default() };
        println!("== {} budget {} start {start:?}", dir.display(), prm.budget);
        let far = |p: [f64; 2]| (p[0] - start[0]).hypot(p[1] - start[1]) > 1000.0;
        let lead = |f: &Folder, c: &RockCandidate| c.key.offspring == 0 && tier_at(&f.file, f, c) == Some(0);
        for how in ["rock by rock", "groups, no kept tier", "groups, kept tiers of the file"] {
            let file = ws.folder.file.clone();
            if how == "groups, no kept tier" {
                ws.file_mut().rocks.values_mut().flat_map(|r| &mut r.tiers).for_each(|t| t.keep = false);
            }
            let f = &ws.folder;
            let rocks: Option<(&SpeciesFile, &dyn RockGround)> = (how != "rock by rock").then_some((&f.file, f));
            let cut = budget_cut_load(&ws.won, &prm, rocks);
            let plants = cut.plants.iter().filter(|k| **k).count();
            println!("{how}: {} of {} rocks kept, {} near; {plants} of {} plants", cut.rocks.iter().filter(|k| **k).count(), cut.rocks.len(), cut.inside[0], cut.plants.len());
            for context in [RockContext::Talus, RockContext::Outcrop, RockContext::Field] {
                let n = |all: bool| ws.won.rocks.iter().zip(&cut.rocks).filter(|(c, k)| (all || **k) && c.key.context == context && far(c.pos) && lead(f, c)).count();
                println!("  {context:?}: {} of {} leading rocks past 1 km kept", n(false), n(true));
            }
            ws.folder.file = file;
        }
        let f = &ws.folder;
        // Classes by distance to water (within 15 m, up to 40 m, beyond), and of them the picks of a shore entry.
        let mut classes: BTreeMap<String, [usize; 3]> = BTreeMap::new();
        let (mut shore, mut all, mut units) = ([0usize; 3], [0usize; 3], BTreeMap::<&str, usize>::new());
        let (mut slopes, mut farthest) = ([0usize; 4], 0.0f64);
        for c in &ws.won.rocks {
            let d = f.water_distance_m(c.pos[0], c.pos[1], 40.0);
            farthest = farthest.max(d);
            let band = usize::from(d > 15.0) + usize::from(d > 40.0);
            all[band] += 1;
            *units.entry(f.unit(c.source[0], c.source[1]).unwrap_or("none")).or_default() += 1;
            if c.key.context == RockContext::Outcrop && lead(f, c) {
                let s = f.slope_aspect_deg(c.source[0], c.source[1]).0;
                slopes[usize::from(s >= 8.0) + usize::from(s >= 18.0) + usize::from(s >= 30.0)] += 1;
            }
            let Some(p) = pick(&f.file, &prm, f, c) else { continue };
            shore[band] += usize::from(p.entry.place().hat_water_distance_m.is_some_and(|h| h.i_min <= 0.0));
            if let RockEntry::Class { class, .. } = p.entry {
                classes.entry(class.clone()).or_default()[band] += 1;
            }
        }
        let part = |v: [usize; 3]| [0, 1, 2].map(|b| r3(v[b] as f64 / all[b].max(1) as f64));
        println!("rocks within 15 m of water, to 40 m, beyond: {all:?}; share of shore entries {:?}; the farthest at {farthest:.0} m", part(shore));
        for (class, v) in classes {
            println!("  {class:<14}{v:?} shares {:?}", part(v));
        }
        println!("rocks per unit {units:?}; leading outcrops on slopes under 8, 18, 30 deg and over: {slopes:?}");
    }
}
