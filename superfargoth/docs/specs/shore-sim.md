# Shore simulation (Swash port): a data layer under one water and one ground

Status 2026-12-19: redesigned on the owner's direction (below). Built and kept: the solver (S1), surf (S2), `sea_at` local
swell (S3b), sim level readback into the query (S3c), sand solver (S4a), spray (S5), surf audio (S9), all verbatim Swash
`339d120`. Built and retired: Swash's patch mesh (S3a, retired by R1 2026-12-19). Built: the water level map CPU layout
(M1, 2026-12-19), its GPU textures + compose skeleton (M2, 2026-12-19: sea default from the shore field, toroidal
copy-shift, input registry) and the shore window as a map input (M3, 2026-12-19: `sf_shore_bevy/src/level_map.rs` +
`shaders/shore_level_map.wesl` registers `"shore"` at priority 100, reads the solver `surface` mip by the map level's
texel size and writes level, ground, weight, flow, foam, sea share inside the window) and the clipmap drawing the map (M4,
2026-12-19: `water_common.wesl` `surface_at` mixes the sea's analytic function with the map's water (`map_level + K x
chop`, `K` = sea share x `ocean_attenuation` at the mapped depth) blended across two map levels by vertex spacing, read
by the clipmap vertex, motion vectors, waterline grid and shafts; map channels bound at 121/122 on the material, 9/10
velocity, 8/9 waterline, 18/19 shafts; map textures are Bevy images the material binds; clipmap presets `water.clipmap.*`
(High 0.03125 m, 10 rings); `MapGrid` CPU twin with a no-step-across-the-rim test) and level land drawn through the
terrain (C1, 2026-12-19: `sf_level::LandDraw` `Mesh | Terrain`, per-region ground layer names, `mw_exterior_bevy::level::terrain::LevelTiles`
over `Land::ground` at 0.5 m samples / 256 m tiles with layer maps from the named records, `TerrainCamera` and the streamed
terrain physics chunks in place of greybox meshes and trimesh) and the coast test level (J1, 2026-12-19: `coast-lab`
+ kit + scene `level-coast`: terrain layers sand/rock/grass by region, a 400 m beach turning round a rocky headland,
a sea at 0 m in the west, a lake at ~5 m and a 12 m river to its mouth in the 72 m shore window; the river network rests
with 3.0 m³/s in = out and crosses the window's inland rim wet) and the bed from the terrain (C2, 2026-12-19:
`sf_terrain_bevy` `shaders/base_height.wesl` + `TerrainHeightsGpu`/`TerrainHeightWindows`; `sf_shore_bevy/src/bed.rs`
+ four `shore_bed_*.wesl` kernels fill the solver bed and the sand scene map (heights from `base_height`, signed shore
distance by a GPU jump flood) once the terrain's level-0 height clipmap covers the window; the sand scene map is
`rgba32float` (storage needs four channels)) and the window as a CPU state machine (D1, 2026-12-19: `sf_shore/src/window.rs`
`CoastProbe`/`TerrainCoast`, `ShoreWindow` Off -> WarmingUp -> Fading -> Live with engage/release hysteresis at
`engage_m` / `engage_m + release_m`, fixed `WindowFrame`, pinned levels never move or release, `shift_quantum` 24 cells at
1536/2048, moves in whole quanta after `recentre_m`, `shore.window.*` tunables wired) and the window's copy-shift on the
GPU (D2, 2026-12-19: `sf_shore_bevy/src/window.rs` `encode_shift` copies the carried ping-pong pairs into their partners
at the offset and flips parity, rotates single carried maps through scratch twins, and fills the entering strips with
`shore_window_water/clear/sand/bake/ground.wesl`; `shore_common.wesl` `grid_cell_position` and `SwellParams.origin`
keep swell phases and `sea_at` anchored; still sea across 10 moves, a bore across 6 moves with volume within 0.5 % and
front within a cell, strip = fresh reset, 0.84 ms per move at 1536 cells water-only) and the moving window wired into
the render world (D3, 2026-12-19: `ShoreCoast` host for unpinned sea levels, main-world window drives the planner's
`grid_origin` and emits moves; render world applies `encode_shift` with strip fills (GPU `fill_bed` on terrain levels,
CPU twin otherwise) and the six window strip pipelines; weight ramps into the map input, warm-up spreads at
`warmup_per_frame`, release frees GPU textures, audio map rebuilds from the shifted bed, spray landing clears on move)
and flow into the query (B1, 2026-12-19: `flow` gains six mips reduced 2x2 by `shaders/shore_surf_flow_reduce.wesl` in
the surf pass; the readback buffer holds the `surface` map, the `flow` map and a 32 B trailer carrying the grid frame
(`encode_readback_frame`, written in the same solve as the copies, so a move between copy and arrival is exact);
`sf_shore::surface` decodes the flow (`rgba16float` xy) and turns it from the square's local axes to world XZ;
`sf_water::SimSample` gains `velocity` and the query returns it inside the square) and networks and guide bodies into
the map (J4, 2026-12-19: `sf_water::network::rest` `NetworkRest`/`ShapeRest`; `sf_water_bevy` map input `"rest"` reading
`RestBodies` with one-texel dilation, `WaterNetworks` filling it; tests: readback = `Network::sample` within 5 mm on the
river, guide shapes = query) and network meshes off (J5, 2026-12-19: `water.network.draw` `mesh` | `map` hides the network
`WaterMeshSurface` tiles on the map arm, falls stay; clipmap def `WATER_MAP_FLOW` reads the map's flow for the heading
ripples, speed foam and mirror tolerance; `RestLevels` feeds `mirror_plane`) and the query and under water across joins
(J6, 2026-12-19: `sf_water::DrySpaces` hook first in the query order, `SimSurface::weight` blending the window's readback
into the water outside over its last 3 m, `ShoreSurface::fade`, the shore map input's flow turned from the square's local
axes to world XZ; GPU test: lake -> river -> window -> sea swimmer path, floater, medium and waterline across the joins,
map readback = CPU query within 5 mm) and Swash's foam look with its start-up bakes (F1, 2026-12-19: `sf_water_bevy`
`foam_swash.rs`: four baked maps on the GPU once in `RenderGraphSystems::Begin` — `lace`, `raft`, `dome`, `response` —
from `water_foam_bake.wesl`, `water_foam_swash.wesl` the verbatim look; `water.foam.style = swash` draws Swash's
`foam_surface` + `foam_shade` over the finished water inside the shore window from the solver's full-resolution
`foam`, `drift`, `slope` and `rollers` copied into Bevy images each frame; kit row `foam-style` on `level-coast`).
Next: J7 foam, J8 panel + visual check, then F2 foam everywhere, W2, L1, U1'-U6'. Port record (frame,
time step, textures, where we differ, map corrections, solver tunables): `shore-sim-port.md`. Previous design (fixed
square, patches, holes in our sea): `archive/shore-sim-2026-12-19.md`.

Owner 2026-12-18: "port it there, now ... don't take shortcuts". Owner 2026-12-19: "the seam you describe seems very
kludgy"; "having only one water mesh would be cleaner"; the sand "should be integrated with our terrain system"; the square
exists "close to beaches, around the player's camera ... as we move to open sea, the square is left behind"; rocks are ours
(Rock generation lane), from Swash only the logic (water around rocks, surf moving small stones, the wet band and algae).

