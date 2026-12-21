# River / shore-square seam at the `level-coast` mouth: diagnosis (2026-12-20, read-only)

No cargo, no launch. [F] = fact read in code, [S] = suspicion still to measure. Branch fix/swash-port at 7f2b4188.

## 1. Who draws each pixel

The square draws no water surface of its own [F]. `sf_shore_bevy` spawns no mesh. It feeds the water level map
(`sf_shore_bevy/src/shaders/shore_level_map.wesl:118-157`) and the Swash foam look, which only the ocean clipmap gets
(`sf_water_bevy/src/lib.rs:1662-1665`, `shore_frame.w` = cells only `if ocean`).

| Where | Map channel A.w (mesh share) | River mesh | Clipmap |
|---|---|---|---|
| Outside the square, on the river | 1, from `rest_level_map.wesl:270` | keeps (`water_material.wesl:713`) | discards (`:787`) |
| Under the banks (dilated texels) | 0 | discards | draws the body's level, hidden under the terrain |
| Inside the square, where mask k > 0 (more than 0.1 m from the edge) | 0, from `shore_level_map.wesl:152,156` on every level | discards | draws `mix(ocean, map, weight)` |

The tests in the draw path:
- Clipmap. `covered_by_finer` (`water_material.wesl:698`) and bounds (`:701`) run on rings. The land test
  (`sh.x < -2 && weight <= 0`, `:784`) and the film test (`:794-803`, depth under about 1.2 to 4.5 mm,
  `water_thin_film.wesl:10-20`) read the map at the pixel's footprint level. The owner test (`:787`) reads
  `map_owner`. The film dither runs at `:1346-1356`.
- River mesh. The owner test (`:713`). The network mesh has no `WATER_RIVERNESS` (`water_network.rs:357-360`
  adds only `ATTRIBUTE_WATER_FLOW`).
- Velocity redraw. Ring test and depth test only (`water_velocity.wesl:71-82`).

Resolution [F]:
- `map_owner` reads the finest map level that holds the point, bilinear (`water_common.wesl:816-825`).
- The live map is 512 texels with a 0.05 m finest texel and 10 levels, centred on the eye (`sf_water/src/level_map.rs:12-32`).
  The finest level therefore covers 25.6 m, and each level doubles that.
- The square's edge lies 40 to 80 m from the eye, where texels are 0.2 to 0.4 m. Across one such texel the pixels are
  dithered between the mesh and the clipmap.
- The clipmap's vertices read the map at their ring spacing (`map_sample`).

Both draws read the same function with the same dither (`water_material.wesl:708-712`), so the geometry has one owner
per pixel wherever the two surfaces stand at the same height [F].

## 2. Where the levels and the looks disagree

Levels at the cut [F]. All three come from the same rest solve:
- The mesh: `network.mesh`.
- The rest body texels: `sample_from`.
- The held rim: `ShoreHeldWater.at` = `network_sample`, per half-cell block, bilinear (`mw_exterior_bevy/src/level/shore.rs:112-118`,
  `sf_shore/src/rim.rs:161`).

The compose writes `mix(held, sim, k)` with `k = smoothstep(0.1, 3.0, e)` (`shore_level_map.wesl:74-77,150`). So at the
cut the map holds the network's level. The step there should be the interpolation error (under 1 cm on a flat reach
[S]). The 0.47 m staircase was fixed in 02194025 (owner: "smoother, no black squares").

The sim [F]:
- Held rim cells relax toward the river's level and current over a 12 m sponge (`shore_water.wesl:357-363`,
  `shore.join.river_rim` 12 m).
- Past 3 m from the edge the map holds the sim's own water at weight 1.
- Past 12 m the sim is free.

Whether it carries the river's depth there has not been measured [S]. Three things can thin it: the Manning friction
differs from the rest solve's, the sand sim moves the channel's sand, and the entering strips reset to the sea level.
Where its depth falls under about 4.5 mm, the clipmap discards the water (`:801`) and the mesh is already discarded:
the bed shows with no water on it.

The look changes at the owner line even with equal levels [F]. The two owners shade with different inputs:

| Input | River mesh (outside) | Clipmap (inside the square) |
|---|---|---|
| Sea share S | 1 (map weight 0, `:805`) | k over held water, 1 elsewhere (`shore_level_map.wesl:153,157`): sea waves and FFT chop on the river |
| Designed river-to-sea S gradient | none | `RimTargets::sea_share` is used only in a test (`level/shore.rs:662`). Spec `water-seams.md:205`: "still not uploaded" |
| Flow ripples (`WATER_CURRENT`) | yes, from the mesh's flow attribute | none: map-path ripples (M3) not ported (handoff of 61086bb4) |
| Thin film | none (`map_shape.x` = 0 on meshes, `lib.rs:1675-1678`) | yes (`:794-803`, `:1346`) |
| Swash foam look | none | yes (sim foam) |
| Bed under the water | content texture, or the far state | sand sim state, wet (`terrain_sand.wesl:688`), the "wet square" of WA-44 |

