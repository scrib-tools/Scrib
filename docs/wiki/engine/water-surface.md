# Water surface: plugin, ocean, clipmap, foam

## What it does

The water surface drawn by `WaterPlugin`: GPU FFT ocean, clipmap, debug views, carried foam and foam looks. Overview: [Terrain and water](terrain-and-water.md); level map: [Water level map](water-level-map.md).

## How it works

**Host** (`superfargoth/crates/sf_water_host_bevy/src/lib.rs`, both games): `add` = the query (`Water`) and the active worldspace's still pool (`Pools`),
no renderer needed; `add_step` = its fixed step, only for water that moves; `add_drawn::<Camera>` = `WaterPlugin`, the live tunables (`tunables.rs`), the
camera's medium, the cover feed, the sky's light. A game hands in its pools (level, look, extent), `HomeWorldspace`, `WaterOrigin`,
its sea (`add_sea`) and the wet mask of its shore (`add_shore`). The optics by region and the bed of streamed terrain are still the game's.

**Water**: `WaterPlugin` (`sf_water_bevy/src/lib.rs:280`). The host supplies `OceanSpectrum`, `WaterFrame`, `WaterLook`,
`WaterShoreInput`, `WaterRegionsInput`, `WaterQuality` and marks `WaterCamera`, `OceanSurface`, `WaterSurface`. GPU FFT
cascades share `h0` with the CPU twin (`sf_water/src/twin.rs`, `spectrum.rs`): waves are a pure function of seed, inputs,
time and absolute XZ. Surface is a camera-centred clipmap with a horizon skirt (`mesh.rs`); the water pass takes a colour
and depth snapshot of the opaque scene, draws in Bevy's transmissive pass (alpha 1, depth-write, no fog of its own; the
sky, aerial perspective, clouds and fog run after it by its depth, W-ORDER), then redraws motion vectors for DLSS/TAA
(`render.rs`, `lib.rs` `WaterCamera`). Snapshot and SSPR images are sized at the view's render resolution (DLSS's, reported by the render world: `MainPassReport`, `water.targets.render_resolution`, 2026-12-07). Local reflections: SSPR of the snapshot (`water_sspr.wesl`, `sspr_pass` in
`PassStage::Reflection` between snapshot and water; plane = nearest shown body below the camera, sliding between two, the sea only where it shows, `sf_water/src/sspr.rs`, [water bodies](water-bodies.md),
keyed by source height above the plane); the water draw swaps the environment-map specular for it where it hits
(`water_material.wesl` `sspr_sample`, `environment_specular`). `WaterReflections` (on, `wave_distortion` 0.6);
`WaterQuality::sspr_scale` Low off, Medium ½, High/Ultra full. Reflections are unfogged (fog is applied over the water after). `WaterQuery::sample`
(`query.rs:294`). **Mesh bodies** (`WaterMeshSurface { mesh, chop, look }`, `WATER_MESH` shader def): a host-supplied mesh (lake polygon at its level, sloped river ribbon; builders `sf_water::body_mesh`, spade CDT) drawn with the same material, flat (chop ripples only), Aabb-culled, counted by the visibility gate and SSPR plane (box mid height); rivers come from a guide's `water.json` and, on the original map, from `bevyrrowind/base/water/*.json` (`WaterInputs::with_rivers`); their current is solved from the bed (`sf_water::flow_field`, vertices and query alike, switch `water.guide.bed_flow`) and moves their own ripples (`flow_normals.rs`, `ripple_layer`, `water.flow.*`); joins: `water-river-flow.md` RF-6 (designed); no motion-vector redraw, underwater medium or shore foam for them yet. Shore: `ShoreField::bake` (`shore.rs`) runs on a thread at startup, not in the bake store
(`mw_environment_bevy/src/water.rs:172-182`), then attenuates swell and foam. At the shore the displacement settles but the
shading normal keeps the chop's wind wavelets at `ShoreSettings::normal_floor` (0.5; `shore_normal_scales`, W-SHORE). Where the
FFT swell fades, `sf_water::ShoreWaves` (`shore_waves.rs`; GPU `water_common.wesl` `shore_waves`, in the draw, the velocity redraw
and the CPU query) adds three Gerstner trains rolling in along the baked shoreward direction plus a beach swash, scaled by the
sea state (W-GERSTNER; the shore field is `Rgba16Float`: distance, openness, direction), shoaling over the local bed slope β = depth / shore distance baked from the adapter's depths (W-GERSTNER-DEPTH, `ShoreField::bed_slope`, `shore.rs`: a second `R16Float` texture, clamped 0.02-0.3, the 1:20 `beach_slope` where unknown).  The shore foam band follows the local breaking energy (`ShoreWave::breaking`, W-FOAM-GATE), so calm and enclosed water has none. The sea follows the weather's 10 m mean
wind (W-WIND, `sf_water/src/sea_wind.rs`): low-passed (30 s) and blended between two `h0` sets of one seed (6 s transitions, new
`h0` on a worker thread), the CPU twin and shore waves blended alike; the exterior copies `WindField` into `WaterWind`. Morrowind wiring:
`mw_environment_bevy/src/water.rs:141` (`add`: its numbers, optics by region and terrain `bed`; the sea itself is the host's `sf_water_host_bevy/src/sea.rs`: `add_sea` with fixed-tick `step_sea` before `step` and `spawn_ocean`, `add_shore` with the bake's thread; a level file's `sea`: `level.rs` `sea_of`); `mw_water` gives bodies (sea at 0,
interiors at `WHGT`), optics by region (`optics::*`), `SEA_FETCH_M` 20 km, shore settings. The live shore square
(Swash port, `sf_shore`) replaces the query inside its cut: a coarse `surface` mip (`shore.readback_texels`) is read
back each frame into `ShoreLevel` (`sf_shore::ShoreSurface`: height, depth, tilt normal, and from B1 the flow
velocity turned from the square's axes, in a buffer whose trailer carries the grid frame of the copy) and
`set_sim_surface` (`sf_water::SimSurface`) makes `WaterQuery::sample` answer from it first (dry sim cells no water,
velocity from the flow readback), wired in `sf_shore_host_bevy/src/lib.rs` (`sync_query_level`). Around the square the local swell (`sea_at`, Swash `seaSample.ts`:
`water_local_swell.wesl` on the GPU, `sf_water::local_swell` on the CPU) takes the FFT swell's and shore trains' place
over a 150 m ramp, weighted as their complement: `WaterParams::local_swell` on the clipmap draw (`surface_at`), motion
vectors (`local_swell_earlier`) and waterline grid, and `WorldspaceWater::set_local_swell` in `WaterQuery::sample`
(`WaterLocalSwell` resource published by `sf_shore_bevy::drive_shore`, removed with the square). Swash's own patch mesh
and its `SHORE` vertex path on our material were retired (2026-12-19, `shore-sim.md` R1); the square's level, foam and
flow are being rehosted as inputs of one water surface drawn by our clipmap (`water-seams.md`, M1-M4; the CPU layout
`sf_water::LevelMapLayout` — nested snapped toroidal levels, dirty strips after a move, footprint level — is built, M1).
Each still mesh body has a material of its own, uploaded and bound every frame: about 0.075 ms a frame each on a dev build (BG-542). A host that looks for its bodies must see parked ones too (`Allow<Disabled>`, BG-543).
**Debug views** (`water.show`, dev; panel "Show only"): each part of the light alone, the largest part, `normals`, `rings and wakes` (only the reactive slope, weak ones turned up, dark = not simulated).

**Carried foam** (FO-2, `water.foam.field`, on): the host hands the active worldspace's water over (`feed_cover`, `sf_water_host_bevy/src/lib.rs`); `sf_water_bevy/src/water_map.rs` keeps a map of it (level, depth, current, agitation)
under two camera-centred grids (0.25 m and 2 m texels, 512 px); `foam_field.rs` + `foam_field_pass.rs` run `water_foam_field.wesl` after the waves; `water_material.wesl` `carried_at` reads the result. Extra sources: `WaterFoamSources`, refilled every frame.
**Whitecaps** (`water.whitecaps`, framework default on, off in the game's base mod until WA-47 passes; BG-325): the fold (Jacobian) of the *summed* cascades, not of each alone, is found after the FFT by `water_whitecaps.wesl` (`sf_water_bevy/src/whitecaps.rs`, GPU span `water_whitecaps`; CPU twin `sf_water/src/whitecaps.rs`) into one image read by the material (binding 133) and by `water_foam_field.wesl` (binding 6); tunables `water.whitecaps.threshold` 0.71, `.gain` 16, `.decay_s` 2.5, `water.choppiness` 0.8. Off = no pass, no read, whitecap 0. Bound in `mw_environment_bevy/src/water.rs` `bind_whitecaps`. Test scene `level-open-sea` (deep sea, no shore).

**Waves far out** (`water.sea_far_waves`, framework default on, off in the game's base mod until WA-47 passes; BG-325): the displacement and last frame's have mips (`water_mips.wesl`), and `water_common.wesl` `displacement_level` reads the one whose texel is half the vertex spacing (`d / 48`), so a cascade stays until its coarsest mip is finer than that. Off = level 0 alone, no extra mips, each cascade gone at 10 to 16 of its shortest waves: flat at 500 m. Both end at `ClipmapSettings::displacement_range` (900 m). `sf_water_bevy/src/far_waves.rs`, test `far_waves_gpu_tests.rs`.

**Light through the crests** (`water.crest_light`, framework default on, off in the game's base mod until looked at; BG-325): `water_material.wesl` adds the brightest directional light, seen through a pinched crest, in the water's scattering colour (`water_crest_light.wesl`, after Crest), with shadow and cloud shadow, under the foam. Off = wave tops up to 40 % brighter by height in metres. `sf_water_bevy/src/crest_light.rs`, test `crest_light_gpu_tests.rs`.

**Long swell** (`water.sea_long_swell`, framework default on, off in the game's base mod until WA-47 passes; BG-325): the first tile is 512 m instead of 256 m (`Cascades::long`; the shorter tiles and their noise stay) and the sea stops growing at `Hs = 0.21 U²/g` (`SpectrumParams::developed`, `DEVELOPED_FETCH`). Off = 256 m and the bare JONSWAP, which gives a breeze too high a sea. `sf_water_bevy/src/long_swell.rs` `follow` writes it into `OceanSpectrum`; a host's own tiles stay. The CPU twin's grid doubles with the tile (`Cascades::twin_resolution`). The fetch is the host's (`water.sea_fetch_m` in the game).

**Around a shore square** (framework default on, off in the game's base mod until looked at with WA-43; BG-325): over the 150 m ramp `water_common.wesl` `local_swell_shares` gives (the square's swell, the open sea) by power with `water.sea_even_join`, else by height (they partly cancel, -30 % half way); CPU twin `LocalSwell::shares`, read by the water query. `water.sea_outer_surf` (0 = none): waves too high for the depth (`sea_breaking`, both sides) make the shore trains' bore foam (`outer_surf`), in the material and the carried foam. `sf_water_bevy/src/sea_join.rs`, test `sf_shore/src/sea_join_tests.rs`.

**Foam look** (`water.foam.style`: `cut` = FO-1's picture cut, the default; `rayengine` = FO-3, failed the owner's look WA-42 2026-12-18, kept as a choice): RayEngine fee796c ported (`water_foam.wesl` `re_*`, twins `sf_water/src/rayengine_foam.rs`): the amount (a share s) becomes RayEngine's s/(1-s), covers bubble walls + lace (`re_foam_cover`), past 1 a whitewater roll (`water.foam.whitewater_m`, slope from pixel derivatives, no vertex rise); drawn opaque in `water.foam.color`, `water.foam.cover_roughness`; falls tear and whiten by it too (`water_fall.wesl`).

## Switches and counters


`--water on|scaffold|off` (`mw_environment_bevy/src/water.rs:46`; scaffold is a flat plane, `exterior.rs:881`), `--water-wind`;
`--off waterssr` (environment map only), `--off shorenormals` (flat normal at the shore, the old look), `--off shorewaves` (no Gerstner shore waves or swash), `--off seawind` (the fixed 7 m/s sea breeze; `--water-wind` pins any speed), `--off shoredepth` (the shore waves over the uniform 1:20 slope proxy), `--off terrain` and `--off far` perf parts (`mw_game_core/src/perf.rs:127`). `TerrainSettings` `upload_budget`, `max_loads`, `splat_range`, `raise_m`, `hex_tiling`.
`water.quality` (`low|medium|high|ultra`, T5a): the FFT tier, live (`water::bind_quality`; `WaterQuality` re-sizes the wave
images, `sf_water_bevy/src/lib.rs:529`); the quality level writes it at `Preset`. `water.cascades` (live) overrides the tier's cascade
count (`WaterCascades::count`; 0 = the tier's own): 4 on Medium adds the 4 m tile's small ripples and moves the caustics to it (BG-523).

