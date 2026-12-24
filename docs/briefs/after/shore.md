# Handoff: shore (lane menu)

Row `shore` of `NEXT.md`, branch `claude/after-shore`, from `main` 01880ee3e. No pull request, CI never ran on it. Causes were read in the code; nobody has seen any of it on a graphics card.

## Built (compare all on `scene level-swash`, camera `surf`)
- **BG-334, the stall when the square moves.** The CPU work of a move and of the first setup runs in a task beside the frame (`sf_shore_bevy/src/window_work.rs`). Switch `shore.window.background` (on).
  Walk along the beach, console `ab shore.window.background false,true`; the log line `shore: window move ...` gives the time.
- **BG-559, lighter ground 2 m into the sea.** Sand is under water where the waves are, not from the still waterline on. Switch `terrain.sand_look.water_depth` (on; the sand look itself is off in the game). Costs 16 MB and 4
  texture reads per sand pixel in the square, not measured.
- **BG-560, spray barely visible.** With an upscaler on (DLSS) the drops were drawn over the whole target, while the picture fills only a corner of it: too large and in the wrong place. And their light ignored the camera's
  exposure, the atmosphere and the sky. Repaired in `render.rs` `spray_draw`, `spray_light`, and `spray.rs` `encode_draw`. By the numbers the sun's part gets brighter below EV100 13 (dusk, night) and about half as bright at 14
  (noon), so look at hours 10 and 20, DLSS on and off. New `shore.spray.amount` (1; 0 to 4), panel row "How much spray waves and rocks throw up".

## Tested here
- BG-334: `window_work_tests`, the moving window's headless test, the audio bridge. BG-559: `sand_is_under_water_...`, `the_ground_window_publishes_...`. BG-560: all five `spray_tests`; the picture test fails without the
  repair. The GPU ones ran on a software card, with the gate in `gpu_tests::real_gpu` lifted for the run (not committed; `apt-get install mesa-vulkan-drivers`).
- `sf_shore` 53 of 53; clippy clean on `sf_shore` and `sf_shore_bevy`, all targets; the panel rows of `level-swash` bind (`mw_exterior_bevy` `swash_lab_tests`).
- `walk_tests` and `the_moving_window_moves_the_gpu_grid_...` print SKIPPED without a graphics card and count as passed. First on the laptop: `test -p sf_shore_bevy --lib -- walk_tests the_moving_window spray_tests --nocapture`.
- Not measured: whether a hitch is left (a move still copies the grids in the render world, `apply_strip_fill`).

Merges clean with main 01880ee3e.

## Next, in order
1. BG-349. BG-350 (the river darker inside the square): look again with `terrain.sand_look.water_depth` on, it may be gone. Not checked.
2. BG-560, if spray is still too little: Swash gives the upscaler motion and a "reactive" value per drop (`SprayOut.motion`), our pass does not, so TAA or DLSS may wipe thin drops. `shore.wind` does not follow the weather.
3. Not ported from Swash's sand: the sun's direction and lost light under water (`water_light`).

## Lines for the shared files
- `docs/bugs.md`: BG-334 built 2026-12-24, to be measured on the laptop; BG-559, BG-560 built 2026-12-24, wait for the owner's look on `level-swash` (all on `claude/after-shore`).
- CHANGELOG: The simulated shore prepares its moves beside the frame (BG-334); switch `shore.window.background`.
- CHANGELOG: Sand counts as under water where the waves are (BG-559); switch `terrain.sand_look.water_depth`.
- CHANGELOG: The shore's spray is drawn in the right place under an upscaler, lit with the camera's exposure and the sky (BG-560); `shore.spray.amount`.
- `docs/tunables-index.md` is to be regenerated.

A first build takes 10 to 12 minutes here (`apt-get update`, then `apt-get install libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`).