The dark brown channel inside the square is the sim's water over the wet sand-sim bed, drawn without ripples. The green
strip outside is the mesh over the far sand [S: inferred from these inputs, not measured].

## 3. Why the earlier fixes did not reach the live game

- 793abfa8 proved its skirt on the J6 map, finest 0.5625 m = 72/128 (`join_tests.rs:380-384`). The live map is
  0.05 m. Its own handoff says the twin "does not reproduce red". Slice A removed those skirts.
- 61086bb4 (one owner) has no draw test at game sizes. `join_tests.rs:372-374`: "its twin at the game's sizes with the
  rest body in the map is still to write".
- 02194025 probes the solver state (held cells beside a wet bed, walls), not the draw.
- No test compares the look inputs (S, ripples, film, bed wetness) across the cut. The owner's complaint now sits there.
- Follow vs pinned: `shore.window.follow` defaults to false (`sf_shore/src/tunables.rs:108`). The owner ran with the panel
  switch on, so the rim targets come from `grid_rim` + `with_held` (`sf_shore_bevy/src/render.rs:93-99,1140`).
  The pinned path uses `rim_targets_of` instead. The tests cover the follow-on rim (02194025), not its draw.

## 4. Recommended fix (one surface, one owner, no new discards or skirts)

The owner rule is right. What breaks the seam is that **the two owners shade the same water with different inputs**,
and that the sim's river depth inside the square has never been checked. Slice "J5-look":

1. **Probe first (engineer, GPU, game sizes).** Set up the real `coast-lab` network, the map at 512 x 0.05 m x 10, the
   High clipmap (0.03125 m, 10 rings), 1536 cells over 72 m, follow on, the square across the river, 60 s of sim.
   - Lines across the edge every 1 cm.
   - Count the pixels with 0 or 2 owners where the river is at least 2 cm deep.
   - Count the level jumps over 1 cm.
   - Measure the jumps in S, flow, foam and film cover.
   - Compare the sim's depth with the network's at 6, 12 and 24 m inside.

   Tells: depth well under the network's means the sim does not keep the river. S jumping from 0 to 1 within 3 m means
   the look inputs differ.
2. **Make S continuous.** Upload `RimTargets::sea_share` (already built, `rim.rs`) as a texture of the compose. Write S
   from it instead of `k` / `1.0` (`shore_level_map.wesl:153,157`). S then stays 0 on the river and ramps to 1 toward
   the sea over `shore.join.reach_widths` x river width, as J2/J3 specify.
3. **Ripples on the map path (M3).** The clipmap reads `WATER_CURRENT`-style ripples from the map's flow (B.xy). The
   river then has ripples on both sides of the cut.
4. **Bed.** Outside the square the sand look must mark the river bed wet from the map's held water. This is the sand-look
   lane (WA-44, BG-329); hand it to that agent, not this slice.
5. If the probe says the sim drains the river: the sponge or the strip reset must keep the held water inside. That is a
   solver slice.

Files: `shore_level_map.wesl`, `sf_shore_bevy/src/level_map.rs` (binding), `water_material.wesl` / `water_common.wesl`
(map ripples), and a new test in `sf_shore_bevy/src/join_tests.rs`.

**Industry (read this run).** UE5 Water draws every body (rivers, lakes, the ocean) on one quadtree mesh with one base
material, one instance per body. Rivers have no waves. A "River to Ocean Transition" material instance on the river
conforms the look where the two meet, and its colours are matched by hand
(https://dev.epicgames.com/documentation/en-us/unreal-engine/water-meshing-system-and-surface-rendering-in-unreal-engine;
API https://dev.epicgames.com/documentation/unreal-engine/API/Plugins/Water/UWaterBodyRiverComponent). The blend zone's
parameters were not found in the docs. Our point 2 plays the role of that transition, and point 3 is the shared base
material.

**Owner decision only if points 2 and 3 fail the look.** In player terms: "Near the sea, should the river be drawn by the
same water as the beach (one look that turns smoothly into sea water at the mouth, losing its own river ripples until
they are ported), rather than by its own river water up to the square's edge?" That is the `water.network.draw` = `map`
arm, already built.

Open: the guide bodies (worldgen ribbons) are not rest bodies; a lake wholly inside the square; BG-348 (bank dip).
