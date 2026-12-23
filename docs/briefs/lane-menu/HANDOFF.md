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
State 2026-12-23 10:00 UTC: slices 1 to 3 of row 5 are built; a session is at work on the first start (setup screen).
**First: the new first row, the first start inside the game** (`claude/orders`, `docs/briefs/lanes/menu.md`; READY by 2026-12-24 20:00 Bangkok, not started). Then the everyday faults of slice 3, slice 4, row 6.
Open from the review of 08:06 UTC: the message of an unreadable HUD layout may run out behind the loading screen (`tell_unread` in `mw_player_bevy/src/hud.rs`: wait for the loading screen too); what other lanes meet
at a merge is listed there (new labels need a row in `sf_ui_screens/src/stock_words.rs`).

Row 4 is built; its notes that still hold:
   - A mod cannot patch one part inside a `ui.hud_layout` (dots in the ids split the path): it defines a layout of its own. A mod's own `.ftl` is not read
     by the game (`mw_controls_bevy` `strings`, TODO there), so its labels are the text itself.
   - The quest line stays right-aligned at a left anchor; a reply panel set to Never still lifts the toasts.
   - A part in the middle of the panel's own edge is under the panel: keys or the arrows pick it. Each wheel notch is one undo.
   - Mouse tests need real picking: `Mouse` in `tests_hud_edit.rs` (a window, a pointer, visibility set by hand).
   - A push cancels the CI run before it, and the Windows tests take about 35 minutes: hold pushes until a run you need has ended.
1. **Row 5, `DESIGN-SIZES.md`.** Slice 1 (text pass, row `ui.size.text`, books cut for the sheet's font) is built. Left, in order:
   - **Slice 2, the clip test and most boxes: built** (`scr/tests_sizes.rs`, `mw_boot_bevy/src/ui_theme_sizes_tests.rs` for the game's sheets, both at 1920x1080 and 1280x720; table
     `scr/demo/sizes.rs`, check `scr/demo/clip.rs`). `SIZES_LIST=1 ... sizes_tests --nocapture` prints what `KNOWN` should be; `SIZES_PLACES=<folder> ... the_places_at_full_size --ignored`
     writes every node's place at 100 %, for a diff before and after. The faults left stand in the `KNOWN` lists, each with its reason. In everyday words under the game's sheets: Cancel in the count window
     (39 px at 100 %, the owner's call) and the composing screen's steps at 75 %.
   - Not checked: words broken inside, except in the Classic menu; whether the rest window follows the focus when it scrolls; pictures of an install.
   - **Slice 3, the interface size: built** (`uib/interface_size.rs`, `ui.size.interface`). Its faults stand in the lists `RESIZED` and `RESIZED_SMALLEST` beside `KNOWN`, their reasons read
     from the check's output, not diagnosed. Everyday words, to mend first: the options row's arrow (`sf-options-more`, 39 to 53 px) and the HUD editor's buttons (36 to 49 px) on 1280x720, a journal block (2 px) at 150/150.
     Not tried: a real slider drag in the options screen (the wait is tested with a made-up drag).
   - **Slice 4 as designed, not started.** At 150/150 on 1920x1080: Carry's tab words 5 px and facts 101 px, Wear's money 312 px and weight 111 px; Modern main menu in long words from 100/150.
   - Different from the design: the row is a `Float` in percent, not a `Choice` (no words per step, a mod widens it by its `max`).
   - The size goes on every `TextFont`, so developer panels grow too.
2. **Row 6**, the modders' page. Tests with made-up mods to copy: `mw_mods` `menu_background`, `mw_boot_bevy/src/ui_theme_mod_tests.rs`.
3. Untested in row 3: the step from the loaded profile (`mods::load`) to `UiCssSheets.mods`. Two theme switches within one reload may still leave a value of the first (not seen, by reading `sf_ui_css/src/plugin.rs` `attribute_errors`).
