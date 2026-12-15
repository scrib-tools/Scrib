# Terrain and water

## What it does

Terrain: baked canonical heightfield tiles, streamed into GPU clipmaps and drawn as CDLOD patches (one shared grid mesh,
batched indirect draws), plus a far shadow map and CPU height queries. Water: a GPU FFT ocean with a CPU twin
(`WaterQuery`) shared by rendering, buoyancy, swimming and sound, plus lakes and interior pools at their own level.
Crates: `sf_terrain`, `sf_terrain_bevy`, `sf_water`, `sf_water_bevy`; Morrowind facts in `mw_water`.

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
(ISPC Fast), normal X/Y BC5, AO + roughness BC5, full chains, `LayerArrays` FORMAT 3 (`product.rs`); edge = the host's
max (`mw_bake` `LAYER_ARRAY_SIZE` 2048) capped at the largest source (`LayerInfo::source_edge`); `terrain.layers` v4.
Load: `BakedTerrain::layers_capped` copies only the levels `TerrainSettings::layer_cap` keeps (preset cap + 1 GiB
budget, `DEFAULT_LAYER_BUDGET`); log `terrain layers: N x S², X MiB (L levels)`; no BC on the device = error + flat layers.

**Terrain runtime** (`sf_terrain_bevy/src/lib.rs`): `TerrainPlugin` `:230`; `TerrainWorld` (`:150`) streams tiles from the
store on the async pool around the `TerrainCamera` (`:146`), feeds `TerrainHeightsMap` (CPU queries, `sf_terrain/src/query.rs`).
Clipmaps: 10 levels of 512² `R32Float` heights, 3 splat levels, 10 macro levels, toroidal strip updates under
`TerrainSettings::upload_budget` (`:73`; fill in `sf_terrain/src/clipmap.rs:155,194,259`). `cdlod::select` (`cdlod.rs:144`)
picks patches per frame; the vertex shader morphs (from `terrain.cdlod.morph_start` 0.85 of each range, live; floor 0.78 = Strugar's crack-free bound on level ground, `CdlodSettings::crack_free_morph_start`) and displaces. Shading (WG-LOD): normals, curvature and the cliff rock weight read the finest height level resident around the camera, never the mesh LOD (`common.wesl` `shade_levels`: Chebyshev cover 234 texels per level, cross-fade over the outer `terrain.shade.blend_texels` 48, Losasso & Hoppe 2004), so a LOD switch changes no shading; `set terrain.shade.decoupled off` = the old coupling. Patch transforms are relative to the floating origin
(`TerrainOrigin`). `TerrainMaterial`: `material.rs:20`. Height edits: `edits.rs`.

**Tile providers** (2026-11-19): `TerrainWorld { tiles: Arc<dyn TerrainTiles> }` (`sf_terrain/src/provider.rs`); the bake
store (`BakedTerrain`) is one provider (CPU fill, unchanged), `sf_worldgen::tiles::GuideTiles` another (generated worlds,
`view world:<guide dir>`): it hands the runtime a WGSL height function + data (`GpuField`), so clipmap strips fill on the
GPU (`sf_terrain_bevy/src/gpu_fill.rs`, `sf_worldgen/src/tiles.wgsl`), CDLOD bounds come from `block_bounds` without
evaluating heights, and a CPU twin (2 threads, `terrain.twin.*`) feeds `TerrainHeightsMap` near the camera. `--off
gputerrain` = CPU tiles for every level. A world folder may carry `filter.toml` (`tiles::world_filter`, only the
`steep_fade*` values, LF-2b): the gully amplitude fades out on base slopes 40-50 deg (no dents in rock faces); without
the file it is off, so `x10s` fills bit for bit as before. A guide folder may also carry `water.json` (lakes + rivers from scrib-worldgen `worldgen-water`, Magna Urbis water chain; reader `sf_worldgen::water`), spawned by `mw_environment_bevy::worldgen_water` as `WaterMeshSurface`s (switch `water.guide.bodies`) and, since FL-5a, added to the exterior's CPU `WaterQuery` by `guide_bodies` (`worldgen_water.rs:304`, called at `water.rs:265`): a lake is a `Polygon` body at its level (priority 20), a river `Ribbon` bodies of at most `water.query.ribbon_chunk` (64) points sharing their seam point (priority 30, ocean 0), with the mesh bake's speeds, so a sample in a river returns its sloped level and its flow velocity (844 ns per river sample on x10s-b2w, 2296 ns unchunked). River joins (FL-4): `worldgen_water::resolved` (`worldgen_water.rs:307`) runs `sf_water::joins::resolve` (`joins.rs:195`) once at start, and the query bodies and the mesh bake share its splines: a river end in a lake, at the sea or on the river it joins (snapped within `water.join.snap_max_m`) gets `river_ness` 1 to 0 over `water.join.mix_widths` widths of its run inside the receiver's water, and its point speeds scale with it. `river_mesh` writes the value per vertex (`body_mesh.rs:468`), the game puts it on the ribbon as `ATTRIBUTE_WATER_RIVERNESS` (`sf_water_bevy/src/mesh.rs:29`, `worldgen_water.rs:494`; shader def `WATER_RIVERNESS`, `material.rs:232`), and the water draw discards the ribbon where `1 - water.join.fade * (1 - river_ness)` is at or under Bevy's interleaved gradient noise (`water_material.wesl:254-262`; a new pattern each frame only under `TEMPORAL_JITTER`), so the receiver's own mesh under it shows: the draw is opaque and writes depth, nothing blends by alpha. `water.join.fade` (live, default 1; 0 = the ribbon ends hard) is the A/B arm of scene `river-join-ab`. In a lake the fade follows the course, not the record: where a river ends at the lake's edge and another starts within its half width of that point (a `lake_link`), the fade-out runs on along the second, and the fade-in toward the outlet starts on the piece before the river that leaves the lake; between the two zones a piece in a lake has `river_ness` 0 and draws nothing (22 of the 23 river mouths into a lake of x10hs-b2w are carried on this way: `worldgen-water` writes a `lake_link` through its basin lakes too, as Magna Urbis does through its own; the last one fades fully on its own run). Also `roads.json` (`worldgen-roads`; reader + draped ribbon chunks `sf_worldgen::roads`), spawned by `mw_exterior_bevy::worldgen_roads` with a road LTEX texture, plus any road network a loaded mod carries under `worldgen/roads/*.json` (a town's streets, `worldgen-town --streets`) (`--off roads`, `worldgen.road_depth_bias`, `worldgen.road_opacity`). The flora pass (`mw_worldgen::flora`, scatter v2 since WG-E2i.3: the source's flora base records are the models of `bevyrrowind/worldgen/scatter_species.toml`'s rows, or a guide folder's own copy; canopy intensity comes from the file's `[classes]` stems/ha per biome class, `sf_worldgen::scatter::CanopyTargets`, its `m` and `g` from the bake's class census and calibration, `sf_worldgen::scatter_calib`, written to `<guide>/scatter/calibration.toml`: since WG-E2o.f on a hash-ordered sample of each class's tiles, no rescale, then joint checks at every class's kept `g`; since WG-E2o.h that sample is a pilot of at least `scatter.calib_tiles_min` tiles, each converged class's sample then sized from its ratio-estimator CV to `calib_z` SE within `calib_tol`, at most `calib_tiles_max`; since WG-E2o.c a class's optional `size_max_m` truncates the canopy size law of candidates drawn in it, set for taiga and temperate rainforest 13 m, temperate forest 18 m) reads the guide's `climate/` product (`flora::product_fields`; without it the pass logs the `scrib-worldgen climate` command to run and places nothing) and `water.json`, and keeps out of the road ribbons plus `clearing.road_m` (6 m) and out of the footprints of judged sites (`sites.valid.json`, else `sites.json`) plus their `clearing_m` (`flora::guide_clearings`, `sf_worldgen::sites::clearings`, WG-V1b), besides the stamps and the guide towns, as forced clearings of the stand mosaic. Since WG-E3f.4 the rock layer runs first (`flora::rocks`: talus, outcrops and field stones on the guide's `geology/` product, else each region's largest `geology.toml` unit; the source's rock models are pack-model entries of the units and of their regime overrides, the field-stone prior comes from the source's rock density; since RG-9k each unit's classes and field-stone density change per weathering regime, the climate class at the clump's parent mapped by the file's `[rock_regimes]`); rocks are budget group 0, and a kept rock takes its mesh and pose at load: a pack model is placed (extra group `rocks`, at its learned origin offset), a library rock (since RG-P5a) joins as extra group `rocks library` (`flora::rocks::library_placements` over the bake's `rockgen.library` products, which the app reads unless `--off rocklibrary`), indexed with its variant's bounds (`WorldgenContent::models`) and drawn by `sf_rockgen_bevy::RockSpawner`, registered for `ROCK_LIBRARY` at startup (`mw_exterior_bevy::worldgen`, materials from `bevyrrowind/worldgen/rock_textures.toml`); no collision yet (RG-P5b). At load the pass reads the guide's `scatter/` product (the kept set before the budget, WG-E2j) when its inputs hash (`flora::product_inputs`: guide, fields, learned rows, prior, towns, clearings, `flora::PRODUCT_FILES`) matches; otherwise it runs the passes and writes it (`flora::scatter_cached`). The budget and pose stay at load, and the summary line says `product read` / `written` / `rebuilt`. Since WG-E2p every kept instance within `scatter.full_radius_m` (1000 m; `--set scatter.full_radius_m=<m>`, 0 = off) of the start position (the eye) is placed whatever the budget, and the rest share one remainder `max(0, budget - inside)` (`sf_worldgen::scatter::budget_cut_focus`), logged as `worldgen flora: full radius ...`; a scaffold until BW-3's per-ring instance source. Since WG-E2q, before the radius and the budget, each `scatter.tile_m` (256 m) tile keeps at most `scatter.canopy_stems_per_ha_max` (400/ha, `--set`, not in the product hash) canopy instances, the lowest budget ranks (`sf_worldgen::scatter::budget_cut_load`); lower layers are not capped.

**Far shadow map** (`far_map.rs`): `far_shadow_map` (`sf_terrain/src/shadow.rs`, march 40 steps, reach 6000 m) over
`FAR_MAP_SIZE` 384 texels, computed on the async pool and uploaded as a texture; far proxies and impostors read it (one
fetch), the terrain marches the clipmap itself. `update_far_map` runs before `update_terrain` (`lib.rs:256-258`).

**Water**: `WaterPlugin` (`sf_water_bevy/src/lib.rs:280`). The host supplies `OceanSpectrum`, `WaterFrame`, `WaterLook`,
`WaterShoreInput`, `WaterRegionsInput`, `WaterQuality` and marks `WaterCamera`, `OceanSurface`, `WaterSurface`. GPU FFT
cascades share `h0` with the CPU twin (`sf_water/src/twin.rs`, `spectrum.rs`): waves are a pure function of seed, inputs,
time and absolute XZ. Surface is a camera-centred clipmap with a horizon skirt (`mesh.rs`); the water pass takes a colour
and depth snapshot of the opaque scene, draws in Bevy's transmissive pass (alpha 1, depth-write, no fog of its own; the
sky, aerial perspective, clouds and fog run after it by its depth, W-ORDER), then redraws motion vectors for DLSS/TAA
(`render.rs`, `lib.rs` `WaterCamera`). Snapshot and SSPR images are sized at the view's render resolution (DLSS's, reported by the render world: `MainPassReport`, `water.targets.render_resolution`, 2026-12-07). Local reflections: SSPR of the snapshot (`water_sspr.wesl`, `sspr_pass` in
`PassStage::Reflection` between snapshot and water; plane = nearest shown body below the camera, `sf_water/src/sspr.rs`,
keyed by source height above the plane); the water draw swaps the environment-map specular for it where it hits
(`water_material.wesl` `sspr_sample`, `environment_specular`). `WaterReflections` (on, `wave_distortion` 0.6);
`WaterQuality::sspr_scale` Low off, Medium ½, High/Ultra full. Reflections are unfogged (fog is applied over the water after). `WaterQuery::sample`
(`query.rs:294`). **Mesh bodies** (`WaterMeshSurface { mesh, chop, look }`, `WATER_MESH` shader def): a host-supplied mesh (lake polygon at its level, sloped river ribbon; builders `sf_water::body_mesh`, spade CDT) drawn with the same material, flat (chop ripples only), Aabb-culled, counted by the visibility gate and SSPR plane (box mid height); `ATTRIBUTE_WATER_FLOW` carried, not yet shaded; no motion-vector redraw, underwater medium or shore foam for them yet. Shore: `ShoreField::bake` (`shore.rs`) runs on a thread at startup, not in the bake store
(`mw_environment_bevy/src/water.rs:172-182`), then attenuates swell and foam. At the shore the displacement settles but the
shading normal keeps the chop's wind wavelets at `ShoreSettings::normal_floor` (0.5; `shore_normal_scales`, W-SHORE). Where the
FFT swell fades, `sf_water::ShoreWaves` (`shore_waves.rs`; GPU `water_common.wesl` `shore_waves`, in the draw, the velocity redraw
and the CPU query) adds three Gerstner trains rolling in along the baked shoreward direction plus a beach swash, scaled by the
sea state (W-GERSTNER; the shore field is `Rgba16Float`: distance, openness, direction), shoaling over the local bed slope β = depth / shore distance baked from the adapter's depths (W-GERSTNER-DEPTH, `ShoreField::bed_slope`, `shore.rs`: a second `R16Float` texture, clamped 0.02-0.3, the 1:20 `beach_slope` where unknown).  The shore foam band follows the local breaking energy (`ShoreWave::breaking`, W-FOAM-GATE), so calm and enclosed water has none. The sea follows the weather's 10 m mean
wind (W-WIND, `sf_water/src/sea_wind.rs`): low-passed (30 s) and blended between two `h0` sets of one seed (6 s transitions, new
`h0` on a worker thread), the CPU twin and shore waves blended alike; the exterior copies `WindField` into `WaterWind`. Morrowind wiring:
`mw_environment_bevy/src/water.rs:141` (`add`; fixed-tick `step`, `bed`, `pools`, `sync`); `mw_water` gives bodies (sea at 0,
interiors at `WHGT`), optics by region (`optics::*`), `SEA_FETCH_M` 20 km, shore settings.

