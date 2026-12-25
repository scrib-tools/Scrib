//! A world folder's own rocks and plants as placements, and the place a walk starts at.

use super::*;
use sf_rockgen::{Aabb, Library, RockLods, Variant};
use sf_worldgen::filter::FilterParams;
use sf_worldgen::reach::{ReachGround, ReachMap, ReachValues};
use sf_worldgen::tiles::GuideTiles;
use sf_worldgen::world::models::{ModelFacts, ModelTable};
use sf_worldgen::world::{WorldRequest, run_world, scatter::start_m};
use std::path::Path;

const RECIPE: &str = "format = 1\nname = \"Small Walk\"\nseed = 5\nextent_m = [1600, 1600]\nspacing_m = 16\nsea_level_m = 0\n\
    geology = \"rocks.toml\"\nspecies = \"plants.toml\"\nstart_m = [300, 0]\n[values]\n\"world.margin_m\" = 300\n\"world.young_steps\" = 80\n\
    [ground]\nrelief_m = 200\n[coast]\nsea = [[[-3000, -3000], [-500, -3000], [-500, 3000], [-3000, 3000]]]\n";

/// A one-variant library per built-in class: bounds only, no mesh.
fn libs() -> Libraries {
    let bounds = Aabb { min: [-1.0, -0.8, -0.5], max: [1.0, 0.8, 0.5] };
    let one = || Library { key: 1, size_m: 2.0, variants: vec![Variant { seed: 1, lods: RockLods { lods: Vec::new(), bounds, hash: 1 }, hull: None }] };
    Libraries::new(sf_rockgen::ClassTable::builtin().iter().map(|c| (c.name.clone(), one())))
}

// Coordinates; counts far under 2^52.
#[allow(clippy::many_single_char_names, clippy::cast_precision_loss)]
/// Prints and checks what a walker finds at the start of the world in `dir`.
fn facts(dir: &Path) {
    let tiles = GuideTiles::open(dir, sf_world::WorldspaceId::new("walk")).unwrap();
    // As the viewer shows it: the filter without its sharp landforms, not the folder's own values.
    let shown: FilterParams = tiles.params().with_sharp_scale(0.0);
    let tiles = tiles.with_params(shown);
    let g = |x: f64, y: f64| f64::from(tiles.height(x, -y, 0));
    let t0 = std::time::Instant::now();
    let ws = WorldScatter::load(dir).unwrap().on_ground_of(shown);
    let load_s = t0.elapsed().as_secs_f64();
    let [x, y, guide_z] = start_m(dir).unwrap().expect("a start");
    let prm = Params { focus: Some([x, y]), ..Params::default() };
    let t0 = std::time::Instant::now();
    let out = placements(&ws, &prm, Some([x, y]), Some(&libs()), &HashMap::new());
    println!("load {load_s:.2} s, place {:.2} s, dropped {}", t0.elapsed().as_secs_f64(), out.dropped);
    println!("the budget keeps {}", out.cut_line());
    for ((_, list), (&baked, &kept)) in out.lists.iter().zip(out.cut.baked.iter().zip(&out.cut.kept)) {
        assert!(list.len() <= kept && kept <= baked && baked > 0);
    }
    assert!(out.cut_line().starts_with(&format!("rocks {} of {} ({} near), canopy ", out.cut.kept[0], ws.won.rocks.len(), out.cut.inside[0])));

    let slope = (g(x + 2.0, y) - g(x - 2.0, y)).hypot(g(x, y + 2.0) - g(x, y - 2.0)).atan2(4.0).to_degrees();
    println!("start {x:.0} {y:.0}: guide {guide_z:.1} m, shown {:.1} m, slope over 4 m {slope:.1} deg", g(x, y));
    let sea = tiles.guide().sea_level_m;
    assert!(g(x, y) > sea && !ws.water().wet(x, y, g(x, y)), "the start is in water");
    // The ground on foot from the start, 1 km each way.
    let (cell_m, n) = (4.0, 501);
    let origin = [x - 1000.0, y + 1000.0];
    let grid = ReachGround::sample(origin, n, n, cell_m, |x, y| (g(x, y), ws.water().wet(x, y, g(x, y)))).unwrap();
    let map = ReachMap::flood(&grid, &[grid.cell_at(x, y).unwrap()], &ReachValues { cell_m, ..Default::default() }).unwrap();
    let ha = (0..n * n).filter(|&i| map.foot.reached(i)).count() as f64 * cell_m * cell_m / 1e4;
    println!("on foot from the start, within 1 km: {ha:.0} ha of {:.0}", (n * n) as f64 * cell_m * cell_m / 1e4);
    // tunables: const (test: the patch is no ledge)
    assert!(ha > 10.0, "{ha} ha");
    // The bake's own limit on the guide is `world.start_slope_deg` (12 deg); the filter adds gullies to it.
    let walk = ReachValues::default().max_walk_deg;
    assert!(slope < walk, "the start is steeper than a body walks: {slope} deg");

    let off: Vec<f64> = ws.place(&prm).1.iter().map(|r| (r.pos[2] - g(r.pos[0], r.pos[1])).abs()).collect();
    assert!(off.iter().all(|&o| o < 0.01), "a rock is picked off the shown ground");
    let mut ids = std::collections::HashSet::new();
    for (name, list) in &out.lists {
        let (mut near, mut astray) = (0, 0);
        for p in list {
            let at = p.transform.pos.to_f64();
            let d = (at.x - x).hypot(-at.z - y);
            near += usize::from(d < 100.0);
            assert!(ids.insert(p.id), "{name}: a second {:?}", p.id);
            let info = &out.models[p.model.as_ref().unwrap()];
            let r = p.transform.scale.x * info.max.x.max(-info.min.x);
            assert!(d >= f64::from(r) * 0.99, "{name} stands on the start: {d} m");
            // A plant's base is on the ground; a rock's own up axis crosses the ground inside the rock.
            let over = |t: f32| {
                let q = at + (p.transform.rotation * Vec3::Y * t).as_dvec3();
                q.y - g(q.x, -q.z)
            };
            let half = p.transform.scale.max_element();
            let ok = if name == "rocks" { over(-half) < 0.0 && over(half) > 0.0 } else { over(0.0).abs() < 0.01 };
            astray += usize::from(!ok);
        }
        println!("{name}: {} placed, {near} within 100 m of the start, {astray} not across the ground once sunk", list.len());
        // Sinking moves a rock some cm sideways, and the shown ground has a few steps of a metre in that.
        assert!(astray * 100 <= list.len() && (name == "rocks" || astray == 0), "{name}: {astray}");
        assert!(!list.is_empty(), "no {name}");
    }
}

