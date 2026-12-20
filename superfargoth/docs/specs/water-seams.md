# One water surface: the water level map and the joins (M1-M4, J1-J8)

Design 2026-12-19 (owner: "having only one water mesh would be cleaner"; "how should we connect the different water bodies
together so we don't see any seam?"). Replaces the same-day two-mesh version (`archive/water-seams-2026-12-19.md`). Builder:
DeepSeek slice by slice (an `engineer` for M2-M4), review: Opus once at the end. Shore window: `shore-sim.md`; volumes and
dry spaces: `water-volumes.md`. *[read]* = in code or a source read this run.

## Goal

A player walks from a lake down a river, through its mouth on a beach, and swims out to sea, in calm and in storm, and sees
no line anywhere: no step in height, no jump in colour, ripples, waves or foam, no hole, no doubled surface, no pop when the
camera moves, nothing that changes when the head goes under water, and a floating crate drifts across every join without a
jolt. With the live shore window running and without it.

## The rule: one mesh, one map, inputs by priority

- **One mesh:** our camera clipmap (`sf_water_bevy/src/mesh.rs:1-5`: nested rings, CDLOD-morphed, horizon skirt; 7 rings
  of 128 quads from 0.25 m, `lib.rs:520`) draws all water: sea, shore window, lakes, rivers, volume tops.
- **One map:** the **water level map**, a camera-centred toroidal clipmap of water data (water.md "Water bodies at any
  height", designed 2026-10, not built: no code matches *[read, grep 2026-12-19]*). Every water writes into it as an
  **input**; the clipmap vertex and fragment, the waterline grid, caustics, shafts, SSPR's plane and the underwater post
  read it. Where no input wrote, the sea's analytic function answers (FFT + shore trains + `sea_at`).
- **Priority** (higher overwrites; bands blend by the input's own mask): live inputs (shore window) > volume tops and
  bodies at rest (by `WaterBody.priority`, water.md data model) > the sea. A join is then one texel field read by one
  function: there is no seam to hide, only a blend inside one input's mask.
- **Named exceptions with their own mesh**, each meeting the surface by the same function at its edge: falling sheets
  (`WaterMeshSurface::falling`, RF-6 Falls), and volumes whose water stands over other water (a pool on a deck at sea; one
  map layer holds one surface). Unreal does the same with Custom bodies (own static mesh,
  [body actors](https://dev.epicgames.com/documentation/unreal-engine/water-body-actors-in-unreal-engine)).

## Reuse check and industry comparison

- **Unreal Water:** one quadtree mesh draws all bodies so they blend
  ([meshing](https://dev.epicgames.com/documentation/en-us/unreal-engine/water-meshing-system-and-surface-rendering-in-unreal-engine));
  the water info texture carries water Z and ground Z, depth their difference, landscape drawn into it
  ([forum report](https://forums.unrealengine.com/t/gpu-water-depth-calculated-wrong-in-water-info/2743113), user source).
  Taken: one mesh, water and ground height in one texture. Our clipmap instead of a quadtree: it exists, is morphed and
  already carries every water feature (motion vectors, waterline, caustics, SSPR).
- **Crest:** height, flow, foam and sea-floor-depth inputs render into viewer-centred LOD cascades the ocean reads; vertices
  blend two LODs and snap to the grid ([inputs](https://crest.readthedocs.io/en/stable/user/water-inputs.html),
  [system notes](https://crest.readthedocs.io/en/stable/user/system-notes.html)). Taken: inputs into cascades, LOD blend.
- **Toroidal levels:** only new rows and columns are written on a move
  ([GPU Gems 2 ch. 2](https://developer.nvidia.com/gpugems/GPUGems2/gpugems2_chapter02.html)); as our terrain clipmaps.
- **Rims between a live sim and its surroundings:** SWASH sponge layers at least three wavelengths wide, XBeach discharge
  sections, Far Cry's "dampening and blending" between simulated and baked data (sources in the archived version, read
  2026-12-19). Taken: relaxation by kind at the window rim (J2-J3).

## Design

### 1. The map (M1-M2)

- `water.level_map.levels` levels of `water.level_map.texels`² texels, finest texel `water.level_map.finest_m`, each level
  double; each level snapped to its own texel grid around the eye, toroidal, a moved level refreshes its new strips.
- Per texel: A `Rgba32Float` = (level, ground, weight, body index) with level and ground relative to the sea level uniform;
  B `Rgba16Float` = (flow x, flow z, foam, sea share `S`). Weight 0 = the sea's function, 1 = the map's level.
- Compose each frame: moved strips and changed static inputs re-raster (rest bodies, volume tops: rare); live inputs
  (shore window) every frame over the levels they overlap. Ground comes from the terrain's base height (the same function
  as `fill_bed`, `shore-sim.md` C2), so depth = level - ground everywhere.
- Memory at 512² x 10 levels: 63 MB; Low 256². Cost guess < 0.1 ms per frame; measured in M4 with `perf ab`.

### 2. The draw (M4)

- Vertex: `surface_at(xz) = mix(ocean(xz), map_level(xz) + K x chop(xz), map_weight(xz))`, map values blended across the
  two levels around the vertex's spacing (Crest's LOD blend); `ocean` = today's function; `K` = RF-6c's wave weight
  (`S`, depth attenuation through `ocean_attenuation`). Swash's `water_vertex` composition is this formula with one input.
- Finer rings: `water.clipmap.base_spacing` and `rings` per preset so the finest ring reaches the window's cells (High:
  0.03125 m, 10 rings; +3 x 128² vertices).
- A rest body's raster is dilated by one texel past its shore at the body's level: the terrain occludes the water under
  its banks, so a brook narrower than a texel far away stays visible where its channel is.
- Fragment: flow, foam, `S` from map B; the window's full-resolution look inputs inside its mask (F1).

### 3. Rims of the shore window (J2-J3, unchanged from the archived design §1-3)

At engage and per strip, `RimTargets` per rim cell: kind 0 dry (wall), 1 sea (today's swell relaxation, bit-identical),
2 held water (a river or lake: relax toward its level and current, `f = 1 - exp(-dt x 14 q^2)`, over
`shore.join.river_rim`). Mass enters through the relaxation: the river flows in, the sea rim takes it out. `S` on the sim
grid from distances to kind-1 and kind-2 rim cells.

### 4. Networks into the map (J4-J5)

The network solve (`sf_water::network`, RF-6) and guide bodies (FL-5a) write their rest level, flow and `S` into the map
as rest inputs. Their meshes stop drawing (switch `water.network.draw` = `mesh` | `map`, the live A/B arm), RF-6's looks
(ripples by current, `river_ness` fade, mirror plane from `mirror_plane`) read the map instead. Falls keep their sheets.

**Amended 2026-12-20 (owner): rivers and lakes keep their own simulation and mesh** (`water.network.draw` = `mesh`, the
default; `map` stays the A/B arm). On `mesh` no network is in the map; the clipmap meets them only inside the shore
window: over held rim cells (J2 kind 2) the window's input writes weight 1 at `mix(held level, sim, mask)` (sea share =
mask) and 1.5 texels past the window's edge (BG-328 fixed on both arms); a sloping mesh discards where the window's
analytic weight is > 0 (`WaterParams.join.x`), the ocean, while the map holds no rest body, discards outside the window
over land and over held texels (`join.y`). Each pixel has one owner; both stand at the river's level at the cut.
Known: outside the window the sea still draws under a river mouth below sea level (as before 12-19).

### 5. Query

The CPU query keeps analytic shapes (deterministic): dry spaces first (`water-volumes.md`), then the window's readback
(`SimSurface`, S3c), then bodies and volumes by priority, then the sea. Same order and same functions as the map's raster;
a test compares CPU samples with a map readback within 5 mm. Medium, waterline and look from the query and `S`. Across the
window's last 3 m (its blend mask, Swash's `domain_mask`) the readback is mixed with the water outside it (the rest body,
the body or the sea) by its weight, as the clipmap's `surface_at` mixes the map with the sea; the dry-spaces hook
(`DrySpaces`) is asked first at the 3D point (built with the query order in J6; the closed-mesh storage is V1's).

### 6. Foam across rims (J7)

Network foam at a kind-2 rim relaxes into the sim's foam; the sim's foam leaving at the sea rim feeds our foam field.

## Tunables

| Key | Unit | Default | Range | Source |
|---|---|---|---|---|
| `water.level_map.levels` | levels | 10 | 4..14 | Guess (finest x 2^9 ≈ 13 km) |
| `water.level_map.texels` | texels | 512 (Low 256) | 128..1024 | water.md "Water bodies at any height" (512²) |
| `water.level_map.finest_m` | m | 0.05 | 0.02..0.5 | Swash cell at High (72 m / 1536) |
| `water.clipmap.base_spacing` | m | 0.03125 (Low/Medium 0.0625) | 0.015..0.5 | water-seams.md M4 (High window cells 72/1536 = 0.047 m) |
| `water.clipmap.rings` | rings | 10 (Low/Medium 9) | 4..14 | water-seams.md M4 (~1 km extent, +3 x 128² vertices) |
| `water.network.draw` | - | mesh | mesh, map | owner 2026-12-20 (rivers and lakes keep their own mesh; map = A/B arm) |
| `shore.join.river_rim` | m | 12 | 4..30 | Guess; SWASH manual 5.3 sponge width |
| `shore.join.min_depth` | m | 0.02 | 0.005..0.2 | Guess |
| `shore.join.reach_widths` | widths | 3 | 1..10 | Guess; distance `S` falls up-river, in river widths at the rim (`shore.join.*` in sf_shore) |

`water.clipmap.*` preset values change; the 14 in the relaxation is Swash's scheme constant (`const`).

## The test level `level-coast` (J1; one owner look at the end of the whole build)

`bevyrrowind/base/levels/coast-lab.ron` + `.kit.ron`, `scenes.ron` entry. Land drawn through the terrain (`shore-sim.md`
C1), with sand, rock and grass layers. A 400 m beach (1:40 from -4 m to 2 m) turning round a rocky headland; a lake at 5 m
with a 12 m river to a mouth on the beach; the sea in the west, swell from the west. Volumes and a hull are added by V5
(`water-volumes.md`). Cameras: `mouth`, `upstream`, `along-beach` (a walk path for the window to follow), `headland`,
`under`, `open-sea` (window released), `overview`. Panel (buttons): live shore on/off, network draw mesh/map, sea calm /
breeze / storm, drop crates, seam view off / input owner / `S` / current (debug def, one line on screen saying which).

## Slices (tagged; one commit each; order in `shore-sim.md` "Build order")

- **M1 [builder] map layout, CPU.** `superfargoth/crates/sf_water/src/level_map.rs`: `LevelMapLayout { levels, texels,
  finest }`, per-level snapped origin for an eye, world <-> texel, toroidal address, strips to refresh after a move,
  level for a footprint. Tunables in `sf_water` + catalog. Tests: a move by one texel refreshes one row per level; address
  wraps; levels nest; overrides change the layout.
- **M2 [engineer] map GPU.** `sf_water_bevy/src/level_map.rs` + `water_level_map.wesl`: textures, compose pass in the
  render graph before the water pass, the sea default, the ground from the terrain function where a terrain exists (else
  the sea's shore field), a `LevelMapInput` trait-like registry (render-world: a list of input passes with priority).
  GPU test: an input writing a disc at level 0.3 reads back 0.3 inside, weight 0 outside, correct after an eye move.
- **M3 [engineer] the shore input.** `sf_shore_bevy` registers its compose kernel (`shore-sim.md` "Water"). GPU test: a
  pinned still window at +0.3 m reads back 0.3 in every overlapping level, the mip chosen by texel size, weight 0 outside.
- **M4 [engineer] the clipmap draws the map.** `water_common.wesl` `surface_at` and the motion, waterline and caustics
  callers; ring presets; `ShoreImages` and `WaterLocalSwell`'s square fields retired. Tests: Rust twin on lines across the
  window rim (sea and sim at 2 m/s current, calm and 22 m/s): height step < 5 mm; shader link of every water variant.
- **J1 [builder] `level-coast`** (after C1). Tests: validates; network solves to rest (discharge in = out to 5 %); the
  river is wet where the window's inland rim will cross it; reach test (scene loads terrain, sea, network, kit rows).
- **J2 [builder] rim targets and `S`, CPU** (`sf_shore/src/rim.rs`, as archived J2; built per strip after D2).
  **Built 2026-12-19:** `sf_shore::rim` (`Outside { Dry, Sea, Held { level, current } }` world frame in; `RimTargets { cells, dx, rim, river_rim, texels: [level_rel, u_local, v_local, kind], river_width, river_level }`; `build(setup, rim, river_rim, outside)` asks `outside` at each rim-band cell's centre (`e < max(rim, river_rim)`), stores kind 0/1/2 and the current in the local frame, counts held cells on the outermost ring for `river_width` and takes the highest held level as `river_level`; `from_bed` is the sea/dry fallback; `sea_share(bed, reach_m)` = `smoothstep(0, reach, d_river) * (1 - smoothstep(0, reach, d_sea))`, distances through 8-neighbour cells wet at rest for each source kind (`bed < 0` for the sea, `bed < river_level` for held water), 1/0 on kind-1/2 rim cells, `to_bytes` for `rgba32float`). Tunables `shore.join.river_rim` 12 (4..30), `shore.join.min_depth` 0.02 (0.005..0.2), `shore.join.reach_widths` 3 (1..10), in `TUNABLES`/`ShoreSettings.join`. Host: `level/shore.rs` `rim_targets_of` (network sample first where at least `min_depth` deep — `sf_water::WorldspaceWater::network_sample`, added — else the sea where the ground is under sea level, else dry), built from the bed at load and rebuilt with the network when `WaterNetworks.status` says it rests; `ShoreRimTargets` resource. Tests: `sf_shore::rim_tests` 4 (channel across the inland rim: kind 2 with level/current to 1e-4, open sea kind 1, land 0, inside band only, river width, network over sea wins, S 1 sea rim / 0 river rim / monotone along the channel, `river_rim` override narrows the band, `from_bed`); `mw_exterior_bevy` `the_coast_labs_rim_targets_take_the_river_and_the_sea` (coast-lab network at rest: held rim cells match the network's rest level/current, sea rim row all kind 1, dry inland rim 0, S 1/0, override narrows). Note: targets are sampled at the cell centre (not one cell past the edge as the archive worded it), so the held rim spans the whole band.
- **J3 [builder, escalate if it fails twice] relaxation by kind** (as archived J3, plus: kind-1 path bit-identical).
  **Built 2026-12-19:** `WaterParams` grows to 80 B (`river_rim` at offset 64 + 3 pad floats, WGSL `riverRim`/`riverPad*`), filled from `shore.join.river_rim`; `SolverGpu` holds the `cells`² `rgba32float` `rim_targets` texture (default: kind 1 where the static bed lies under the still sea, else 0 — the same rim as before, the kernel's sea-level gate unchanged) with `upload_rim`/`reset_rim`; `continuity` binds it at group 0 binding 13: kind 1 keeps the exact old branch (swell relaxation with `smoothstep(0.1, 0.6, seaLevel - bed)` gate), kind 2 relaxes toward `max(seaLevel + level - bed, 0)` and the local current with `f = 1 - exp(-dt * 14 * q^2)` over `riverRim` and no gate, kind 0 does nothing. Render world: `ShoreRim(Arc<RimTargets>)` resource copied via `ShoreFrameOut.rim` to `ShoreRenderFrame.rim`; `prepare` uploads when the `Arc` changes and resets when removed; game `build_rim_targets` swaps it when the network rests. Tests: `gpu_tests::the_tilted_channel_relaxes_toward_the_held_level_and_current` (6 m tilted channel, still sea, 60 s: depth within 3 cm and speed within 0.1 m/s at 10 m inside, face-flux discharge 8 m inside within 5 %, dry land stays dry, no NaN), `the_water_params_layout_matches_the_shader_struct`, shader link; existing still-sea and swell tests unchanged and green; `render_tests::the_shore_runs_in_the_renderer_and_its_ledger_comes_back` green after skipping the C3 ground-window publish when there is no terrain (`GroundWindow` absent: `Option` handles). Ignored measurement `a_bore_up_the_channel_reflects_at_the_river_rim` prints the rim's reflected amplitude.
- **J4 [engineer] networks into the map.** Rest-input raster of network and guide bodies (level, flow, `S`, dilation).
  Test: map readback = CPU `Network::sample` within 5 mm on the river; dilated texel = body level.
  **Built 2026-12-19:** `sf_water::network::rest` (`NetworkRest::of(&Network)`: cells `(level, current, agitation)`,
  `(bed, wet)`, an FNV-1a open-addressed `(level, node) -> cell` table shared with the shader as `rest_hash`, the
  flowing fall cut edges; `ShapeRest::of(&WaterBody)`: polygon rings/holes or ribbon points; CPU twins `sample` =
  `Network::sample` and the query's `contains`). `sf_water_bevy/src/rest.rs` + `shaders/rest_level_map.wesl`: input
  `"rest"` (priority 10, below the shore window 100) registered by `WaterPlugin`; main-world `RestBodies`
  (networks first, then priority desc, id asc; `set`/`remove`/`clear`, revision), extracted into a render-world
  snapshot, packed once per revision into storage buffers (`RestBody` 96 B, cells 32 B, slots, cuts, shape, rings);
  `compose_rest` writes for every texel in a body's box A = (level, ground, weight 1, body index) and B = (world-XZ
  flow, 0 foam, sea share 0 = held water); networks evaluate `sample_from` exactly (bilinear over every level, the
  level-0 corners joined across no fall) and write ground = level - depth (solved bed); shapes evaluate the query's
  polygon even-odd (holes) or nearest ribbon segment and write the map default's shore-field ground (computed by
  `level_map_ground`, the default layout's `WaterParams`/shore/bed inputs handed to inputs via `LevelMapPrepare`) and
  polygon flow 0; a texel no body covers takes the body's values from the first covered 8-neighbour one map texel
  away (dilation). The `"rest"` input rewrites its texels every frame; a `RestBodies` revision change refreshes the
  map whole (`LevelMapGpu::rest_revision`), so a body that changes or leaves leaves no texels. Game:
  `mw_environment_bevy::water_network` flattens each solved network on the worker (`NetworkRest::of`) and `arrive`
  puts it in `RestBodies` (`RestBodies::set`, priority 0). Tests: `sf_water` `the_flattened_network_samples_like_the_network`
  and `the_flattened_shapes_sample_like_the_query`; `sf_water_bevy` `rest_tests::the_rest_input_reads_the_network_like_the_cpu_and_dilates_one_texel`
  (solved channel, map readback = `Network::sample` within 5 mm on level, ground and flow; covered > 100, dilated > 10,
  default > 100) and `rest_tests::the_rest_input_reads_guide_bodies_like_the_query` (polygon + ribbon against
  `WorldspaceWater::sample`); `mw_exterior_bevy` `the_coast_labs_river_rests_from_the_lake_to_the_sea` asserts the
  resting river is in `RestBodies` with the query's level and current at mid river. Not built: `worldgen_water` does
  not put its guide bodies into `RestBodies` yet (no guide in `level-coast`); a ribbon's solved `FlowField` override
  is not flattened (point speed x direction only); `RestBodies` is app-global (no worldspace filter); rest texels
  are rewritten every frame rather than on dirty strips.
- **J5 [builder] network meshes off.** `water.network.draw` switch; RF-6 looks read the map. Test: with `map`, no network
  `WaterMeshSurface` is drawn (falls still are); shader link.
  **Built 2026-12-19:** `water.network.draw` choice `mesh` | `map` (default `map`, live; `mw_environment_bevy::water_network::DRAW`, in `TUNABLES`, registered by `WaterNetworksPlugin`; kit row `river-draw` on `level-coast`). `view` shows a network's own `WaterMeshSurface` tiles (`NetworkView(0)`) only on the `mesh` arm while `water.network.show` is `water`; the falls' sheets (`NetworkSheet`/`NetworkSpray`) stay with the water on both arms, false-colour views (`NetworkView(view>0)`) whenever asked, as before. The clipmap's fragment gets the new def `WATER_MAP_FLOW` (`material.rs::specialize_water` pushes it on the non-mesh path only): where the map owns the water (`ms.weight`), the current `ms.flow * ms.weight` from channel B drives the `WATER_CURRENT` heading ripples (`heading_ripples` along the two nearest of `water.flow6.x` directions, wind cascades taking over as the current calms, `weights *= sqrt(1 - share^2)`), the normal gain and the flow-speed foam (`water.flow3.x * smoothstep(flow2.z, flow2.w, speed)`); `ripples` (binding 116) is now bound under `WATER_RIBBON || WATER_CURRENT || WATER_MAP_FLOW`. The join fade on the map is the rest data itself: a river's flow speed (and the guide bodies' `river_ness`) fade to 0 over the mixing zone, so the heading share falls smoothly to the wind waves; no per-pixel dither is needed on the one surface, and a guide ribbon's `river_ness` is not flattened (guide bodies are not in `RestBodies` yet). Mirror plane from `mirror_plane`: `RestBody` carries `RestLevels { levels: Arc<WaterLevels>, origin }` (`RestBodies::set_levels`, no map revision bump; `water_network::arrive` hands the same `Arc` as the mesh tiles' so mesh and rest body count once); when the level map is live `drive` adds each rest body's levels to its `Sloping` candidates, shifted into render space (`add_rest_sloping`), and `params` gives the ocean `mirror.x = water.reflection.slip`; the fragment applies `mirror_share(ms.level - plane, distance, slip)` to the SSPR hit by `(1 - sea_share) * smoothstep(weight)` (held water only: the sea and the shore window, whose input writes S = 1, keep all of it). The map flow anchors its ripple pattern at the clipmap's Lagrangian point (render space; a floating-origin move shifts the ripple phase on map water until a world-anchored coordinate is passed). Tests: `mw_environment_bevy` `the_draw_switch_hides_the_network_meshes_on_the_map_arm_and_keeps_the_falls` (map arm hides the tile, shows the sheet; mesh arm shows the tile; false-colour view with map arm shows the painted mesh and hides the sheet), `sf_water_bevy` `shader_tests::map_flow_reads_the_river_look_from_the_water_level_map` (compiles with `WATER_MAP_FLOW` and with the map/clipmap defs, checks the linked map flow, heading ripples, foam and mirror terms; unchanged without the def), `water_shaders_compile` jobs with `WATER_MAP_FLOW`, `flow_tests` clipmap def assertion (`WATER_MAP_FLOW` + `REFRACTIVE_LAYER`), `rest::tests` (`set_levels` keeps the revision; rest bodies reach `Sloping` in render space under a moved origin), `coast-lab` kit row check. Not done: `worldgen_water` guide bodies still not in `RestBodies` (their ribbons' `river_ness` dither stays mesh-only until then); map flow's ripple pattern not anchored across a floating-origin move; no GPU look measurement.
- **J6 [builder] query and under water across joins.** Order as Design 5. Test: a swimmer path lake -> river -> window ->
  sea at 1 m/s: height steps < 1 cm, current steps < 5 cm/s, kind changes once; a floater crossing changes velocity
  < 0.2 m/s per step.
  **Built 2026-12-19:** `sf_water/src/query.rs`: `DrySpaces` trait (checked first at the 3D `WorldPos`, returns no water;
  the concrete closed-mesh storage is V1's) and `WorldspaceWater::set_dry_spaces`; `SimSurface` gains a default `weight`
  (1 inside the cut; `ShoreSurface` returns Swash's `domain_mask` `smoothstep(0.1, 3.0, e)` times its new `fade` field,
  set by the render world from `ShoreFrameOut::weight`); `sample` blends a weighted readback with the water outside
  (`body_sample`: the rest bodies, the bodies by priority, the sea) linearly on height, depth and velocity, the normal
  lerped and re-normalised, weight 0 releasing the point; weight 1 keeps the old fast path. `sf_shore_bevy/
  shaders/shore_level_map.wesl`: the window's `flow` (the solver's local axes) is turned to world XZ by the window's
  `axes` before it is written to channel B (the rest input writes world XZ; a turned window's map flow was rotated
  before). GPU test `sf_shore_bevy` `join_tests::the_query_and_the_underwater_views_cross_the_joins_and_match_the_map_readback`:
  a synthetic lake -> 12 m river network -> pinned 72 m window (held rim targets from the network) -> sea, 60 s of solver;
  a swimmer at 1 m/s, 60 Hz from the lake to the open sea (height steps < 1 cm, current steps < 5 cm/s, kind River ->
  Ocean once, the query equals the readback inside the window and the network/sea outside); a floater advected by the
  query current crosses the rim and reaches the sea with velocity steps < 0.2 m/s; a camera on the surface stays
  `MediumState::Split` with `Drive::Waterline`, a diver 0.25 m under stays `Under`/`Deep`, no cues after the first step;
  the shore input's map readback equals the CPU query within 5 mm on level and ground and 5 mm/s on flow (rotated
  window, 100+ wet window texels) and the sea default equals the sea body outside. Also `sf_water` tests
  `the_query_answers_dry_spaces_then_the_window_then_rest_bodies_then_bodies_then_sea` and
  `a_sim_surfaces_weight_blends_it_with_the_water_outside`; `sf_shore` `surface_tests::the_surface_weight_is_swashs_domain_mask_times_the_fade`.
  Not done: the map's *draw* still blends the shore input's weight with the analytic ocean, so in the 3 m rim band the
  rest body under the window is overwritten (the query blends with the rest body there; `docs/bugs.md` BG-328); `S` from
  `RimTargets::sea_share` is still not uploaded to the map input (it writes S = 1); the `worldgen_water` guide bodies
  stay out of `RestBodies`.
- **J7 [builder, after F1] foam across rims.** Test: upstream foam reaches 10 m inside the window at half its amount.
- **J8 [builder] panel, seam view, visual-check entry** for the whole build (`visual-checks/water.md`, "awaiting owner").

## Risks

- **Precision:** level in f32 relative to the sea level; a lake 2 km up keeps mm precision. Body index as float to 2^24.
- **Thin brooks far away** rely on terrain occlusion of the dilated raster; a brook on a ridge-top channel with low banks
  could show a wide sheet; J4 checks a crafted case.
- **Two solvers disagree** at a kind-2 rim (Manning vs Swash's friction): bounded in J3 (3 cm); hidden by the mask.
- **Scope of the water session:** M4, J4, J5 change `sf_water_bevy`'s draw; register in `.sessions/` before editing.
- **Memory:** 63 MB at High; Low halves texels.

## Owner decisions (player terms)

1. **Tides?** Should the sea rise and fall over the day, pushing salt water up river mouths? Default no.
2. **A visible plume?** Should a river's water stain the sea at its mouth in a drifting cloud, or blend by distance? Default
   by distance.
