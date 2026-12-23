# Handoff of the menu lane (2026-12-22, 17:30 UTC)

Row 1 (main menu) is built, behind `ui.main_menu.look` (Options > Interface > Main menu style): `classic`, the menu as on main, is the default; `modern` is the new one. Rows 2 to 6 are not started. Goes away with this folder in the lane's last slice.

- `AUDIT.md`: where the interface enlarges original pictures, how themes work and what is missing, every HUD part, how scales work (read from code before row 1; its main menu lines are out of date).
- `RESEARCH.md`: sourced findings and values for menus, HUD editing, interface and text size. `[S]` = seen only as a search result: open the source before a spec quotes it.

## How to work here
- A first build takes about 22 minutes on the cloud machine, the game crate's tests 12 more. Start `cargo test --no-run` for the crates of the row in the background first. Environment: `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; clang and lld are installed.
- `tools/work_gate.mjs` stops an agent at 260k tokens. The first builder spent all of it reading whole documents. Give an agent one deliverable, the line numbers, and tell it to grep.
- Run clippy with `--all-targets` before a push: CI refused two small things here.

## Next rows, with what was found
2. Stretched pictures. Enlarged today: book and journal page (`tx_menubook.dds`, about 2x), scroll, equipped frame of window cells, small icons until the item's own picture is ready, loading splashes, intro videos. Frames are 1:1 and tiled. The dark journal inks are made for the paper art: replace both together. The main menu's classic look is back through `ui.main_menu.look` (rules `.classic` in `theme.css`), not through a theme; `ThemeDef::menu_art` is gone. The other screens' classic look still needs its own `ui.theme` record and sheet.
3. Theme list. `UiRegistry::extend_themes` exists. Missing: `UiCssSheets.mods` is never filled in the game, so a mod's sheet is never loaded; `ui.theme` records of mods are not read into the game's registry; no setting; `ThemeDef.fonts` has no reader; the focus ring is switched off at start for every theme. The options code has run-time lists (`options_from`, `offer_options`).
4. HUD layout. Toasts, enemy bars and the lock marker are roots of their own, not children of the HUD. Bevy UI has no opacity per node: a fade multiplies each colour. Suggested storage: one of 9 anchors, offset from the safe area in 1080-line units, scale, opacity, shown always / automatic / never, and whether it was moved at all. The keys and pad bindings of the edit mode need care: CONTRIBUTING keeps new keys for the owner, so use the existing interface actions.
5. Sizes. `UiScale` is never set, `hud_scale` and `menu_scale` have no reader, `text_scale` no writer; most screens use a fixed 18 px. The main menu and the Carry view size in vh, which `UiScale` does not reach: the tokens `--menu-*` in `theme.css` are the one place to change.
6. Modders' page: not started. `ui.backdrop` (row 1) has a test with a made-up mod to copy from (`mw_mods` `menu_background`).
