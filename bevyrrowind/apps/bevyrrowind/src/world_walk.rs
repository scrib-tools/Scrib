//! `view world:<folder>` of a world that brings its own nature (`scrib-worldgen world`): the
//! folder's rocks and plants as the exterior's content (`mw_worldgen::world_scatter`).

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use mw_exterior_bevy::worldgen::WorldgenContent;
use mw_worldgen::scatter_models::{self, GameModel};
use mw_worldgen::world_scatter::{BRIDGE_LIST, FIELD_LISTS, HOUSE_LIST, bridges, fields, houses, placements};
use sf_rockgen::Libraries;
use sf_worldgen::bridges::{Bridge, BridgesFile};
use sf_worldgen::buildings::Buildings;
use sf_worldgen::filter::FilterParams;
use sf_worldgen::roads::RoadNetwork;
use sf_worldgen::scatter::Params;
use sf_worldgen::water::GuideWater;
use sf_worldgen::world::models::ModelTable;
use sf_worldgen::world::scatter::{self, WorldScatter};

/// `ws` with the models `listed` ([`mw_worldgen::scatter_models`]) gives its world, as `game` resolves them; a world without
/// any, or a list that does not hold (said on the console), stays as it is.
fn with_game_models(
    ws: WorldScatter,
    dir: &Path,
    game: &dyn Fn(&ModelTable) -> HashMap<String, GameModel>,
    listed: &str,
) -> (WorldScatter, HashMap<String, GameModel>) {
    let name = scatter::name(dir).ok().flatten().unwrap_or_default();
    let table = scatter_models::parse(listed).map(|mut worlds| worlds.remove(&name));
    let checked = table.and_then(|t| t.map(|t| t.check(ws.file()).map(|()| t).map_err(|e| e.to_string())).transpose());
    let table = match checked {
        Ok(Some(t)) => t,
        Ok(None) => return (ws, HashMap::new()),
        Err(e) => {
            eprintln!("warning: world:{}: {e}; its plants are stand-ins, its rocks the library's", dir.display());
            return (ws, HashMap::new());
        }
    };
    let game = game(&table);
    let (ws, missing) = ws.with_models(&table, &|n| game.get(n).map(|g| g.facts)).expect("the table was checked");
    for m in &missing {
        eprintln!("warning: scatter models: {m}: no such record, or its mesh is not in the bake; stand-ins and library rocks take its place");
    }
    for m in &ws.models().all {
        let f = &m.facts;
        println!("scatter model {}: {:.1} m high, scales {:.2} to {:.2}, origin {:?} m over the ground", m.name, f.top_m - f.foot_m, m.scale[0], m.scale[1], f.lift_m);
    }
    (ws, game)
}

