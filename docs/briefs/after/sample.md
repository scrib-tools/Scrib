# Handoff: `sample` (lane `answers`, branch `claude/after-sample`)

**State, 2026-12-24, 21:15 (Bangkok):** the row is built: options and keys, the benchmark scene, the list. CI never ran on this branch. Nobody has seen any
of it in a window. Spec: `superfargoth/docs/specs/sample.md`, "Options", "Benchmark", "What the engine lacks".
`claude/after-hosts` (up to 7f29f9e46) is merged in, because a changed key reaches the character through its `sf_player_bevy`.

## Built
1. **4973a74f3, engine:** an option row named after a tunable sets it (`sf_ui_bevy::TunableRowsPlugin`, `IgnoreKeptOptions`), moved out of `mw_rpg_bevy`. The game uses it; nothing should differ there.
2. **bd68ebe98, sample:** Options in the main menu and the pause: mouse and stick speed, camera distance, saving when one leaves; a keys screen. One more option: a row in
   `base/assets/records/options.ron` and its words, from a mod too. Kept in `options.toml` beside the saves.
   Engine, for every game: `Keymap::make_defaults`, `UiRegistry::retain_settings`, sliders with up to five decimals.
3. **ccdb0b7f0, benchmark scene:** `cargo run --release -p sf_sample -- --bench town` (a mod's: `--mod <folder> --bench <name>`): a 400 m town, about 2000 objects, 72 people, 52 creatures, a fixed
   camera path, about 75 s, then the report's place and the end. All its numbers are guesses. One more benchmark: `base/assets/benchmarks/<name>.ron` and a level. Engine: `repeat:` in level files.
4. **The list:** 30 points with their places as of today; 2 is gone, 24 to 30 are new. The five that matter most are named at its top.

**For the laptop:** the first run of `--bench town` in a window. Nothing was measured here.

**To try it:** `cargo run -p sf_sample`. Options in the main menu, then in the pause (Esc). Change the mouse speed: the camera follows it at once. Bind Jump to another key: it works at
once, the old one no longer. Reset: the old one is back. Quit, start again: the choices are kept. In the other game: its options screen, one slider, as before.

**Tests passed (Linux):** `sf_level` 40, `sf_sample` 106 (2 ignored), `sf_ui` 150, `sf_ui_bevy` 68, `sf_ui_screens` 345 (2 ignored); clippy on these and `mw_rpg_bevy`, both censuses, the wiki check.
In the game: the four option-row tests of `mw_rpg_bevy` and the four of `mw_exterior_bevy` named "options" pass.
`mw_exterior_bevy` and `mw_player_bevy` compile with the new level format (`cargo check --all-targets`).
Not run: the other tests of `bevyrrowind/`, `cargo deny`, hakari (`sf_sample` gained `sf_diag` and `sf_diag_bevy`, the hosts branch added a crate).

## Known limits
- An `options.toml` that cannot be read is only logged, and the next change writes over it.
- A mod's `controls.toml` replaces the whole file: without its own `[ui] open_map` line, M stays the engine's map key.
- A mod's value finer than its row's step is shown rounded.
- The keys screen lists the game's actions only, not the windows' own.
- The benchmark: a new run overwrites the last report; keys still reach the game while it measures; every object has its own mesh and material, which is part of what is
  measured; the warm-up is a fixed time and does not wait for shaders. The builder's two starts here ended in a panic before a window opened: without a display that is
  winit's own error; the second, under a virtual display, was not looked into.

## Next
- The row has nothing left. What comes next is moving the hosts, rows `hosts`, `people-host`, `dev-panel`; add `GameKeys` (point 24) and the options host (25) to `hosts`.
- Not opened for the list, maybe more points: `mw_saves_bevy/src/{pictures,checks,capture}.rs`, `mw_exterior_bevy/src/{crash_report,menu_backdrop,origin_rebase}.rs`,
  `mw_walkers_bevy/src/{errand,noise_emitters,nav_tiles}.rs`, `mw_player_bevy/src/{ladder_climb,takeover}.rs`, `mw_boot_bevy/src/{prepare,setup_app}.rs`. Of points 26 to 30 only heads and signatures were read.
- For whoever has `hosts`: this branch changes `controls.rs`, `list.rs` and `save.rs` of the sample; merge it before the next slice there.

## Lines for others
- CHANGELOG: "2026-12-24: the sample has options and keys, kept between runs; an option row named after a tunable works in every game (SAMPLE-1, 10b)."
- CHANGELOG: "2026-12-24: the sample measures itself (`--bench town`); a level file can repeat a piece of itself (SAMPLE-1, 12)."
