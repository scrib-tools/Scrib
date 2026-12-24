//! Morrowind's own models for the plants and rocks of a world folder (`base/worldgen/scatter_models.toml`, by the
//! world's name): a row names a record; its mesh comes from the record database, its size from the bake's bounds, its
//! scales and its height over the ground from how the game's own exterior uses it (as `flora` learns them).

use std::collections::{BTreeMap, HashMap};

use mw_world::convert::UNIT_METERS_F64;
use mw_world::terrain::HeightSampler;
use sf_records::{RecordDb, RecordId};
use sf_vfs::VfsPath;
use sf_world::{ModelInfo, PlacementClass, RecordRef};
use sf_worldgen::world::models::{ModelFacts, ModelTable};

/// The file, in the VFS and in the game's base folder.
pub const PATH: &str = "worldgen/scatter_models.toml";

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    world: BTreeMap<String, ModelTable>,
}

/// The models `text` lists, by world name.
///
/// # Errors
/// A text that is not a table of worlds.
pub fn parse(text: &str) -> Result<BTreeMap<String, ModelTable>, String> {
    toml::from_str::<File>(text).map(|f| f.world).map_err(|e| format!("{PATH}: {e}"))
}

/// A record's model, ready to place.
#[derive(Debug, Clone, PartialEq)]
pub struct GameModel {
    pub path: VfsPath,
    pub base: RecordRef,
    pub info: ModelInfo,
    pub facts: ModelFacts,
}

/// Every model `table` names that is a record of `db` with a mesh `bounds` knows, by the name in the table.
#[must_use]
#[allow(clippy::implicit_hasher)] // one caller, the default map
pub fn resolve(db: &RecordDb, table: &ModelTable, bounds: &dyn Fn(&[VfsPath]) -> HashMap<VfsPath, ModelInfo>) -> HashMap<String, GameModel> {
    let records: Vec<(String, VfsPath, RecordRef)> = table
        .names()
        .into_iter()
        .filter_map(|name| {
            let base = mw_world::source::resolve_base(db, name).filter(|b| b.class != PlacementClass::Actor)?;
            Some((name.to_owned(), VfsPath::new(&base.model?).ok()?, RecordRef::new(base.tag, name)))
        })
        .collect();
    let infos = bounds(&records.iter().map(|r| r.1.clone()).collect::<Vec<_>>());
    let mut found = uses(db, records.iter().map(|r| r.0.as_str()));
    let known = records.into_iter().filter_map(|(name, path, base)| {
        let info = *infos.get(&path)?;
        let (lo, hi) = (info.min.as_dvec3(), info.max.as_dvec3());
        let used = found.remove(&RecordId::new(&name));
        let facts = ModelFacts {
            foot_m: lo.y,
            top_m: hi.y,
            reach_m: [-lo.x, hi.x, -lo.z, hi.z].into_iter().fold(0.0, f64::max),
            axis_m: (hi - lo).max_element(),
            lift_m: used.as_ref().map(|u| u.0),
            scale: used.map(|u| u.1),
        };
        Some((name, GameModel { path, base, info, facts }))
    });
    known.collect()
}

/// How the exterior uses each of `names`: the median height of its origin over the ground at scale 1 (m), and its scales.
fn uses<'a>(db: &RecordDb, names: impl Iterator<Item = &'a str>) -> HashMap<RecordId, (f64, [f64; 2])> {
    let mut seen: HashMap<RecordId, (Vec<f64>, [f64; 2])> = names.map(|n| (RecordId::new(n), (Vec::new(), [f64::MAX, 0.0]))).collect();
    if seen.is_empty() {
        return HashMap::new();
    }
    let mut heights = HeightSampler::new(db);
    for r in db.iter::<tes3::esp::Cell>().filter(|(_, c)| !c.is_interior()).flat_map(|(_, c)| c.references.values()) {
        let Some((lifts, scales)) = seen.get_mut(&RecordId::new(&r.id)) else { continue };
        let [x, y, z] = r.translation;
        let scale = f64::from(r.scale.unwrap_or(1.0));
        let Some(ground) = heights.height(x, y).filter(|_| scale > 0.0) else { continue };
        lifts.push(f64::from(z - ground) * UNIT_METERS_F64 / scale);
        *scales = [scales[0].min(scale), scales[1].max(scale)];
    }
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied()
    };
    seen.into_iter().filter_map(|(id, (lifts, scales))| Some((id, (median(lifts)?, scales)))).collect()
}

#[cfg(test)]
mod tests {
    use sf_worldgen::scatter_species::SpeciesFile;

    use super::*;

    /// The shipped list names only species and rock classes its worlds have.
    #[test]
    fn the_shipped_models_fit_the_shipped_worlds() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../superfargoth/base/framework/worldgen/worlds");
        let worlds = parse(&mw_base::GAME.text(PATH)).unwrap();
        assert!(!worlds.is_empty());
        for (name, table) in worlds {
            let file = std::fs::read_to_string(dir.join(format!("{}.species.toml", name.to_lowercase().replace(' ', "_")))).unwrap();
            table.check(&SpeciesFile::parse_toml(&file).unwrap()).unwrap();
            assert!(!table.species.is_empty() && !table.rocks.is_empty());
        }
    }

    /// A record gives its mesh, its bounds and how the map uses it; one that is not there gives nothing.
    #[test]
    fn a_record_becomes_a_model_and_an_unknown_one_does_not() {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let src = db.add_source("t", &[]);
        let tree = tes3::esp::Static { id: "made_up_tree".into(), mesh: "f\\made_up.nif".into(), ..Default::default() };
        db.define(src, RecordId::new("made_up_tree"), tree).unwrap();
        let table: ModelTable = toml::from_str("scale = [0.5, 2]\n[species]\na = [{ model = \"made_up_tree\" }, { model = \"made_up_bush\" }]").unwrap();
        let info = ModelInfo { min: glam::Vec3::new(-2.0, -1.0, -3.0), max: glam::Vec3::new(2.0, 7.0, 3.0), bytes: 0, lod_distance: 0.0 };
        let got = resolve(&db, &table, &|paths| paths.iter().map(|p| (p.clone(), info)).collect());
        assert_eq!(got.len(), 1);
        let g = &got["made_up_tree"];
        assert_eq!((g.path.as_str(), &*g.base.kind), ("meshes/f/made_up.nif", "STAT"));
        assert_eq!(g.facts, ModelFacts { foot_m: -1.0, top_m: 7.0, reach_m: 3.0, axis_m: 8.0, lift_m: None, scale: None });
        assert!(resolve(&db, &table, &|_| HashMap::new()).is_empty(), "a mesh the bake lacks");
    }
}
