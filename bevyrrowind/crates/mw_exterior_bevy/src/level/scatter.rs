//! A level's trees (`scatter:` of its land, `sf_level::Scatter`) as the one tree source every tier draws from
//! (`sf_bigworld::InstanceSource`): [`LevelTrees`]. Any level with a scatter gets a [`CanopyForest`] over it, for the near trees and
//! the far forest; nothing else inserts one, so the game has none.

use std::sync::Arc;

use bevy::prelude::*;
use glam::DVec2;
use sf_bigworld_bevy::sf_bigworld::{CanopySpecies, Instance, InstanceSource, SpeciesDims, SyntheticForest, Thinned, TileKey, tunables::DENSITY_SCALE};
use sf_bigworld_bevy::{CanopyForest, ForestDensity};
use sf_level::{Land, Level, Scatter};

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

/// What the far forest needs of each species, in the file's order: [`Instance::species`] indexes both.
#[must_use]
pub fn canopy_species(scatter: &Scatter) -> Vec<CanopySpecies> {
    scatter.species.iter().map(|s| CanopySpecies { dims: SpeciesDims { height_m: s.height, crown_m: s.crown }, albedo: s.albedo, rho: s.side_to_top }).collect()
}

/// The land of a level with a scatter.
#[derive(Resource, Clone)]
pub struct ScatterLand(pub Arc<Land>);

/// Plants the level's trees; nothing for a level without a scatter.
pub fn add(app: &mut App, level: &Level) {
    if let Some(land) = level.land.as_ref().filter(|l| l.scatter.is_some()) {
        app.init_resource::<ForestDensity>().insert_resource(ScatterLand(Arc::new(land.clone()))).add_systems(Update, plant);
    }
}

/// The far forest over the level's trees, made anew (and so measured again) when the density changes.
fn plant(mut commands: Commands, land: Res<ScatterLand>, density: Res<ForestDensity>, mut planted: Local<Option<ForestDensity>>) {
    if planted.replace(*density) == Some(*density) {
        return;
    }
    let (Some(scatter), Some(trees)) = (&land.0.scatter, LevelTrees::new(land.0.clone(), *density)) else { return };
    info!("level trees: {} a hectare x {}, {} species", scatter.per_ha, density.0, scatter.species.len());
    commands.insert_resource(CanopyForest { source: Arc::new(trees), species: canopy_species(scatter) });
}
