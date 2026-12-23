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
At work since 2026-12-23 05:55 UTC: slice 2 (a), (b), (c) of row 5, then slice 3.
Review of 06:07 UTC: its points 1 to 3 (journal tabs, "Continue" in Classic, container at 1280x720) belong to this slice; point 4: `KNOWN` must tell everyday
words from long ones. Then the two open points on the HUD edit mode below.

Row 4 is built; its notes that still hold:
   - A mod cannot patch one part inside a `ui.hud_layout` (dots in the ids split the path): it defines a layout of its own. A mod's own `.ftl` is not read
     by the game (`mw_controls_bevy` `strings`, TODO there), so its labels are the text itself.
   - The quest line stays right-aligned at a left anchor; a reply panel set to Never still lifts the toasts.
   - A part in the middle of the panel's own edge is under the panel: keys or the arrows pick it. Each wheel notch is one undo.
   - Mouse tests need real picking: `Mouse` in `tests_hud_edit.rs` (a window, a pointer, visibility set by hand).
   - From the review of 04:04 UTC (2026-12-23), open: Back with a part held undoes one step only, so after a turn of the wheel the size goes back and the place stays
     (`sf_ui_screens/src/hud_edit.rs`, the wheel marks the draft again); a layout file that does not read is told to the log only, not to the player.
   - A push cancels the CI run before it, and the Windows tests take about 35 minutes: hold pushes until a run you need has ended.
1. **Row 5, `DESIGN-SIZES.md`.** Slice 1 (text pass, row `ui.size.text`, books cut for the sheet's font) is built. Left, in order:
   - **Slice 2, the clip test and most boxes: built** (`scr/tests_sizes.rs`, table `scr/demo/sizes.rs`, check `scr/demo/clip.rs`; made-up 20 px sheet, 1920x1080 only). `SIZES_LIST=1 ... tests_sizes --nocapture` prints
     the list `KNOWN` should be; `SIZES_PLACES=<folder> ... the_places_at_full_size --ignored` writes every node's place at 100 %, for a diff before and after. Still faulty, at the size named and every larger one:
     - `journal`: `sf-journal-tab` and `sf-journal-filter` from 75 % in long words (`flex_wrap` moves them at 100 % in everyday words, so wrap only when the text is larger, or widen the side by `text_px`); `sf-journal-block`
       from 125 % in everyday words, 13 px below `sf-reader-page-body` (perhaps only the unseen start of the next page, see `mw_boot_bevy` `ui_theme_book_tests.rs`: check before mending).
     - `sheet`: `sf-sheet-detail` from 100 %, a 400 letter description. `creation text`: `sf-chargen-input` from 75 %, a 60 letter name wraps in a one-line field.
     - `inventory`, `inventory count`, `container`: `sf-inventory-name` from 75 %, a name wider than its cell; the tooltip has it whole. Mending it changes the picture at 100 %: the owner's call.
   - **Slice 2, not started:** (a) the same table under the shipped sheets (`morrowind`, `quiet`) in `mw_boot_bevy`: `sizes::check(cases, screen, known, app)` takes any app; give it `sizes::registry()`, `JournalUiPlugin::<DemoWorld>`,
     `QuestLinePlugin` and wait for the sheet's font. No fault of the game's sheets is known or excluded, their px boxes (`.sf-journal-index`, main menu entry and version) are untouched. (b) 1280x720. (c) A maximum of 96 / 94 % for windows that
     have none (`trade`, `container`, `inventory`, `service list`): at 150 % trade is 1650x900, too large for 1280x720. (d) `max_width` for the HUD's prompt, list and marks: whole at 1920 in the table, so not changed.
   - A second factor (interface scale) goes into `Sizes` and `SIZES` of `scr/demo/sizes.rs`; `Known` holds the text size only.
   - Slices 3 and 4 as designed. In slice 3 `vh` fonts need text x interface in `sf_ui_bevy/src/text_size.rs` `enlarged` and in the measurer. The marker and enemy bar fix for `UiScale` is done already.
   - Different from the design: the row is a `Float` in percent, not a `Choice` (no words per step, a mod widens it by its `max`); no `ui.size.interface` yet.
   - The size goes on every `TextFont`, so developer panels grow too.
2. **Row 6**, the modders' page. Tests with made-up mods to copy: `mw_mods` `menu_background`, `mw_boot_bevy/src/ui_theme_mod_tests.rs`.
3. Untested in row 3: the step from the loaded profile (`mods::load`) to `UiCssSheets.mods`. Two theme switches within one reload may still leave a value of the first (not seen, by reading `sf_ui_css/src/plugin.rs` `attribute_errors`).
