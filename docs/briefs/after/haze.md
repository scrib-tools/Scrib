# After version 1: heat haze (row `haze`, lane screens; branch `claude/after-haze`)

State 2026-12-25: **HH-1, HH-2a and the fires of HH-2b are built, off.** The game has the haze, its records, a test scene and the fires of the world.
CI never ran on this branch; nobody has seen it; no milliseconds. Spec and slices: `superfargoth/docs/specs/heat-haze.md`. As built:
`docs/wiki/engine/heat-haze.md`.

## What works
- `sf_heat`, `sf_heat_bevy` (HH-1): records `sf.heat.source`, the choice of what is drawn, six `heat.*` tunables, one pass `heat_haze`.
- The game (HH-2a): `GameHeatPlugin` (`mw_fx_bevy/src/heat.rs`) fills the library from the records, again on a live edit. Records
  `campfire`, `torch`, `lava` in `bevyrrowind/base/records/heat.ron`, all numbers guesses. `sf_heat` is in the tunables catalog.
- The fires of the world (HH-2b): rows of `mw.light.heat` in `heat.ron` (the 22 lights of `sf.interact.landmark` that are a fire), a mark `FireLight` on the
  light at spawn, an observer that adds the `HeatSource`. Put out: none; lit again: there. A saved file counts for fires that already burn.
- Level word `heat: [(source, at, yaw, size, area)]` (`sf_level/src/heat.rs`, `mw_exterior_bevy/src/level/heat.rs`).

## Tests (Linux)
- HH-2b fires: `cargo test -p mw_fx_bevy --lib` 13 passed; `-p mw_mods --lib heat` 1; `-p mw_exterior_bevy --lib fire_heat_tests` 2.
- HH-2a: `-p sf_level --lib` 34 passed; `-p mw_exterior_bevy --lib level::heat::` 4; `-p mw_devtools_bevy --lib
  perf::tunables` 9. Never run: `cargo hakari`, `cargo deny` (not installed; five manifests name workspace crates more).
- HH-1, on 2026-12-24: `-p sf_heat -p sf_heat_bevy --lib` 9 and 7 passed; the five drawn tests with `mesa-vulkan-drivers`:
  `cargo test -p sf_heat_bevy --lib -- --ignored --test-threads=1 app_tests`. Not run again since; nothing they test changed.

## Try it
`bevyrrowind scene level-heat-haze`: noon, haze on by the scene's flags. Cameras `plumes`, `post`, `slab`; Insert opens the panel: on / off,
strength, speed. Visual check HAZE-1 (`bevyrrowind/docs/visual-checks/rendering.md`), awaiting owner. In the game: console `set heat.enabled true`
beside a fire pit or a log pile; put it out and light it. More haze: a row in `bevyrrowind/base/records/heat.ron`, saved while a dev build runs.

## Nobody has seen
The scene, the haze on a real card, behind a real upscaler, or through the game's own camera (only that MSAA, a sub-viewport and an orthographic
camera give none is tested). Whether the numbers in `heat.ron` look right. No fire of the
real game: that the 22 names carry the FIRE flag there, and where in the model the light sits (`from_m` counts from the light), are unproven.

## Next: the ring of equal fires (point 6 of HH-2b)
More equal fires than `heat.max_sources` (8) fade out as a whole, since each fades against the first one left out. In work: the
choice remembers, per camera, how much of each source is there.

Then HH-3 (hot ground from sun, cloud, wetness; `HotGround.height_m` counts in `GlobalTransform` space: write it again when the floating origin moves)
and HH-4 (the sample).

## Known limits
- The ring of equal fires above. Held torches have none. From a level eye the near side of a plume covers a few pixels below the flame's tip. No lean in the wind. No haze
  with MSAA, a sub-viewport or an orthographic camera.

## Decided by the agents, owner to confirm
A plume is worked out along the look in metres and ends softly; one pass over the picture, no buffer of offsets; no sheet, since the owner asked for
this look and it changes no play. The scene has no flames: boxes mark what is hot, so that only the haze is judged.

## Lines for the coordinator
- ROADMAP: heat haze `[~]`, HH-1, HH-2a and the fires of HH-2b built, off, HAZE-1 awaiting owner. CHANGELOG: heat haze in the game, off (`heat.enabled`); level
  `level-heat-haze`.
