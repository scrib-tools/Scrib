//! The ground of a small made-up world.

use super::*;
use crate::layers::GuideLayers;
use crate::world::{WorldRequest, run_world};

const GROUND: &str = "format = 1\ncell_m = 8\nblend_m = 4\ndefault = \"dust\"\n\
    [material.dust]\ncolor = [0.5, 0.4, 0.3]\n[material.mud]\ncolor = [0.2, 0.2, 0.1]\n[material.stone]\ncolor = [0.4, 0.4, 0.4]\n\
    [material.beach]\ncolor = [0.6, 0.6, 0.4]\n[material.clay]\ncolor = [0.3, 0.2, 0.1]\n[material.path]\ncolor = [0.3, 0.3, 0.2]\n\
    [[ground]]\nmaterial = \"mud\"\nwater_m = [-1, 4]\n[[ground]]\nmaterial = \"path\"\nroad_m = 6\n[[ground]]\nmaterial = \"path\"\nhouse_m = 6\n\
    [[ground]]\nmaterial = \"mud\"\nland = [\"field\"]\n\
    [[ground]]\nmaterial = \"beach\"\nsea_m = [-900, 1]\n[[ground]]\nmaterial = \"stone\"\ncliff = true\n[[ground]]\nmaterial = \"stone\"\nslope_deg = [30, 90]\n\
    [[ground]]\nmaterial = \"clay\"\nrocks = [\"till\"]\n";

const RECIPE: &str = "format = 1\nname = \"Small Ground\"\nseed = 5\nextent_m = [1600, 1600]\nspacing_m = 16\nsea_level_m = 0\n\
    geology = \"rocks.toml\"\nmaterials = \"ground.toml\"\n[values]\n\"world.margin_m\" = 300\n\"world.young_steps\" = 80\n\
    [ground]\nrelief_m = 200\nrocks = { till = 0.5, gneiss = 0.5 }\n\
    [coast]\nsea = [[[-3000, -3000], [-500, -3000], [-500, 3000], [-3000, 3000]]]\n";

fn world(recipe: &str, ground: &str) -> (tempfile::TempDir, Result<()>) {
    let tmp = tempfile::tempdir().unwrap();
    let r = again(tmp.path(), recipe, ground);
    (tmp, r)
}

fn again(tmp: &Path, recipe: &str, ground: &str) -> Result<()> {
    let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../base/framework/worldgen/worlds");
    std::fs::copy(worlds.join("skerry_sound.geology.toml"), tmp.join("rocks.toml")).unwrap();
    std::fs::write(tmp.join("small.toml"), recipe).unwrap();
    std::fs::write(tmp.join("ground.toml"), ground).unwrap();
    run_world(&WorldRequest { recipe: tmp.join("small.toml"), seed: None, out: tmp.join("out"), sets: Vec::new(), bare: false }).map(|_| ())
}

/// The material at a point, and the middle of its cell.
fn at(l: &GuideLayers, x: f64, y: f64) -> (&str, [f64; 2]) {
    let g = &l.global;
    let (c, r) = (((x - g.origin_m[0]) / g.spacing_m).floor(), ((g.origin_m[1] - y) / g.spacing_m).floor());
    let name = &l.palette[usize::from(g.texels[r as usize * g.dims[0] + c as usize])];
    (name, [g.origin_m[0] + (c + 0.5) * g.spacing_m, g.origin_m[1] - (r + 0.5) * g.spacing_m])
}

