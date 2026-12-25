# Water shore: bed, ground window, sand look, rim targets

## What it does

Where the sea meets the land: shore bed from the terrain (C2), ground window (C3), Swash sand look (C4), rim targets (J2-J3). Overview: [Terrain and water](terrain-and-water.md); foam look and window state machine: [Water shore window](water-shore-window.md).

## How it works

**Shore bed and sand scene from the terrain** (C2, `shore-sim.md`, `sf_shore_bevy/src/bed.rs`): `sf_terrain_bevy`
`shaders/base_height.wesl` reads the terrain's clipmaps in group 0 (`TERRAIN_BLEND`, bindings 100..113) and evaluates
the terrain's base height (level-0 bicubic + detail displacement, no layer 3); `TerrainHeightsGpu` carries the clipmap
handles and `TerrainHeightWindows::covers_rect` says when the level-0 height clipmap covers a world rectangle. Once the
terrain is active and covers the shore window, `fill_bed` evaluates `base_height` at the water-grid and sand-grid cell
centres (solver bed, `r32float`; sand scene heights, `r32float`), runs a GPU jump flood over the sand-grid heights for
the signed distance to the waterline (replacing the CPU chamfer) and writes the sand scene map (`rgba32float`: height,
signed shore distance; z/w 0). Levels without an active terrain keep the CPU `ShoreSetup::from_level` bed.

