//! A world folder (`scrib-worldgen world`): its terrain, its start and its bare ground.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use bevy_math::{DVec2, DVec3, IVec3};
use sf_terrain_bevy::sf_terrain::{BLOCKS, BlockBounds, TerrainTiles, TileCoord};
use sf_world::{IndexParams, Partition, WorldIndex, WorldspaceId, build_directory, build_pages_over, ground_cells};
use sf_worldgen::filter::FilterParams;
use sf_worldgen::tiles::GuideTiles;
use sf_worldgen::world::scatter;

use crate::filter::{WORLDGEN_SHARP, WorldgenTiles, summary};

/// The file that makes a folder a world.
pub const FILE: &str = "world.json";

/// The eye above the ground where a walk starts, m: the player drops to its feet there.
// tunables: const (a framing default: where a debug view starts; `--camera` overrides it)
pub const EYE_M: f64 = 1.7;

/// Eye and target (engine frame) of a walk from `start` (x east, y north) over the shown ground `tiles`: at eye height,
/// towards the summit.
#[must_use]
pub fn start_view(tiles: &GuideTiles, [x, y]: [f64; 2]) -> (DVec3, DVec3) {
    (DVec3::new(x, f64::from(tiles.height(x, -y, 0)) + EYE_M, -y), DVec3::from_array(tiles.summit()))
}

/// The tile level whose blocks are the streaming cells: 16 quads of 8 m.
const LEVEL: u8 = 4; // tunables: const (layout: a level 4 block is `Partition::STREAMING`'s cell)

/// The index of a worldspace that is terrain alone, `[x0, z0, x1, z1]` meters of it: every streaming cell the ground passes
/// through, with nothing in it. `None`: the provider does not know its heights without making its tiles
/// (`TerrainTiles::block_bounds`).
#[must_use]
pub fn ground_index(tiles: &dyn TerrainTiles, [x0, z0, x1, z1]: [f64; 4]) -> Option<WorldIndex> {
    let params = IndexParams { partition: Partition::STREAMING, ..IndexParams::default() };
    let side = i32::try_from(BLOCKS).ok()?;
    let known: RefCell<HashMap<(i32, i32), Option<BlockBounds>>> = RefCell::default();
    let heights = |[a, b]: [DVec2; 2]| {
        let mid = a.midpoint(b);
        let IVec3 { x, z, .. } = params.partition.cell_of(sf_coords::WorldPos::from_f64(DVec3::new(mid.x, 0.0, mid.y)));
        let tile = (x.div_euclid(side), z.div_euclid(side));
        let mut known = known.borrow_mut();
        let bounds = known.entry(tile).or_insert_with(|| tiles.block_bounds(TileCoord::new(LEVEL, tile.0, tile.1)));
        let k = usize::try_from(z.rem_euclid(side) * side + x.rem_euclid(side)).expect("not negative");
        bounds.as_ref().map_or([0.0; 2], |b| [b.min[k], b.max[k]])
    };
    let ground = ground_cells(params.partition, [DVec2::new(x0, z0), DVec2::new(x1, z1)], &heights);
    if known.into_inner().values().any(Option::is_none) {
        return None;
    }
    let (pages, stats) = build_pages_over(&params, [], &|_| None, &ground);
    let directory = build_directory(tiles.worldspace().clone(), &params, &pages);
    Some(WorldIndex { directory, pages, stats })
}

/// An opened world folder.
#[derive(Clone)]
pub struct WorldFolder {
    /// The terrain as it is first shown.
    pub tiles: Arc<GuideTiles>,
    /// The start's ground (engine frame).
    pub start: DVec3,
    /// What the folder says about itself, a line for the log.
    pub label: String,
    base: Arc<GuideTiles>,
}

impl WorldFolder {
    /// Opens `dir` as the terrain of worldspace `ws`.
    ///
    /// # Errors
    /// It is no world folder, a file of it is missing or wrong, or its recipe names no start; the message names the folder.
    pub fn open(dir: &Path, ws: WorldspaceId) -> Result<Self, String> {
        let wrong = |e: &dyn std::fmt::Display| format!("{}: {e}", dir.display());
        let [x, y, _] = scatter::start_m(dir).map_err(|e| wrong(&e))?.ok_or_else(|| wrong(&format!("no start: the recipe needs `start_m`, or this is no world folder (`{FILE}`)")))?;
        let base = GuideTiles::open(dir, ws).and_then(GuideTiles::with_twin_pool).map_err(|e| wrong(&e))?;
        let tiles = base.with_params(base.params().with_sharp_scale(WORLDGEN_SHARP.default_value()));
        let start = DVec3::new(x, f64::from(tiles.height(x, -y, 0)), -y);
        let (g, [x0, z0, x1, z1]) = (tiles.guide(), tiles.extent_m());
        let label = format!("{}x{} at {} m, x {x0:.0}..{x1:.0} m, z {z0:.0}..{z1:.0} m, sea {} m, start {start:.1}", g.w, g.h, g.spacing_m, g.sea_level_m);
        Ok(Self { tiles: Arc::new(tiles), start, label, base: Arc::new(base) })
    }

