//! The grass file on a small made-up world.

use glam::Vec3;
use sf_groundcover::{Overrides, ScatterSettings, Scatterer, SpeciesIndex};

use super::*;
use crate::world::{WorldRequest, run_world};

const GRASS: &str = "format = 1\nroad_m = 1\n[[style]]\nname = \"a\"\nbase = \"meadow\"\nblade = { height_m = [0.1, 0.3] }\n\
    [[plant]]\nname = \"low\"\nstyle = \"a\"\nper_m2 = 80\nslope_deg = [0, 40]\nshore_m = 0.5\n\
    [[plant]]\nname = \"tall\"\nstyle = \"a\"\nper_m2 = 20\nshore_m = 2\n\
    [[grow]]\nrocks = [\"till\"]\nplants = { tall = 0.5 }\n[[grow]]\nplants = { low = 1 }\n";

const RECIPE: &str = "format = 1\nname = \"Small Meadow\"\nseed = 5\nextent_m = [1600, 1600]\nspacing_m = 16\nsea_level_m = 0\n\
    geology = \"rocks.toml\"\ncover = \"grass.toml\"\n[values]\n\"world.margin_m\" = 300\n\"world.young_steps\" = 80\n\
    [ground]\nrelief_m = 200\nrocks = { till = 0.5, gneiss = 0.5 }\n\
    [coast]\nsea = [[[-3000, -3000], [-500, -3000], [-500, 3000], [-3000, 3000]]]\n";

fn bake(grass: &str) -> (tempfile::TempDir, Result<()>) {
    let tmp = tempfile::tempdir().unwrap();
    let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../base/framework/worldgen/worlds");
    std::fs::copy(worlds.join("skerry_sound.geology.toml"), tmp.path().join("rocks.toml")).unwrap();
    std::fs::write(tmp.path().join("small.toml"), RECIPE).unwrap();
    std::fs::write(tmp.path().join("grass.toml"), grass).unwrap();
    let req = WorldRequest { recipe: tmp.path().join("small.toml"), seed: None, out: tmp.path().join("out"), sets: Vec::new(), bare: false };
    let r = run_world(&req).map(|_| ());
    (tmp, r)
}

/// Dry level ground, as a host hands it over.
fn sample(c: &CoverFields, x: f64, y: f64) -> GroundSample {
    let mut s = GroundSample { height: 30.0, normal: Vec3::Y, water_distance: 30.0, ..GroundSample::blank() };
    c.fill(x, -y, &mut s);
    s
}

#[test]
fn grass_follows_the_rock_and_leaves_water_roads_and_cliffs_bare() {
    let (tmp, r) = bake(GRASS);
    r.unwrap();
    let dir = tmp.path().join("out");
    let c = WorldCover::load(&dir).unwrap().expect("the folder has its grass file");
    let f = c.fields();
    let rock = GeologyGrid::read(&dir).unwrap();
    let mut seen = [0usize; 3];
    for i in 0..rock.w * rock.h {
        let (x, y) = (rock.origin_m[0] + (i % rock.w) as f64 * rock.spacing_m, rock.origin_m[1] - (i / rock.w) as f64 * rock.spacing_m);
        let want = if rock.cliff[i] != 0 { 2 } else { usize::from(rock.units[usize::from(rock.unit[i])] != "till") };
        let mut channels = vec![0.0; 2];
        if want < 2 {
            channels[want] = 1.0;
        }
        let got = sample(&f, x, y).channels;
        assert!(got.iter().zip(&channels).all(|(a, b)| (a - b).abs() < 1e-3), "{got:?} for {channels:?} at ({x}, {y})");
        seen[want] += 1;
    }
    assert!(seen[0] > 100 && seen[1] > 100, "both rocks are there: {seen:?}");
    assert!(sample(&f, 5000.0, 0.0).channels.iter().all(|&w| w == 0.0), "off the map");

    // A river 10 m wide and a road 4 m wide across the land.
    std::fs::write(dir.join("water.json"), r#"{"format":1,"rivers":[{"points":[[-700,300,10,5],[700,300,10,4]]}]}"#).unwrap();
    let road = r#"{"format":1,"segments":[{"id":0,"class":"track","width_m":4,"a":0,"b":1,"points":[[-700,-300],[700,-300]]}]}"#;
    std::fs::write(dir.join("roads.json"), road).unwrap();
    let c = WorldCover::load(&dir).unwrap().unwrap();
    let f = c.fields();
    let total = |s: &GroundSample| s.channels.iter().sum::<f32>();
    assert!(sample(&f, 0.0, 302.0).water_distance < 0.0, "in the river");
    let bank = sample(&f, 0.0, 306.0).water_distance;
    assert!((bank - 1.0).abs() < 1e-3, "{bank} m from the bank");
    // Where the ground grows something without a road, the road alone clears it.
    let x = (-40..40).map(|i| f64::from(i) * 16.0).find(|&x| total(&sample(&f, x, -304.0)) > 0.5).expect("green ground beside the road");
    assert!(total(&sample(&f, x, -302.5)) <= 0.0, "road edge and its bare metre");

    // A place 80 m across with one house on that green ground, and a field beside it: grass between, none in either.
    let site = format!(r#"{{"format":2,"seed":1,"guide_blake3":"","table_blake3":"","packs_blake3":"","sites":[
        {{"key":"h","centre_m":[{x},-340],"radius_m":80,"kind":"hamlet","kept":false,"clearing_m":6}}]}}"#);
    std::fs::write(dir.join("sites.json"), site).unwrap();
    let green = |dir: &Path, y: f64| total(&sample(&WorldCover::load(dir).unwrap().unwrap().fields(), x, y)) > 0.0;
    let open = (0..12).map(|k| -315.0 - 4.0 * f64::from(k)).find(|&y| total(&sample(&f, x, y)) > 0.5).expect("green ground in the place");
    assert!(!green(&dir, open), "without its houses the whole place is bare");
    let house = format!(r#"{{"format":1,"looks":{{"plain":{{"shape":"block","color":[0.5,0.5,0.5]}}}},
        "buildings":[{{"id":"h#0","site":"h","look":"plain","at":[{x},{}],"size_m":[4,4],"height_m":3}}]}}"#, open - 12.0);
    std::fs::write(dir.join("buildings.json"), house).unwrap();
    assert!(green(&dir, open) && !green(&dir, open - 12.0), "grass between the houses, none under them");
    let field = format!(r#"{{"format":1,"covers":{{"field":{{"clear":true,"trees":1}}}},"boundaries":{{}},"parishes":[{{"areas":[
        {{"id":"f","kind":"field","ring":[[{},{}],[{},{}],[{},{}],[{},{}]]}}]}}]}}"#, x - 3.0, open - 3.0, x + 3.0, open - 3.0, x + 3.0, open + 3.0, x - 3.0, open + 3.0);
    std::fs::write(dir.join("landuse.json"), field).unwrap();
    assert!(!green(&dir, open), "crops, not grass");
}