/// The rocks and plants of world folder `dir`, posed on the ground of filter values `shown` and clear of `start`
/// (x east, y north); without `libs` no rocks. `None` (said on the console) without a readable product: the world opens
/// bare. `listed` and `game`: [`with_game_models`].
pub(crate) fn own_scatter(
    dir: &Path,
    shown: &FilterParams,
    start: Option<[f64; 2]>,
    prm: &Params,
    libs: Option<Arc<Libraries>>,
    game: &dyn Fn(&ModelTable) -> HashMap<String, GameModel>,
    listed: &str,
) -> Option<WorldgenContent> {
    // A guide of another tool has no scatter to miss.
    let seed = scatter::seed(dir).ok()??;
    let d = dir.display();
    if !dir.join(sf_worldgen::scatter_product::DIR).is_dir() {
        eprintln!("warning: world:{d}: no rocks or plants; make them with `scrib-worldgen world-scatter {d}`");
        return None;
    }
    let began = std::time::Instant::now();
    let ws = match WorldScatter::load(dir) {
        Ok(ws) => ws.on_ground_of(*shown),
        Err(e) => {
            eprintln!("warning: world:{d}: {e}; no rocks or plants (`scrib-worldgen world-scatter {d}` makes them again)");
            return None;
        }
    };
    let (ws, game) = with_game_models(ws, dir, game, listed);
    let mut out = placements(&ws, prm, start, libs.as_deref(), &game);
    match Buildings::read(dir) {
        Ok(None) => {}
        Ok(Some(all)) => {
            let (placed, models, looks) = houses(&all, &|x, y| ws.ground_m(x, y));
            out.lists.push((HOUSE_LIST.to_owned(), placed));
            out.models.extend(models);
            out.looks.extend(looks);
        }
        Err(e) => eprintln!("warning: world:{d}: {e}; its places stand without houses"),
    }
    match world_bridges(dir, &|x, y| ws.ground_m(x, y)) {
        Ok(None) => {}
        Ok(Some((kinds, all))) => {
            let (placed, models, looks) = bridges(&kinds, &all);
            out.lists.push((BRIDGE_LIST.to_owned(), placed));
            out.models.extend(models);
            out.looks.extend(looks);
        }
        Err(e) => eprintln!("warning: world:{d}: {e}; its roads stop at the water"),
    }
    let roads = RoadNetwork::read(dir).ok().flatten().map(|n| n.segments.into_iter().map(|s| s.points).collect::<Vec<_>>());
    let land = fields(&ws, &roads.unwrap_or_default());
    if !land.models.is_empty() {
        out.lists.extend(FIELD_LISTS.iter().map(|n| (*n).to_owned()).zip([land.crops, land.walls]));
        out.models.extend(land.models);
        out.looks.extend(land.looks);
    }
    let start = start.map_or("none".to_owned(), |[x, y]| format!("({x:.0} east, {y:.0} north)"));
    let counts: Vec<String> = out.lists.iter().map(|(name, l)| format!("{name} {}", l.len())).collect();
    println!(
        "worldgen scatter: seed {seed}, start {start}, {}; {} left out for want of a library, in {:.2} s; the budget keeps {}",
        counts.join(", "),
        out.dropped,
        began.elapsed().as_secs_f32(),
        out.cut_line()
    );
    let about = format!("seed {seed}: {}", counts.join(", "));
    Some(WorldgenContent { about, extra: out.lists, models: out.models, rock_libraries: libs, standins: out.looks, ..Default::default() })
}

/// The kinds of bridge and the bridges of the world folder `dir` on the shown ground; `None` without roads or kinds.
fn world_bridges(dir: &Path, ground: &dyn Fn(f64, f64) -> f64) -> sf_worldgen::Result<Option<(BridgesFile, Vec<Bridge>)>> {
    let (Some(kinds), Some(mut roads)) = (BridgesFile::read(dir)?, RoadNetwork::read(dir)?) else { return Ok(None) };
    let water = GuideWater::read(dir)?.unwrap_or_default();
    let all = kinds.build(&mut roads, &water, ground);
    Ok(Some((kinds, all)))
}

#[cfg(test)]
mod tests {
    use mw_exterior_bevy::worldgen::{EYE_M, content_index, content_models, index_line, start_view};
    use sf_rockgen::{Aabb, Library, RockLods, Variant};
    use sf_worldgen::tiles::GuideTiles;
    use sf_worldgen::world::{WorldRequest, run_world, scatter::start_m};

    use super::*;

    const RECIPE: &str = "format = 1\nname = \"Small Walk\"\nseed = 5\nextent_m = [1600, 1600]\nspacing_m = 16\nsea_level_m = 0\n\
        geology = \"rocks.toml\"\nspecies = \"plants.toml\"\nstart_m = [300, 0]\n[values]\n\"world.margin_m\" = 300\n\"world.young_steps\" = 80\n\
        [ground]\nrelief_m = 200\n[coast]\nsea = [[[-3000, -3000], [-500, -3000], [-500, 3000], [-3000, 3000]]]\n";

    /// A one-variant library per built-in class: bounds only, no mesh.
    fn libs() -> Libraries {
        let bounds = Aabb { min: [-1.0, -0.8, -0.5], max: [1.0, 0.8, 0.5] };
        let one = || Library { key: 1, size_m: 2.0, variants: vec![Variant { seed: 1, lods: RockLods { lods: Vec::new(), bounds, hash: 1 }, hull: None }] };
        Libraries::new(sf_rockgen::ClassTable::builtin().iter().map(|c| (c.name.clone(), one())))
    }