#[test]
fn a_small_world_gives_every_layer_and_a_free_start() {
    let dir = tempfile::tempdir().unwrap();
    let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../superfargoth/base/framework/worldgen/worlds");
    std::fs::write(dir.path().join("small.toml"), RECIPE).unwrap();
    for (from, to) in [("skerry_sound.geology.toml", "rocks.toml"), ("skerry_sound.species.toml", "plants.toml")] {
        std::fs::copy(worlds.join(from), dir.path().join(to)).unwrap();
    }
    let out = dir.path().join("out");
    run_world(&WorldRequest { recipe: dir.path().join("small.toml"), seed: None, out: out.clone(), sets: Vec::new(), bare: false }).unwrap();
    facts(&out);

    // The game's own models: the record's mesh and bounds, unstretched, in the layer's class; the ids stay.
    let table: ModelTable = toml::from_str("scale = [0.1, 10]\n[species]\nheath = [{ model = \"tuft\" }]\n[rocks]\ncobble = [{ model = \"crag\" }]\n\
        block = [{ model = \"crag\" }]\ntalus = [{ model = \"crag\" }]\nplaty = [{ model = \"crag\" }]\njagged = [{ model = \"crag\" }]").unwrap();
    let facts = ModelFacts { foot_m: -1.0, top_m: 1.0, reach_m: 1.0, axis_m: 2.0, lift_m: None, scale: None };
    let game: HashMap<String, GameModel> = ["tuft", "crag"]
        .map(|n| {
            let path = VfsPath::new(&format!("meshes/{n}.nif")).unwrap();
            let info = ModelInfo { min: -Vec3::ONE, max: Vec3::ONE, bytes: 0, lod_distance: 0.0 };
            (n.to_owned(), GameModel { path, base: RecordRef::new("STAT", n), info, facts })
        })
        .into();
    let plain = placements(&WorldScatter::load(&out).unwrap(), &Params::default(), None, Some(&libs()), &HashMap::new());
    let (ws, missing) = WorldScatter::load(&out).unwrap().with_models(&table, &|n| game.get(n).map(|g| g.facts)).unwrap();
    let with = placements(&ws, &Params::default(), None, Some(&libs()), &game);
    assert!(missing.is_empty() && with.dropped == plain.dropped);
    for (k, model) in [(0, "crag"), (3, "tuft")] {
        let ids = |w: &WorldPlacements| w.lists[k].1.iter().map(|p| p.id).collect::<std::collections::HashSet<_>>();
        assert_eq!(ids(&plain), ids(&with), "{model}");
        let of: Vec<&Placement> = with.lists[k].1.iter().filter(|p| p.base.id.as_str() == model).collect();
        assert!(!of.is_empty() && of.iter().all(|p| p.class == plain.lists[k].1[0].class && p.model.as_ref() == Some(&game[model].path)));
        assert!(of.iter().all(|p| p.transform.scale == Vec3::splat(p.transform.scale.x)) && with.models[&game[model].path] == game[model].info);
    }
}

