# Hosts: the player's host moves into the engine

Row `hosts` of `NEXT.md`, lane `items`. Branch `claude/after-hosts`, from `main` 01880ee3e. CI never ran on it. Nobody has seen either game run with it.

## Built
1. **Keys to controls** (7bd9060ff), `superfargoth/crates/sf_player_bevy`: `spawn_player_controls`, `spawn_camera_controls`, `Rebind`; one action alone with
   `sf_ui_bevy::bind_action`. The game and the sample both use it.
   - Game: nothing should differ; the code only moved.
   - Sample: a changed keymap counts at once for the character (its list and save keys still bind at the start only); sticks have a dead zone, as in the game.
   - Tests passed (Linux): `sf_player_bevy` 4, `sf_sample` 92 (2 ignored), `mw_controls_bevy` 13, `mw_player_bevy` 287 (7 ignored), `sf_ui_bevy` 65, `sf_camera_bevy` 20 (2 ignored);
     clippy clean on the six. `mw_rpg_bevy` and `mw_exterior_bevy` were only checked. `cargo deny` did not run.

2. **The game under a screen**, `sf_player_bevy/src/pause.rs`: `Standstill` (time), `Hearing` (the body's keys), `CursorHold`, `MenuCursor` (the cursor hides while a pad
   drives a menu). Both games use them; when each is thrown stays the game's.
   - Game: nothing should differ; the code moved, its tests are the same (imports apart).
   - Sample (`src/pause.rs`): on Windows the cursor can no longer stay outside the window; a pad hides the cursor in menus; closing a screen no longer gives a dead body its keys.
   - Tests passed (Linux): `sf_player_bevy` 8, `sf_sample` 93 (2 ignored), `mw_player_bevy` 287 (7 ignored); clippy clean on these and `mw_exterior_bevy`, whose tests
     were not run. `cargo hakari` and `cargo deny` did not run (`bevy_window` is new for `sf_player_bevy`, and only for tests in `mw_player_bevy`).

3. **The player's body and its view**, `sf_player_bevy/src/body.rs`: `PlayerSpawn` (the components that every playable character is made of), `view_of` (a camera that
   follows it and looks its way). Game `spawn_body`, `apply_mode`; sample `player.rs` `Entrance`. Nothing should differ in either: the code moved.
   Each game still has its marker, grid, looks, and what happens to the old body and camera on a load.
   Tests passed (Linux): `sf_player_bevy` 9, `sf_sample` 93, `mw_player_bevy` 287; clippy clean on these and `mw_exterior_bevy`.

**To try it:** `cargo run -p sf_sample`: walk, look, zoom, jump, sprint, swing, with keys and with a pad; Esc and I: the cursor comes, the game waits, and both end with the
screen. In the game: the same, the console and F11 too, then rebind a key in the options and use it.

## Next (`superfargoth/docs/specs/sample.md`, "What the engine lacks")
- 7: what the player faces. The queries are the engine's already (`sf_interaction_bevy::aim` `by_eye`, `by_facing`). Left is the keys' glue, nothing built: the game latches a
  frame's edges until a fixed tick takes them (`mw_interaction_bevy/src/input.rs` `latch`, `InteractLatch`, and `mw_game_core/src/player.rs` `ButtonEdges`, `InteractButtons`,
  none of it Morrowind's); the sample sends only the use key (`src/usable.rs` `aim`), so it has no second verb and no list. Move the latch to `sf_interaction_bevy`, keep the
  game's names as re-exports (many tests build them).
- After that 3, 9, 11, 12.
- Merge `origin/main` before every slice: the files still change for version 1. The version 1 branch `claude/lane-items` also changes `sf_sample` (meters).

## Lines to add
- CHANGELOG: The engine turns a keymap into the player's and the camera's controls, makes the player's body and stops time, keys and cursor under a screen; the game and the sample share it.
