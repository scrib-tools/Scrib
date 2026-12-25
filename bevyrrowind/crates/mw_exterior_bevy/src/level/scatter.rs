//! A level's trees (`scatter:` of its land, `sf_level::Scatter`) as the one tree source every tier draws from
//! (`sf_bigworld::InstanceSource`): [`LevelTrees`]. Any level with a scatter gets a
//! `CanopyForest` over it, for the near trees and the far forest, with the models its species list ([`crate::tree_models`]);
//! nothing else inserts one, so the game has none.

use std::sync::Arc;

use bevy::prelude::*;
use glam::DVec2;
use sf_bigworld_bevy::sf_bigworld::{CanopySpecies, Instance, InstanceSource, SpeciesDims, SyntheticForest, Thinned, TileKey, tunables::DENSITY_SCALE};
use sf_bigworld_bevy::{ForestDensity, ForestSheds};
use sf_level::{Land, Level, Scatter, ScatterSpecies};
use sf_records::{RecordDb, RecordId};

use crate::tree_models::{self, TreeAsk, TreeAssets, TreeKinds, TreeKindsLoad, TreeSpecies};

/// The trees of a land with a scatter: a jittered grid at the densest `bigworld.density_scale` allows, thinned to the
/// density asked for, then to where the scatter lets trees grow, each on the land's own ground.
pub struct LevelTrees {
    land: Arc<Land>,
    grid: Thinned<SyntheticForest>,
}

impl LevelTrees {
    /// `None` for a land without a scatter.
    #[must_use]
    pub fn new(land: Arc<Land>, density: ForestDensity) -> Option<Self> {
        let scatter = land.scatter.as_ref()?;
        let densest = DENSITY_SCALE.bounds().map_or(1.0, |(_, most)| most);
        let source = SyntheticForest {
            seed: scatter.seed,
            density_per_ha: scatter.per_ha * densest,
            // An even draw over all of u16, which the species' shares divide in `tile`.
            species_count: u16::MAX,
            scale: scatter.scale.into(),
            relief_m: 0.0,
            relief_wavelength_m: 0.0,
        };
        Some(Self { grid: Thinned { source, keep: density.0 / densest }, land })
    }
}

impl InstanceSource for LevelTrees {
    fn tile(&self, key: TileKey, tile_m: f32, out: &mut Vec<Instance>) {
        let Some(scatter) = &self.land.scatter else { return };
        let corner = DVec2::from(key.min_corner(tile_m));
        let first = out.len();
        self.grid.tile(key, tile_m, out);
        let all = out.split_off(first);
        out.extend(all.into_iter().filter_map(|mut tree| {
            let p = corner + DVec2::new(f64::from(tree.pos[0]), f64::from(tree.pos[2]));
            let ground = self.land.ground(p)?;
            if !scatter.grows(p, ground) {
                return None;
            }
            #[allow(clippy::cast_possible_truncation)] // metres to f32; the species count is checked to fit
            {
                tree.pos[1] = ground as f32;
                tree.species = scatter.pick(f32::from(tree.species) / f32::from(u16::MAX)) as u16;
            }
            Some(tree)
        }));
    }

    fn max_scale(&self) -> f32 {
        self.grid.max_scale()
    }
}

/// The scatter's species in the file's order: their numbers for stand-ins, and the models they list.
#[must_use]
pub fn tree_species(scatter: &Scatter) -> Vec<TreeSpecies> {
    let species = |s: &ScatterSpecies| TreeSpecies {
        stand_in: CanopySpecies { dims: SpeciesDims { height_m: s.height, crown_m: s.crown }, albedo: s.albedo, rho: s.side_to_top },
        models: s.models.iter().map(|m| TreeAsk { model: m.model.clone(), weight: m.weight, lift_m: m.lift, height_m: s.fit_height }).collect(),
    };
    scatter.species.iter().map(species).collect()
}

/// The models a scatter lists by the id of a record become the paths of those records' models. An id without one stays: the
/// load names it.
pub fn resolve_models(level: &mut Level, db: &RecordDb) {
    let listed = level.land.iter_mut().flat_map(|l| &mut l.scatter).flat_map(|s| &mut s.species).flat_map(|s| &mut s.models);
    for m in listed {
        if let Some(path) = mw_world::source::resolve_base(db, &m.model).and_then(|base| base.model) {
            info!("level trees: {} is {path}", m.model);
            m.model = path;
        }
    }
}

/// The land of a level with a scatter.
#[derive(Resource, Clone)]
pub struct ScatterLand(pub Arc<Land>);

/// Plants the level's trees; nothing for a level without a scatter.
pub fn add(app: &mut App, level: &Level) {
    if let Some(land) = level.land.as_ref().filter(|l| l.scatter.is_some()) {
        app.init_resource::<ForestDensity>()
            .insert_resource(ScatterLand(Arc::new(land.clone())))
            .add_systems(Update, (plant, tree_models::follow_lod_screen));
    }
}

/// The species' models on their way in, then what they came to.
#[derive(Default)]
enum Kinds {
    #[default]
    Unasked,
    Loading(TreeKindsLoad),
    Loaded(TreeKinds),
}

/// The far forest over the level's trees, once, when every species' models are there or known to be missing; made anew (and
/// so measured again) when the density changes.
fn plant(
    mut commands: Commands,
    land: Res<ScatterLand>,
    density: Res<ForestDensity>,
    mut assets: TreeAssets,
    (mut kinds, mut planted): (Local<Kinds>, Local<Option<ForestDensity>>),
) {
    if *planted == Some(*density) {
        return;
    }
    let Some(scatter) = &land.0.scatter else { return };
    if matches!(*kinds, Kinds::Unasked) {
        *kinds = Kinds::Loading(TreeKindsLoad::start(&tree_species(scatter), &assets));
    }
    if let Kinds::Loading(load) = &mut *kinds {
        let Some(loaded) = load.finish(&mut assets) else { return };
        *kinds = Kinds::Loaded(loaded);
    }
    let (Kinds::Loaded(kinds), Some(trees)) = (&*kinds, LevelTrees::new(land.0.clone(), *density)) else { return };
    *planted = Some(*density);
    let models = kinds.models.iter().flatten().count();
    info!("level trees: {} a hectare x {}, {} species, {models} models", scatter.per_ha, density.0, scatter.species.len());
    let sheds = kinds.species_of().map(|s| scatter.species[s].sheds.as_deref().map(RecordId::new)).collect::<Vec<_>>();
    if sheds.iter().any(Option::is_some) {
        let land = land.0.clone();
        commands.insert_resource(ForestSheds { kinds: sheds, ground: Arc::new(move |at| land.ground(at.into())) });
    }
    commands.insert_resource(kinds.forest(trees));
}
