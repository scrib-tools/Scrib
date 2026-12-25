//! The rocks and plants a world folder brings itself (`scrib-worldgen world`, its `scatter/`), as streamed placements:
//! one list per layer for the exterior's in-memory index. Rocks are library rocks ([`world_rocks`]); a plant is a
//! placement of model `standin/<species>` (`sf_worldgen::standin`), class per layer ([`SCATTER_PLANTS`]).
//! Either may be a model of the game instead ([`crate::scatter_models`]): its mesh, bounds and record in the same class,
//! so the layer's switches and its physics hold for it too.

use std::collections::HashMap;

use glam::{DVec3, Quat, Vec3};
use mw_world::source::{ROCK_LIBRARY, SCATTER_PLANTS, WORLD_HOUSES};
use sf_coords::{WorldPos, WorldTransform};
use sf_rockgen::Libraries;
use sf_vfs::VfsPath;
use sf_world::{ModelInfo, Placement, PlacementFlags, PlacementId, RecordRef};
use sf_worldgen::bridges::{Bridge, BridgesFile, Part};
use sf_worldgen::buildings::Buildings;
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
/// Hash namespace of the houses' placement ids.
// tunables: const (format: id namespace)
const HOUSE_ID_NAMESPACE: &str = "mw_worldgen.world.houses";
/// Record kind of a plain house's base (its id is the look).
// tunables: const (format: the record kind of plain houses)
const HOUSE_BASE_KIND: &str = "world_house";
/// Hash namespace of the bridge pieces' placement ids.
// tunables: const (format: id namespace)
const BRIDGE_ID_NAMESPACE: &str = "mw_worldgen.world.bridges";
/// Record kind of a bridge piece's base (its id is the look).
// tunables: const (format: the record kind of plain bridges)
const BRIDGE_BASE_KIND: &str = "world_bridge";
/// The bridges' list name.
// tunables: const (name in the log)
pub const BRIDGE_LIST: &str = "bridge pieces";
/// Hash namespace of the crops' and walls' placement ids.
// tunables: const (format: id namespace)
const FIELD_ID_NAMESPACE: &str = "mw_worldgen.world.fields";
/// Record kind of a crop's or wall's base (its id is the look).
// tunables: const (format: the record kind of plain crops and walls)
const FIELD_BASE_KIND: &str = "world_field";
/// The crops' and the walls' list names.
// tunables: const (names in the log)
pub const FIELD_LISTS: [&str; 2] = ["crops", "field walls"];
/// The houses' list name.
// tunables: const (name in the log)
pub const HOUSE_LIST: &str = "houses";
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
        if let Some((path, _)) = model {
            out.models.insert(path.clone(), standin_info(&look));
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

/// The houses of a world folder's places (`sf_worldgen::buildings`) as placements, each seated on `ground` (guide
/// frame, the shown one), with the bounds and the look of every model they name.
#[must_use]
pub fn houses(all: &Buildings, ground: &dyn Fn(f64, f64) -> f64) -> (Vec<Placement>, HashMap<VfsPath, ModelInfo>, HashMap<VfsPath, StandinLook>) {
    let model = |look: &str| VfsPath::new(&format!("{}{look}", standin::PREFIX)).ok();
    let (mut models, mut looks) = (HashMap::new(), HashMap::new());
    for (name, look) in &all.looks {
        let Some(path) = model(name) else { continue };
        models.insert(path.clone(), standin_info(look));
        looks.insert(path, *look);
    }
    let placed = all.seat(ground).filter_map(|(b, floor)| {
        #[allow(clippy::cast_possible_truncation)] // poses are f32 in the placement
        let scale = Vec3::new(b.size_m[0] as f32, b.height_m as f32, b.size_m[1] as f32);
        Some(Placement {
            id: PlacementId::from_key(HOUSE_ID_NAMESPACE, b.id.as_bytes()),
            base: RecordRef::new(HOUSE_BASE_KIND, b.look.as_str()),
            model: Some(model(&b.look)?),
            transform: pose([b.at[0], b.at[1], floor], [0.0, 0.0, 1.0], b.yaw_deg.to_radians(), scale),
            class: WORLD_HOUSES,
            flags: PlacementFlags::default(),
        })
    });
    (placed.collect(), models, looks)
}

/// The pieces of a world folder's bridges (`sf_worldgen::bridges`) as placements, solid like the houses, with the bounds
/// and the look of every model they name.
#[must_use]
pub fn bridges(kinds: &BridgesFile, all: &[Bridge]) -> (Vec<Placement>, HashMap<VfsPath, ModelInfo>, HashMap<VfsPath, StandinLook>) {
    let (mut models, mut looks, mut bases) = (HashMap::new(), HashMap::new(), HashMap::new());
    for (i, kind) in kinds.kind.iter().enumerate() {
        for (part, look) in kind.looks() {
            let name = format!("bridge_{}_{}", kind.name, if part == Part::Deck { "deck" } else { "wood" });
            let Ok(path) = VfsPath::new(&format!("{}{name}", standin::PREFIX)) else { continue };
            models.insert(path.clone(), standin_info(&look));
            looks.insert(path.clone(), look);
            bases.insert((i, part), (path, RecordRef::new(BRIDGE_BASE_KIND, name.as_str())));
        }
    }
    let mut placed = Vec::new();
    for b in all {
        for (n, p) in b.pieces.iter().enumerate() {
            let Some((model, base)) = bases.get(&(b.kind, p.part)) else { continue };
            #[allow(clippy::cast_possible_truncation)] // poses are f32 in the placement
            let scale = Vec3::new(p.size_m[0] as f32, p.size_m[2] as f32, p.size_m[1] as f32);
            placed.push(Placement {
                id: PlacementId::from_key(BRIDGE_ID_NAMESPACE, format!("{}/{n}", b.id).as_bytes()),
                base: base.clone(),
                model: Some(model.clone()),
                transform: pose(p.at, p.up, p.yaw_rad, scale),
                class: WORLD_HOUSES,
                flags: PlacementFlags::default(),
            });
        }
    }
    (placed, models, looks)
}

/// What the farmers of a world folder put on their land (`sf_worldgen::landuse`): crops and orchard trees, then walls,
/// hedges and fences, as stand-ins seated on the shown ground, with their models' bounds and looks.
#[must_use]
pub fn fields(ws: &WorldScatter, roads: &[Vec<[f64; 2]>]) -> WorldFields {
    let mut out = WorldFields::default();
    let Some(land) = ws.worked() else { return out };
    let keep_out = |x: f64, y: f64| ws.taken(x, y);
    let mut look = |name: String, look: &StandinLook| {
        let path = VfsPath::new(&format!("{}{name}", standin::PREFIX)).ok()?;
        out.models.insert(path.clone(), standin_info(look));
        out.looks.insert(path.clone(), *look);
        Some((path, RecordRef::new(FIELD_BASE_KIND, name.as_str())))
    };
    let crops: HashMap<&str, _> =
        land.covers.iter().filter_map(|(k, c)| Some((k.as_str(), (c.rows.as_ref()?, look(format!("crop_{k}"), &c.rows.as_ref()?.look)?)))).collect();
    let walls: HashMap<&str, _> = land.boundaries.iter().filter_map(|(k, b)| Some((k.as_str(), (b, look(format!("bound_{k}"), &b.look)?)))).collect();
    let id = |n: u64| PlacementId::from_key(FIELD_ID_NAMESPACE, &n.to_le_bytes());
    #[allow(clippy::cast_possible_truncation)] // poses are f32 in the placement
    let scale = |x: f64, y: f64, z: f64| Vec3::new(x as f32, y as f32, z as f32);
    for a in &land.areas {
        let Some((rows, (model, base))) = crops.get(a.kind.as_str()) else { continue };
        // A trunk makes a tree: solid, and seen as far as one.
        let class = SCATTER_PLANTS[if rows.look.trunk > 0.0 { 0 } else { 2 }];
        out.crops.extend(land.rows(a, &keep_out).into_iter().map(|p| Placement {
            id: id(p.id),
            base: base.clone(),
            model: Some(model.clone()),
            transform: pose([p.at[0], p.at[1], ws.ground_m(p.at[0], p.at[1])], [0.0, 0.0, 1.0], p.yaw_rad, scale(rows.crown_m, rows.height_m, rows.crown_m)),
            class,
            flags: PlacementFlags::default(),
        }));
    }
    for (name, p) in land.pieces(roads, &keep_out) {
        let Some((b, (model, base))) = walls.get(name) else { continue };
        let (sin, cos) = p.yaw_rad.sin_cos();
        let end = |s: f64| ws.ground_m(p.at[0] + s * cos * p.length_m, p.at[1] + s * sin * p.length_m);
        out.walls.push(Placement {
            id: id(p.id),
            base: base.clone(),
            model: Some(model.clone()),
            // Level, its foot in the ground: the higher end carries the height.
            transform: pose([p.at[0], p.at[1], f64::midpoint(end(-0.5), end(0.5))], [0.0, 0.0, 1.0], p.yaw_rad, scale(p.length_m, b.height_m, b.thick_m)),
            class: WORLD_HOUSES,
            flags: PlacementFlags::default(),
        });
    }
    out
}

/// What [`fields`] made.
#[derive(Debug, Default)]
pub struct WorldFields {
    pub crops: Vec<Placement>,
    pub walls: Vec<Placement>,
    pub models: HashMap<VfsPath, ModelInfo>,
    pub looks: HashMap<VfsPath, StandinLook>,
}

/// The bounds of a stand-in's unit mesh.
fn standin_info(look: &StandinLook) -> ModelInfo {
    let at = standin::mesh(look).positions.into_iter().map(Vec3::from_array);
    let (min, max) = at.fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    ModelInfo { min, max, bytes: 0, lod_distance: 0.0 }
}

#[cfg(test)]
#[path = "tests_world_scatter.rs"]
mod tests;
