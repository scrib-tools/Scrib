//! The rocks and plants a world folder brings itself (`scrib-worldgen world`, its `scatter/`), as streamed placements:
//! one list per layer for the exterior's in-memory index. Rocks are library rocks ([`world_rocks`]); a plant is a
//! placement of model `standin/<species>` (`sf_worldgen::standin`), class per layer ([`SCATTER_PLANTS`]).
//! Either may be a model of the game instead ([`crate::scatter_models`]): its mesh, bounds and record in the same class,
//! so the layer's switches and its physics hold for it too.

use std::collections::HashMap;

use glam::{DVec3, Quat, Vec3};
use mw_world::source::{ROCK_LIBRARY, SCATTER_PLANTS};
use sf_coords::{WorldPos, WorldTransform};
use sf_rockgen::Libraries;
use sf_vfs::VfsPath;
use sf_world::{ModelInfo, Placement, PlacementFlags, PlacementId, RecordRef};
use sf_worldgen::scatter::Params;
use sf_worldgen::scatter_species::Layer;
use sf_worldgen::standin::{self, StandinLook};
use sf_worldgen::world::scatter::{CutCounts, Plant, RockMesh, WorldScatter};

use crate::flora::rocks::{rock_id, world_rocks};
use crate::scatter_models::GameModel;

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
    /// What the load cut took from the bake, by [`LISTS`] name.
    pub cut: CutCounts,
}

impl WorldPlacements {
    /// What the budget left of the bake, as text: per list, kept of baked, and how many of those the full radius holds.
    #[must_use]
    pub fn cut_line(&self) -> String {
        let n = &self.cut;
        let group = |i: usize| format!("{} {} of {} ({} near)", LISTS[i], n.kept[i], n.baked[i], n.inside[i]);
        (0..LISTS.len()).map(group).collect::<Vec<_>>().join(", ")
    }
}

/// A plant's transform in the engine frame (Y up, -Z north): the unit stand-in to its crown and height.
/// A model of the game keeps its shape.
// Poses are f32 in the placement.
#[allow(clippy::cast_possible_truncation)]
fn transform(p: &Plant) -> WorldTransform {
    let scale = p.model.map_or(Vec3::new(p.crown_m as f32, p.size_m as f32, p.crown_m as f32), |m| Vec3::splat(m.scale as f32));
    pose(p.pos, p.up, p.yaw_rad, scale)
}

// Poses are f32 in the placement.
#[allow(clippy::cast_possible_truncation)]
fn pose(pos: [f64; 3], up: [f64; 3], yaw_rad: f64, scale: Vec3) -> WorldTransform {
    let up = Vec3::new(up[0] as f32, up[2] as f32, -up[1] as f32);
    WorldTransform {
        pos: WorldPos::from_f64(DVec3::new(pos[0], pos[2], -pos[1])),
        rotation: Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(yaw_rad as f32),
        scale,
    }
}

/// What the load values `prm` keep of `ws`, clear of `start` (x east, y north), as placements; without `libs` no rocks.
/// `game`: the models `ws` was given, by name.
#[must_use]
#[allow(clippy::implicit_hasher)] // one caller, the default map
pub fn placements(ws: &WorldScatter, prm: &Params, start: Option<[f64; 2]>, libs: Option<&Libraries>, game: &HashMap<String, GameModel>) -> WorldPlacements {
    let (plants, rocks, cut) = ws.place_from(prm, start);
    let mut out = WorldPlacements { cut, ..Default::default() };
    let mut rock = libs.map(|l| world_rocks(&rocks, l)).unwrap_or_default();
    for r in rocks.iter().filter(|_| libs.is_some()) {
        let RockMesh::Model { model, scale } = &r.mesh else { continue };
        let Some(g) = game.get(model) else {
            rock.dropped += 1;
            continue;
        };
        rock.models.insert(g.path.clone(), g.info);
        #[allow(clippy::cast_possible_truncation)] // poses are f32 in the placement
        rock.placements.push(Placement {
            id: rock_id(&r.key),
            base: g.base.clone(),
            model: Some(g.path.clone()),
            transform: pose(r.pos, r.up, r.yaw_rad, Vec3::splat(*scale as f32)),
            class: ROCK_LIBRARY,
            flags: PlacementFlags::default(),
        });
    }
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
    // By the index a plant's model has.
    let own: Vec<Option<(VfsPath, RecordRef)>> =
        ws.models().all.iter().map(|m| game.get(&m.name).map(|g| (g.path.clone(), g.base.clone()))).collect();
    for g in ws.models().all.iter().filter_map(|m| game.get(&m.name)) {
        out.models.insert(g.path.clone(), g.info);
    }
    let mut layers: [Vec<Placement>; 3] = Default::default();
    for p in &plants {
        let Some((model, base)) = p.model.map_or(&species[p.species as usize], |m| &own[m.index as usize]) else {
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
