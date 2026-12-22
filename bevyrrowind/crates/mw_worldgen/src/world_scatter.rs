//! The rocks and plants a world folder brings itself (`scrib-worldgen world`, its `scatter/`), as streamed placements:
//! one list per layer for the exterior's in-memory index. Rocks are library rocks ([`world_rocks`]); a plant is a
//! placement of model `standin/<species>` (`sf_worldgen::standin`), class per layer ([`SCATTER_PLANTS`]).

use std::collections::HashMap;

use glam::{DVec3, Quat, Vec3};
use mw_world::source::SCATTER_PLANTS;
use sf_coords::{WorldPos, WorldTransform};
use sf_rockgen::Libraries;
use sf_vfs::VfsPath;
use sf_world::{ModelInfo, Placement, PlacementFlags, PlacementId, RecordRef};
use sf_worldgen::scatter::Params;
use sf_worldgen::scatter_species::Layer;
use sf_worldgen::standin::{self, StandinLook};
use sf_worldgen::world::scatter::{Plant, WorldScatter};

use crate::flora::rocks::world_rocks;

/// Hash namespace of the plants' placement ids.
// tunables: const (format: id namespace)
const PLANT_ID_NAMESPACE: &str = "mw_worldgen.world.plants";
/// Record kind of a plant's base (its id is the species name).
// tunables: const (format: the record kind of scattered plants)
const PLANT_BASE_KIND: &str = "scatter_species";
/// The layers' list names, rocks first.
// tunables: const (names in the log)
pub const LISTS: [&str; 4] = ["rocks", "canopy", "understorey", "ground plants"];

/// What [`placements`] made of a folder's scatter.
#[derive(Debug, Default)]
pub struct WorldPlacements {
    /// One per [`LISTS`] name.
    pub lists: Vec<(String, Vec<Placement>)>,
    /// Bounds of every model the lists name.
    pub models: HashMap<VfsPath, ModelInfo>,
    /// The look of every plant model of the species file.
    pub looks: HashMap<VfsPath, StandinLook>,
    /// Rocks whose class has no library here, and plants whose name is no path.
    pub dropped: usize,
}

/// A plant's transform in the engine frame (Y up, -Z north): the unit stand-in to its crown and height.
// Poses are f32 in the placement.
#[allow(clippy::cast_possible_truncation)]
fn transform(p: &Plant) -> WorldTransform {
    let up = Vec3::new(p.up[0] as f32, p.up[2] as f32, -p.up[1] as f32);
    WorldTransform {
        pos: WorldPos::from_f64(DVec3::new(p.pos[0], p.pos[2], -p.pos[1])),
        rotation: Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(p.yaw_rad as f32),
        scale: Vec3::new(p.crown_m as f32, p.size_m as f32, p.crown_m as f32),
    }
}

/// What the load values `prm` keep of `ws`, clear of `start` (x east, y north), as placements; without `libs` no rocks.
#[must_use]
pub fn placements(ws: &WorldScatter, prm: &Params, start: Option<[f64; 2]>, libs: Option<&Libraries>) -> WorldPlacements {
    let (plants, rocks) = ws.place_from(prm, start);
    let mut out = WorldPlacements::default();
    let rock = libs.map(|l| world_rocks(&rocks, l)).unwrap_or_default();
    out.dropped = if libs.is_some() { rock.dropped } else { rocks.len() };
    out.models = rock.models;
    let species: Vec<Option<(VfsPath, RecordRef)>> = ws
        .file()
        .species
        .iter()
        .map(|s| Some((VfsPath::new(&format!("{}{}", standin::PREFIX, s.name)).ok()?, RecordRef::new(PLANT_BASE_KIND, s.name.as_str()))))
        .collect();
    for (s, model) in ws.file().species.iter().zip(&species) {
        let look = StandinLook::of(s);
        let mesh = standin::mesh(&look);
        let at = mesh.positions.iter().map(|&p| Vec3::from_array(p));
        let (min, max) = at.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
        if let Some((path, _)) = model {
            out.models.insert(path.clone(), ModelInfo { min, max, bytes: 0, lod_distance: 0.0 });
            out.looks.insert(path.clone(), look);
        }
    }
    let mut layers: [Vec<Placement>; 3] = Default::default();
    for p in &plants {
        let Some((model, base)) = &species[p.species as usize] else {
            out.dropped += 1;
            continue;
        };
        let k = &p.key;
        let mut key = vec![k.layer as u8];
        for v in [k.species.to_le_bytes(), k.tile.0.to_le_bytes(), k.tile.1.to_le_bytes(), k.parent.to_le_bytes(), k.offspring.to_le_bytes()] {
            key.extend_from_slice(&v);
        }
        let layer = match k.layer {
            Layer::Canopy => 0,
            Layer::Understorey => 1,
            Layer::Ground => 2,
        };
        layers[layer].push(Placement {
            id: PlacementId::from_key(PLANT_ID_NAMESPACE, &key),
            base: base.clone(),
            model: Some(model.clone()),
            transform: transform(p),
            class: SCATTER_PLANTS[layer],
            flags: PlacementFlags::default(),
        });
    }
    out.lists = LISTS.iter().map(|n| (*n).to_owned()).zip(std::iter::once(rock.placements).chain(layers)).collect();
    out
}

#[cfg(test)]
#[path = "tests_world_scatter.rs"]
mod tests;
