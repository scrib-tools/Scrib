# Handoff: `sample` (lane `answers`, branch `claude/after-sample`)

**State, 2026-12-24, 20:35 (Bangkok):** options and keys (slice 10b) are built. Next: the benchmark scene (slice 12), then the list. CI never ran on this
branch. Nobody has seen any of it in a window. Spec: `superfargoth/docs/specs/sample.md`, "Options".
`claude/after-hosts` (up to 7f29f9e46) is merged in, because a changed key reaches the character through its `sf_player_bevy`.

## Built
1. **4973a74f3, engine:** an option row named after a tunable sets it (`sf_ui_bevy::TunableRowsPlugin`, `IgnoreKeptOptions`), moved out of `mw_rpg_bevy`. The game uses it; nothing should differ there.
2. **bd68ebe98, sample:** Options in the main menu and the pause: mouse and stick speed, camera distance, saving when one leaves; a keys screen. One more option: a row in
   `base/assets/records/options.ron` and its words, from a mod too. Kept in `options.toml` beside the saves.
   Engine, for every game: `Keymap::make_defaults`, `UiRegistry::retain_settings`, sliders with up to five decimals.

**To try it:** `cargo run -p sf_sample`. Options in the main menu, then in the pause (Esc). Change the mouse speed: the camera follows it at once. Bind Jump to another key: it works at
once, the old one no longer. Reset: the old one is back. Quit, start again: the choices are kept. In the other game: its options screen, one slider, as before.

**Tests passed (Linux):** `sf_sample` 100 (2 ignored), `sf_ui` 150, `sf_ui_bevy` 68, `sf_ui_screens` 345 (2 ignored); clippy on these and `mw_rpg_bevy`, both censuses, the wiki check.
In the game: the four option-row tests of `mw_rpg_bevy` and the four of `mw_exterior_bevy` named "options" pass.
Not run: the other tests of `bevyrrowind/`, `cargo deny`, hakari (no manifest changed here; the hosts branch added a crate).

## Known limits
- An `options.toml` that cannot be read is only logged, and the next change writes over it.
- A mod's `controls.toml` replaces the whole file: without its own `[ui] open_map` line, M stays the engine's map key.
- A mod's value finer than its row's step is shown rounded.
- The keys screen lists the game's actions only, not the windows' own.

## Next
- **Slice 12, the benchmark scene:** a big generated level with the numbers of `sf_diag`. No milliseconds claimed without the laptop.
- **The list** ("What the engine lacks", 22 points): point 2 is mostly gone with the hosts branch; add `GameKeys` (`sf_sample/src/options.rs`: keys that work beside an open window, bound
  anew on a change), which every game with such keys needs; check the line numbers, many are from 22 December.
- For whoever has `hosts`: this branch changes `controls.rs`, `list.rs` and `save.rs` of the sample; merge it before the next slice there.

## Lines for others
- CHANGELOG: "2026-12-24: the sample has options and keys, kept between runs; an option row named after a tunable works in every game (SAMPLE-1, 10b)."
