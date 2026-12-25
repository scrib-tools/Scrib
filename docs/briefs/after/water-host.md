# Water host: a level's water, drawn and felt, is made by the engine

Row `water-host` of `NEXT.md`, lane `answers`. Branch `claude/after-water-host`, on `after-menu-host` (with hosts, level-host, sample) and `after-swim-host`, so it goes home after those.
CI never ran on it. Nobody has seen the picture of either game with it.

## Built: slice 1, still water (`superfargoth/crates/sf_water_host_bevy`)
- `add`: the query (`Water`) and the active worldspace's pool, without a renderer. `add_step`: the fixed step, only for water that moves. `add_drawn::<Camera>`: the renderer, its
  live tunables, sight under water, the cover feed, the sky's light. Moved out of `mw_environment_bevy/src/water.rs`; that `add` keeps its signature, old paths are re-exports.
- A game hands in pools (level, look, extent), `HomeWorldspace` (the place meant while none is active; was a method of `SwimWater`), `SeaPlace`, `WaterOrigin` (its floating origin).
- The sample opens the game's `water-lab.ron` unchanged: swum in, drawn, a benchmark can name it. Its blue plane and `sample.water.opacity` are gone, so its own pool looks different.
- Left out there and said so: `weather`, the bubbles, the torch.

**To try it:** `cargo run -p sf_sample -- bevyrrowind/base/levels/water-lab.ron` and `cargo run -p sf_sample pool`; in the game the scene `water-lab`, a flooded interior and the sea: nothing should differ.
1. Is the pool drawn to its edges, from above and from below? 2. Does the picture under water change as you dive?

**Tests (Linux, on the merge of 25 December):** `sf_sample` 138, `mw_environment_bevy` 129, `mw_exterior_bevy` 484, `mw_devtools_bevy` 127, `sf_menu_bevy` 4, `sf_ui_screens` 351 pass, none fails; clippy is clean on
these six; both censuses and the wiki refs too. Not run on the merge: other crates, `cargo hakari`, `cargo deny`, the ignored tests (they need the install), a window.

**Merging (25 December):** `origin/main` 238dcb31e (batch 18) is merged in, and with it the lane's `after-level-host` and `after-menu-host`, which this branch holds. Carried over by hand into moved code:
the game settings of swimming and breath stand below a mod's line (`set_game_settings`); a level's fixed objects carry `BodyVisual` for the console's click; "I am stuck" is a record of the pause
menu (`pause.stuck`, `PauseChoice::EVERY`), grey in a fight, dead or held (`offer`); in the sample a piece put down keeps its meters (`Laid`). `claude/ui` changes `pause_menu.rs` and the sample's `menu.rs`
again: merge `main` once more when the interface pass is in it.
Clean with `origin/main` 238dcb31e. With `origin/claude/ui` 10 files conflict: `Cargo.lock`, `mw_exterior_bevy/src/loading_screen.rs`, `mw_exterior_bevy/src/pause_menu.rs`, `mw_player_bevy/Cargo.toml`, `docs/ledger/ui.md`, `sf_level_bevy/Cargo.toml`, `sf_level_bevy/src/lib.rs`, `sf_sample/src/menu.rs`, `sf_ui/src/registry.rs`, `tools/tunables-baseline.json`.

## Built: slices 2 and 3, the sea and its shore (`src/sea.rs`, `src/level.rs`, 25 December)
- `add_sea(Sea, wind)`: spectrum, twin, wind and the ocean's surface, one seed for what is seen and felt. `add_shore(mask, settings, optics)`: the bake on its thread; the closure is the game's
  hook for its optics by area. `tunables::bind_shore`, `bind_sea_wind`. `level::sea_of`, `LandBed`: a level file's `sea`, its land's wet mask and bed.
- The game's `add` keeps its spectrum and bodies (`MwWaterSource`), seed, optics, quality tier, and `bed` (streamed terrain; the host does not depend on `sf_terrain_bevy`).
- One difference: the system that waits for the bake is gone once it is in, or never there without a shore.
- The sample opens the game's `beach-lab` unchanged: swell, bed, shore. Its simulated `shore` square and its weather are left out and said so.

**To try it:** `cargo run -p sf_sample -- bevyrrowind/base/levels/beach-lab.ron`, and `open-sea.ron`; in the game `level-beach-lab`, `level-open-sea` and any coast: nothing should differ.
1. Does the sample's sea calm down toward the beach? 2. Is the game's coast as before, swamp water in enclosed places included?

@@TESTS@@

## Next
4. The simulated shore square (`mw_exterior_bevy/src/level/shore.rs`), and what stands in the water (`level/standing.rs` `solids`, `hand_over`): then `shore` in the sample (`src/foreign.rs`).
5. Then `weather`, the same way.
- A sample test that swims in the sea. `water.quality` is bound by the game beside its presets; the sample always runs the default tier.

## Decided by the agents, owner to confirm
The sample's pool ends at its ground's edge, seen and felt; the game's goes on for ever, as before. The sample's sea has the engine's plain spectrum (`DefaultWaterSource`), not the game's fetch.

## Lines to add
- CHANGELOG: "Still water, drawn and felt, is the engine's (`sf_water_host_bevy`); the sample opens the game's `water-lab` unchanged."
- CHANGELOG: "The sea, its wind and its shore are the engine's too; the sample opens the game's `beach-lab`."
