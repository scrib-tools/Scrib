# Hosts: the player's host moves into the engine

Row `hosts` of `NEXT.md`, lane `items`. Branch `claude/after-hosts`, from `main` 01880ee3e. CI never ran on it. Nobody has seen either game run with it.

## Built, each used by the game and the sample (`superfargoth/crates/sf_player_bevy` unless named)
1. Keys to controls (7bd9060ff). 2. The game under a screen, `src/pause.rs` (1dc3ddc85). 3. The body and its view, `src/body.rs` (5056ebc1e). 4. The keys that use things, `src/interact.rs` (fb950f372).
5. Putting things down, `src/drop.rs` (5fb5e5ef2). What each changes in either game: the commit messages and this file at 9cffc2c2a.
6. **A game's own keys and opening the options** (ca7ed9c6f): `sf_ui_bevy::GameKeys` (from the sample) and `sf_ui_screens/src/open_options.rs`. Game: inventory, character, journal, quick save and
   load use it, which cures a fault (below). The list of verbs comes before these keys. Sample: nothing should differ.

**A fault version 1 still has, by reading `main` 01880ee3e:** in the options' keys, choosing F9 for an action loads the last quick save at once, F5 saves, and a new key for saving saves as it is
chosen. The same test failed on this branch's old code (one save heard while the key was chosen) and passes now; it was not run on `main`. Small cure there, if wanted before this branch goes home:
`mw_saves_bevy/src/lib.rs` `keys` does nothing while `UiRebinder` `.0.blocks_ui()`.

**Merged in:** `claude/after-level-host` and with it `claude/after-sample` (e3aea16bc), 6 conflicts by hand, all in the sample and its spec.

**Tests passed (Linux), slice 6:** `mw_controls_bevy` 14, `sf_ui_bevy` 68, `sf_player_bevy` 13, `sf_sample` 114 (2 ignored), `mw_rpg_bevy` 737 (4 ignored), `mw_saves_bevy` 90, `mw_exterior_bevy` 61 by
name (menus, options pages); clippy clean on these but `mw_rpg_bevy` and `mw_saves_bevy` (not changed, not run), and on `sf_ui_screens` (its tests not run); both censuses, wiki refs. `mw_player_bevy` and
`mw_interaction_bevy` were last run at slice 4. **Never run on this branch:** `cargo hakari`, `cargo deny` (slice 5 changed `sf_player_bevy`'s manifest).

**To try it:** `cargo run -p sf_sample`: walk, look, jump, sprint, swing, with keys and a pad; Esc and I: the cursor comes, the game waits, both end with the screen. At the closed door: Q bolts it, E
unbolts it; hold E, choose, let go. In the game the same, the console and F11 too; put things down from the bag, before a wall too. Options, Key bindings, from both menus and with F10: give quick save F6
(no "saved" while choosing, then F6 saves), choose F9 for jump (nothing loads; it asks). I and J open and close their windows.

## Next (`superfargoth/docs/specs/sample.md`, "What the engine lacks")
- 11 (talk), then 12 (fights). Of 9: taking an item, and what is kept with a piece that lies there (`mw.loose` in the game, `Laid` in the sample on `claude/lane-items`).
- What is left of 25 (carrying out a change and a reset) waits for the graphics presets: 29, row `menu-host`.
- **`claude/lane-items` (version 1, meters) does not merge clean with this branch:** `sf_sample` `Cargo.toml`, `src/{lib,list,save,view}.rs`, `tests/it/main.rs`, `sample.md`, `Cargo.lock`, by an older
  trial; `src/items.rs` changed since. Merge it when `main` has it.
- Merges clean with main 01880ee3e and with `claude/after-menu-host` 85ee0854f (built on slice 5).

## Lines to add
- CHANGELOG: The engine turns a keymap into the player's and the camera's controls, makes the player's body, stops time, keys and cursor under a screen, reads the use keys and the list of verbs, finds
  where a thing is put down, and opens the options and the keys; the game and the sample share it. A key chosen in the options no longer saves or loads at once.