    /// The index of its bare ground ([`ground_index`]).
    #[must_use]
    pub fn ground(&self) -> WorldIndex {
        ground_index(&*self.tiles, self.tiles.extent_m()).expect("a guide knows its block bounds")
    }

    /// Its filter live ([`crate::add_live_filter`]).
    pub fn add_filter(&self, app: &mut bevy_app::App) {
        let (base, shown) = (Arc::clone(&self.base), Arc::clone(&self.tiles));
        let rebuild = move |octaves: u32, sharp: f32| -> WorldgenTiles {
            let tiles = Arc::new(base.with_params(FilterParams { octaves, ..*base.params() }.with_sharp_scale(sharp)));
            let report = Arc::clone(&tiles);
            (tiles, Arc::new(move || summary(&report.timings())))
        };
        crate::add_live_filter(app, self.tiles.params().octaves, Arc::new(move || summary(&shown.timings())), Arc::new(rebuild));
    }
}

#[cfg(test)]
mod tests {
    use sf_coords::WorldPos;
    use sf_world::Aabb;
    use sf_worldgen::world::{WorldRequest, run_world};

    use super::*;

    const RECIPE: &str = "format = 1\nname = \"Small Walk\"\nseed = 5\nextent_m = [1600, 1600]\nspacing_m = 16\nsea_level_m = 0\n\
        geology = \"rocks.toml\"\nspecies = \"plants.toml\"\nstart_m = [300, 0]\n[values]\n\"world.margin_m\" = 300\n\"world.young_steps\" = 80\n\
        [ground]\nrelief_m = 200\n[coast]\nsea = [[[-3000, -3000], [-500, -3000], [-500, 3000], [-3000, 3000]]]\n";

    /// A baked folder opens dry at its start, and every place of its ground lies in a streaming cell that holds that height.
    #[test]
    fn a_folder_opens_on_dry_ground_and_its_cells_hold_all_of_it() {
        let tmp = tempfile::tempdir().unwrap();
        let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../base/framework/worldgen/worlds");
        std::fs::write(tmp.path().join("small.toml"), RECIPE).unwrap();
        for (from, to) in [("skerry_sound.geology.toml", "rocks.toml"), ("skerry_sound.species.toml", "plants.toml")] {
            std::fs::copy(worlds.join(from), tmp.path().join(to)).unwrap();
        }
        let dir = tmp.path().join("out");
        run_world(&WorldRequest { recipe: tmp.path().join("small.toml"), seed: None, out: dir.clone(), sets: Vec::new(), bare: false }).unwrap();

        let world = WorldFolder::open(&dir, WorldspaceId::new("small")).unwrap();
        assert!(world.start.y > 0.0, "dry: {}", world.start);
        let index = world.ground();
        let part = index.directory.partition;
        assert!(index.pages.iter().flat_map(|p| &p.cells).all(|c| c.placements.is_empty()));
        let [x0, z0, x1, z1] = world.tiles.extent_m();
        let at = |i: u32, a: f64, b: f64| a + (b - a) * f64::from(i) / 60.0;
        for (i, j) in (0..60).flat_map(|i| (0..60).map(move |j| (i, j))) {
            let (x, z) = (at(i, x0, x1), at(j, z0, z1));
            let pos = WorldPos::from_f64(DVec3::new(x, f64::from(world.tiles.height(x, z, 0)), z));
            let cell = part.cell_of(pos);
            let there = &index.directory.cells[index.directory.find(cell).unwrap_or_else(|| panic!("no cell at {x} {z}"))];
            assert!(there.bounds.contains(&Aabb::point(part.cell_origin(cell).delta_f32(pos)), 0.01), "{x} {z}: {:?}", there.bounds);
        }

        let e = WorldFolder::open(tmp.path(), WorldspaceId::new("small")).err().expect("no world");
        assert!(e.contains(FILE) && e.contains(&tmp.path().display().to_string()), "{e}");
    }
}
