//! Which of the game's terrain layers stands for a material of a made-up world's ground (`base/worldgen/ground_materials.toml`;
//! `superfargoth/docs/specs/worldgen-ground.md`). Read at load: the baked world is the same with and without it.

use std::collections::BTreeMap;

use sf_terrain::LayerTable;

/// The file, in the VFS and in the game's base folder.
pub const PATH: &str = "worldgen/ground_materials.toml";

/// Material -> layer records to try in order.
type Names = BTreeMap<String, Vec<String>>;

/// The parsed file.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundMaterials {
    /// For every world.
    #[serde(default)]
    all: Names,
    /// By a world's name, before `all`.
    #[serde(default)]
    world: BTreeMap<String, Names>,
}

/// # Errors
/// A text that is not such a table.
pub fn parse(text: &str) -> Result<GroundMaterials, String> {
    toml::from_str(text).map_err(|e| format!("{PATH}: {e}"))
}

impl GroundMaterials {
    /// The first record listed for `material` in `world` that the bake's `table` has; `None`: the material keeps its colour.
    #[must_use]
    pub fn layer(&self, world: &str, material: &str, table: &LayerTable) -> Option<String> {
        let own = self.world.get(world).and_then(|n| n.get(material));
        let records = own.or_else(|| self.all.get(material))?;
        records.iter().find_map(|r| table.layers.iter().find(|l| l.record.eq_ignore_ascii_case(r))).map(|l| l.record.clone())
    }
}

#[cfg(test)]
mod tests {
    use sf_terrain::{LayerInfo, layer_id};

    use super::*;

    fn table(records: &[&str]) -> LayerTable {
        let layers = records.iter().map(|r| LayerInfo {
            record: (*r).to_owned(),
            id: layer_id(r),
            tiling_m: 4.0,
            triplanar: false,
            displacement_m: 0.0,
            mean_albedo: [0.2; 3],
            mean_height: 0.5,
            p90_height: 0.6,
            source_edge: 0,
        });
        LayerTable { layers: layers.collect(), ..LayerTable::default() }
    }

    #[test]
    fn a_world_comes_before_all_and_a_missing_record_gives_way_to_the_next() {
        let m = parse("[all]\nheath = [\"gone\", \"Scrub\"]\nsand = [\"gone\"]\n[world.\"Far Isle\"]\nheath = [\"moss\"]\n").unwrap();
        let t = table(&["scrub", "Moss"]);
        assert_eq!(m.layer("Near Isle", "heath", &t).as_deref(), Some("scrub"));
        assert_eq!(m.layer("Far Isle", "heath", &t).as_deref(), Some("Moss"));
        assert_eq!(m.layer("Far Isle", "sand", &t), None);
        assert_eq!(m.layer("Far Isle", "ice", &t), None);
        assert!(parse("[all]\nheath = 3\n").is_err());
    }

    /// The shipped names are materials of the made-up worlds: a typo would leave a plain colour without a word.
    #[test]
    fn every_name_in_the_games_file_is_a_material_of_a_world() {
        let m = parse(&mw_base::GAME.text(PATH)).unwrap();
        let worlds = sf_base::FRAMEWORK.dir().unwrap().join("framework/worldgen/worlds");
        let mut known: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for f in std::fs::read_dir(worlds).unwrap().map(|e| e.unwrap().path()) {
            if f.to_string_lossy().ends_with(".world.toml") {
                let r = sf_worldgen::world::recipe::WorldRecipe::parse_toml(&std::fs::read_to_string(&f).unwrap()).unwrap();
                let Some(name) = r.materials else { continue };
                let text = std::fs::read_to_string(f.with_file_name(name)).unwrap();
                let file = sf_worldgen::world::materials::MaterialsFile::parse_toml(&text).unwrap();
                known.insert(r.name, file.material.into_keys().collect());
            }
        }
        assert!(known.len() >= 3);
        for n in m.all.keys() {
            assert!(known.values().flatten().any(|k| k == n), "no world has the material {n:?}");
        }
        for (w, names) in &m.world {
            let have = known.get(w).unwrap_or_else(|| panic!("no world is called {w:?}"));
            assert!(names.keys().all(|n| have.contains(n)), "{w}: {names:?}");
        }
    }
}
