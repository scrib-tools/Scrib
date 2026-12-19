// The terrain's base height for passes outside the terrain material (`shore-sim.md` C2, `fill_bed`): the height the
// terrain's detail LODs draw, level-0 bicubic plus the layers' detail displacement, without the raised cover or a
// ground window (layer 3, C3). The clipmaps are read through `common.wesl` in its group-0 form (`TERRAIN_BLEND`,
// bindings 100..113, as `blend.wesl` reads the ground): a consumer binds the terrain's clipmap resources in group 0.

import super::common::{height_bicubic, detail_displacement};

// tunables: const (layout: the finest CDLOD detail spacing, 0.5 m * 2^-5 = MIN_LOD; the shore's cells are coarser)
const BASE_HEIGHT_DETAIL_SPACING: f32 = 0.015625;

/// Base height (world Y, meters) at render-space XZ `xz` (world XZ minus the terrain origin). The fill height
/// where no clipmap level covers `xz`.
fn base_height(xz: vec2<f32>) -> f32 {
    return height_bicubic(xz) + detail_displacement(xz, BASE_HEIGHT_DETAIL_SPACING);
}
