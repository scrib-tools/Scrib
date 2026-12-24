# Hosts: the player's host moves into the engine

Row `hosts` of `NEXT.md`, lane `items`. Branch `claude/after-hosts`, from `main` 01880ee3e. CI never ran on it. Nobody has seen either game run with it.

## Built
1. **Keys to controls** (7bd9060ff), `superfargoth/crates/sf_player_bevy`: `spawn_player_controls`, `spawn_camera_controls`, `Rebind`; one action alone with
   `sf_ui_bevy::bind_action`. The game and the sample both use it.
   - Game: nothing should differ; the code only moved.
   - Sample: a changed keymap counts at once for the character (its list and save keys still bind at the start only); sticks have a dead zone, as in the game.
   - Tests passed (Linux): `sf_player_bevy` 4, `sf_sample` 92 (2 ignored), `mw_controls_bevy` 13, `mw_player_bevy` 287 (7 ignored), `sf_ui_bevy` 65, `sf_camera_bevy` 20 (2 ignored);
     clippy clean on the six. `mw_rpg_bevy` and `mw_exterior_bevy` were only checked. `cargo deny` did not run.

**To try it:** `cargo run -p sf_sample`: walk, look, zoom, jump, sprint, swing, with keys and with a pad. In the game: the same, then rebind a key in the options and use it.

## Next (`superfargoth/docs/specs/sample.md`, "What the engine lacks")
- 10: stopping the game and freeing the cursor under a screen. Sample `src/list.rs` `wait`, `src/view.rs` `hold_cursor`; game `mw_player_bevy/src/lib.rs` `controls_active`, `grab_cursor`, `wants_grab`, `menu_cursor.rs`.
- 7: what the player faces. Sample `src/usable.rs` `aim` (by facing), game `update_focus` (camera ray).
- 1: spawning the body. Then the sample's `src/player.rs` and `src/controls.rs` go, as far as nothing of the sample's own is left in them.
- After that 3, 9, 11, 12.
- Merge `origin/main` before every slice: the files still change for version 1. The version 1 branch `claude/lane-items` also changes `sf_sample` (meters).

## Lines to add
- CHANGELOG: The engine turns a keymap into the player's and the camera's controls; the game and the sample share it.
