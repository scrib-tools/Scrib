# Menu host: what any game needs of its menus moves into the engine

Row `menu-host` of `NEXT.md`, lane `answers`. Branch `claude/after-menu-host`, on `claude/after-hosts` 9cffc2c2a (with `after-sample` and `after-level-host`), so it goes home after that one.
CI never ran on it. Nobody has seen either game run with it.

## Built
1. **Loading screen**, new crate `superfargoth/crates/sf_menu_bevy`, `src/loading.rs`: moved from `mw_exterior_bevy/src/loading_screen.rs`. The game keeps its folder `splash/` and when loading ends.
   Nothing should differ there. The sample starts behind it until the level can be drawn (new for it), then the main menu, or the level when one is named; not with `--bench`.
   A mod's images in `assets/loading/` are its pictures. `sf_world_bevy::RevealGatePlugin` is split out of `WorldStreamingPlugin` for it.

**To try it:** `cargo run -p sf_sample`, and `-- town`: a bar first, then the whole picture, no parts popping in. Put a png into a mod's `assets/loading/` and start with `--mod`.
In the game: start, New game, Continue: picture, bar, "Preparing shaders", silence behind it, as before.

**Tests passed (Linux):** `sf_menu_bevy` 4, `sf_sample` 117 (2 ignored; new: `tests/it/loading.rs` 3), `sf_world_bevy` lib 152 (3 ignored), `mw_exterior_bevy` by name (`loading_screen`, `phase`,
`main_menu`, `pause_menu`, `teardown`) 48; clippy on the four, both censuses, wiki refs, `cargo hakari generate` and `manage-deps` (no changes). Not run: the rest of `mw_exterior_bevy`, `cargo deny`.
In a window on Mesa's software renderer `start` and `town` ran 60 s each: loading ended by itself after about 7 s and 3 s, without reaching its cap. Nobody looked at the picture.

**Limits:** the sample's New game and Load show no loading screen, since its level is whole by then. Merges clean with main 01880ee3e.

## Next
- `pause_menu.rs`, then `main_menu.rs`, `quality_presets.rs` with `graphics_page.rs` (`sample.md` "What the engine lacks" 19 and 29; the sample's `src/menu.rs`). Which rows, entries and presets are files the game hands in.
- 25, the options host (`open_options`, `open_keybinds`, the sample's `src/options.rs`), is the next step of `claude/after-hosts`: look there first.

## Lines to add
- CHANGELOG: "The loading screen's host is the engine's (`sf_menu_bevy`); the sample starts behind it, and a mod brings its own pictures."