#[test]
fn each_material_lies_where_its_row_says() {
    let (tmp, r) = world(RECIPE, GROUND);
    r.unwrap();
    let dir = tmp.path().join("out");
    let l = GuideLayers::read(&dir).unwrap().expect("the bake wrote the layers");
    let (rock, guide) = (GeologyGrid::read(&dir).unwrap(), Guide::read(&dir).unwrap());
    assert_eq!(l.global.dims, [((guide.w - 1) * 2), ((guide.h - 1) * 2)]);
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for r in 0..l.global.dims[1] {
        for c in 0..l.global.dims[0] {
            let (name, [x, y]) = at(&l, l.global.origin_m[0] + (c as f64 + 0.5) * 8.0, l.global.origin_m[1] - (r as f64 + 0.5) * 8.0);
            // A cell's middle lies between four samples of the maps; where those and their like agree there is one answer.
            let corners = [(-12.0, -12.0), (12.0, -12.0), (-12.0, 12.0), (12.0, 12.0)].map(|(a, b)| rock.sample(x + a, y + b));
            let same = |f: &dyn Fn(usize) -> bool| corners.iter().all(|i| i.is_some_and(f));
            if same(&|i| f64::from(guide.heights[i]) < -1.0) {
                assert_eq!(name, "beach", "the sea's floor at ({x}, {y})");
            } else if same(&|i| f64::from(guide.heights[i]) > 2.0 && rock.cliff[i] != 0) {
                assert_eq!(name, "stone", "a cliff at ({x}, {y})");
            } else if name == "clay" {
                assert!(!same(&|i| rock.units[usize::from(rock.unit[i])] != "till"), "clay on hard rock at ({x}, {y})");
            }
            *seen.entry(name).or_default() += 1;
        }
    }
    for name in ["beach", "stone", "clay", "dust"] {
        assert!(seen.get(name).is_some_and(|&n| n > 50), "{name}: {seen:?}");
    }
    assert!(!seen.contains_key("mud") && !seen.contains_key("path"), "no water, road or field yet: {seen:?}");

    // What other tools bring in afterwards: a river, a road, a house, a field.
    std::fs::write(dir.join("water.json"), r#"{"format":1,"rivers":[{"points":[[-700,300,10,5],[700,300,10,4]]}]}"#).unwrap();
    let road = r#"{"format":1,"segments":[{"id":0,"class":"track","width_m":4,"a":0,"b":1,"points":[[-700,-300],[700,-300]]}]}"#;
    std::fs::write(dir.join("roads.json"), road).unwrap();
    let site = r#"{"format":2,"seed":1,"guide_blake3":"","table_blake3":"","packs_blake3":"","sites":[
        {"key":"h","centre_m":[100,0],"radius_m":80,"kind":"hamlet","kept":false,"clearing_m":6}]}"#;
    std::fs::write(dir.join("sites.json"), site).unwrap();
    let house = r#"{"format":1,"looks":{"plain":{"shape":"block","color":[0.5,0.5,0.5]}},
        "buildings":[{"id":"h#0","site":"h","look":"plain","at":[100,0],"size_m":[10,10],"height_m":3}]}"#;
    std::fs::write(dir.join("buildings.json"), house).unwrap();
    let field = r#"{"format":1,"covers":{"field":{"clear":true,"trees":1}},"boundaries":{},"parishes":[{"areas":[
        {"id":"f","kind":"field","ring":[[200,-50],[300,-50],[300,50],[200,50]]}]}]}"#;
    std::fs::write(dir.join("landuse.json"), field).unwrap();
    let report = rebake(&dir).unwrap().unwrap();
    assert!((report.shares.iter().map(|s| s.1).sum::<f64>() - 1.0).abs() < 1e-9);
    let l = GuideLayers::read(&dir).unwrap().unwrap();
    for (x, y, want) in [(0.0, 300.0, "mud"), (0.0, -300.0, "path"), (100.0, 0.0, "path"), (250.0, 0.0, "mud")] {
        assert_eq!(at(&l, x, y).0, want, "({x}, {y})");
    }
    assert_ne!(at(&l, 100.0, 40.0).0, "path", "a place is not one yard");
    assert_ne!(at(&l, 0.0, 330.0).0, "mud", "off the bank");
}