#[test]
#[ignore = "measurement: a baked world folder, SCRIB_WORLD=<folder>"]
fn facts_of_a_baked_world() {
    let dir = std::env::var("SCRIB_WORLD").expect("SCRIB_WORLD=<folder>");
    let dir = Path::new(&dir);
    facts(dir);
    // The places: every house and crop on dry ground, no two under one id.
    let ws = WorldScatter::load(dir).unwrap();
    let all = Buildings::read(dir).unwrap().unwrap_or_default();
    let (homes, ..) = houses(&all, &|x, y| ws.ground_m(x, y));
    let roads = sf_worldgen::roads::RoadNetwork::read(dir).unwrap().map(|n| n.segments.into_iter().map(|s| s.points).collect::<Vec<_>>());
    let land = fields(&ws, &roads.unwrap_or_default());
    let wet = all.all.iter().filter(|b| b.corners().iter().any(|&[x, y]| ws.water().wet(x, y, ws.ground_m(x, y)))).count();
    let ids: std::collections::BTreeSet<_> = homes.iter().chain(&land.crops).chain(&land.walls).map(|p| p.id).collect();
    println!("houses {} ({wet} with a wet corner), crops {}, field walls {}, ids {}", homes.len(), land.crops.len(), land.walls.len(), ids.len());
    assert_eq!(ids.len(), homes.len() + land.crops.len() + land.walls.len());
}

/// A house of the file is a placement on the shown ground, ridge along its long side, with bounds and a look.
#[test]
fn a_house_is_a_solid_stand_in_on_the_ground() {
    let text = r#"{ "format": 1, "looks": { "plain_gable": { "shape": "gable", "color": [0.4, 0.4, 0.4], "crown_from": 0.6 } },
        "buildings": [{ "id": "a#0", "site": "a", "look": "plain_gable", "at": [100, 50], "yaw_deg": 90, "size_m": [12, 6], "height_m": 5 }] }"#;
    let (placed, models, looks) = houses(&Buildings::parse(text).unwrap(), &|_, _| 7.0);
    let [p] = placed.as_slice() else { panic!("{} houses", placed.len()) };
    let model = p.model.as_ref().unwrap();
    assert!(p.class == WORLD_HOUSES && models.contains_key(model) && standin::trunk(&looks[model]).is_some());
    let t = &p.transform;
    assert!((t.pos.to_f64() - DVec3::new(100.0, 7.0, -50.0)).length() < 1e-3);
    // The ridge's end: 6 m north (-Z) of the middle.
    let end = t.rotation * (t.scale * Vec3::new(0.5, 0.0, 0.0));
    assert!((end.abs() - Vec3::new(0.0, 0.0, 6.0)).length() < 1e-3, "{end}");
}

/// A bridge piece keeps its place, its lean and its size as a solid placement; no two share an id.
#[test]
fn a_bridge_piece_leans_as_it_was_laid() {
    let kinds = BridgesFile::parse_toml(
        "format = 1\nabutment_m = 1\n[[kind]]\nname = \"zorp\"\nclear_m = 1\nthickness_m = 0.2\nmargin_m = 0\nboard_m = 2\npost_every_m = 4\npost_m = 0.3\n\
         post_foot_m = 0.5\nrail_from_m = 1\nrail_height_m = 1\ngrade_max = 0.3\ndeck_color = [0.4, 0.4, 0.3]\nwood_color = [0.3, 0.3, 0.2]\n",
    )
    .unwrap();
    // A board 5 m long that climbs 3 m over 4 m to the north.
    let piece = |part| sf_worldgen::bridges::Piece { part, at: [10.0, 20.0, 5.0], yaw_rad: std::f64::consts::FRAC_PI_2, up: [0.0, -0.6, 0.8], size_m: [5.0, 3.0, 0.2] };
    let bridge = Bridge { id: "7#0".into(), kind: 0, length_m: 4.0, grade: 0.75, low_m: 0.0, pieces: vec![piece(Part::Deck), piece(Part::Wood)] };
    let (placed, models, looks) = bridges(&kinds, &[bridge]);
    let [a, b] = placed.as_slice() else { panic!("{} pieces", placed.len()) };
    assert!(a.id != b.id && a.model != b.model && models.len() == 2);
    assert!(standin::trunk(&looks[a.model.as_ref().unwrap()]).is_some(), "solid");
    let end = a.transform.rotation * (a.transform.scale * Vec3::new(0.5, 0.0, 0.0));
    assert!((end - Vec3::new(0.0, 1.5, -2.0)).length() < 1e-4, "{end}");
    assert!((a.transform.pos.to_f64() - DVec3::new(10.0, 5.0, -20.0)).length() < 1e-3);
}
