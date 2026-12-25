# Handoff: shore (lane menu)

Row `shore` of `NEXT.md`, branch `claude/after-shore`, from `main` 01880ee3e. No pull request, CI never ran on it. Causes were read in the code; nobody has seen any of it on a graphics card.

**For the owner's afternoon.** `scene level-swash`, camera `surf`: panel rows of the shore; look for no stall as you walk along the beach, no light band 2 m into the sea, spray one can see. `scene level-coast`,
camera `mouth`: panel "The river keeps its own colour in the square"; look for one colour of the river across the square's edge.

**Way home (2026-12-25, 10:15 Bangkok):** `claude/after-hosts` and `claude/ui` 787caf65b are merged in, no conflict. Goes into `claude/after` as soon as that exists: merge it in, run the tests named below, push the
head to `claude/after`. Tried against the others: no conflict with arrows, people-host, setup, upscaler, splashes, lamps; with `water-host` only `mw_environment_bevy/src/water.rs` is this branch's.

## Built (BG-334, 559, 560: `scene level-swash`, camera `surf`; BG-349, 350: `scene level-coast`, camera `mouth`)
- **BG-334, stall when the square moves.** Its CPU work runs beside the frame (`sf_shore_bevy/src/window_work.rs`). Switch `shore.window.background` (on). Walk the beach, console `ab shore.window.background false,true`; log `shore: window move ...`.
- **BG-559, lighter ground 2 m into the sea.** Sand is under water where the waves are. Switch `terrain.sand_look.water_depth` (on; the sand look is off in the game). 16 MB and 4 texture reads per sand pixel in the square, not measured.
- **BG-560, spray barely visible.** Under an upscaler drops were misplaced; their light ignored exposure, atmosphere and sky (`render.rs` `spray_draw`, `spray_light`). Hours 10 and 20, DLSS on and off. `shore.spray.amount` (1; 0 to 4).
- **BG-349, the river in the square reacts too strongly.** Ripples no longer lift it there. Wade up the mouth across the edge; `water.reactive.held_lift` (1 = as before). `water.reactive` is off in the game.
- **BG-350, the river brown in the square: the water's half.** The sea's mesh draws it there and used the sea's colour; now it takes the look of the river's own mesh, mixed into the sea's over the mouth (`held_look`,
  `look_with_held`). Switch `water.join.look` (on), panel "The river keeps its own colour in the square". One river at a time, the nearest to the square. Refraction strength and the fog of an eye under water stay the sea's.

## Tested here
- BG-334, 559, 560: their named tests, the GPU ones on a software card (for the shore's the gate `gpu_tests::real_gpu` was lifted for the run, not committed); clippy clean. BG-349: 19 tests of `sf_water_bevy`, 3 of `mw_environment_bevy`, the coast scene.
- BG-350: `sf_water_bevy` `mesh_body_tests shader_tests flow_tests` (57 passed), no picture rendered. The switch's bind test (`mw_environment_bevy`) and the coast scene with its panel row (7) pass; clippy clean on `sf_water_bevy`, `mw_environment_bevy`.
- `walk_tests` and `the_moving_window_moves_the_gpu_grid_...` print SKIPPED without a graphics card and count as passed. First on the laptop: `test -p sf_shore_bevy --lib -- walk_tests the_moving_window spray_tests --nocapture`.
- Not measured: whether a hitch is left (`apply_strip_fill` still copies the grids in the render world).

## Next, in order
1. BG-350, the bed's half: outside the square `sand_submerged` (`terrain_sand_far.wesl`) knows the still sea alone, so sand under a river above sea level is drawn as damp beach, inside as soaked (darker). It needs the river's
   level: the water level map (`sf_water_bevy::level_map`, channel A) given to the terrain material. Only with `terrain.sand_look.style` on.
2. BG-560, if spray is still too little: our pass gives the upscaler no motion or "reactive" value per drop (Swash does, `SprayOut.motion`). `shore.wind` does not follow the weather.
3. Not ported from Swash's sand: the sun's direction and lost light under water (`water_light`).

## Lines for the shared files
- `docs/bugs.md`, built 2026-12-24 on `claude/after-shore`: BG-334 (to be measured on the laptop), BG-559, BG-560, BG-349, BG-350 (water; bed open) wait for the owner's look.
- CHANGELOG, one line each: the shore's moves prepared beside the frame (BG-334); sand under water where the waves are (BG-559); spray in place and lit (BG-560); a river in the square reacts to waders (BG-349) and is coloured (BG-350) as outside.
- `docs/tunables-index.md` is to be regenerated.

A first build takes 10 to 12 minutes here (`apt-get install libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`; for GPU tests `mesa-vulkan-drivers`).
