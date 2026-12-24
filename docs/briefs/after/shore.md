# Handoff: shore (lane menu)

Row `shore` of `NEXT.md`, branch `claude/after-shore`, from `main` 01880ee3e. No pull request, CI never ran on it. Causes were read in the code; nobody has seen any of it on a graphics card.

## Built (compare all on `scene level-swash`, camera `surf`)
- **BG-334, the stall when the square moves.** The CPU work of a move and of the first setup runs in a task beside the frame (`sf_shore_bevy/src/window_work.rs`). Switch `shore.window.background` (on).
  Walk along the beach, console `ab shore.window.background false,true`; the log line `shore: window move ...` gives the time.
- **BG-559, lighter ground 2 m into the sea.** Sand is under water where the waves are, not from the still waterline on. Switch `terrain.sand_look.water_depth` (on; the sand look itself is off in the game). Costs 16 MB and 4
  texture reads per sand pixel in the square, not measured.
- **BG-560, spray barely visible.** Under an upscaler the drops were drawn too large and in the wrong place, and their light ignored exposure, atmosphere and sky (`render.rs` `spray_draw`, `spray_light`).
  Look at hours 10 and 20, DLSS on and off. New `shore.spray.amount` (1; 0 to 4), panel row "How much spray waves and rocks throw up".
- **BG-349, the river in the square reacts too strongly to who walks in it.** Ripples may lift only the sea; rivers show them by light. Inside the square the sea's mesh draws the river, so it was lifted
  too, by about 0.23 m round a wader (measured, 1.5 and 4 m/s). Now it is not, and its ripples go by the river's own level. Look: `scene level-coast`, wade up the river mouth across the square's edge; panel "Ripples raise the river in the
  square" (1 = as before; `water.reactive.held_lift`). `water.reactive` is still off in the game.

## Tested here
- BG-334, BG-559, BG-560 have their named tests, all passed, the GPU ones on a software card (`mesa-vulkan-drivers`; for the shore's the gate `gpu_tests::real_gpu` was lifted for the run, not committed).
  Clippy clean on `sf_shore`, `sf_shore_bevy`. BG-349: 19 tests of `sf_water_bevy`, 3 of `mw_environment_bevy`, the coast scene with its panel row;
  clippy clean on both crates.
- `walk_tests` and `the_moving_window_moves_the_gpu_grid_...` print SKIPPED without a graphics card and count as passed. First on the laptop: `test -p sf_shore_bevy --lib -- walk_tests the_moving_window spray_tests --nocapture`.
- Not measured: whether a hitch is left (a move still copies the grids in the render world, `apply_strip_fill`).

Merges clean with main 01880ee3e.

## Next, in order
1. BG-350 (the river darker and brown inside the square). Two leads, read only: (a) the bed: outside the square `sand_submerged` (`terrain_sand_far.wesl`) knows the still sea alone, so sand under a river
   that lies above sea level is drawn as damp beach, inside as soaked; it needs the river's level from the water level map. (b) the water's colour: the river's mesh takes its own `WaterMeshSurface.look`,
   the sea's mesh the sea's or the region's (`water_material.wesl` `look_at`). Tell them apart with `terrain.sand_look.style=off`.
2. BG-560, if spray is still too little: Swash gives the upscaler motion and a "reactive" value per drop (`SprayOut.motion`), our pass does not, so TAA or DLSS may wipe thin drops. `shore.wind` does not follow the weather.
3. Not ported from Swash's sand: the sun's direction and lost light under water (`water_light`).

## Lines for the shared files
- `docs/bugs.md`: BG-349 built 2026-12-24, waits for the owner's look on `level-coast`; BG-334 built 2026-12-24, to be measured on the laptop; BG-559, BG-560 built 2026-12-24, wait for the owner's look on `level-swash` (all on `claude/after-shore`).
- CHANGELOG: The simulated shore prepares its moves beside the frame (BG-334); switch `shore.window.background`.
- CHANGELOG: Sand counts as under water where the waves are (BG-559); switch `terrain.sand_look.water_depth`.
- CHANGELOG: The shore's spray is drawn in the right place under an upscaler, lit with the camera's exposure and the sky (BG-560); `shore.spray.amount`.
- CHANGELOG: A river inside the shore square reacts to waders as it does outside (BG-349); `water.reactive.held_lift`.
- `docs/tunables-index.md` is to be regenerated.

A first build takes 10 to 12 minutes here (`apt-get update`, then `apt-get install libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`).
