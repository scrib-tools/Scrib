# Water host: a level's water, drawn and felt, is made by the engine

Row `water-host` of `NEXT.md`, lane `answers`. Branch `claude/after-water-host`; all of it is in `claude/after`.
CI never ran on it. Nobody has seen the picture of either game with it.

## Built: slice 1, still water (`superfargoth/crates/sf_water_host_bevy`)
- `add`: the query (`Water`) and the active worldspace's pool, without a renderer. `add_step`: the fixed step, only for water that moves. `add_drawn::<Camera>`: the renderer, its
  live tunables, sight under water, the cover feed, the sky's light. Moved out of `mw_environment_bevy/src/water.rs`; that `add` keeps its signature, old paths are re-exports.
- A game hands in pools (level, look, extent), `HomeWorldspace` (the place meant while none is active; was a method of `SwimWater`), `SeaPlace`, `WaterOrigin` (its floating origin).
- The sample opens the game's `water-lab.ron` unchanged: swum in, drawn, a benchmark can name it. Its blue plane and `sample.water.opacity` are gone, so its own pool looks different.
- Left out there and said so: `weather`, the bubbles, the torch.

**To try it:** `cargo run -p sf_sample -- bevyrrowind/base/levels/water-lab.ron` and `cargo run -p sf_sample pool`; in the game the scene `water-lab`, a flooded interior and the sea: nothing should differ.
1. Is the pool drawn to its edges, from above and from below? 2. Does the picture under water change as you dive?

## Built: slices 2 and 3, the sea and its shore (`src/sea.rs`, `src/level.rs`, 25 December)
- `add_sea(Sea, wind)`: spectrum, twin, wind and the ocean's surface, one seed for what is seen and felt. `add_shore(mask, settings, optics)`: the bake on its thread; the closure is the game's
  hook for its optics by area. `tunables::bind_shore`, `bind_sea_wind`. `level::sea_of`, `LandBed`: a level file's `sea`, its land's wet mask and bed.
- The game's `add` keeps its spectrum and bodies (`MwWaterSource`), seed, optics, quality tier, and `bed` (streamed terrain; the host does not depend on `sf_terrain_bevy`).
- One difference: the system that waits for the bake is gone once it is in, or never there without a shore.
- The sample opens the game's `beach-lab` unchanged: swell, bed, shore. Its simulated `shore` square and its weather are left out and said so.

**To try it:** `cargo run -p sf_sample -- bevyrrowind/base/levels/beach-lab.ron`, and `open-sea.ron`; in the game `level-beach-lab`, `level-open-sea` and any coast: nothing should differ.
1. Does the sample's sea calm down toward the beach? 2. Is the game's coast as before, swamp water in enclosed places included?

**Tests (Linux):** `sf_water_host_bevy` 5, `sf_sample` `it` 139, `mw_environment_bevy` 129, `mw_exterior_bevy` `level::` and `quality_presets::` 299, `mw_devtools_bevy` 127: none fails.
The app compiles; its seven `reach` tests did not run (they need the install). Clippy clean on the first four; censuses, tunables catalog and wiki refs too. Not run: the rest of `mw_exterior_bevy`, the ignored tests (they need the install), `cargo hakari`, `cargo deny`, a window.
No test swims in the sample's sea.

## Built: slice 4, the simulated shore (new crate `sf_shore_host_bevy`, 25 December)
- `add(app, level, worldspace)`: the pinned square or the moving window of a level file, its live switches, its rim, its surface and swell in the water query. The game adds the surf's sound and says when
  its river network rests (`RiversRest`). `sf_water_host_bevy::standing`: what stands in a level's water, and its land as the bed.
- The sample runs `beach-lab`'s `shore`, in its window only (it is worked out on the graphics card). No surf sound there, and no wet sand (that is the terrain's).
- Five of the game's tests of the host went with it, onto a made-up beach; the game keeps the two on its own levels.

**To try it:** `cargo run -p sf_sample -- bevyrrowind/base/levels/beach-lab.ron`; in the game `level-beach-lab`, `level-coast-lab`, `level-swash-lab`: nothing should differ.
1. Does the surf run up the sample's beach near (-12, 46), by the pier? 2. Is the game's coast lab as before, where the river meets the square?

**Tests (Linux):** `sf_shore_host_bevy` 5, `sf_water_host_bevy` 5, `sf_sample` `it` 139, `mw_exterior_bevy` `level::` 268: none fails. Censuses, tunables catalog and wiki refs clean. Clippy (these four) and `cargo hakari` clean.
The sample's window ran `beach-lab` for four minutes on a software renderer: the solver started, no shader error, no crash; nobody judged the picture. Not run: `cargo deny`, the ignored tests, the game itself.

## In `claude/after` since 25 December, with level-host, menu-host, swim-host and sample
Ported by hand in the merge, because the interface pass had changed files that had moved:
- **Pause menu** (`sf_menu_bevy/src/pause.rs`): the windows under the entries are records again (`base/records/screens.ron`: `aside: true`; `action: "gameplay.journal"` leaves one out while the
  device in hand has a key for it). Another device or key while the menu is open lists it again. The HUD layout and "I am stuck" are actions of the options, as in the pass.
- **Loading over a long journey** (`sf_menu_bevy/src/loading.rs` `Journey`): the game only names the place (`mw_exterior_bevy/src/loading_screen.rs` `name_place`).
- `water.join.look` and `water.reactive.held_lift` (shore) are bound in `sf_water_host_bevy/src/tunables.rs`.

**To try it in the game:** Esc: Resume, Save, Load, Options, Main menu, Quit, and smaller under them Character, Magic, Rest (Journal only without a key for it). A long trip: "Loading" and the place's name.

## Next
- `weather` of a level, the same way as the water (row `water-host` of `NEXT.md`). Not started.
- A sample test that swims in the sea. `water.quality` is bound by the game beside its presets; the sample always runs the default tier.

## Decided by the agents, owner to confirm
The sample's pool ends at its ground's edge, seen and felt; the game's goes on for ever, as before. The sample's sea has the engine's plain spectrum (`DefaultWaterSource`), not the game's fetch.

## Lines to add
- CHANGELOG: "Still water, drawn and felt, is the engine's (`sf_water_host_bevy`); the sample opens the game's `water-lab` unchanged."
- CHANGELOG: "The sea, its wind and its shore are the engine's too; the sample opens the game's `beach-lab`."
- CHANGELOG: "A level's simulated shore is the engine's (`sf_shore_host_bevy`); the sample runs it."