#[test]
fn the_same_files_twice_and_none_once_the_recipe_drops_them() {
    let patchy = format!("wander = {{ m = 12, scale_m = 50 }}\n{GROUND}").replace("rocks = [\"till\"]", "patches = { share = 0.3, scale_m = 30 }");
    let (tmp, r) = world(RECIPE, &patchy);
    r.unwrap();
    let dir = tmp.path().join("out");
    let read = || ["layers.json", "layers.u16"].map(|n| std::fs::read(dir.join(n)).unwrap());
    let first = read();
    let share = rebake(&dir).unwrap().unwrap();
    assert_eq!(read(), first);
    // Cliffs, slopes and the beach come first; of the rest a third is clay.
    let of = |n: &str| share.shares.iter().find(|s| s.0 == n).unwrap().1;
    let clay = of("clay") / (of("clay") + of("dust"));
    assert!((clay - 0.3).abs() < 0.08, "{clay} of the open ground");
    again(tmp.path(), &RECIPE.replace("materials = \"ground.toml\"\n", ""), &patchy).unwrap();
    assert!(!dir.join("layers.json").exists() && !dir.join(FILE).exists());
    assert_eq!(rebake(&dir).unwrap(), None);
}

#[test]
fn a_file_that_does_not_hold_is_refused_and_says_where() {
    let says = |ground: &str, what: &str| {
        let e = world(RECIPE, ground).1.unwrap_err().to_string();
        assert!(e.contains(what), "{e:?} for {what:?}");
    };
    says(&GROUND.replace("\"till\"", "\"marble\""), "no rock \"marble\"");
    says(&GROUND.replace("material = \"clay\"", "material = \"gold\""), "no [material] is called \"gold\"");
    says(&GROUND.replace("default = \"dust\"", "default = \"air\""), "\"air\"");
    says(&GROUND.replace("slope_deg = [30, 90]", "slope_deg = [90, 30]"), "ground row 7");
    says(&GROUND.replace("road_m = 6", "road_m = 600"), "ground row 2");
    says(&GROUND.replace("cell_m = 8", "cell_m = 0.001"), "cell_m 0.001 makes");
}

#[test]
fn a_games_record_takes_a_name_and_a_nameless_one_keeps_its_colour() {
    use sf_terrain::{LayerInfo, LayerTable, layer_id};
    let (tmp, r) = world(RECIPE, GROUND);
    r.unwrap();
    let l = GuideLayers::read(&tmp.path().join("out")).unwrap().unwrap();
    let l = l.renamed(&|n| (n == "stone").then(|| "game_rock".to_owned()));
    let mean = [0.9, 0.1, 0.1];
    let info = LayerInfo {
        record: "game_rock".into(), id: layer_id("game_rock"), tiling_m: 4.0, triplanar: false, displacement_m: 0.0, mean_albedo: mean, mean_height: 0.5, p90_height: 0.6, source_edge: 0,
    };
    let mut field = crate::layers::LayerField::new(l, 0).unwrap();
    let missing = field.with_means(&LayerTable { layers: vec![info], ..LayerTable::default() });
    assert_eq!(missing.len(), 5, "{missing:?}");
    let rock = GeologyGrid::read(&tmp.path().join("out")).unwrap();
    let guide = Guide::read(&tmp.path().join("out")).unwrap();
    let sample = |i: usize| (((rock.origin_m[0] + (i % rock.w) as f64 * 16.0 + 128.0) * 2.0) as i64, ((-(rock.origin_m[1] - (i / rock.w) as f64 * 16.0) + 128.0) * 2.0) as i64);
    let colour = |i: usize| field.albedo(sample(i).0, sample(i).1, 0, None, &[]).unwrap();
    let inside = |i: usize| (1..rock.w - 1).contains(&(i % rock.w)) && (1..rock.h - 1).contains(&(i / rock.w));
    let deep = (0..rock.w * rock.h).find(|&i| inside(i) && guide.heights[i] < -20.0).expect("open sea");
    // sRGB 0.6 is 0.319 linear.
    assert!((colour(deep)[0] - 0.319).abs() < 0.01, "{:?}", colour(deep));
    let cliff = (0..rock.w * rock.h).find(|&i| inside(i) && rock.cliff[i] != 0 && guide.heights[i] > 10.0 && [1, rock.w, rock.w + 1].iter().all(|d| rock.cliff[i + d] != 0 && rock.cliff[i - d] != 0));
    if let Some(i) = cliff {
        assert!((colour(i)[0] - 0.9).abs() < 0.01, "{:?}", colour(i));
    }
}