**Ground window, terrain layer 3** (C3, `shore-sim.md`, `sf_terrain_bevy/src/ground_window.rs` + `sf_shore_bevy/src/ground_window.rs`):
the terrain material binds two 2048² images at 114/115 (+ sampler 116): `delta` (`RG32F` metres: height change, and the depth of the simulated water on the sand; read bilinearly with
`textureLoad`) and `wet` (`RGBA16F`: the sand state, moisture, film, ripple strength, packing), zero and unframed until
a writer fills them; `TerrainMaterial`'s
pipelines get the `GROUND_WINDOW` def (the object blend's do not). Each frame `update_terrain` writes the window frame
in render space (world XZ minus the terrain origin), its fade and last frame's frame into `P_GROUND*`; the shader's
`ground_window_at` weights delta by Swash's `domain_mask` (smoothstep over the last 3 m of the square) times fade, so
it is 0 outside, at the faded edge, with fade 0 or with no frame; the main and prepass vertices add the weighted delta
(prepass adds last frame's delta to the previous position for motion vectors), so shadows, depth and the drawn ground
agree, and the main fragment tilts its normal by the delta gradient with `raised_normal`. `sf_shore_bevy` publishes the
window after its sand step: a fullscreen render pass (`shore_ground_window.wesl`) writes `delta` = sand height minus
the scene bed (and the water surface over the sand) and `wet` = the sand state (moisture, film, ripple strength, packing); `drive_shore` gives the terrain the
grid frame, `weight x sand.enabled` fade, sea level and elapsed time. Tunables `terrain.ground_window.enabled` (kit row
`terrain-ground` on `level-coast`) and `terrain.ground_window.margin_m` (node bounds either way). Shallow changes stay
render-only (no collider until G5/G6).

**Swash sand look on sand layers** (C4, `shore-sim.md`, `sf_terrain_bevy/src/sand_maps.rs`, `shaders/terrain_sand*.wesl`):
a terrain layer whose surface type is `sand` (`TerrainLayer.surface` → `LayerShading::surface = SurfaceLook::Sand` in the
live `sf.terrain.layer_shading` records, filled by `mw_environment_bevy::terrain_shading`; layer flag `LAYER_SAND`)
is shaded by Swash's sand maths ported verbatim (`terrain_sand.wesl`: grain and shell synthesis, wind/wave ripples from
the baked ripple envelope, draining film, Hapke moist albedo, Oren-Nayar diffuse and GGX specular). Six tiling maps
(grain colour/shape 2048² 0.5 m tile, detail colour/shape 2048² 2.6 m tile, noise 1024², ripple 512²) are made with the
first terrain and baked once on the GPU by `sand_bake.wesl` (Swash's `bake.wgsl` entry points, 1300-step ripple
relaxation) in the render world's Begin; the material binds them at 117-122 + sampler 123 under the `SAND_LOOK` def.
The sand state comes from `GroundWindow` `wet` (Swash's far dry state outside the window), wind and waves run inland
along the window's local +Z. In the fragment, sand pixels are lit by `sand_shade` + `sand_shadeFilm` with our key
directional light, cascade shadow (and terrain far shadow factor), ambient + environment irradiance and environment
mirror radiance, mixed into the PBR result by the sand share of the height-blended layers. Tunable
`terrain.sand_look.style` (2026-12-20; kit row "Sand look" on `level-coast` and `level-swash`, `P_GROUND_SAND.z`):
`swash` (default) draws that look on every sand surface, window or not (sand maps made for any terrain with a sand
layer), the window's state blended into the far state over its last 3 m, so the square's edge does not show;
`texture` keeps the layer texture and adds only Swash's wetting inside the window (`terrain_sand_fit.wesl`
`sand_wetting`: `sand_moistAlbedo` darkening and wet gloss before our PBR, then `sand_shadeFilm`), fading out at the
rim; `off` draws the layer textures alone. Whether sand is under water (no film, no gloss, soaked) comes from the window's own
water depth, the still sea only outside it (`sand_submerged`, `terrain.sand_look.water_depth`, BG-559). Not included
from Swash's material: the sim height grid spline, detail field, caustics/underwater light, spray landing and fire.

**Rim targets and relaxation by kind** (J2-J3, `water-seams.md`, `sf_shore/src/rim.rs`): at each cell of the square's rim
band (`e < max(rim, river_rim)`) the host asks what water owns the place outside: the level's river network (`sf_water::
WorldspaceWater::network_sample`, at least `shore.join.min_depth` deep; it wins over the sea), else the sea where the
ground is under sea level, else dry. `RimTargets` stores per cell the held level relative to the still sea, the current
in the square's local frame and the kind (0 dry wall, 1 sea, 2 held water), plus the river's width at the rim and the
highest held level; `sea_share` gives `S` on the grid: 1 at the sea rim, 0 at the river rim, `smoothstep(0, reach,
d_river) * (1 - smoothstep(0, reach, d_sea))` from wet-at-rest distances, `reach` = `shore.join.reach_widths` x river
width. The host (`sf_shore_host_bevy/src/lib.rs`) builds them from the bed at load (`from_bed`: kind 1 under the still sea) and rebuilds them with
the network when the game says it rested (`RiversRest`; Morrowind's from `WaterNetworks`, `mw_exterior_bevy/src/level/shore.rs`). The solver uploads them to a `cells`² `rgba32float` texture bound
by `continuity` at binding 13, and `WaterParams` (96 B) carries `riverRim`: kind 1 runs the unchanged swell relaxation
(sea-level gate), kind 2 relaxes toward `max(seaLevel + level - bed, 0)` and the local current over `riverRim` with
`f = 1 - exp(-dt * 14 q²)` and no gate, kind 0 forces nothing. `ShoreRim(Arc<RimTargets>)` reaches the render world
through `ShoreFrameOut` and is uploaded when it changes.


## Sea state at the rim (2026-12-21)

With `shore.swell.from_sea` on (default) the square's rim swell is the open sea's own: `LongWaves::from_spectrum`
(`superfargoth/crates/sf_shore/src/swell.rs`) builds the 12 components from `OceanSpectrum` (cascades 0-1), shoals and
refracts them to the rim and caps Hs at `shore.swell.breaking` x rim depth; `sea_at` beyond the rim follows the breaking
envelope (`superfargoth/crates/sf_water/src/local_swell.rs` `envelope`), 1 at the rim. Wired in
`superfargoth/crates/sf_shore_bevy/src/render.rs` `RimDrive`. Spec: `shore-sim.md` "Sea state at the rim".

## Tests

The simulation and renderer tests of `sf_shore_bevy` need a real GPU: `gpu_tests.rs` `real_gpu` prints a `SKIPPED` line and
skips them on a software adapter, which is all CI has (WARP). There they are both slow (minutes to compile the solvers at
the first dispatch) and wrong: `evolve` (`shaders/shore_sand_grid.wesl`) reads its workgroup memory as 0 on WARP, so all
sand heights become 0, while DX12 and Vulkan on an RTX 4060 agree. CI keeps the shader compile, layout, sand map bake,
level map mip and surf sense tests. So shore changes are checked locally, on a GPU, before a push. To see what CI sees:
`WGPU_FORCE_FALLBACK_ADAPTER=1`.

**Spray of the simulated shore** (`sf_shore_bevy/src/spray.rs`, `render.rs` `spray_step`, `spray_draw`): drawn after the transparents, before the upscaler, into the pixels the main pass covers (`main_pass_extent`: under DLSS a corner of the target). Its light (`spray_light`): the strongest light above the horizon less the atmosphere's share, the sky as `light_of` counts it, handed over in the target's exposure. Not there yet: motion vectors and Swash's `reactive` output for the upscaler.
