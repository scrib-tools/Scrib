# Water level map (M1-M4)

## What it does

The map that rehosts level, ground, flow, foam and sea share as inputs of one water surface. Overview: [Terrain and water](terrain-and-water.md); surface: [Water surface](water-surface.md).

## How it works

The map's GPU half (M2, `sf_water_bevy/src/level_map.rs` + `water_level_map.wesl`) owns the channel A/B array textures
(level, ground, weight, body index; flow, foam, sea share), composes the sea default (weight 0, ground from the shore
field until C2's terrain height) over dirty strips before the water pass, keeps every other
texel where it is (its address is its world texel modulo the side, `LevelMapLayout::address`, packed in `origins[l].w`,
read by the shaders' `map_address`), and runs `LevelMapInput` passes in ascending priority (`LevelMapInputs`, `add_level_map_input`; `LevelMapPrepare`
hands an input the map uniform's binding and the pipeline cache). An input says when it writes (`LevelMapRefresh`): `Live`
(the shore window) every frame, `Strips` (the rest bodies, `rest.rs` priority 10) only over the strips the sea default rewrites
(`still_strips`: entered by the eye's move, or left by a live input), so a still camera away from a shore window composes
nothing. A new rest body, shore field or sea level (`StillKey`) refreshes every level whole in one frame. The shore window is the `"shore"` input (M3,
`sf_shore_bevy/src/level_map.rs` + `shaders/shore_level_map.wesl`, priority 100): its render-world extract shares the
solver's `surface` (all mips), `flow`, current `foam` side and a linear sampler with the prepare closure, which builds a
window uniform (render-space centre, axes, sea-level offset under the floating origin, each level's texel rectangle in
the window's bounding box); the compute kernel writes for texels where Swash's `domain_mask` x fade > 0: level + the sea
offset, ground = level - depth, weight, body -1; flow xy, foam x, sea share 1 (the surface mip picked by the map level's
texel size through Swash's `water_level_at`); texels outside keep the sea default. `water.level_map.levels/texels/finest_m`
are bound live to `LevelMapSettings`. The clipmap draws the map (M4): `water_common.wesl` `map_sample` blends the two
map levels around the vertex spacing (smoothstep in `log2(spacing / finest)`, `textureLoad` bilinear with toroidal wrap),
and `surface_at` (`surface_from` with the map already read; the motion vectors read it once for both frames) evaluates `mix(ocean(xz), map_level + K x chop, weight)` (`ocean` = the FFT cascades, shore waves and
local swell; `K` = sea share `S` x `ocean_attenuation` at the mapped depth, scaling the FFT displacement at unit shore
scales). The clipmap vertex, the motion-vector redraw (`water_velocity.wesl`: the current map for both now and prev), the
waterline grid (`water_waterline.wesl`) and the shafts inject call the same surface; the material binds the map channels at
121/122 (`texture_2d_array`, non-filterable), velocity at 9/10, waterline at 8/9, shafts at 18/19. The map's textures are
Bevy images (`WaterImages::level_map_a/b`, `Rgba32Float`/`Rgba16Float`, recreated with the layout by `level_map::size_images`)
so the material binds the same textures the compose pass writes. The fragment reads the map's flow, foam and sea share: `S`
scales the analytic sea's own look (waves, shore foam), the sim's foam adds to the foam amount, and the flow counts as the
water moving against standing things. Clipmap rings are presets: `water.clipmap.base_spacing` and `rings` (High 0.03125 m,
10 rings; Low/Medium 0.0625 m, 9 rings; `ClipmapSettings`). CPU twin `sf_water::MapGrid`/`surface_height`.

