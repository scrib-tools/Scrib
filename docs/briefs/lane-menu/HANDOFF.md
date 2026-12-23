# Handoff of the menu lane (2026-12-23, 00:25 UTC)

Built, all behind options with today's look as the default, none seen running:
- Row 1, main menu: `ui.main_menu.look`.
- Row 3, theme list: `ui.theme.active`, `ui.theme` records (`base/records/ui_themes.ron`, `based_on`, `shows_focus`, `styles_loading`), mods' own sheets.
- Row 2, theme `quiet`: `base/ui/themes/quiet/theme.css`.
- Row 4: the HUD layout's engine, the player's file, the setting, and parts a mod adds (`sf_ui/src/hud_layout.rs`, `sf_ui_bevy/src/hud_layout.rs`, `sf_ui_screens/src/hud_shown.rs`, `base/framework/records/hud_parts.ron`), and the edit mode by keys, pad and mouse (pause menu, HUD layout; check HL-1).

- `AUDIT.md`, `RESEARCH.md`: read from code and sources before row 1; `[S]` = seen only as a search result.
- `DESIGN-HUD.md`, `DESIGN-SIZES.md`: what to build next, slice by slice.

## How to work here
- A first build takes about 22 minutes on the cloud machine, the game crate's tests 12 more. Start `cargo test --no-run` for the crates of the row in the background first. Environment: `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; clang and lld are installed.
- `tools/work_gate.mjs` stops an agent at 260k tokens. The first builder spent all of it reading whole documents. Give an agent one deliverable, the line numbers, and tell it to grep.
- Run clippy with `--all-targets` before a push: CI refused two small things here.

- After `cargo test --no-run` run the test programs side by side (from the crate's folder); loop a test 50 times with `xargs -P4` when it waits for files: that found two flaky ones.

## Next, in order
Row 4 is built; its notes that still hold:
   - A mod cannot patch one part inside a `ui.hud_layout` (dots in the ids split the path): it defines a layout of its own. A mod's own `.ftl` is not read
     by the game (`mw_controls_bevy` `strings`, TODO there), so its labels are the text itself.
   - The quest line stays right-aligned at a left anchor; a reply panel set to Never still lifts the toasts.
   - A part in the middle of the panel's own edge is under the panel: keys or the arrows pick it. Each wheel notch is one undo.
   - Mouse tests need real picking: `Mouse` in `tests_hud_edit.rs` (a window, a pointer, visibility set by hand).
1. **Row 5, `DESIGN-SIZES.md`.** Slice 1 (text pass, row `ui.size.text`, books cut for the sheet's font) is built. Left, in order:
   - **Slice 2, the clip test and the boxes: not started, so no screen has been checked and none is known to be free of cut text at 125 or 150 %.** All rows of "Fixed boxes" are open.
     `scr/tests_sizes.rs` over `Ui::sized` (`scr/tests.rs`), table with a second factor for the interface scale, one app per screen for all factors, the HUD and `hud_edit.rs` in it. First the made-up 40 px box.
     The shipped sheet belongs to the game and must not be named in `superfargoth/`: `sf_ui_screens` links `sf_ui_css`, so give it a made-up sheet with 20 px; the shipped one goes in `mw_boot_bevy`
     (`ui_theme_book_tests.rs` has a small app with the real sheet, screens and layout).
     Boxes: `Val::Rem(px / 20)` follows the text size (`RemSize`), exact at 100 %. `scr/sheet_screen.rs:199` computes a height from the font size in px.
   - Slices 3 and 4 as designed. In slice 3 `vh` fonts need text x interface in `sf_ui_bevy/src/text_size.rs` `enlarged` and in the measurer. The marker and enemy bar fix for `UiScale` is done already.
   - Different from the design: the row is a `Float` in percent, not a `Choice` (no words per step, a mod widens it by its `max`); no `ui.size.interface` yet.
   - The size goes on every `TextFont`, so developer panels grow too.
2. **Row 6**, the modders' page. Tests with made-up mods to copy: `mw_mods` `menu_background`, `mw_boot_bevy/src/ui_theme_mod_tests.rs`.
3. Untested in row 3: the step from the loaded profile (`mods::load`) to `UiCssSheets.mods`. Two theme switches within one reload may still leave a value of the first (not seen, by reading `sf_ui_css/src/plugin.rs` `attribute_errors`).
