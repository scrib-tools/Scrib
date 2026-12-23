# Terrain: bake, runtime, far shadow map

## What it does

Baked canonical heightfield tiles, streamed into GPU clipmaps and drawn as CDLOD patches; a far shadow map; ground shapes. Overview: [Terrain and water](terrain-and-water.md).

## How it works

**Terrain bake** (`sf_terrain/src/bake.rs:46-51`): `terrain.tile` (level 0: `upsample` Catmull-Rom of the source,
`constrain` under footprints), `terrain.pyramid` (level k from four k-1 tiles), `terrain.macro` (257² far albedo),
`terrain.layer_table`/`terrain.layers` (splat textures as arrays), `terrain.rt_proxy`. Tiles are 513² samples,
`TILE_QUADS` 512 (`tile.rs:10`), level k at `0.5*2^k` m. Adapters implement `TerrainSource` (`source.rs`); Morrowind:
`mw_bake::world` (`MwTerrainSource`, `MwLayers`). Layer maps (T5): `MwLayers::with_sources` gives each `LTEX` its pack
normal + ARM companions (`world/layer_maps.rs`, the cook's lookups and per-source profiles), converted to canonical in
`LayerSource::decode` (normal +Y up; ARM R = AO, G = roughness); `normal_to_array_frame` (`bake.rs`) stores them in
the arrays' +V frame that `surface.wesl` `sample_projection` reads (x along +U = world +X, y along +V = world +Z).
Bake line `terrain layers: N, n with a normal map, a with ARM`. Arrays (T6, `encode_layer`): albedo + height BC7 sRGB
(ISPC Fast), normal X/Y BC5, AO + roughness BC5, full chains, `LayerArrays` FORMAT 3 (`product.rs`); edge = the subject,
capped at the largest source (`LayerTable::array_edge`). **Only the size the game loads is baked** (`TerrainBake::layers_edge`, `LayerCap::edge`, the
loader's own `skip`): at most `LAYER_ARRAY_MAX_EDGE` 2048, under the 1 GiB budget (63 layers at 2048², from 64 on every preset gets 1024²) and the preset's
cap, which lowers it no further than `terrain.layers.bake_floor_px` 1024 (`mw_bake::world::ground_cap`). Made from the source, never cut from a larger product.
`LayersStep` reads and encodes in chunks of one layer per thread, at most 16.
Load: `BakedTerrain::layers_capped` copies only the levels `TerrainSettings::layer_cap` keeps (preset cap + 1 GiB
budget, `DEFAULT_LAYER_BUDGET`); baked smaller than the preset takes = the largest there is, and a log line that a bake sharpens the ground; log `terrain layers: N x S², X MiB (L levels)`; no BC on the device = error + flat layers.

**Terrain runtime** (`sf_terrain_bevy/src/lib.rs`): `TerrainPlugin` `:230`; `TerrainWorld` (`:150`) streams tiles from the
store on the async pool around the `TerrainCamera` (`:146`), feeds `TerrainHeightsMap` (CPU queries, `sf_terrain/src/query.rs`).
Clipmaps: 10 levels of 512² `R32Float` heights, 3 splat levels, 10 macro levels, toroidal strip updates under
`TerrainSettings::upload_budget` (`:73`; fill in `sf_terrain/src/clipmap.rs:155,194,259`). `cdlod::select` (`cdlod.rs:144`)
picks patches per frame; the vertex shader morphs (from `terrain.cdlod.morph_start` 0.85 of each range, live; floor 0.78 = Strugar's crack-free bound on level ground, `CdlodSettings::crack_free_morph_start`) and displaces. Shading (WG-LOD): normals, curvature and the cliff rock weight read the finest height level resident around the camera, never the mesh LOD (`common.wesl` `shade_levels`: Chebyshev cover 234 texels per level, cross-fade over the outer `terrain.shade.blend_texels` 48, Losasso & Hoppe 2004), so a LOD switch changes no shading; `set terrain.shade.decoupled off` = the old coupling. Patch transforms are relative to the floating origin
(`TerrainOrigin`). `TerrainMaterial`: `material.rs:20`. Height edits: `edits.rs`.

**Far forest hook** (`canopy.rs`, off by default): a writer fills `CanopyLayer` (cover array and crown texture, 12 parameter
slots, the highest lift, the start distance). `attach_canopy` gives the textures and the pipeline key to the material
only when they change (bindings 124 and 125, def `CANOPY`); `update_terrain` copies the slots to `P_CANOPY` each frame and
grows the bounds of every patch that can reach past the start (`CanopyReach::margin_m`). `terrain.wesl` and
`terrain_prepass.wesl` call `canopy_lift`, the main pass also `canopy_surface`, both from `sf_bigworld_bevy`
(`src/shaders/canopy.wesl`). Without the def none of it is compiled in. Heights read by the CPU, water, blending and the far
shadow never hold the lift. Its writer is `CanopyPlugin` (`sf_bigworld_bevy/src/canopy.rs`, switch `bigworld.canopy.enabled`,
needs a `CanopyForest` resource, which only a test level with a `scatter` inserts: `mw_exterior_bevy/src/level/scatter.rs`): it runs between `TerrainSystems::Origin` (the origin is copied; the game's `sync_origin` is in it) and `Update`.

**Far shadow map** (`far_map.rs`): `far_shadow_map` (`sf_terrain/src/shadow.rs`, march 40 steps, reach 6000 m) over
`FAR_MAP_SIZE` 384 texels, computed on the async pool and uploaded as a texture; far proxies and impostors read it (one
fetch), the terrain marches the clipmap itself. `update_far_map` runs before `update_terrain` (`lib.rs:256-258`).

## Ground shapes

Riverbeds and dykes over the original land are `sf.terrain.ground_shape` records (`bevyrrowind/base/records/ground_shapes.ron`), applied in the `terrain.tile` bake (`sf_terrain/src/ground_shapes.rs`); a change needs a bake. Readers of raw `LAND` miss them: the sea's wet mask applies them itself (`mw_environment_bevy/src/water.rs` `shape_lands`); the start camera (`main.rs` `ground_m`) and the console's `coc` do not.
