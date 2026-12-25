//! Broken world files (`sf_damage`): the text of a made-up world, its geology, cover, ground, plants and bridges.

use sf_damage::Broken;

use super::recipe::WorldRecipe;
use super::{cover::CoverFile, materials::MaterialsFile};
use crate::bridges::BridgesFile;
use crate::geology::GeologyTable;
use crate::scatter_species::SpeciesFile;

fn shipped(name: &str) -> String {
    std::fs::read_to_string(sf_base::FRAMEWORK.dir().unwrap().join("framework/worldgen").join(name)).unwrap()
}

fn read<T>(bytes: &[u8], parse: impl Fn(&str) -> crate::Result<T>) -> Result<T, String> {
    parse(std::str::from_utf8(bytes).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

fn broken(name: &'static str, (cases, seed): (u64, u64)) -> Broken {
    Broken::new(name).seed(seed).cases(cases)
}

fn recipe(run: (u64, u64)) {
    broken("sf_worldgen: world", run).text(&shipped("worlds/skerry_sound.world.toml"), |b| {
        let r = read(b, WorldRecipe::parse_toml)?;
        let [w, h] = r.dims();
        assert!(w * h <= 1 << 26 && r.spacing_m.is_finite() && r.ridge.iter().all(|s| s.width_m > 0.0) && r.bed.iter().all(|b| b.cliff_m > 0.0));
        Ok(())
    });
}

fn tables(run: (u64, u64)) {
    broken("sf_worldgen: geology", run).text(&shipped("worlds/skerry_sound.geology.toml"), |b| read(b, GeologyTable::from_toml)?.declared().map(drop).map_err(|e| e.to_string()));
    broken("sf_worldgen: cover", run).text(&shipped("worlds/skerry_sound.cover.toml"), |b| read(b, CoverFile::parse_toml).map(drop));
    broken("sf_worldgen: materials", run).text(&shipped("worlds/skerry_sound.materials.toml"), |b| read(b, MaterialsFile::parse_toml).map(drop));
    broken("sf_worldgen: bridges", run).text(&shipped("bridges.toml"), |b| read(b, BridgesFile::parse_toml).map(drop));
}

fn species(run: (u64, u64)) {
    broken("sf_worldgen: species", run).text(&shipped("worlds/skerry_sound.species.toml"), |b| read(b, SpeciesFile::parse_toml).map(drop));
}

#[test]
fn a_broken_world_is_an_error() {
    recipe((1000, 1));
}

#[test]
fn a_broken_table_of_a_world_is_an_error() {
    tables((600, 1));
}

#[test]
fn a_broken_species_file_is_an_error() {
    species((600, 1));
}

#[test]
fn nan_and_inf_are_no_numbers_of_a_world() {
    let good = shipped("worlds/skerry_sound.world.toml");
    for (from, to) in [("spacing_m = 8", "spacing_m = nan"), ("sea_level_m = 0", "sea_level_m = inf"), ("blend_m = 1200", "blend_m = inf"), ("[8192, 8192]", "[1e300, 1e300]")] {
        assert!(good.contains(from), "{from}");
        assert!(WorldRecipe::parse_toml(&good.replace(from, to)).is_err(), "{to}");
    }
}

#[test]
#[ignore = "measurement: the long run over broken worlds, minutes"]
fn long_run_world() {
    recipe((20_000, 2));
}

#[test]
#[ignore = "measurement: the long run over broken tables, minutes"]
fn long_run_tables() {
    tables((20_000, 2));
}

#[test]
#[ignore = "measurement: the long run over broken species files, minutes"]
fn long_run_species() {
    species((20_000, 2));
}
