# Handoff of the menu lane (2026-12-23, 00:25 UTC)

Built, all behind options with today's look as the default, none seen running:
- Row 1, main menu: `ui.main_menu.look`.
- Row 3, theme list: `ui.theme.active`, `ui.theme` records (`base/records/ui_themes.ron`, `based_on`, `shows_focus`, `styles_loading`), mods' own sheets.
- Row 2, theme `quiet`: `base/ui/themes/quiet/theme.css`.
- Row 4, first half: the HUD layout's engine, the player's file, the setting, and parts a mod adds (`sf_ui/src/hud_layout.rs`, `sf_ui_bevy/src/hud_layout.rs`, `sf_ui_screens/src/hud_shown.rs`, `base/framework/records/hud_parts.ron`), and the edit mode by keys and pad, which no menu opens yet.

- `AUDIT.md`, `RESEARCH.md`: read from code and sources before row 1; `[S]` = seen only as a search result.
- `DESIGN-HUD.md`, `DESIGN-SIZES.md`: what to build next, slice by slice.

## How to work here
- A first build takes about 22 minutes on the cloud machine, the game crate's tests 12 more. Start `cargo test --no-run` for the crates of the row in the background first. Environment: `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; clang and lld are installed.
- `tools/work_gate.mjs` stops an agent at 260k tokens. The first builder spent all of it reading whole documents. Give an agent one deliverable, the line numbers, and tell it to grep.
- Run clippy with `--all-targets` before a push: CI refused two small things here.

- After `cargo test --no-run` run the test programs side by side (from the crate's folder); loop a test 50 times with `xargs -P4` when it waits for files: that found two flaky ones.

## Next, in order
1. **HUD, slice 4: the edit mode, second half.** Built: the screen by keys and pad (`sf_ui_screens/src/hud_edit.rs`, tests `tests_hud_edit.rs`),
   its record `hud_edit` in `base/ui/screens.ron`, its words in `bevyrrowind.ftl` (`hud-edit-*`), `show_hud` keeps the HUD under it. **No player can open it yet.** Left, in order:
   - *Pause menu entry.* `PauseChoice::HudLayout` in `sf_ui_screens/src/pause_menu.rs` (label field in `labels.rs`, class `hud-layout`, not in `ALL`), a word `pause-hud-layout`
     set in `mw_exterior_bevy/src/pause_menu.rs` `localize_labels`, listed after Options in `model()`, opened in `host_pause_menu` as `open_options` does:
     `spawn((UiScreenRoot("hud_edit".into()), HudEditScreen::default()))` and `stack.0.push`, the pause menu stays under it. `add()` must also
     `extend_screens` with `ui/screens.ron`: today only `magic_window.rs` `screens()` reads it. Not in the front end. Tests that count entries: ~578 and ~803 there; `options_opens_on_top_and_quit_exits_after_yes`
     steps one down from Options to Quit. Test: opened from the menu by keys and by pad, moved, kept, read by a new app. That crate's tests were never built here (~12 min).
   - *Mouse.* Observers for `PointerPress` / `PointerDragStart` / `PointerDrag` on `HudEditBox` (press: `Editor::pick`; start: `HudEdit::mark`, keep the box's corner; drag: `Editor::move_to`).
     `distance` is in window pixels: times `target.scale_factor() / UiScale` for `move_to`'s physical ones. Wheel over a box: the smallest box holding the pointer, `step_value` of Size.
     Snap: a pure function in `sf_ui/src/hud_edit.rs` with a tunable `ui.hud.snap_px` (8): safe edges, middle, neighbours, then the grid while it shows. A press beside the boxes lets go. Test at `UiScale` 1.5.
   - The check scene in `visual-checks/player-ui.md` and its line, and `docs/reviews/hud-layout-2026-12-23.html`.
   Open: the grid is only drawn, nothing snaps to it; no test that an override of an edit tunable changes the behaviour.
   A mod cannot patch one part inside a `ui.hud_layout` (dots in the ids split the path): it defines a layout of its own. A mod's own `.ftl` is not read
   by the game (`mw_controls_bevy` `strings`, TODO there), so its labels are the text itself.
   Open points of the engine: no test that a moved part survives a theme's reload; the quest line stays right-aligned at a left anchor; a reply panel set to Never still lifts the toasts.
2. **Row 5, `DESIGN-SIZES.md`**, slices 1 to 4. Test first whether books are measured at 18 px and drawn at the theme's 20 px (read from code only). The marker and enemy bar fix for `UiScale` is done already.
3. **Row 6**, the modders' page. Tests with made-up mods to copy: `mw_mods` `menu_background`, `mw_boot_bevy/src/ui_theme_mod_tests.rs`.
4. Untested in row 3: the step from the loaded profile (`mods::load`) to `UiCssSheets.mods`. Two theme switches within one reload may still leave a value of the first (not seen, by reading `sf_ui_css/src/plugin.rs` `attribute_errors`).