/// The scatter's own density: the first row's plant on its rock, the other elsewhere, none where it is steep or wet.
#[test]
fn density_reads_the_row_the_slope_and_the_shore() {
    struct Flat(Arc<CoverFields>, Vec3, f32);
    impl sf_groundcover::GroundSampler for Flat {
        fn sample(&self, x: f64, z: f64, out: &mut GroundSample) {
            *out = GroundSample { height: 30.0, normal: self.1, water_distance: self.2, ..GroundSample::blank() };
            self.0.fill(x, z, out);
        }
    }
    let file = CoverFile::parse_toml(GRASS).unwrap();
    let cover = file.groundcover().unwrap();
    // Sample 0 is the first row's, sample 1 the second's.
    let fields = CoverFields {
        w: 2, h: 1, spacing_m: 10.0, origin_m: [0.0, 0.0], row: vec![0, 1], rows: 2, water: WaterMask::default(), clearings: None, worked: None,
    };
    let fields = Arc::new(fields);
    let none = Overrides::none();
    let s = Scatterer::new(&cover, &none, ScatterSettings::default());
    let at = |x: f64, up: Vec3, dry: f32| [0, 1].map(|i| s.density_at(&Flat(fields.clone(), up, dry), x, 0.0, SpeciesIndex(i)));
    let close = |a: [f32; 2], b: [f32; 2]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-2);
    let scale = ScatterSettings::default().density_scale;
    let want = |low: f32, tall: f32| [low * scale, tall * scale];
    assert!(close(at(0.0, Vec3::Y, 30.0), want(0.0, 10.0)), "{:?}", at(0.0, Vec3::Y, 30.0));
    assert!(close(at(10.0, Vec3::Y, 30.0), want(80.0, 0.0)));
    assert!(close(at(5.0, Vec3::Y, 30.0), want(40.0, 5.0)), "half way, half of each");
    let steep = Vec3::new(1.0, 1.0, 0.0).normalize();
    assert!(close(at(10.0, steep, 30.0), [0.0; 2]), "45 degrees is too steep");
    assert!(close(at(0.0, Vec3::Y, 1.0), [0.0; 2]) && at(10.0, Vec3::Y, 1.0)[0] > 0.0, "each plant keeps its own shore");
}

#[test]
fn a_wrong_name_is_said_when_the_world_is_made() {
    let (_tmp, r) = bake(&GRASS.replace("\"till\"", "\"tyll\""));
    let e = r.unwrap_err().to_string();
    assert!(e.contains("tyll") && e.contains("gneiss"), "{e}");
    let e = CoverFile::parse_toml(&GRASS.replace("style = \"a\"\nper_m2 = 80", "style = \"b\"\nper_m2 = 80")).unwrap_err().to_string();
    assert!(e.contains("\"b\""), "{e}");
    let e = CoverFile::parse_toml(&GRASS.replace("{ low = 1 }", "{ law = 1 }")).unwrap_err().to_string();
    assert!(e.contains("law"), "{e}");
}

/// The shipped files parse, and name only rocks and classes their worlds can have.
#[test]
fn the_shipped_worlds_grass_holds() {
    let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../base/framework/worldgen/worlds");
    let classes = crate::climate_classes::ClassTable::whittaker();
    for w in ["skerry_sound", "redstep_tableland", "ashmother_isle"] {
        let read = |kind: &str| std::fs::read_to_string(worlds.join(format!("{w}.{kind}.toml"))).unwrap();
        let file = CoverFile::parse_toml(&read("cover")).unwrap_or_else(|e| panic!("{w}: {e}"));
        let rocks = crate::geology::GeologyTable::from_toml(&read("geology")).unwrap();
        for g in &file.grow {
            assert!(g.classes.iter().all(|c| classes.names().contains(c)), "{w}: {:?}", g.classes);
            assert!(g.rocks.iter().all(|r| rocks.units.iter().any(|u| u.name == *r)), "{w}: {:?}", g.rocks);
        }
        assert!(read("world").contains(&format!("cover = \"{w}.cover.toml\"")));
    }
}
