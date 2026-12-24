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

4. **The keys that use things**, `sf_player_bevy/src/interact.rs`: `add_interact_controls`, `spawn_interact_controls`, `RebindInteract` (use key, second key, the list
   of verbs with its own keys), `InteractLatch` (edges kept until a fixed tick takes them). Used by `mw_controls_bevy`, `mw_interaction_bevy` and the sample.
   - Game: the code moved, its tests are the same (imports apart). One difference: after a key is bound anew, a mouse in motion turns the view at once.
   - Sample: a second key (Q, D-pad right) and the list (hold E; wheel, arrows, mouse). New to use them on: a closed door can be bolted (two verbs, a state and two
     outcomes, all in `records/objects.ron`). The use key itself still comes from the character's command, so playtests press it. A bolt is not in a save, as an open
     door is not (sample.md, 18).
   - Tests passed (Linux): `sf_player_bevy` 9, `sf_sample` 95 (2 ignored), `mw_controls_bevy` 13, `mw_interaction_bevy` 127, `mw_player_bevy` 287 (7 ignored).
   - Also passed: `mw_crime_bevy` `tests_lock_reach` 1; clippy clean on all these, `mw_game_core` and `mw_exterior_bevy`, whose tests were not run (imports changed in `touch_lab_tests.rs`).
     `cargo hakari` and `cargo deny` did not run (`sf_player_bevy` now needs `bevy_app` and `sf_interaction`).

**To try it:** `cargo run -p sf_sample`: walk, look, zoom, jump, sprint, swing, with keys and with a pad; Esc and I: the cursor comes, the game waits, and both end with the
screen. At the closed door: Q bolts it, E unbolts it; hold E, choose with the arrows, let go. In the game: the same, the console and F11 too, then rebind a key in the
options and use it; Q and the held E on a candle.

## Next (`superfargoth/docs/specs/sample.md`, "What the engine lacks")
- 9 (item host), 11, 12, 24, 25. Point 3 is another lane's row (`level-host`).
- Of 7 only the aim is left with each game: the queries are the engine's (`sf_interaction_bevy::aim`), which one is used is the game's choice.
- Merge `origin/main` before every slice: the files still change for version 1. The version 1 branch `claude/lane-items` also changes `sf_sample` (meters).
- Merges clean with main 01880ee3e.

## Lines to add
- CHANGELOG: The engine turns a keymap into the player's and the camera's controls, makes the player's body, stops time, keys and cursor under a screen, and reads the use keys and the list of verbs; the game and the sample share it.
