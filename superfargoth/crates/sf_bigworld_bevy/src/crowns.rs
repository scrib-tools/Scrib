//! The forest's trees round the eye as crowns that shed their leaves (`docs/specs/fall-leaves.md`): lists them in
//! [`SheddingCrowns`] while somebody wants them. The leaves themselves are others' work.
//!
//! The tiles are placed on worker threads, as the near trees' are, from the same source with the same tile size: the same trees.
//! Nothing runs without a [`ForestSheds`], while nobody wants crowns, or while no near trees are drawn.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_math::{Vec3, Vec3Swizzles};
use sf_bigworld::{CanopySpecies, Instance, RingSettings, TileKey};
use sf_coords::WorldPos;
use sf_fx::{Crown, SheddingCrowns};
use sf_records::RecordId;

use crate::tiles::TreeTiles;
use crate::{CanopyForest, NearTreesSettings};

/// Who lists them.
const LISTER: &str = "forest";
/// How far to each side of a tree the ground is measured for its slope, metres.
const SLOPE_M: f64 = 2.0; // tunables: const (exactness: about a crown's radius)

/// The ground's height at a world place `[x, z]`; none: there is no ground.
pub type GroundHeight = Arc<dyn Fn([f64; 2]) -> Option<f64> + Send + Sync>;

/// What the trees of the [`CanopyForest`] shed; whoever inserts the forest says it.
#[derive(Resource, Clone)]
pub struct ForestSheds {
    /// By [`Instance::species`]: a `sf.fx.shed` record; missing or `None`: that kind sheds nothing.
    pub kinds: Vec<Option<RecordId>>,
    pub ground: GroundHeight,
}

#[derive(Default)]
pub(crate) struct Listed {
    tiles: Option<TreeTiles<Vec<Instance>>>,
    tile_m: f32,
    wanted: Option<(WorldPos, f32)>,
}

/// See the module docs.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn list(
    set: Res<NearTreesSettings>,
    forest: Option<Res<CanopyForest>>,
    sheds: Option<Res<ForestSheds>>,
    crowns: Option<ResMut<SheddingCrowns>>,
    mut listed: Local<Listed>,
) {
    let Some(mut crowns) = crowns else { return };
    let (Some((middle, far)), Some(forest), Some(sheds), true) = (crowns.wanted, forest, sheds, set.enabled) else {
        if listed.tiles.take().is_some() {
            crowns.list(LISTER, Vec::new());
        }
        return;
    };
    let listed = &mut *listed;
    let stale = sheds.is_changed() || listed.tile_m.to_bits() != set.tile_m.to_bits();
    if listed.tiles.as_ref().is_none_or(|t| stale || !t.are_from(&forest.source)) {
        let kinds = sheds.kinds.clone();
        let sheds = move |tree: &Instance| kinds.get(usize::from(tree.species)).is_some_and(Option::is_some);
        listed.tiles = Some(TreeTiles::new(forest.source.clone(), Arc::new(move |_, mut trees| {
            trees.retain(&sheds);
            trees
        })));
        (listed.tile_m, listed.wanted) = (set.tile_m, None);
    }
    let Some(tiles) = &mut listed.tiles else { return };
    let ring = RingSettings { tile_m: set.tile_m, radius_m: far, hysteresis_tiles: set.hysteresis_tiles, bounds: None };
    let eye = middle.to_f64();
    let changed = tiles.advance([eye.x, eye.z], &ring, set.tiles_in_flight, f64::INFINITY);
    if !changed && listed.wanted == crowns.wanted {
        return;
    }
    listed.wanted = crowns.wanted;
    let near = tiles.ready().flat_map(|(key, trees)| trees.iter().map(move |tree| (key, tree)));
    let near = near.filter_map(|(key, tree)| {
        let kind = usize::from(tree.species);
        let crown = crown(key, tree, set.tile_m, forest.species.get(kind)?, sheds.kinds.get(kind)?.as_ref()?, &sheds.ground)?;
        (middle.delta_f32(crown.middle).length() <= far).then_some(crown)
    });
    let near = near.collect();
    crowns.list(LISTER, near);
}

/// The crown of `tree` in tile `key`; its size is the stand-in's (`sf_bigworld::stand_in`), which a model's numbers
/// are measured for too.
fn crown(key: TileKey, tree: &Instance, tile_m: f32, species: &CanopySpecies, sheds: &RecordId, ground: &GroundHeight) -> Option<Crown> {
    let wide = 0.5 * species.dims.crown_m * tree.scale;
    let height = species.dims.height_m * tree.scale;
    if !(wide > 0.0 && height > 0.0) {
        return None;
    }
    let tall = (wide * species.rho).max(0.0).min(0.5 * height);
    let [x, z] = key.min_corner(tile_m);
    let at = [x + f64::from(tree.pos[0]), z + f64::from(tree.pos[2])];
    let foot = WorldPos::from_f64(bevy_math::DVec3::new(at[0], f64::from(tree.pos[1]), at[1]));
    // Where the ground ends beside it, it goes on as it is below the tree.
    let own = f64::from(tree.pos[1]);
    let side = |dx: f64, dz: f64| ground([at[0] + dx, at[1] + dz]).unwrap_or(own);
    #[allow(clippy::cast_possible_truncation, reason = "a few metres")]
    let up = Vec3::new((side(-SLOPE_M, 0.0) - side(SLOPE_M, 0.0)) as f32, (2.0 * SLOPE_M) as f32, (side(0.0, -SLOPE_M) - side(0.0, SLOPE_M)) as f32).normalize();
    // The tile and the place in it: the same number each time, whatever else is held.
    let spot = Vec3::from(tree.pos).xz();
    let key = [u64::from(key.x.cast_unsigned()) << 32 | u64::from(key.z.cast_unsigned()), u64::from(spot.x.to_bits()) << 32 | u64::from(spot.y.to_bits())];
    let key = key.into_iter().fold(0_u64, |sum, v| (sum ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29));
    Some(Crown { key, middle: foot.offset(Vec3::from(tree.up) * (height - tall)), half: Vec3::new(wide, tall, wide), ground: (foot, up), sheds: sheds.clone() })
}