**Swimming (FL-5c, 2026-11-26):** `mw_environment_bevy/src/swim.rs`, `FixedUpdate` in `ControllerSystems::Drive`
after the water's `step`: every awake `Mover` not in `Fly` (NPCs, creatures; system `swim`) and every
`sf_action_bevy::ActionBody` not in `Fly` (the player; system `swim_bodies`, before `ActionSystems::Move`, logs
`swim: body ... starts / stops swimming` only on entering or leaving the water, `swim.rs` `transition`) asks `WaterQuery::immersion` for its capsule in the active
worldspace, the pure rule `sf_water::swim::medium` decides (`swim.enter_fraction`, `swim.exit_fraction` hysteresis), and the
system writes `MoverMode::Swim { surface }` or back to `Ground`, and `Locomotion::current` (the sample's horizontal
velocity x `swim.current.gain`, x `swim.current.wade_gain` x submerged share when wading, capped at
`swim.current.max_mps`; zero when dry). The mover adds the current to its displacement before the sweep, so banks stop
the drift and the intent stays relative to the water. Wading (WD-1, swimming.md "Wading"): the systems also write
`Locomotion::water_drag` = `sf_water` `Medium::drag` (`1 - wade_factor(f)`, f = submerged share: 1 up to
`swim.wade.start` 0.1, smoothstep down to `swim.wade.min_factor` 0.5 at `swim.enter_fraction`; 0 dry, swimming or
flying), and the mover keeps `1 - water_drag` of a walker's intended horizontal speed (`mover.rs`, after
`motion.goals`; not on a water floor, not swimming or traversing; the current and root-motion windows unscaled). One rule for every body in the query: sea, flooded interiors (IP-1, IP-2), lab levels with `water` (WL-1, as a flooded interior), guide lakes
and rivers. Morrowind's `fSwimHeightScale` (0.9) sets `swim.enter_fraction` at the `Mod` layer at start (`water.rs`
`WaterInputs::build`); a swimmer floats at 0.75 of its height (`MoverParams::swim_depth`), above the 0.6 exit; one
below that top with no vertical intent floats up to it at `move.swim.rise_mps` (`MoverParams::swim_rise`, SW-2), never past it. Strokes move at `move.swim.speed_scale` 0.5 of the land gait (`MoverParams::swim_speed_scale`, OpenMW `fSwimRunBase`, SW-3; the rise and the current unscaled), times `1 + 0.01 x` the running Swift Swim magnitude (`mw_environment_bevy/src/swim.rs` `swift_swim`, SW-12; a magnitude stat of the game's effect table, EF-W). `Fly`
movers (pure-swimmer creature scaffold, noclip) are skipped. Water Walking (WW-1, WW-2): a non-flying body with a running
`WaterWalking` effect gets `Locomotion::water_floor` (`sf_water::swim::walk_floor`, none deeper than `(enter_fraction + 1)` x
its height) each tick in `swim`/`swim_bodies`; the mover stands it on the surface as one more ground hit and lifts a swimmer
or wader there when the way up is clear; a `Ground` body within `step_up` of its floor never swims; effect gone = floor
gone, it falls in. The action layer senses the swim (`Sense::swim`, filled by
`sf_action_bevy` from `MoverMode::Swim`, none while traversing): `Phase::Swimming` runs base rule `loco.swim`, never
`air.fall` or a coyote jump; water entry ends `air.jump` (touchdown edge, no landing band); a Jump press in water
latches for swim-state rules; Sneak held there is no sneak gait (SW-4). Stamina (SW-13): plain strokes are free; Sprint + stick is `Mode::FreeRun` in water too, so the sprint stroke drains by the land sprint rule (`sf_combat` `vitals`, near a hostile) and winded ends it; breath never reads stamina. Steering (`sf_action` `step.rs` `swim_intent`,
SW-5): Jump held rises and Sneak held dives at `move.swim.vertical_ratio` x the run forward speed, stick or not; once the
feet are `move.swim.pitch_below_m` under the top, the stroke along the view follows the view pitch (flat at the top).
A sneak set to toggle is parked while the player swims (`mw_player_bevy/src/swim_keys.rs`, SW-5b): it clears on entry,
Ctrl dives only while held, and the toggle returns on land once the key is up. The player's animation graph gets
`swimming` from `MoverMode::Swim` (`mw_player_bevy/src/avatar.rs` feed, SW-6), which selects its swim states.
Jump (or Up) with forward at a quay whose lip is 0.72-1.25 capsule heights over the swimmer's feet (just under the
waterline to ~0.9 m above it) starts `traverse.swim.climb_out` (`sf_action/src/traversal_rules.ron`, SW-10): the high
mantle's clip warped onto the top; the water rule turns the body to `Ground` as the warp lifts it out.
Breath (`sf_water/src/breath.rs` rule, SW-7; `mw_environment_bevy/src/breath.rs` system, SW-8): a submerged player or
NPC body (never a creature) holds `swim.breath.hold_s`, then loses `swim.breath.damage_per_s` health every tick at 0
(a `StatCommand` before `StatSystems::Apply`), refills over `swim.breath.refill_s` out of the water; a `Breath`
component (`mw_game_core/src/breath.rs`, seconds left + hold) exists only while submerged or refilling, and the HUD
(`mw_player_bevy/src/hud.rs`, SW-9) shows a `breath` bar after the vitals while it holds less than a full breath; `fHoldBreathTime`, `fSuffocationDamage`, `fSwimHeightScale` set
the Mod layer. Water breathing is the running `WaterBreathing` magnitude on the sheet (a magnitude stat in `mw_effects`
since EF-W). Not built: strokes (ROADMAP 3.6); the bar is teal, OpenMW's drowning colour (owner check WA-18, `scene wa-seyda-swim`). Guide rivers are wade-deep: their surface lies ~0.6 m above uncarved 18 m ground (no bed
yet), so swimming happens in the sea, lakes and pools.

