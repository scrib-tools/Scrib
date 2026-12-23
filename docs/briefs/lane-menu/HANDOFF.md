# Handoff of the menu lane (2026-12-23, 00:25 UTC)

Built, all behind options with today's look as the default, none seen running:
- Row 1, main menu: `ui.main_menu.look`.
- Row 3, theme list: `ui.theme.active`, `ui.theme` records (`base/records/ui_themes.ron`, `based_on`, `shows_focus`, `styles_loading`), mods' own sheets.
- Row 2, theme `quiet`: `base/ui/themes/quiet/theme.css`.
- Row 4, first half: the HUD layout's engine (`sf_ui/src/hud_layout.rs`, `sf_ui_bevy/src/hud_layout.rs`, `base/framework/records/hud_parts.ron`), no way for a player to use it yet.

- `AUDIT.md`, `RESEARCH.md`: read from code and sources before row 1; `[S]` = seen only as a search result.
- `DESIGN-HUD.md`, `DESIGN-SIZES.md`: what to build next, slice by slice.

## How to work here
- A first build takes about 22 minutes on the cloud machine, the game crate's tests 12 more. Start `cargo test --no-run` for the crates of the row in the background first. Environment: `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; clang and lld are installed.
- `tools/work_gate.mjs` stops an agent at 260k tokens. The first builder spent all of it reading whole documents. Give an agent one deliverable, the line numbers, and tell it to grep.
- Run clippy with `--all-targets` before a push: CI refused two small things here.

- After `cargo test --no-run` run the test programs side by side (from the crate's folder); loop a test 50 times with `xargs -P4` when it waits for files: that found two flaky ones.

## Next, in order
1. **HUD, slice 3 of `DESIGN-HUD.md`: files.** The player's `<profile>.hud.ron`, the setting `ui.hud.layout`, parts a mod adds (`shows`). The API that is there: `HudLayout::{set_player, player, choose, layouts, parts, place, screen}`, `HudBoxes::drawn(id)`, `HudPart::{new, below}`. Left out of the records until something reads them: `label`, `sample`, `shows`, `always`, `Shown: Always`. A mod cannot patch one part inside a `ui.hud_layout` (dots in the ids split the path): it defines a layout of its own.
2. **HUD, slice 4: the edit mode**, from the pause menu, plus an HTML sketch in `docs/reviews/`.
   Open points of the engine: no test that a moved part survives a theme's reload; the quest line stays right-aligned at a left anchor; a reply panel set to Never still lifts the toasts.
3. **Row 5, `DESIGN-SIZES.md`**, slices 1 to 4. Test first whether books are measured at 18 px and drawn at the theme's 20 px (read from code only). The marker and enemy bar fix for `UiScale` is done already.
4. **Row 6**, the modders' page. Tests with made-up mods to copy: `mw_mods` `menu_background`, `mw_boot_bevy/src/ui_theme_mod_tests.rs`.
5. Untested in row 3: the step from the loaded profile (`mods::load`) to `UiCssSheets.mods`. Two theme switches within one reload may still leave a value of the first (not seen, by reading `sf_ui_css/src/plugin.rs` `attribute_errors`).
