# Handoff: shore (lane menu)

Row `shore` of `NEXT.md`, branch `claude/after-shore`, from `main` 01880ee3e. No pull request, CI never ran on it.

## Built
- **BG-334, the stall when the square moves along the beach.** The CPU work of a move (strips, bed, rim, the sound's shore map) and of the square's first appearance (its whole setup) runs in a
  task beside the frame: `sf_shore_bevy/src/window_work.rs`, used by `drive_shore`. Before, all of it ran inside the frame. The square moves some frames later than it did.
- Switch `shore.window.background` (on; off = the old way). Compare on the laptop: `scene level-swash`, the square follows you, walk along the beach, console `ab shore.window.background false,true`, or set it
  by hand and watch the frame graph. The log line `shore: window move ...` says how long the work took and whether it was in the frame.

## Tested here
`sf_shore` 53; `sf_shore_bevy` by name: `window_work_tests` (a host that is held up never holds a frame; the same grid as with the work in the frame; work for a released window changes nothing), the moving window's
headless test, the audio bridge. The panel row "Prepare the square's moves beside the frame" on `level-swash` binds (`mw_exterior_bevy` `swash_lab_tests`). Clippy clean on both crates, all targets.

## Not tested, nobody has seen it
- No graphics card here: `walk_tests` and `the_moving_window_moves_the_gpu_grid_and_frees_it_on_release` print SKIPPED and count as passed. Run them on the laptop first:
  `test -p sf_shore_bevy --lib -- walk_tests the_moving_window --nocapture`.
- Not measured: whether a hitch is left. What a move still does in the frame: the render world stages the strips' bytes and copies the grids (`render.rs` `apply_strip_fill`), and the sound clones its map.

## Next, in order
1. **BG-559**, about 2 m into the sea the ground suddenly gets lighter: not diagnosed. Read so far: `terrain_sand.wesl` `sand_rippleFlavour` jumps from 0 to 0.51 where the ground is 6 cm over the sea, a step made on purpose
   (Swash), but at the waterline, not 2 m out. On `level-swash` 2 m out is about 0.22 m deep. Not read yet: `sand_look` and `sand_state_at` (`terrain_sand_fit.wesl`), `sand_moistAlbedo`, the shore's `evolve` under
   water, and how the water's material draws shallow water over its ground.
2. **BG-560**, spray barely visible: not begun (`sf_shore_bevy/src/spray.rs`, `shore_spray_*.wesl`, `shore.spray.*`).
3. BG-349, BG-350: not begun.

## Lines for the shared files
- `docs/bugs.md` BG-334: built 2026-12-24 on `claude/after-shore`, to be measured on the laptop.
- CHANGELOG: The simulated shore prepares its moves beside the frame (BG-334); switch `shore.window.background`.

A first build takes about 10 minutes here (`apt-get install libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`).