    /// A baked folder in, what streams out: every layer indexed with bounds, a look per plant model, a start on the
    /// shown ground with room round it; without `scatter/` the world opens bare.
    #[test]
    fn a_baked_folder_streams_its_scatter_and_starts_on_the_ground() {
        let tmp = tempfile::tempdir().unwrap();
        let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../superfargoth/base/framework/worldgen/worlds");
        std::fs::write(tmp.path().join("small.toml"), RECIPE).unwrap();
        for (from, to) in [("skerry_sound.geology.toml", "rocks.toml"), ("skerry_sound.species.toml", "plants.toml")] {
            std::fs::copy(worlds.join(from), tmp.path().join(to)).unwrap();
        }
        let dir = tmp.path().join("out");
        run_world(&WorldRequest { recipe: tmp.path().join("small.toml"), seed: None, out: dir.clone(), sets: Vec::new(), bare: false }).unwrap();

        let ext = mw_world::ids::exterior();
        let tiles = GuideTiles::open(&dir, ext.clone()).unwrap();
        let shown = tiles.params().with_sharp_scale(0.0);
        let tiles = tiles.with_params(shown);
        let [x, y, _] = start_m(&dir).unwrap().expect("a start");
        let (eye, target) = start_view(&tiles, [x, y]);
        let over = eye.y - f64::from(tiles.height(eye.x, eye.z, 0));
        assert!((over - EYE_M).abs() < 1e-6 && (eye.x, eye.z) == (x, -y) && target.y > eye.y, "{eye} {target}");

        let prm = Params { focus: Some([x, y]), ..Params::default() };
        let roomy = Params { start_clear_m: prm.start_clear_m + 60.0, ..prm };
        let libs = Arc::new(libs());
        // This world is not in the shipped list: no record is asked for.
        let shipped = mw_base::GAME.text(scatter_models::PATH);
        let none = |_: &ModelTable| -> HashMap<String, GameModel> { panic!("asked for models") };
        let content = own_scatter(&dir, &shown, Some([x, y]), &prm, Some(libs.clone()), &none, &shipped).expect("content");
        assert!(content.about.starts_with("seed 5: rocks "), "{}", content.about);
        assert!(content.placements.is_empty() && content.extra.len() == 4 && content.extra.iter().all(|(_, l)| !l.is_empty()));
        let models = content.all().filter_map(|p| p.model.as_ref());
        let plants: Vec<_> = models.filter(|m| m.as_str().starts_with(sf_worldgen::standin::PREFIX)).collect();
        assert!(!plants.is_empty() && plants.iter().all(|m| content.standins.contains_key(*m)));
        let near = |c: &WorldgenContent, r: f64| {
            c.all().map(|p| p.transform.pos.to_f64()).filter(|p| (p.x - eye.x).hypot(p.z - eye.z) < r).count()
        };
        assert_eq!(near(&content, prm.start_clear_m), 0);
        let wide = own_scatter(&dir, &shown, Some([x, y]), &roomy, Some(libs), &none, &shipped).unwrap();
        assert!(near(&content, roomy.start_clear_m) > 0 && near(&wide, roomy.start_clear_m) == 0, "the clear radius is read");

        let bake = HashMap::new();
        let index = content_index(&ext, Some(&content), &content_models(Some(&content), &bake));
        assert_eq!(index.stats.placements, content.all().count());
        assert!(index.stats.missing_models.is_empty() && index.stats.duplicate_ids.is_empty());
        let line = index_line(&content, &index, content.models.len(), 0.0);
        assert!(line.contains(&format!("canopy {}", content.extra[1].1.len())), "{line}");

        // No rock libraries: the plants alone.
        let rockless = own_scatter(&dir, &shown, None, &prm, None, &none, &shipped).unwrap();
        assert!(rockless.extra[0].1.is_empty() && !rockless.extra[1].1.is_empty());
        // Houses, once a place has some: solid stand-ins of a class of their own.
        let house = r#"{ "format": 1, "looks": { "plain": { "shape": "block", "color": [0.5, 0.5, 0.5] } },
            "buildings": [{ "id": "a", "site": "a", "look": "plain", "at": [310, 20], "size_m": [8, 6], "height_m": 4 }] }"#;
        std::fs::write(dir.join("buildings.json"), house).unwrap();
        let settled = own_scatter(&dir, &shown, None, &prm, None, &none, &shipped).unwrap();
        let (name, list) = settled.extra.last().unwrap();
        assert!(name == HOUSE_LIST && list.len() == 1 && settled.standins.contains_key(list[0].model.as_ref().unwrap()));
        std::fs::remove_dir_all(dir.join("scatter")).unwrap();
        assert!(own_scatter(&dir, &shown, None, &prm, None, &none, &shipped).is_none());
    }
}
