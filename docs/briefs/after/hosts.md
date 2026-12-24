# Hosts: the player's host moves into the engine

Row `hosts` of `NEXT.md`, lane `items`. Branch `claude/after-hosts`, from `main` 01880ee3e. CI never ran on it. Nobody has seen either game run with it.

## Built
1. **Keys to controls** (7bd9060ff), `superfargoth/crates/sf_player_bevy`: `spawn_player_controls`, `spawn_camera_controls`, `Rebind`; one action alone with
   `sf_ui_bevy::bind_action`. Game: nothing should differ. Sample: a changed keymap counts at once; sticks have a dead zone.

2. **The game under a screen**, `src/pause.rs`: `Standstill` (time), `Hearing` (the body's keys), `CursorHold`, `MenuCursor`. When each is thrown stays the game's.
   Sample: on Windows the cursor cannot stay outside the window; a pad hides the cursor in menus; closing a screen no longer gives a dead body its keys.

3. **The player's body and its view**, `src/body.rs`: `PlayerSpawn`, `view_of`. Each game still has its marker, grid, looks, and what happens to the old body on a load.

4. **The keys that use things**, `src/interact.rs`: `add_interact_controls`, `spawn_interact_controls`, `RebindInteract`, `InteractLatch`.
   Game: after a key is bound anew, a mouse in motion turns the view at once. Sample: a second key (Q, D-pad right) and the list (hold E); a closed door can be bolted.

5. **Putting things down**, `src/drop.rs`, moved out of `mw_rpg_bevy/src/item_drop.rs` with its tunables (`items.drop.*`, names unchanged): `drop_place`, `drop_place_beside`, and new `put_down`
   (out of the bag and into the world in one step, or nothing changes). Nothing should differ in either game. The sample keeps its own distances and tries round the character, as before.

**Merged in:** `claude/after-level-host` and with it `claude/after-sample` (e3aea16bc), 6 conflicts by hand, all in the sample and its spec.

**Tests passed (Linux):** with slice 5: `sf_player_bevy` 13, `sf_sample` 114 (2 ignored), `mw_rpg_bevy` 737 (4 ignored), `mw_devtools_bevy` `tunables` 14; clippy clean on these and
`mw_exterior_bevy`, `mw_saves_bevy`, `mw_crime_bevy`, whose tests were not run; both censuses, wiki refs. After the merge also `sf_level_bevy` 7. From slices 1 to 4, not run again: `mw_player_bevy` 287,
`mw_interaction_bevy` 127, `mw_controls_bevy` 13. **Never run on this branch:** `cargo hakari`, `cargo deny` (slice 5 adds `sf_rpg`, `sf_tunables_bevy`, `sf_world` to `sf_player_bevy`).

**To try it:** `cargo run -p sf_sample`: walk, look, zoom, jump, sprint, swing, with keys and with a pad; Esc and I: the cursor comes, the game waits, and both end with the
screen. At the closed door: Q bolts it, E unbolts it; hold E, choose with the arrows, let go. In the game: the same, the console and F11 too, then rebind a key in the
options and use it; Q and the held E on a candle; put things down from the bag, several in one pause, and before a wall. In the sample: take an item in the hand, face nothing, E.

## Next (`superfargoth/docs/specs/sample.md`, "What the engine lacks")
- **25, options host, first:** `mw_exterior_bevy/src/pause_menu.rs` `open_options`, `mw_controls_bevy/src/lib.rs` `open_keybinds` and the sample's `src/options.rs` `open`, `change` do the same.
  Those two opening functions fit into `sf_ui_screens`; the game's picks for graphics and advanced rows (`host_options`) stay its own.
- **24, `GameKeys`** (sample `src/options.rs`) into the engine. The game never asks `UiRebinder::blocks_ui`. Read in the code only, not tried: choosing F5 or J as a key in the options may also
  save or open the journal. Test that first; if so, `GameKeys` for its quick keys and screens cures it.
- Then 11, 12. Of 9: taking an item, and what is kept with a piece that lies there (`mw.loose` in the game, `Laid` in the sample on `claude/lane-items`).
- **`claude/lane-items` (version 1, meters) does not merge clean with this branch:** `sf_sample` `Cargo.toml`, `src/{lib,list,save,view}.rs`, `tests/it/main.rs`, `sample.md`, `Cargo.lock`, by a trial with
  the level-host branch before slice 5; `src/items.rs` changed since. Merge it when `main` has it.
- Merges clean with main 01880ee3e.

## Lines to add
- CHANGELOG: The engine turns a keymap into the player's and the camera's controls, makes the player's body, stops time, keys and cursor under a screen, reads the use keys and the list of verbs, and
  finds where a thing is put down; the game and the sample share it.
