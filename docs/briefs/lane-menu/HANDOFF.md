# Handoff of the menu lane (2026-12-23, 00:25 UTC)

Built, all behind options with today's look as the default, none seen running:
- Row 1, main menu: `ui.main_menu.look`.
- Row 3, theme list: `ui.theme.active`, `ui.theme` records (`base/records/ui_themes.ron`, `based_on`, `shows_focus`, `styles_loading`), mods' own sheets.
- Row 2, theme `quiet`: `base/ui/themes/quiet/theme.css`.
- Row 4, first half: the HUD layout's engine, the player's file and the setting (`sf_ui/src/hud_layout.rs`, `sf_ui_bevy/src/hud_layout.rs`, `base/framework/records/hud_parts.ron`), no way for a player to use it yet.

- `AUDIT.md`, `RESEARCH.md`: read from code and sources before row 1; `[S]` = seen only as a search result.
- `DESIGN-HUD.md`, `DESIGN-SIZES.md`: what to build next, slice by slice.

## How to work here
- A first build takes about 22 minutes on the cloud machine, the game crate's tests 12 more. Start `cargo test --no-run` for the crates of the row in the background first. Environment: `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; clang and lld are installed.
- `tools/work_gate.mjs` stops an agent at 260k tokens. The first builder spent all of it reading whole documents. Give an agent one deliverable, the line numbers, and tell it to grep.
- Run clippy with `--all-targets` before a push: CI refused two small things here.

- After `cargo test --no-run` run the test programs side by side (from the crate's folder); loop a test 50 times with `xargs -P4` when it waits for files: that found two flaky ones.

## Next, in order
1. **HUD, slice 3 B: parts a mod adds** (A, the player's file and `ui.hud.layout`, is built: `HudLayout::keep(layout, profile)`). Left:
   - `HudPartDef` (`sf_ui/src/hud_layout.rs`) gets `label`, `shows: Option<HudShows>` (`Mark`, `Bar`, `Text`, `Image`), `sample`. `place_of` drops the
     place of a `move: false` part, its default too: one with `shows` must keep its own, and needs an anchor when it names none.
   - Drawing in `sf_ui_screens`: a system in `ScreenSystems::Sync` before `hud::sync_hud`, a child of each `HudScreen` root per part with `shows`,
     kept in `HudParts` by id; made and despawned when `HudLayout` changes. When the set changes, clear `HudParts::shown` and `marks_shown`,
     so `sync_hud` leaves a `Bar(id)` out of the column (and `sync_hud_marks` a `Mark(id)`, else it is twice on the screen).
     Take the bar row's spawn out of `sync_hud` as a function: themes style `.sf-hud-bar.<id>`. Images load from `sf_ui_css::CONTENT_SOURCE`;
     texts through `theme::name`, again when `UiLocalizer` changes.
   - Labels and samples of the shipped parts (`hud_parts.ron`), words in `bevyrrowind.ftl`. A mod's own `.ftl` is not read by the game yet
     (`mw_controls_bevy` `strings`, TODO there), so a mod's label is its text until then.
   - Tests: `mw_mods` (next to `a_mods_file_moves_a_hud_part_and_adds_a_layout`), and `hud.tide` with `quiet_harbour` up to the HUD's nodes and
     the options row, as `mw_boot_bevy/src/ui_theme_mod_tests.rs`; a live reload adds and removes a part.
   A mod cannot patch one part inside a `ui.hud_layout` (dots in the ids split the path): it defines a layout of its own.
2. **HUD, slice 4: the edit mode**, from the pause menu, plus an HTML sketch in `docs/reviews/`.
   Open points of the engine: no test that a moved part survives a theme's reload; the quest line stays right-aligned at a left anchor; a reply panel set to Never still lifts the toasts.
3. **Row 5, `DESIGN-SIZES.md`**, slices 1 to 4. Test first whether books are measured at 18 px and drawn at the theme's 20 px (read from code only). The marker and enemy bar fix for `UiScale` is done already.
4. **Row 6**, the modders' page. Tests with made-up mods to copy: `mw_mods` `menu_background`, `mw_boot_bevy/src/ui_theme_mod_tests.rs`.
5. Untested in row 3: the step from the loaded profile (`mods::load`) to `UiCssSheets.mods`. Two theme switches within one reload may still leave a value of the first (not seen, by reading `sf_ui_css/src/plugin.rs` `attribute_errors`).