**Floating (buoyancy BY-6, `mw_environment_bevy/src/float.rs`; spec `superfargoth/docs/specs/buoyancy.md`).** The
game runs `sf_buoyancy_bevy::BuoyancyPlugin<Water>` after the water step. Every dynamic body that wakes in a worldspace
the CPU query has water for (the exterior and every interior with a water level, IP-1) gets a `Floater`: items at the adapter's
density from the record weight (`item_density`: weight x 0.5 kg over the body volume, weightless 400 kg/m3, never the
0.2-60 kg simulated clamp), other bodies (dev balls `V`) at mass over volume. Items that never woke stay where they were
placed, even under water. Corpses (BY-7, `attach_corpses`): a death ragdoll (`sf_ragdoll`, not Delirium's) gets one
`Floater` of all its bones at `mw.buoyancy.corpse_density` (1050 kg/m3, BY-7b: corpses sink and settle on the bed), gone with the ragdoll.
Drag uses the velocity a body moved at over the last step (rapier's post-step `linvel` carries ~g dt / 2 of phantom
sink at rest, which lifted dense bodies), and a floated body sinking faster than `buoyancy.wake_sink_speed_mps` stays
awake until it rests (BY-7b, `sf_buoyancy_bevy/src/tick.rs` `float`).
Switch `buoyancy.enabled`. A floating body going into the water writes one `sf_buoyancy_bevy::EnteredWater` (surface
point, downward speed, real mass; BY-8) for splash sound and VFX, none while it bobs; nothing reads it yet.
Cost (BY-9, release): 0.10 ms per tick at the full 256-pontoon budget (32 crates on a 12 m/s ocean), 136 us to
build a cooked hull's pontoons at attach.

## Bevy features used

`MaterialPlugin` for both materials, batched indirect draws and per-view culling for patches (see
[Render](../bevy/render-and-visibility.md)); terrain is drawn in the depth prepass and shadow cascades.

## Switches and counters

`--water on|scaffold|off` (`mw_environment_bevy/src/water.rs:46`; scaffold is a flat plane, `exterior.rs:881`), `--water-wind`;
`--off waterssr` (environment map only), `--off shorenormals` (flat normal at the shore, the old look), `--off shorewaves` (no Gerstner shore waves or swash), `--off seawind` (the fixed 7 m/s sea breeze; `--water-wind` pins any speed), `--off shoredepth` (the shore waves over the uniform 1:20 slope proxy), `--off terrain` and `--off far` perf parts (`mw_game_core/src/perf.rs:127`). `TerrainSettings` `upload_budget`, `max_loads`, `splat_range`, `raise_m`, `hex_tiling`.
- **Ground relief (2026-12-14, triangle size 2026-12-15):** the CDLOD detail levels (-1 down to -5, 0.25 m at 24 m to 1.6 cm at 1.5 m; each frame's finest from `terrain.detail.triangle_px` and the camera's clearance, `sf_terrain/src/cdlod.rs finest_detail_lod`; 3D distance draws LOD -4 only within 3 m, so ~11-21 px triangles reach the feet; the select gate's quantum scales with the finest LOD, `gate_quantum`) displace by the layers' height channel x per-layer amplitude (`common.wesl detail_displacement`). The bake now fills that channel from a layer's `_nh` alpha (`mw_bake/src/world/layer_maps.rs` `Convert::Height`, `sf_terrain/src/bake.rs` `LayerImage::with_height`), so SaintJ / West Gash ground has relief after a re-bake; vanilla ground stays flat. Amplitude is live: `sf.terrain.layer_shading` `displacement_m`, else `terrain.detail.displacement_m` (0.05 m), `terrain.detail.enabled` (`sf_terrain_bevy/src/lib.rs layer_displacement_m`); node bounds follow the live max. The material height blend also reads the new channel. Off by default (owner 2026-12-15: opt-in until benchmarked): `terrain.detail.enabled` turns it on live; off also drops the levels finer than 12.5 cm, so off costs what the terrain cost before.
- **Anti-tiling (WG-X7a, Mikkelsen 2022):** `surface.wesl` `hex_grid`/`hex_tap` breaks periodic layer tiling with a 1024 m-periodic simplex hex grid (floating-origin invariant via `sf_terrain::bake::quantize_tiling`), rotated derivatives (`textureSampleGrad`), inverse-rotated tangent normals `R(-theta)`, and contrast-pruned taps (`w > 0.002`) shared by Pass-1 `layer_height` and Pass-2 `sample_projection`. Live tunables: `terrain.hex_tiling` (default on), `terrain.hex_tiling.rot_strength` (1.0), `terrain.hex_tiling.contrast` (7.0), `terrain.hex_tiling.scale` (1.0), written to `P_HEX` (`params.rs:25`).
- **Object-terrain blending (2026-12-15, `terrain.blend.*`, on by default, look TR-BL1 passed):** statics at least `min_height_m` (0.5, the model's own unrotated height; a rule line `sf.terrain.blend_rule` overrides either way) take the ground's colour, roughness, AO and normal over `band_m` / `normal_band_m` above their base. Vendored patch "TB" gives the camera's view the terrain's own bindings (100-110, 113) and each static one flag bit (`sf_scene_bevy` `map_ranges`, `sf_world_bevy` `spawn_levels`); `sf_terrain_bevy` `blend.rs` + `shaders/blend.wesl` do the rest in the forward pass (no prepass, no deferred). `terrain.blend.enabled` off removes the view component (stock pipelines; the warm-up view look in `mw_exterior_bevy` `catalog_warm.rs` follows it). Scene `terrain-blend`. Spec terrain.md "Object-terrain blending" lists what is not built: weak-card limit guard, merged precombine buckets (`--off scene`), GPU cost, a device run with weather and sky.
- **Slope-driven cliff rock & crevices (WG-X7b):** `surface.wesl` `sample_layer_triplanar`, `cliff_strata_mod`, `terrain_curvature` height-blend a regionally tinted triplanar rock layer onto steep faces (near and far macro, with subtle horizontal strata banding) and darken concave crevices / brighten convex cliff lips (curvature at the fixed `terrain.cliff.curvature_scale_m` 2 m from four filtered normal taps, `surface.wesl` `curvature_fixed`, on the shading levels; `cliff_w` from the shading normal). Near splat/rock also multiplies `layer_edge_fade` (outer 24 texels of the coarsest layer clipmap), and `shade_levels`/`macro_albedo` cross-fade into the next coarser level near window borders so clipmap boundaries stay seamless. Live tunables: `terrain.cliff.enabled` (default on), `terrain.cliff.slope_start_deg` (28), `terrain.cliff.slope_full_deg` (45), `terrain.cliff.crevice_strength` (0.45), written to `P_CLIFF` (`params.rs:27`); host supplies `CliffShadingSettings::rock_layers` preference list (fallback: first `triplanar` layer).

**Selection gate (CW-2, on by default (owner 2026-11-17)):** `TerrainSettings::select_gate` skips CDLOD selection
and the patch diff (`sf_terrain_bevy/src/lib.rs:975`) while the camera stays within `terrain.select.move_m` (0.5 m, 3D,
`lib.rs:121`) of the last selection and its key (tile slots, edits, settings, debug, origin) is unchanged; distance only, so
turning never re-runs it. Crack-free because the shader's morph zones move the quantum closer (`params.rs:67`, test
`stale_selection_stays_crack_free_with_the_morph_slack`). On with `set select.gate on` (live; alias `BEVYRROWIND_SELECT_GATE=1`), `--off selectgate`
forces it off (`exterior.rs:284`).

`water.quality` (`low|medium|high|ultra`, T5a): the FFT tier, live (`water::bind_quality`; `WaterQuality` re-sizes the wave
images, `sf_water_bevy/src/lib.rs:529`); the quality level writes it at `Preset`.

**Every water and swim tunable is in the console (TUN-W):** `mw_environment_bevy::water::LANE_TUNABLES` lists the lane's
lists; each is in the app catalog (`bevyrrowind tunables --md`) and registered by the water setup (tests
`every_lane_tunable_is_registered_by_the_water_setup`, `the_catalog_lists_every_water_and_swim_tunable`). Live: breaker foam
`water.surf_foam.*` (into `WaterSurfFoam`), swim stroke `move.swim.vertical_ratio` / `pitch_below_m` (into every
`ActionCharacter`, `swim.rs` `swim_stroke`). Read at start (Restart): surf shape `water.surf.*`, `water.shore.foam_full_breaking`
(baked into the shore field, `water.rs` `shore_tunables`), lake/river mesh `water.lake.*` / `water.river.*`
(`worldgen_water::settings`).

**Water visibility gate (CW-10a, opt-in, built 2026-11-17, not measured):** without it the FFT, mips, snapshot, SSPR and
velocity run in every exterior frame (the velocity redraw tests the view's depth in hardware, read-only, since 2026-12-07: `water.velocity.depth_test`, on; its shader test still decides) (the clipmap is one `NoFrustumCulling` mesh to the 32 km skirt). `set water.gate.visible on`
(live both ways; `water.gate.margin_m` 16, `water.gate.idle_fft_s` 0.125; `sf_water_bevy/src/gate.rs`, bound in
`mw_environment_bevy/src/water.rs` `bind_gate`). Frustum term (CPU): per `WaterCamera`, boxes where water can be drawn (the shore
field's wet leaves, `sf_water::WetTiles`, plus the open sea around the field and the shown bodies, grown by the margin) culled by
the frustum planes and a view-pyramid SAT; none left: that camera's snapshot, SSPR, velocity are not queued and the FFT runs every
`idle_fft_s` with all cascades (foam stays current), re-entry runs every cascade and copies `prev_displacement` after the FFT (no
stale motion). Occlusion term (GPU, same frame, no readback): the boxes are drawn depth-only after the opaque pass in an occlusion
query (`water_gate.wesl`, `render.rs` `gate_probe`), resolved into the indirect arguments of the snapshot, SSPR and velocity
(zero when no sample passed). The camera inside a box (shore, swimming) skips the probe. Counters: `sf_water_bevy::gate_stats()`
(frustum closes, probes), GPU timer `water_gate`. On an island the frustum term rarely closes looking level (the sea is in every
direction): the occlusion term is the one that saves in streets and valleys; the FFT (~0.16 ms) is only frustum-gated.

## Known limits

Terrain layer arrays are RGBA8 at 256² (`mw_bake/src/world.rs` `LAYER_ARRAY_SIZE`): BC7/BC5 and size per preset are T6;
layer height for the height blend comes from the albedo's alpha only (a pack's `_nh` height isn't used). Far shadow map upload cost was a walk stutter source (see [perf ledger](../../ledger/perf.md); water history in the
[water ledger](../../ledger/water.md)). Caustics default to the one-plane mode (`water.caustics.depth_mode` = `mip`, 2026-12-15; `planes` stays a choice). Underwater: U1 camera medium built (`sf_water::medium`, `WaterMedium` per `WaterCamera`, cues; an interior with a water level is a still pool in the CPU query, IP-1); the U3 post fogs a camera fully under; U4a (`sf_water_bevy` `render.rs` `underwater_pass`) fogs a split camera below the waterline only: an R16Float grid of the near plane's height over the drawn waves (`water_waterline.wesl`, ocean) or a flat line (other bodies), a 1 px ramp; live switch `water.waterline` (part `waterline`). U4b: on a split view the fog stops where the ray leaves through the local surface plane, and a single-sample split view replaces the target (`post_process_write`, `underwater_replace`) fogging below-line pixels from the opaque snapshot (no air fog on a water path); MSAA, deep Under and camera sub-viewports keep the blend. U4c: a bright film `water.waterline.meniscus_px` (3 px) each side of the line (the light at the surface, tinted toward the albedo) on both paths; on the replace path, High/Ultra water only (`WaterQuality::waterline_refraction`), the 8 px strip above the line reads the live colour pulled away from it (magnified). U4d: the post follows `WaterMedium::drive`, not the CPU state: off only while the whole near plane is more than `band = crest_hs x Hs + shore amplitude + margin_m` above the CPU surface, deep (sky occluded) only that far below, else the waterline (Hs from the uploaded `h0` layers, `WaterWaveHeight`; other bodies: the margin). U2: a back face over an eye under it is the surface from below: Snell's window (`sf_water::underwater::snell`, n 1.333, exact Fresnel, TIR past 48.6°) shows the snapshot refracted where something is behind the surface, else the environment probe along the refracted ray, mixed by R with the medium's colour at infinity (the post's light, `WaterBelow`); foam stays, no SSPR; live switch `water.below` (part `waterbelow`). W-LENS: after surfacing the lens is wet (`sf_water::lens`, as long under as `full_after_s` = fully, a dip = `min_wet`, dries over `duration_s` 4 s; `WaterLens` per camera) and `water_lens.wesl` draws procedural drops (beads, running drops with bead trails, refracting + blurred) after TAA/DLSS, before bloom, masked above the line on a split view; nothing extracted while dry; live switch `water.lens` (part `lensdrops`). Caustics (U5b1): `sf_water_bevy` `caustics.rs` rasters the finest cascade's refracted grid once per frame after the FFT (Wallace area ratio, `water_caustics.wesl`) into the array image `WaterImages::caustics` (High/Ultra 4 planes x 256², Medium 2 x 128², Low a 1x1x1 stand-in of 1; key light above the horizon only); U5c: the water draw multiplies the refracted bed seen from above by `max(0, 1 + k(c - 1))` (`caustics_at` in `water_common.wesl`, k = strength x s_dir x look caustics x chop x CSM x cloud cookie x depth and view fades; slots `WaterCausticsSlots`); U5d: the underwater post multiplies the scene share of a bed pixel (opaque snapshot, nothing nearer) below the line by the same factor on the blend and replace paths (`CAUSTICS` variant, group 1 `caustics_below.rs`; CSM + cookie via `water_light.wesl`; d from the camera body's rest level); the host binds its tunables live (`bind_caustics`), live switch `water.caustics` (part `caustics`); U5-P (cost): a landing pass refracts each grid point once per frame into an `Rgba32Float` N² target that the raster reads (`water.caustics.land_once`, on; off = 18 refractions per cell and plane), and `water.caustics.every_plane` off (opt-in, WA-25) redraws half the planes a frame round robin. Shafts (U6b1): `sf_water_bevy` `shafts.rs` + `water_shafts.wesl` inject and integrate a 160x90x48 froxel volume (Ultra x64, none on Low/Medium) per view the post draws, key light only (CSM x cloud cookie x caustics x HG phase), air above the surface, a history only after a run on the previous frame; dispatched in `PassStage::Medium` before the post (`water_shafts`); U6c: the post (`SHAFTS`, both paths) takes the key light's in-scatter from the volume up to `far` plus an analytic remainder past it, the other lights and the ambient analytic (`sun - e_key`), phase from the body's `WaterLook::phase_g`; U6b2: the host binds its tunables live (`bind_shafts`), live switch `water.shafts` (part `watershafts`; `shafts` is the sky's). U3-T: every water term that reads a directional light (underwater sun, U2's `WaterBelow`, caustics `s_dir` and key, shafts `e_key`) goes through `caustics.rs` `light_pairs`, which multiplies in the light's `WaterLightTransmittance` (absent = 1); the host (`mw_environment_bevy` `water.rs` `add_light_transmittance`) makes it required on `SunLight`/`MoonLight` and writes `transmittance / tint` from `CurrentSky` on raster (the light is above the atmosphere there; Bevy's PBR applies it per pixel), 1 on the ray-traced path, so at a low sun the water's light is as dim and red as the scene's. WT (translucents, `water-translucents.md`): the medium extract also writes `sf_render_order_bevy::ViewMedium` (3 texels: sigma_t + mode, L_inf, level) for the first camera the post draws for (WHOLE deep, PLANE waterline, NONE otherwise), live switch `water.translucent_fog.enabled`; the framework translucents (far blended proxies and light sprites, precipitation, kick-up) and the NIF particles (`mw_assets` `ParticleExt`, binding 114, each with its blend mode) fog through it (`view_fog`: the water's fog where the ray runs in the water, else the froxel fog); NIF blended meshes from WT-6. Rivers, the rest of underwater and
wading are specced (`water.md`); check the code before assuming they are wired. SSPR only mirrors what is on screen
and opaque (no translucents, nothing off screen: the environment map fills in; the dynamic probe is specced, not built).

## Specs

`superfargoth/docs/specs/terrain.md` (Data model, Interfaces, Industry comparison), `water.md` (Ocean surface, Shoreline
and depth colour, Water pass, Rivers, Crate split), `bevyrrowind/docs/specs/water-adapter.md`, `world-adapter.md`.