Source: [Swash](https://github.com/Zicore/swash) `339d120` (MIT, clone `D:/Gamedev/swash`), `THIRD_PARTY_NOTICES.md` "Swash".

## The design in one paragraph

The Swash solvers run unchanged on a square **window** (72 m, ~4.7 cm cells at High) that exists only near a coast,
centred on the camera, moved by whole cells with its state carried, faded out and stopped at open sea or inland. It never
draws anything itself. Its water (level, depth, flow, foam) is one **input of the water level map**, the camera-centred data
layer our one water mesh (the clipmap) draws from, beside the rest bodies and the sea (`water-seams.md`). Its sand (height
minus bed, wetness) is **layer 3 of our terrain** in the window: the terrain draws it, with Swash's sand look in the terrain
material. Its bed is our terrain. Its solids are our objects and generated rocks. The CPU water query reads its level back
(S3c). Water volumes and dry spaces (ships, pipes) feed the same map and query (`water-volumes.md`).

## Reuse check and industry comparison (sources read 2026-12-19)

- **One mesh, data textures.** Unreal draws every water body through one quadtree mesh owned by the Water Zone, near tiles
  denser ([meshing](https://dev.epicgames.com/documentation/en-us/unreal-engine/water-meshing-system-and-surface-rendering-in-unreal-engine));
  its water info texture holds water Z and ground Z, depth = their difference (user report:
  [forum](https://forums.unrealengine.com/t/gpu-water-depth-calculated-wrong-in-water-info/2743113); other channels
  unconfirmed). Custom bodies (any static mesh) and Exclusion Volumes (no water inside, queries fail there) exist
  ([body actors](https://dev.epicgames.com/documentation/unreal-engine/water-body-actors-in-unreal-engine)). Crest feeds
  height, flow, foam and sea-floor depth "inputs" into viewer-centred LOD data cascades that the one ocean reads; tiles snap
  to the grid ([inputs](https://crest.readthedocs.io/en/stable/user/water-inputs.html),
  [system notes](https://crest.readthedocs.io/en/stable/user/system-notes.html)). Taken: the sim is an input, never a mesh.
- **Toroidal camera data.** Each level wraps, only new rows and columns are written
  ([GPU Gems 2 ch. 2](https://developer.nvidia.com/gpugems/GPUGems2/gpugems2_chapter02.html)); our terrain clipmaps do the
  same. Taken for the water level map. Not taken for the solver: toroidal addressing would touch every stencil of the
  verbatim kernels; the window moves by a snapped copy instead (below).
- **Moving a live sim window with its state, and fading it into an analytic ocean:** no public source found (searched
  2026-12-19; Crest's docs only say LOD data is "carried with the waves"). Designed here, proven by tests (D2).
- **Deformable ground in a terrain.** Arkham Origins: a top-down capture into a height field drawn on the snow mesh
  ([GDC 2014 slides](https://www.slideshare.net/colinbb/gdc2014-deformable-snow-rendering-in-batman-arkham-origins)); UE
  rebuilds a collider rectangle after a runtime edit (read in `research/swash-vs-ours-sand-2026-12-19.md` §7). Horizon,
  Death Stranding, RDR2: no primary source found, nothing claimed. Ours: terrain.md's height stack, layer 3 (transient) is
  the window, layer 2 (persistent edits) the write-back later (G5).
- **Rejected 2026-12-19:** Swash's patch mesh inside a square cut out of our sea (two meshes, a seam by rectangle), sand on
  Swash's own mesh, Swash's stone and flora assets.

## Decisions

Kept from 2026-12-18 (text in the archive): 1 fidelity (solvers verbatim, WGSL to WESL is translation), 2 crates
(`sf_shore` Bevy-free, `sf_shore_bevy` render world), 4 engine seams (sky, sun, fog, TAA, shadows are ours), 7
float32-filterable checked not forced, 8 pipeline constants as shader defs. Replaced: 3 (placement), 5 (the sea), 6 (the
scene toggle) by:

9. **One water surface.** The sim writes into the water level map; our clipmap draws sea and shore. No holes, no
   patches. Exceptions with their own mesh are named in `water-seams.md`: falls, stacked volumes, and rivers and lakes
   (owner 2026-12-20: their own simulation and mesh; the clipmap meets them at the shore window's held rim, J5).
10. **Sand is terrain.** The bed is what the terrain draws minus layer 3; sand height minus bed is layer 3 in the window;
    wetness and film feed the terrain material, which gets Swash's sand look on sand layers. Render-only (collider, feet,
    navmesh stay on base + edits) until G5/G6.
11. **A window, not a place.** It engages near a coast around the camera, follows it, fades out and stops away from it.
    `sf_level`'s `shore` stays as an optional **pin** (tests, a set piece): a pinned window never moves or disengages.
12. **Rocks are ours.** Solids come from whatever static colliders and meshes are in the window, generated rocks
    (`sf_rockgen` library instances) included. Swash asset import is parked (S7b-S7g, S8); S7a's glTF decode stays as
    generic importer support.
13. **One switch.** `shore.enabled` turns the sim input on and off on the same mesh and ground (the A/B arm).

## Architecture

### Data flow

```
terrain base height ──fill_bed──▶ solver bed / sand init        objects, rocks ──raster──▶ solids, under, fixed
Swash solver + surf + sand (verbatim, ping-pong, substeps)
  ├─ surface mips, flow, foam ──compose──▶ water level map (input "shore", priority over bodies and sea) ──▶ clipmap draw,
  │                                                         waterline, caustics, underwater, SSPR plane
  ├─ foam, drift, rollers, slope (full res) ──▶ water material look inputs inside the window (F1)
  ├─ coarse surface + flow mip ──readback──▶ ShoreSurface ──▶ sf_water::SimSurface ──▶ WaterQuery (swim, float, medium)
  └─ sand height − bed, wetness ──▶ sf_terrain_bevy GroundWindow (layer 3) ──▶ terrain vertex + sand look
```

### The window (`sf_shore::window`, Bevy-free; GPU side `sf_shore_bevy`)

- **Size and cells:** `shore.window.size` (Swash `DOMAIN` 72 m, `contracts.ts:7`), `shore.cells` per preset (unchanged).
- **Engage.** Each frame the host asks a `CoastProbe` (trait; the generic impl reads terrain heights and the sea level):
  is there both water deeper than `shore.window.min_depth` and dry land within `shore.window.engage_m` of the eye? Yes, and
  the eye is within `engage_m` of that coast: engage. Hysteresis `shore.window.release_m`.
- **Frame.** At engage: rotation from the sea's swell direction (seaward against `toward`, as S1a's default), so the swell
  enters through local -Z as in Swash; `anchor` = the eye snapped to the cell grid. Both fixed for the engagement. Local =
  rotate(world - anchor). The grid's centre in local metres, `grid_origin`, moves; every kernel's cell position goes
  through one helper that adds it (the only kernel change, adapted, marked). Swell phases, `sea_at` and `LocalSwell` stay in
  the anchored frame, so a move never shifts the waves. `shelf` and `far_depth` are measured at engage and kept.
- **Follow (copy-shift).** When the eye's local offset from the grid centre passes `shore.window.recentre_m` on an axis,
  the grid moves by that offset rounded to the **shift quantum** = lcm(front block, raft block, cells per sand cell ratio)
  water cells (`window::shift_quantum`; 24 cells at High). In one encoder: every carried ping-pong texture is copied
  (`copy_texture_to_texture`, overlap only) into its partner at the offset and the parity flips; then entering strips are
  filled. Carried: state, load, foam, drift, damp, fronts, zones, rollers, raft, sand height/state, seepage, hidden.
  Derived next frame, not copied: surface and mips, surfaceBase, freeWater, slope, flow. Filled on strips: bed and scene map
  (`fill_bed`, C2), solids/under/fixed (raster of the objects in the strip), sand init (Swash `bake/init` on a rect), water
  reset (still water at the outside level: `sea_at`, or the rim target), foam 0. The spray landing map clears; the audio
  `ShoreMap` rebuilds from the bed. Cost guess 1-2 ms per move at High (~0.2 GB copied), one move per ~9 m walked;
  measured in D2.
- **Fade and stop.** Released (open sea, inland, teleport): the map weight fades to 0 over `shore.window.fade_s`, the
  solver stops and frees its textures. Engage runs Swash's warm-up (24 s at 1/60, `App.ts:71`) spread at
  `shore.window.warmup_per_frame` sim seconds per frame with weight 0, then fades in. Outside the window our analytic
  shore (shore trains, `water_common.wesl:398`) and `sea_at` around it (S3b ramp, now around the window) carry the look.
- **Pin.** A level `shore` line pins the window (S1a field): no follow, no release; GPU tests use it.

### Water: one surface (design in `water-seams.md`)

- Input "shore" of the water level map (M3): for each map level overlapping the window, a compose kernel reads the
  `surface` mip whose cell matches the level's texel (Swash's `sample_smooth` footprint rule, `render/common.wgsl:5-29`)
  and writes level, depth, flow, foam amount; weight = Swash's `domain_mask` (`common.wgsl:7-10`) x fade.
- Clipmap vertex (M4): Swash's `water_vertex` composition (`render/materials/water.wgsl:123-153`) on our clipmap:
  `mix(outside, sim, mask)`, outside = `sea_at` + our FFT chop through `ocean_attenuation` (S3a rule), foam lift (F1).
  Finer rings near the eye where a window is live. Motion vectors: Swash's rule (motion where foam moves, `water.wgsl:326-337`).
- Fragment: the window's full-resolution foam, drift, rollers and slope are look inputs bound with the window frame (F1);
  the shading stays ours.

### Query

S3c as built (coarse `surface` mip read back, `sf_water::SimSurface` asked first inside the window), plus the flow mip
for velocity (B1). The readback carries its own window frame, so a move between readback and use is exact. J6: the order
is dry spaces (`DrySpaces`, the 3D point), the window's readback, the rest bodies (networks), the bodies by priority, the
sea; over the window's last 3 m (Swash's `domain_mask` x the window's fade, `SimSurface::weight`) the readback is mixed
with the water outside it by that weight, the same blend the clipmap's `surface_at` makes with the map.

### Sand in the terrain (design: `research/swash-vs-ours-sand-2026-12-19.md` §5 Option B, promoted)

- **Levels draw through `sf_terrain`** (C1): a `LevelTiles` provider (`sf_terrain::TerrainTiles`, `provider.rs:47`) bakes a
  level's `Land` into tiles at load, with layer records (sand, rock, grass) and their `surface` types. Test levels
  "never get `TerrainCamera`" today (`bevyrrowind/docs/specs/test-levels.md:105`): a level with `land: terrain` does.
- **Bed** (C2): `fill_bed(rect)` evaluates the terrain's base height function on the GPU (height clipmap bicubic + detail
  displacement, no layer 3), the same the terrain vertex draws, into the solver's bed and the sand scene map.
- **Layer 3** (C3): `sf_terrain_bevy` gets a generic `GroundWindow` input (frame, `delta` R32F metres, `wet` RGBA16F
  sand state: moisture, film, ripple strength, packing, fade). The terrain vertex adds `delta` (main, prepass, shadow, motion vectors, as `surface_raise_at`,
  `common.wesl:17`). `sf_shore_bevy` publishes sand height minus bed and the sand's state. Shallow changes stay
  render-only (terrain.md accepts ~8 cm for detail displacement).
- **Look** (C4): terrain layers whose `surface` is sand get Swash's sand shading (`render/materials/sand.wgsl`, verbatim
  maths, the ripple-phasor NaN fix of `339d120`), state (wet, film, ripples, packing) from `GroundWindow`; only inside
  the window (weight `domain_mask` x fade; 2026-12-20: drawn everywhere it replaced every sand layer's texture), the
  layer textures elsewhere; the maps are made when the first window is framed. As built 2026-12-19: `LayerShading::surface`
  (`SurfaceLook::Sand`) carries `TerrainLayer.surface` into the layer flag word (filled by the game's
  `mw_environment_bevy::terrain_shading::layer_shadings` from `mw_world::terrain::surface_for`, no re-bake); the six
  maps are baked once in the render world (`sf_terrain_bevy/src/sand_maps.rs`, `shaders/sand_bake.wesl`); the look's
  Swash-only inputs (sim height grid, detail field, caustics, spray landing, fire, sky occlusion) are not in the
  terrain material: the terrain draws the ground and our sun, directional shadow, ambient and env map light the sand
  (`sand_shade` + `sand_shadeFilm`); wind and waves run inland along the window's local +Z. Reversed `smoothstep`
  calls in Swash's WGSL were rewritten (`shore-sim-port.md` "Map corrections").
- Later (ground lane, owner's go): G5 write-back of large changes to `HeightEdits` + `TerrainChanged` consumers (collider
  rectangle, navmesh tile, groundcover, clipmap region); G6 near collider from readback; G7 tools; G8 mud and snow rows.

## Contracts with our renderer

As in the archive (sun, sky reflection, ambient, haze, opaque copy, jitter/TAA, shadows), plus:

| Swash needs | Ours |
|---|---|
| Its own water mesh | The water level map + our clipmap (`water-seams.md`) |
| Its own sand mesh and material | `sf_terrain_bevy` `GroundWindow` (layer 3) + sand shading on sand layers |
| Analytic scene height (`world/scenes`) | The terrain's base height function (`fill_bed`) |
| Its stones and flora | Our objects and generated rocks rasterised into solids; flora parked |

## Today's build: kept, rehosted, retired

| Piece | Fate |
|---|---|
| Solver, surf, sand solver, spray, surf audio, ledger and level readbacks, `LongWaves`, time step, `sea_at` + CPU twin | **kept verbatim** |
| `ShoreSetup::from_level` (CPU `Land::ground` grid), `LevelShore` placement, CPU solids raster | **rehosted**: `fill_bed` (C2), the window (D1-D2), raster per strip (D2); the CPU path stays as the test twin |
| `water_shore.wesl` maths (`water_level_at`, `sample_smooth`, `domain_mask`, `bed_shape`, `splineQuick`) | **rehosted** into the map compose and the clipmap vertex (M3, M4) |
| `ShoreImages` mirror copies, `WaterLocalSwell` frame | rehosted: map inputs (M3); the swell frame = the window's anchor |
| `sf_shore::patches`, `sf_shore_bevy::patches`, `SHORE` vertex entry, bindings 130-133, `WaterBody::Shore`, `WaterShorePatch`, `shore.patches` + kit row | **retired** (R1) |
| W1 hole rectangles (never built), S4b sand on patches, S7b-S7g stones, S8 flora | **dropped / parked** |

## Tunables (new; solver tunables in `shore-sim-port.md`)

| Key | Unit | Default | Range | Source |
|---|---|---|---|---|
| `shore.window.size` | m | 72 | 48..160 | Swash `DOMAIN`, `app/contracts.ts:7` |
| `shore.window.engage_m` | m | 60 | 20..200 | Guess |
| `shore.window.release_m` | m | 20 | 5..80 | Guess (hysteresis beyond engage) |
| `shore.window.min_depth` | m | 0.5 | 0.1..3 | Guess |
| `shore.window.recentre_m` | m | 9 | 2..30 | Guess (size / 8) |
| `shore.window.fade_s` | s | 2 | 0.2..10 | Guess |
| `shore.window.warmup_per_frame` | s | 2 | 0.25..6 | Swash warm-up chunks, `App.ts:211,224` |

## Build order (one commit each; details in the spec named; compile only through `cargo_turn.sh`)

Owner priority: water mesh, water level, sand look, then swell, foam, refraction, underwater. One synthetic level
(`level-coast`, `water-seams.md` J1) and **one owner look at the end** (rendering slices end with a shader compile check
and log lines; no agent judges pictures).

| # | Spec | Tag | Deliverable (test) |
|---|---|---|---|
| R1 | here | retire | **Built 2026-12-19**: Remove patches (list above), kit row, catalog line; keep `water_shore.wesl` functions as a library until M4 (existing tests minus the patch ones green; `shader_tests` without `SHORE`) |
| M1 | seams | ours | **Built 2026-12-19**: Water level map layout, CPU (texel maths, toroidal moves, dirty strips) |
| M2 | seams | ours | **Built 2026-12-19**: Map GPU textures + compose pass skeleton, sea default (GPU readback test): `sf_water_bevy` `level_map.rs` + `water_level_map.wesl` (A/B array textures, `compose_default` from the sea's shore field, `shift_level` toroidal copy-shift, `LevelMapInput` priority registry, `LevelMapSettings` bound live from `water.level_map.*`) |
| M3 | seams | adapted | **Built 2026-12-19**: Shore window as a map input (`sf_shore_bevy` `level_map.rs` + `shore_level_map.wesl`: registered `LevelMapInput` "shore" priority 100, solver views shared from render extract, Swash `domain_mask` x fade weight, `water_level_at` mip by the map texel size, level/ground/flow/foam/sea share; `LevelMapPrepare` gains `cache` and `map_binding`; GPU readback tests: synthetic mips + real still sea at +0.3 m) |
| M4 | seams | adapted | **Built 2026-12-19**: Clipmap draws the map (`surface_at` mix + `map_sample` two-level LOD blend, motion/waterline/shafts callers, material bindings 121/122, map textures as Bevy images), finer rings per preset (`water.clipmap.base_spacing`, `rings`: High 0.03125 m, 10 rings); `ShoreImages` retired (R1); `MapGrid` Rust twin (no step > 5 mm across the window rim, calm and 22 m/s, 2 m/s current) + shader link of every water variant |
| C1 | here | ours | **Built 2026-12-19**: Level land through `sf_terrain` (`LevelTiles`; tiles = `Land::ground` to 1 mm; terrain camera in a level; `land_draw: Mesh \| Terrain`, per-region layer names) |
| J1 | seams | ours | **Built 2026-12-19**: `level-coast` on terrain land (`bevyrrowind/base/levels/coast-lab.ron` + `.kit.ron`, `scenes.ron`: `land_draw: Terrain`, layers `tx_ai_grass_01`/`tx_sand_01`/`tx_ac_rock_01`, 400 m 1:40 beach, rocky headland, sea at 0 from the west, shore window at the river mouth, lake + 12 m river network; tests: validates and layers, network rests in=out 3.0 m³/s with the lake at 5.1 m and the river wet where the window's inland rim crosses it, reach: terrain tiles palette, sea, waters, kit rows, scene) |
| C2 | here | adapted | **Built 2026-12-19**: `fill_bed` from the terrain function (`sf_terrain_bevy` `shaders/base_height.wesl` + `TerrainHeightsGpu` (heights, params, layer ids/weights, albedo/height) + `TerrainHeightWindows::covers_rect`; `sf_shore_bevy/src/bed.rs` + `shore_bed_fill/seed/step/finalize.wesl`: `fill_water` + `fill_scene` evaluate `base_height` at the water-grid and sand-grid cell centres, jump flood over the sand-grid heights replaces the CPU chamfer, scene map `rgba32float`; runs once the level-0 height clipmap covers the window; CPU twin stays; GPU test on a synthetic `Land` slope: bed = `Land::ground` to 1 mm at 64 random cells, scene heights = 1 mm, signed distance matches the CPU chamfer) |
| D1 | here | ours | **Built 2026-12-19**: `sf_shore/src/window.rs`: `CoastProbe` + `TerrainCoast` (level land + sea), `ShoreWindow` state machine (Off, WarmingUp, Live, Fading; weight 0 in warm-up then `fade_s` ramp to 1; release past `engage_m + release_m`, frees itself), `WindowFrame { anchor, rotation, grid_origin }`, `shift_quantum(cells, sand_cells)` 24 at 1536/2048, `plan_move(eye) -> Option<IVec2>` in whole quanta, pinned windows never move or release, `shore.window.*` tunables in `TUNABLES`/`ShoreSettings`; 7 tests (synthetic step coast: engage/warm-up/fade, hysteresis at sea and inland, quantum, moves, pin, all seven overrides, a parsed `Level` through `TerrainCoast`) |
| D2 | here | ours | **Built 2026-12-19**: Copy-shift + strip fill (`sf_shore_bevy/src/window.rs` `Shift`/`entering_rects`/`ShiftScratch`/`StripLayouts`/`StripPipelines`/`encode_shift`: carried ping-pong pairs copied active→partner and parity flipped; single carried maps rotated through scratch twins; water reset, block clear, sand init/bake/fill strips; `middle` hook for `fill_bed`; `grid_origin` helpers in `shore_common.wesl`, `SwellParams.origin`); GPU tests: still sea across 10 moves, dam-break bore across 6 moves (volume vs leaving/entering strips within 0.5 %, front within one cell), strip = fresh reset of that rect, no NaN; ignored measurement 0.84 ms/move at 1536 cells (water only) |
| D3 | here | ours | **Built 2026-12-19**: Fade, release, warm-up spread; `encode_shift` wired into the render world; audio map and spray landing on move (tests: weight 0 through a warm-up spread over frames and ramps to 1 in `fade_s`, a quantum move on the GPU with its strip fill, runtime and GPU textures freed on release, strip = fresh setup of the moved grid on the CPU twin, pinned level unchanged; slowest move frame logged) |
| B1 | here | adapted | **Built 2026-12-19**: Flow into the query: `flow` 6 mips + `reduce_flow` in the surf pass; readback buffer = surface map + flow map + 32 B frame trailer (`encode_readback_frame`), `ShoreSurface::from_readback` decodes flow and its own frame, `SimSample.velocity` in world XZ (GPU test: uniform 0.5 m/s current within 2 cm/s through mip 2; frame = moved grid across a move; `Surface` samples in its own frame across a move) |
| V1-V5 | volumes | ours (MWSE behaviour) | Volumes and dry spaces in query, map, draw, swim (see `water-volumes.md`) |
| C3 | here | adapted | **Built 2026-12-19**: `GroundWindow` layer 3 in the terrain vertex (delta 0 outside, = sim inside; shader link all passes); `sf_terrain_bevy` `ground_window.rs` (`GroundWindowFrame`, `GroundWindow`, `sample_delta` twin, `delta_image`/`wet_image` at 2048²), `GROUND_WINDOW` def on `TerrainMaterial` (bindings 114 delta R32F, 115 wet RGBA16F + sampler 116), `common.wesl` `ground_window_at` (domain mask x fade, bilinear `textureLoad`), displacement in main + prepass/shadow + motion vectors + normal tilt, tunables `terrain.ground_window.enabled` / `.margin_m`; `sf_shore_bevy` `ground_window.rs` + `shore_ground_window.wesl` publish pass after the sand step; `level-coast` kit row; tests: terrain passes link with the def (with/without snow weather), twin zero outside/at the faded edge/equal inside, GPU publish = sim, tunable override |
| C4 | here | verbatim maths | **Built 2026-12-19**: Swash's sand look in the terrain material on sand layers: `terrain_sand.wesl` (`src/shaders/sand.wgsl` verbatim), `sand_bake.wesl` + `sand_maps.rs` bake the six maps once on the GPU, `terrain_sand_fit.wesl` + `terrain.wesl` shade sand layers with `sand_shade`/`sand_shadeFilm` on our sun, shadow, sky and ambient, state from `GroundWindow`; layer surface look via `LayerShading::surface` (`TerrainLayer.surface` through the game's shading records); tunable `terrain.sand_look.style` (2026-12-20, was the bool `terrain.sand_look.enabled`: `swash` everywhere on sand, `texture` = layer texture + Swash wetting and film in the window, `off`; Choice row "Sand look" on `level-coast` and `level-swash`); tests: terrain links with the def on low/high (with and without snow weather) and not without it, sand library + bake validate whole, GPU bake output checks, params flag and override, reach: `level-coast`'s layer under the window is sand |
| J2-J8 | seams | mixed | **Built 2026-12-19 (J2, J3, J4, J5, J6)**: rim targets and `S` on the CPU (`sf_shore::rim`: `RimTargets::build`/`from_bed`, `Outside { Dry, Sea, Held }`, `sea_share` Dijkstra through wet-at-rest cells, tunables `shore.join.river_rim`/`min_depth`/`reach_widths`, host `level/shore.rs` `rim_targets_of` from the solved network + sea, rebuilt when the network rests), relaxation by kind (`WaterParams` 80 B with `riverRim`, solver `rgba32float` rim-target texture bound at binding 13 of `continuity`, kind 1 bit-identical with its gate, kind 2 held level/current over `riverRim` with no gate, kind 0 wall; `ShoreRim` resource wired to the render world; tilted-channel GPU test: 10 m inside depth within 3 cm, speed within 0.1 m/s, section discharge within 5 %; still sea/swell tests unchanged), networks + guide bodies into the water level map (`sf_water::network::rest` `NetworkRest`/`ShapeRest` flat forms; `sf_water_bevy/src/rest.rs` + `shaders/rest_level_map.wesl` map input `"rest"` priority 10 reading `RestBodies`, checking `Network::sample` within 5 mm on a solved channel with one-texel dilation and guide polygon/ribbon against the query; `mw_environment_bevy::water_network` puts each solved network into `RestBodies`, reach-tested on `coast-lab`), network meshes off (`water.network.draw` `mesh` | `map`, default `map`, kit row `river-draw`, network `WaterMeshSurface` tiles hidden on the map arm while falls' sheets stay; clipmap def `WATER_MAP_FLOW` reads map channel B's flow for heading ripples, speed foam and the sloping mirror tolerance; `RestLevels` on rest bodies feeds `mirror_plane`) and the query and under water across joins (`sf_water::query`: `DrySpaces` asked first at the 3D point, then the window's readback, then the rest bodies, then the bodies by priority, then the sea; `SimSurface::weight` = Swash's `domain_mask` x `ShoreSurface::fade` blends the readback with the water outside over the square's last 3 m; `sf_shore_bevy` `join_tests`: a synthetic lake -> river network -> pinned window -> sea, 60 s of solver, a swimmer at 1 m/s (height steps < 1 cm, current < 5 cm/s, kind changes once), a floater (< 0.2 m/s per step), a camera on the surface split/Waterline and a diver under/Deep with no cues, and the map readback = the CPU query within 5 mm; `shore_level_map.wesl` turns the window's flow from local to world XZ). Also fixed: C3's ground-window publish now skipped without a terrain (no `GroundWindow`), which restored `render_tests` green. Left: J7 foam, J8 panel + visual check; `worldgen_water` guide bodies not yet in `RestBodies` (their river_ness dither stays mesh-only until then); `S` not uploaded to the map input (writes 1); the map's 3 m shore fade overwrites a rest body's weight (`docs/bugs.md` BG-328) |
| F1, F2 | look doc §5 | verbatim | **Built 2026-12-19 (F1)**: Swash's foam look + bakes from the window inputs: `sf_water_bevy/src/foam_swash.rs` (`FoamSwashMaps`: `lace` rgba16float 2048², `raft` rgba8unorm 2048², `dome` rgba16float 1024², `response` rgba16float 64x16, full mips where Swash has them, repeat/linear/mip/aniso 8 sampler; `FoamSwashBakeRender` extract/prepare/run: all 15 entry points of `shaders/water_foam_bake.wesl` in one compute pass at `RenderGraphSystems::Begin`, the 120²/52²/48² disc packings, rankings, response table and mips included; `WaterFoamLook` resource + `FoamLookImages`/`ensure_look_images`: solver-grid `foam`, `drift`, `slope` (cells²) and `rollers` (blocks²) Bevy images, filled by `sf_shore_bevy` `solve` with `copy_texture_to_texture` each frame and framed by `WaterFoamLook` (world grid frame, size, cells, fade, drift mix) published by `drive_shore`); `shaders/water_foam_swash.wesl` (`src/shaders/foam.wgsl` 339d120 verbatim via type aliases, plus `foam_input_load`/`foam_spline_load`/`foam_linear_load` for the non-filterable drift texture); `water_foam.style = swash` (`foam_look5.y` = 2; `foam_look7` = (drift mix, fade, 0, 0); `shore_frame`/`shore_axes` carry the window) draws `foam_surface` + `foam_shade` over the finished water (premultiplied radiance x `view.exposure`, coverage) on our key light/shadow/ambient/env irradiance and hides the PBR foam in that style; material bindings 123-132 (look textures + sampler 127, baked maps + sampler 132), `WaterExt` handles and stale check; `drive_shore` calls `ensure_look_images` and publishes `WaterFoamLook`, removes it when no window runs; falls keep RayEngine's style only at code 1; kit row `foam-style` (cut/rayengine/swash) on `level-coast`. Tests: `foam_swash::tests::` 3 (map formats/mips/sampler; look images sized/reused; `FoamBake` layout), `foam_swash_gpu_tests::the_swash_foam_maps_bake_and_the_look_shades_on_the_gpu` (128² raw-wgpu run of all 15 entry points: raft bubbles/rank, lace rank mean/spread, dome edges, response shares; the look covers the pixel with finite non-negative lit radiance), shader link job for `water_foam_bake` (imports the look library), `water_shaders_compile`; `fall_tests::a_sheet_is_drawn_by_the_real_renderer` ran the real render-world bake (1.3 ms) and material bindings; `coast-lab` kit reach. Not done: F2 (drift channels in our carried foam field; the style everywhere outside the window); no wave whitecap in the sim density, no `water_shade` self-shadow or occlusion map; `drift_mix` from `FramePlan::drift.mix`; the look textures are copied full-grid each frame (device-local, no mip lookups) |
| W2 | look doc §5 | adapted | FFT sampling merges; `lost` into roughness (swell) |
| L1 | look doc §5 | adapted | Refraction ray + volume term |
| U1'-U6' | look doc §5 | mixed | Underwater additions (waterline and medium already read the map after M4) |
| LOOK | seams | - | Visual-check entry `level-coast`, brief, one owner sitting |

Each builder slice: named files, headless test by name green, clippy clean on touched crates, a ledger line, the ROADMAP
mark, a CHANGELOG line. An `engineer` takes M2-M4, D2, C2, C3 (GPU maths, cross-system) and any builder slice failing twice.

### Slice details (this spec's rows)

- **R1 [builder] retire the patches.** Delete `sf_shore/src/patches.rs`, `patches_tests.rs`, `sf_shore_bevy/src/patches.rs`,
  `patches_tests.rs`; in `sf_water_bevy` the `@if(SHORE) @vertex` entry and bindings 130-133 of `water_material.wesl`,
  `SHORE_DEF`, `WaterKey.shore`, `WaterExt.shore_vertex` + handles, `shore_patch_material`, `WaterShorePatch`,
  `WaterBody::Shore`, `WaterParams.shore_patch` (keep `shore_frame`/`shore_axes`, M3 reuses them), the `SHORE` shader-test
  jobs; tunable `shore.patches`, its `ShoreSettings` field, catalog line, `beach-lab.kit.ron` row and `beach_lab_tests`
  expectation; the `copy_shore_inputs` call in `render.rs`. `water_shore.wesl` stays as a library (no entry point). Done:
  `check -p sf_shore -p sf_shore_bevy -p sf_water_bevy` clean, remaining tests of those crates by name green
  (`render_tests::`, `sand_tests::`, `gpu_tests::`, `water_shaders_compile`, `water_params_layout`), CHANGELOG line.
- **C1 [builder] levels on terrain.** `sf_level` gains `land_draw: Mesh | Terrain` (default `Mesh`, so every level is
  unchanged) and per-region ground layer names; new `LevelTiles` (in `mw_exterior_bevy/src/level/` or a Bevy-free helper in
  `sf_level`) implements `TerrainTiles` from `Land::ground` at the bake's 0.5 m spacing, 256 m tiles, layers from records.
  The level path spawns `TerrainCamera` and the streamed physics chunks instead of the trimesh when `Terrain`. Tests: tile
  heights = `Land::ground` to 1 mm; a `Terrain` level registers the terrain plugin's camera; a `Mesh` level does not.
- **C2 [engineer] bed from the terrain.** `sf_terrain_bevy` exports a WESL `base_height(xz)` (no layer 3) and a resource
  with the clipmap bindings; `sf_shore_bevy` dispatches `fill_bed(rect)` into the bed and scene textures at engage and on
  strips. Signed shore distance for the sand scene map: GPU jump flood over the filled bed (replaces the CPU chamfer).
  Test: on a synthetic `LevelTiles` slope, GPU bed = CPU `Land::ground` twin within 1 mm at 64 random cells.
  **As built 2026-12-19:** `base_height.wesl` imports `common.wesl` with `TERRAIN_BLEND` (terrain clipmaps in group 0 at
  100..113); `TerrainHeightsGpu` gained `layer_ids`, `layer_weights`, `albedo_height`; `TerrainHeightWindows::covers_rect`
  gates on the level-0 clipmap (0.5 m samples, `height_bicubic`'s margin) so a coarse level never fills the bed;
  `fill_bed` runs in the shore's render-world `solve` before the first warm-up frame (waiting while the level-0 window is
  absent; a level without an active terrain keeps the CPU `ShoreSetup` bed). The kernels take a cell rect (whole grid at
  engage; D2 strips pass the entering rect). The sand scene texture is `rgba32float` (z, w = 0) because `rg32float`
  has no storage format; the jump flood stores packed cell indices in `r32uint` and seeds the 4-neighbour boundary
  cells; its Euclidean distance differs from the CPU chamfer by up to ~8 % on diagonals.
- **D1 [builder] the window, CPU.** `sf_shore/src/window.rs`: `CoastProbe` trait + terrain/sea impl, `ShoreWindow` state
  machine (Off, WarmingUp, Live, Fading), `WindowFrame { anchor, rotation, grid_origin }`, `shift_quantum(cells,
  sand_cells)`, `plan_move(eye) -> Option<IVec2>`; tunables above in `tunables.rs` + catalog. Tests: engage on a synthetic
  coast, release at open sea and inland with hysteresis, quantum 24 at 1536/2048, moves are multiples of it, a pin never
  moves.
  **As built 2026-12-19:** `CoastProbe` asks `sea_level`, `toward` and `ground(world)`; `TerrainCoast` is the generic
  impl over `sf_level::Land` and `LevelSea` (`from_level`, `new`); the window samples 32 rays at 1 m rings for the
  nearest radius where dry land (`ground > sea_level`) and water deeper than `min_depth` (`ground < sea_level -
  min_depth`) are both present; engage within `engage_m`, release past `engage_m + release_m`. `Fading` is used for
  both the fade-in after warm-up (`fade_to` 1) and the fade-out on release (0); the warm-up advances
  `warmup_per_frame` per frame and frees the frame after the fade-out. `WindowFrame.rotation` is the angle of local +X
  (local +Z = `toward`); `anchor` is the eye snapped to the cell lattice (`anchor = round(eye along ex/ez / dx) * dx`),
  `grid_origin` is an `IVec2` cell offset of the grid centre from the anchor. `shift_quantum(cells, sand_cells)` is the
  two-argument default (72 m window); `shift_quantum_for(size, cells, sand_cells)` takes the tunable size, since the
  raft block (`round(0.375 / dx)`, `Water.ts:204`) follows `dx` (e.g. 88 at 2048/2048, 120 for a 56 m window at
  1536/2048); `ShoreWindow::plan_move` uses it. Tunables `shore.window.size/engage_m/release_m/min_depth/recentre_m/
  fade_s/warmup_per_frame` are in `TUNABLES`, `ShoreSettings::window` (`WindowSettings`).
- **D2 [engineer] copy-shift on the GPU.** `sf_shore_bevy/src/window.rs`: the copy list above, strip fill kernels (water
  reset rect, sand init rect), `grid_origin` helper in `shore_common.wesl`. GPU tests in `gpu_tests.rs`: still sea stays
  still across 10 moves; a bore crossing a move keeps volume within 0.5 % (minus rim exchange) and its front position
  continuous to one cell; a strip equals a fresh reset of that rect; no NaN. Measurement test (ignored): ms per move.
  **As built 2026-12-19:** `SwellParams` gains `origin` (two floats in the existing 8 B padding at offset 392, size
  stays 416) filled from `PlanInput.grid_origin`; `shore_common.wesl` has `grid_local_position` (Swash's
  `cell_position`) and `grid_cell_position` (adds the origin); `prepare` and `continuity` use them, `sea_at`'s
  `square_distance` and seaward `out` measure from `grid_origin()`, and `prepare`'s layout/bind group gain the swell
  uniform at binding 9 (dynamic offsets `[0, 0]`). A move `m` water cells makes new cell `i` hold old cell `i + m`;
  the entering strips are the high side for `m > 0` and the low side for `m < 0`, scaled per map (blocks, raft
  blocks, sand cells, origin/seepage 1024, ground 512) by the quantum's divisibility. Beyond the spec's carried list the
  static maps are carried too, since carried cells keep their world features while the grid moves: the solver's bed
  (`sand_height`), `solids`, the sand body maps `under`/`fixed`, `origin`, the coarse `ground` (also ping-pong), and
  `BedTextures::scene_height`; the sand scene map itself is not carried (the jump flood's finalize writes it whole).
  The reset kernel mirrors `prepare`'s reset branch (bed, solids, press) at level `seaLevel + sea_at(anchored cell)`;
  because a compute stage allows four storage textures it is split into `reset_rect` (state, load, foam, damp) and
  `reset_drift_rect` (drift). `encode_shift` takes a `middle` hook between copies and strips for `fill_bed` on the
  entering strips. Not in D2: wiring into the render world (D3), the solids/under/fixed strip raster (D3), waking the
  sand tiles on a move (D3), and surf/sand noise patterns still evaluate in the grid frame rather than the anchored
  frame (the surf bind group has no swell uniform). Measured 0.84 ms per move at 1536 water cells, water only (no sand,
  no `fill_bed`).
- **D3 [builder] fade, release, warm-up.** Weight ramp into the map input, warm-up spread, free on release, `ShoreMap`
  rebuild and landing-map clear on move. Tests: weight 0 during warm-up, ramps to 1 in `fade_s`, textures freed after
  release, a pinned level behaves as before (existing `render_tests` green).
  **As built 2026-12-19:** `ShoreCoast(Arc<dyn ShoreHost>)` (`sf_shore::ShoreHost`: `coast`, `setup(frame, cells)`,
  `strips(frame, cells, shift)`; `sf_shore::LevelCoast` is the generic impl over a level's land, sea and objects) hosts
  the moving window; a `ShoreSquare` (a level's `shore` line) stays the pinned path and keeps its batch warm-up.
  `drive_shore` runs the `ShoreWindow` on the active camera's XZ: at engage it builds the setup for the grid frame
  (`ShoreSetup::for_frame`), warms up by planning `warmup_per_frame` sim seconds per frame at ~1/60 s steps (Swash
  `World.advance(2)`, `App.ts:223`) with `weight = 0` and `frame_dt = 0`, then fades `weight` (into the map input's
  `fade`) over `fade_s`; a `plan_move` (gated on a ledger readback) bumps `grid_gen`, shifts the CPU bed twin, sets
  `sand_wake`, and emits the move with its `StripFill` (`sf_shore::strip_fill`: bed, solids, scene, under, fixed over
  the entering rects; `strip_fill_objects` skips the CPU bed/scene on `LandDraw::Terrain`, where the GPU `fill_bed`
  fills them) and the swell's anchored origin. `solve` applies the pending move before the frame's step: `encode_shift`
  with six new window strip pipelines (`shore_window_reset/drift/clear/sand/bake/ground`, 26 `shore_` pipelines at
  High), a `middle` hook that runs `encode_fill_bed` on the strips when an active terrain covers the new grid and
  writes the CPU bed/scene/solids/body-map strips otherwise (`queue.write_texture`, strips only; solids and body maps
  always from the CPU raster), then the water/sand/block strip kernels; a move waits if its pipelines are not
  compiled. `prepare` builds `StripLayouts`/`ShiftScratch` with the solver and frees them with it; warm-up plans queue
  in `ShoreRenderGpu.warmup` until compiled. Release (`WindowState::Off`) despawns the runtime's readbacks and clears
  `out.setup`, so `prepare` drops the solver, sand, bed, map views and strip scratch. `drive_spray` uses the grid frame;
  a move clears the spray landing map and forgets the eye (`SprayGpu::reset_after_move`). `drive_shore_audio` rebuilds
  the `ShoreMap` from the shifted CPU bed in the moved grid frame when `grid_gen` changes. `sf_shore_host_bevy` (until 2026-12-25 the game's `level/shore.rs`) inserts a
  moving `ShoreCoast` for a level with a sea and land but no `shore` pin (no shipped level is unpinned yet; `coast-lab`
  stays pinned). Measured in the headless GPU moving-window test: slowest frame across one move 25 ms on the synthetic
  CPU-twin level (1536 water cells, CPU strip fill of ~1.1 M land cells; the terrain path does no CPU bed sampling);
  water-only move copy 0.84 ms (D2). On a terrain level whose heights do not cover the moved grid yet, the CPU bed is
  not carried on the entering strip (the terrain path leaves `bed`/`scene` values empty) — a known gap.
- **B1 [builder] flow into the query.** Read back the coarse `flow` mip beside `surface` (`sf_shore::surface` decodes
  velocity, local to world); the readback carries its `WindowFrame`. Tests: a uniform current of 0.5 m/s reads back
  within 2 cm/s; a sample across a window move uses the readback's own frame.
  As built: Swash's `flow` texture has no mips, so `flow` gets six mips (`flow_levels`; `flow_view` is mip 0) reduced
  2x2 by `shore_surf_flow_reduce.wesl` `reduce_flow` after `foam` in the surf pass; the readback uses the `surface`
  mip's level for both maps. The frame is not a `WindowFrame` but the grid's `ShoreFrame` (centre, size, axes) in a
  32 B trailer of the buffer, because the copy is issued in the render world where the grid frame is known and the
  main world's `grid_frame` may already be newer on arrival.
- **C3 [engineer] layer 3.** `sf_terrain_bevy`: `GroundWindow` resource + bindings in the terrain material, displacement in
  main, prepass, shadow and motion passes, normal from the delta gradient; `sf_shore_bevy` writes `delta` and `wet` after
  the sand step. Tests: shader link of every terrain pass with the def; Rust twin: delta 0 outside the window and at its
  faded edge, equal to the sim inside.
  **As built 2026-12-19:** `sf_terrain_bevy::ground_window`: `GroundWindowFrame` (world XZ centre, side, axes),
  `GroundWindow` resource (frame, fade, `delta`/`wet` handles), `sample_delta` (the CPU twin of the shader rule),
  `delta_image`/`wet_image` (`GROUND_WINDOW_TEXELS` 2048², zero-filled, `RENDER_ATTACHMENT` for the writer, wet linear
  clamped), made in `setup_terrain` and bound by `TerrainMaterial` at 114 (`R32F`, not filterable) / 115 (`RG16F`)
  + sampler 116; `TerrainMaterial::specialize` pushes the `GROUND_WINDOW` def on the terrain's own pipelines (never the
  object blend's); `common.wesl` `ground_window_at(xz, prev)` reads `P_GROUND`/`P_GROUND_AXES`/`P_GROUND_PREV*`
  (render-space centre = world minus `TerrainOrigin`, written by `set_ground_window` each frame in `update_terrain`,
  which also keeps last frame's frame for motion vectors), weights delta by Swash's `domain_mask` (`0.1..3.0` m inside
  the rim) times the fade and reads it bilinearly with `textureLoad`; `terrain.wesl` adds `g.x * g.y` in the vertex
  and tilts the main normal with `raised_normal`; `terrain_prepass.wesl` adds it in every prepass/shadow view and
  last frame's to `previous` for motion vectors; `sf_shore_bevy::ground_window` + `shore_ground_window.wesl` draw the
  publish pass (fullscreen triangle into the terrain's `delta`/`wet` render attachments: sand height minus
  `scene.x`; state `(moisture, film)`) after `SandGpu::encode_step` in `solve`, skipped when sand is off or the images
  or pipeline are not ready; `drive_shore` publishes the grid frame and `weight * sand.enabled` fade to
  `sf_terrain_bevy::GroundWindow` in the main world. Tunables `terrain.ground_window.enabled` (default on, kit row
  `terrain-ground` on `level-coast`) and `terrain.ground_window.margin_m` (0.25 m, CDLOD node bounds either way on
  `lod <= RAISE_MAX_LOD`). Tests: `sf_terrain_bevy` `ground_window_tests::` 2 (twin outside / faded edge / inside /
  bilinear / rotated / fade 0; params in render space across the origin, tunables and an override reaching the fade),
  `node_bounds_grow_by_the_raise_on_the_displaced_levels`; `sf_shore_bevy` `shader_tests::` compiles the publish
  shader, `sand_tests::the_ground_window_publishes_the_sand_delta_and_wetness` (GPU: published delta = sand height -
  scene, wet = state.xy at all 1024² cells); `sf_surface_bevy` `shader_tests::ground_window_links_in_every_terrain_pass`
  (main with/without snow weather, prepass depth/normal+motion, shadow emulation; def off links nothing). Not done:
  the wet channel is bound but unread until C4; `level-coast` is pinned, so the moving-window frame stays consistent
  with the terrain only while the floating origin is 0 (as C2 `fill_bed`); the publish resamples the sand grid to the
  fixed 2048² window textures; `ground_window_at` is not LOD-gated beyond the node margin.
- **C4 [builder] sand look.** Swash `sand.wgsl` shading as `terrain_sand.wesl` in `sf_terrain_bevy`, chosen per layer by its
  surface type (`TerrainLayer.surface`), inputs from `GroundWindow`. Tests: shader link; reach: `level-coast` has a sand
  layer under the window.
  **As built 2026-12-19:** `shaders/terrain_sand.wesl` is `src/shaders/sand.wgsl` (1052 lines) verbatim (only type
  names, const annotations, `clamp` for Swash's `saturate`, and the reversed `smoothstep`s rewritten as
  `1 - smoothstep`); `shaders/terrain_sand_fit.wesl` is the adapted glue: `sand_far_state` (`bed_farState` with
  Swash's `gnoise` from `noise.wgsl`), `sand_state_at` (window `wet` RGBA16F blended with the far state by
  `domain_mask` x fade), `sand_wind_dir` (window local +Z, +X without one) and `sand_look` (`sand_surface` on the
  six maps, `sand_filmAt` at `P_GROUND_SAND.y`, `sand_soakMargin`, the two normals). `shaders/sand_bake.wesl` is
  `src/render/sand/bake.wgsl` verbatim in WESL (12 entry points, one shared group-0 layout of 11 bindings);
  `sand_maps.rs` makes the six images once per process in `setup_terrain` (2048²/2048²/1024²/512², full mips, sampler
  repeat/linear/aniso 8, `STORAGE_BINDING | TEXTURE_BINDING`) and runs the whole bake once in the render world's
  `RenderGraphSystems::Begin` in one compute pass (grain, detail, noise histogram, 1300 ripple relaxation steps),
  logging the time. `TerrainMaterial` binds them at 117-122 + sampler 123 (`SAND_LOOK` def pushed with
  `GROUND_WINDOW`); `surface.wesl` `TerrainSurface.sand` is the height-blended share of layers flagged `LAYER_SAND`
  (`LayerShading::surface == SurfaceLook::Sand`, bit 4 of the layer flags; `LayerShading::surface` is filled from
  `TerrainLayer.surface` by `mw_environment_bevy::terrain_shading::layer_shadings` with `surface_for`, live records, no
  re-bake); `terrain.wesl` computes the look for sand pixels and replaces the PBR colour by `mix(pbr, view.exposure *
  sand_shadeFilm(sand_shade(...)), sand_w)` with the brightest directional light as sun, Bevy's cascade shadow (with
  the terrain's far-shadow factor), ambient + env irradiance as `skyLight` and env radiance as the sky/film mirror;
  `P_GROUND_SAND` (567) carries sea level, film time and the arm of `terrain.sand_look.style` (0 off, 1 swash, 2
  texture; Choice row "Sand look" on `level-coast` and `level-swash`). As built 2026-12-20 (owner: the square's edge
  slid across the beach, "changing aspect brutally"): `swash` draws on every sand pixel, weight = sand share, the
  state `sand_state_at` (window state inside, `sand_far_state` outside, blended by the window weight), sand maps made
  for any terrain with a sand layer (`SandLook::needs_maps`), sea level the last one the shore published (0 before
  any); `texture` follows Swash's own split: `sand_surface`'s moisture steps and `sand_soakMargin` on the layer's
  albedo, roughness and reflectance before our PBR (`terrain_sand_fit.wesl` `sand_wetting`), `sand_shadeFilm` after
  it, weight = sand share x window weight (0 at the rim and outside); packing, ripples, grains and glints stay
  procedural-only; `GroundWindow` wet became `RGBA16F` (the whole sand state), `drive_shore` passes
  `setup.sea_level` and elapsed time, `shore_ground_window.wesl` writes `state`. Not done: no `sand_heights` sim grid
  spline/detail field/caustics/spray landing in the terrain material (the terrain's own mesh and layer 3 delta draw
  the shape; water light will come with U' / L1); the 2.6 m detail tile does not divide 1024 m, so its pattern shifts
  on a floating-origin move; the bake runs in one frame (one-time startup hitch, measured in its log line).

## Later ROADMAP rows (not in this build order)

- **Water around our rocks:** generated rocks' collision hulls (RG-2) rasterised into `solids` by `SolidMap`'s rule.
- **Surf moves small stones:** small dynamic rocks take drag from the sim's flow readback (Swash's stone forcing,
  `physics/*`, read before porting); moving bodies into `solids` (Swash's GPU pass).
- **Wet band and algae on rocks:** Swash's rock wet/algae maths in `sf_rockgen_bevy`'s material, driven by the window's
  waterline history, outside it by height over the sea and the swell.
- **Ground lane G5-G8** (owner's go first, sand research §8 questions).

## Owner decisions (player terms)

1. When you walk along a long beach, the live surf moves with you; beaches far behind you calm to the simpler surf. Fine,
   or should a beach you are looking at from afar keep its live surf (more cost)?
2. Sand marks: do waves and feet only change the look, or can a hole you dig be stood in (sand research §8)?

## Risks

- **Copy-shift seams:** a move during a breaking bore could tear foam rafts on block borders; D2's mass and foam tests bound
  it; fallback: move only when the strip ahead is calm.
- **Frame drift on long coasts:** the rotation is fixed per engagement; a coast that turns 90 degrees lets swell in through
  a side rim. Rims relax on all four edges, so it stays correct; the look of oblique entry is for the owner.
- **Window rim visible:** 36 m from the eye the sim hands over to the analytic shore; the hand-over band is the owner's look.
- **Presentation feeding gameplay:** S3c lets the local sim move swimmers and floaters; for co-op the host's readback must
  decide, or the query falls back to the rest level (net.md rule); decided when co-op starts.
- **Terrain coupling cost:** `fill_bed` and layer 3 add work to the terrain passes; measured with `perf ab` on `level-coast`.

## Sea state at the rim (as built 2026-12-21, owner's option A)

The rim's twelve components come from the open sea's spectrum when `shore.swell.from_sea` is on (default; off = Swash's
fixed swell, `shore.swell.height` and siblings, the A/B arm). `LongWaves::from_spectrum` (`sf_shore/src/swell.rs`): m0 of
S(w) over cascades 0-1 (k from 2 pi / size(0) to the top of band 1), twelve equal-energy bands, amplitude sqrt(2 m0 / 12),
directions = closed-form Donelan-Banner quantiles around the wind's `toward` paired by the golden ratio, band 5 first
(`CARRIER`, a fixed slot), shoaled and Snell-refracted from `placement.far` to the rim (`shoal`, angle capped at 45 deg,
components heading along or off the beach give 0), all scaled by min(1, `shore.swell.breaking` h_rim / Hs). Beyond the rim
`sea_at` multiplies by `envelope` = min(G Hf, gamma h) / min(Hf, gamma h_rim), uploaded as `reach` = Hf / gamma
(`SwellParams.world.w`, `LocalSwellUniform.step.y`); reach 0 = Swash's G. The render runtime rebuilds on any change of
`OceanSpectrum` (the wind blended through a weather transition) and keeps each component's phase (`LongWaves::follow`).
No `shore.swell.angle` offset in this mode. Tests: `sf_shore` `swell_tests`, `sf_water` `the_breaking_envelope_*`,
`sf_water_bevy` `the_gpu_sea_at_agrees_with_the_cpu_twin` (reach 5), `sf_shore_bevy` `sea_drive_tests` (heights
over five sets of phases and five minutes: twelve fixed phases beat for minutes, 12 s of them read 0.9 to 2.3 m of one sea, BG-351).
