# Handoff: shore (lane menu)

Row `shore` of `NEXT.md`, branch `claude/after-shore`, from `main` 01880ee3e. No pull request, CI never ran on it.

## Built
- **BG-334, the stall when the square moves along the beach.** The CPU work of a move (strips, bed, rim, the sound's shore map) and of the square's first appearance (its whole setup) runs in a
  task beside the frame: `sf_shore_bevy/src/window_work.rs`, used by `drive_shore`. Before, all of it ran inside the frame. The square moves some frames later than it did.
- Switch `shore.window.background` (on; off = the old way). Compare on the laptop: `scene level-swash`, the square follows you, walk along the beach, console `ab shore.window.background false,true`, or set it
  by hand and watch the frame graph. The log line `shore: window move ...` says how long the work took and whether it was in the frame.

- **BG-559, the ground gets lighter about 2 m into the sea.** Cause (read in our shaders against Swash 339d120, not seen in a picture): the sand took "under water" from the still sea's level, Swash
  from the waves' own depth. Under a wave that ran up, the sand kept the film of a drained beach (20 % darker, mirroring the sky) and lost it in a line along the still waterline. Now the depth of the simulated water
  reaches the ground, and the strip between beach ripples and sea ripples is washed smooth, as in Swash.
  Switch `terrain.sand_look.water_depth` (on). Compare: `scene level-swash`, camera `surf`, panel row "Sand is under water where the waves are". The sand look itself stays off in the game.
  Costs one texture channel (16 MB) and 4 texture reads per sand pixel in the square; not measured.

## Tested here
`sf_shore` 53; `sf_shore_bevy` by name: `window_work_tests` (a host that is held up never holds a frame; the same grid as with the work in the frame; work for a released window changes nothing), the moving window's
headless test, the audio bridge. The panel row "Prepare the square's moves beside the frame" on `level-swash` binds (`mw_exterior_bevy` `swash_lab_tests`). Clippy clean on both crates, all targets.
BG-559: `sand_is_under_water_...` (runs on any adapter) and `the_ground_window_publishes_...` (the published depth against the solver's surface; needs a graphics card, seen green here on a software one with the
gate in `gpu_tests::real_gpu` lifted for one run: `apt-get install mesa-vulkan-drivers`), the terrain's shaders link, clippy clean. The panel row binds (`swash_lab_tests`).
Merges clean with main 01880ee3e.

## Not tested, nobody has seen it
- No graphics card here: `walk_tests` and `the_moving_window_moves_the_gpu_grid_and_frees_it_on_release` print SKIPPED and count as passed. Run them on the laptop first:
  `test -p sf_shore_bevy --lib -- walk_tests the_moving_window --nocapture`.
- Not measured: whether a hitch is left. What a move still does in the frame: the render world stages the strips' bytes and copies the grids (`render.rs` `apply_strip_fill`), and the sound clones its map.

## Next, in order
1. **BG-560**, spray barely visible: not begun (`sf_shore_bevy/src/spray.rs`, `shore_spray_*.wesl`, `shore.spray.*`).
2. BG-349. BG-350 (the river darker inside the square): look again with `terrain.sand_look.water_depth` on; a river above the sea's level drew the drained beach's film under it too. Not checked.
3. Not ported from Swash's sand: the sun's direction and lost light under water (`water_light`).

## Lines for the shared files
- `docs/bugs.md` BG-334: built 2026-12-24 on `claude/after-shore`, to be measured on the laptop.
- `docs/bugs.md` BG-559: built 2026-12-24 on `claude/after-shore`, waits for the owner's look on `level-swash`.
- CHANGELOG: Sand counts as under water where the waves are, not from the still waterline on (BG-559); switch `terrain.sand_look.water_depth`.
- CHANGELOG: The simulated shore prepares its moves beside the frame (BG-334); switch `shore.window.background`.

A first build takes about 10 minutes here (`apt-get install libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`).
