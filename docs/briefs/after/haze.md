# After version 1: heat haze (row `haze`, lane screens; branch `claude/after-haze`)

State 2026-12-25: **HH-1 and HH-2a are built, off.** The game has the haze, its records and a test scene; the fires of the world have none yet
(HH-2b). CI never ran on this branch; nobody has seen it; no milliseconds. Spec and slices: `superfargoth/docs/specs/heat-haze.md`. As built:
`docs/wiki/engine/heat-haze.md`.

## What works
- `sf_heat`, `sf_heat_bevy` (HH-1): records `sf.heat.source`, the choice of what is drawn, six `heat.*` tunables, one pass `heat_haze`.
- The game (HH-2a): `GameHeatPlugin` (`mw_fx_bevy/src/heat.rs`) fills the library from the records, again on a live edit. Records
  `campfire`, `torch`, `lava` in `bevyrrowind/base/records/heat.ron`, all numbers guesses. `sf_heat` is in the tunables catalog.
- Level word `heat: [(source, at, yaw, size, area)]` (`sf_level/src/heat.rs`, `mw_exterior_bevy/src/level/heat.rs`).

## Tests (Linux)
- HH-2a: `cargo test -p sf_level --lib` 34 passed; `-p mw_fx_bevy --lib` 9; `-p mw_exterior_bevy --lib level::heat::` 4; `-p mw_mods --lib record` 7;
  `-p mw_devtools_bevy --lib perf::tunables` 9. Clippy on the six touched crates, the censuses and wiki refs clean. `owner_brief --lint` names nine
  scenes, this one not among them. Not run: `cargo hakari` and `cargo deny` (not installed; four manifests name workspace crates more).
- HH-1, on 2026-12-24: `-p sf_heat -p sf_heat_bevy --lib` 9 and 7 passed; the five drawn tests with `mesa-vulkan-drivers`:
  `cargo test -p sf_heat_bevy --lib -- --ignored --test-threads=1 app_tests`. Not run again since; nothing they test changed.

## Try it
`bevyrrowind scene level-heat-haze`: noon, haze on by the scene's flags. Cameras `plumes`, `post`, `slab`; Insert opens the panel: on / off,
strength, speed. Visual check HAZE-1 (`bevyrrowind/docs/visual-checks/rendering.md`), awaiting owner. In the game: console `set heat.enabled true`
shows nothing, since nothing in the world is hot yet.

## Nobody has seen
The scene, the haze on a real card, behind a real upscaler, or through the game's own camera (only that MSAA, a sub-viewport and an orthographic
camera give none is tested). Whether the numbers in `heat.ron` look right.

## Next: HH-2b, the fires of the world (not begun; looked up)
1. **A record per light**, `mw.light.heat`, its id the light's record id, its value a source and a size, in `mw_world` beside `item_surfaces.rs` (the
   pattern), registered twice in `mw_mods/src/lib.rs` beside `sf_heat::register_kinds`. No row: no haze, so a candle has none.
2. **Names the repo proves:** the `sf.interact.landmark` rows of `bevyrrowind/base/records/mannerisms.ron` are "the lights that are a fire one can
   stand at" (`light_pitfire00`, `light_logpile`, `light_fire`, `furn_de_firepit_f`, ...). `light_tikitorch00` resolves on the install
   (`level/water_lab/tests.rs`), its FIRE flag is unproven. Braziers appear in docs as model names only. How high the light sits in a fire's
   model is unproven, so `from_m` is a guess.
3. **Where:** `NifSpawner::spawn_light` (`mw_exterior_bevy/src/exterior.rs`) makes the light; it moves to the model's flame node by itself and has
   the right render layers. Put a mark on it there when `info.fire` (light id, placement scale); an observer on the mark, in `mw_fx_bevy/src/heat.rs`, adds
   the `HeatSource`, and the `RecordsChanged` reload goes over the marks again. So nothing runs per frame while the haze is off.
4. **A light that is out:** `mw_interaction_bevy/src/light.rs` `apply` sets the light entity to `Visibility::Hidden`, and a hidden source has no haze.
   Test it with that system. Lights that are off by default have no light entity at all.
5. **Held torches** are made elsewhere (`mw_actors_bevy/src/held.rs`), with the light pushed away from the flame: leave them out until asked.
6. **A ring of more equal fires than `heat.max_sources` (8)** fades out as a whole, since each fades against the first one left out. The cure looks small:
   `choose` keeps, per camera, how much of each source (by its `seed`) is there; those that are in count a little more in the ranking; one
   that drops out fades over time and one that waits starts only when a place is free, so there are never more than the list holds. A source
   that no list had left out is there at once, as today. The fade time and the bonus are tunables. First a test of the ring that fails.

Then HH-3 (hot ground from sun, cloud, wetness; `HotGround.height_m` counts in `GlobalTransform` space: write it again when the floating origin moves)
and HH-4 (the sample).

## Known limits
- The ring of equal fires above. From a level eye the near side of a plume covers a few pixels below the flame's tip. No lean in the wind. No haze
  with MSAA, a sub-viewport or an orthographic camera.

## Decided by the agents, owner to confirm
A plume is worked out along the look in metres and ends softly; one pass over the picture, no buffer of offsets; no sheet, since the owner asked for
this look and it changes no play. The scene has no flames: boxes mark what is hot, so that only the haze is judged.

## Lines for the coordinator
- ROADMAP: heat haze `[~]`, HH-1 and HH-2a built, off, HAZE-1 awaiting owner; HH-2b next. CHANGELOG: heat haze in the game, off (`heat.enabled`); level
  `level-heat-haze`.
