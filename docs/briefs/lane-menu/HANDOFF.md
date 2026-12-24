# Handoff of the menu lane (2026-12-23)

**2026-12-24, 18:00 Bangkok: the three small rows of `claude/orders` are built, do not build them again.** "I am stuck" (`mw_player_bevy/src/unstuck.rs`, `sf_nav_bevy/src/free_place.rs`,
`sf_controller/src/standing.rs`), the row "Ground relief" (`TERRAIN_RELIEF`) beside "Blend objects into the ground". READY as abb426e29, CI green.
**19:20: the six later points of its review are repaired, tests by name green** (a second press leads out of a pit, a save made in a wall, an arrival spot whose ground is not loaded, the fall that went on, seated or climbing = grey,
the lost line in the wiki). Left from it: a grate of thin bars may let the way through (the test for a wall is one ray).
**21:20: the review of eba37d0e2 has nothing to fix and one later point, left open:** a save made in a pit, loaded, is not led out by any number of presses (the arrival spot is the pit too).
The review's cure (`Way::Any` on a repeated press) is not enough by reading: `nearest_free_place` allows no place more than a step above the body, and a real pit's rim is higher. It also would lead out of a locked
room. What fits: a third way, up, across and down, only where nothing is overhead. Version 1 stays at abb426e29.

Built, all behind options with today's look as the default, none seen running:
- Row 1, main menu: `ui.main_menu.look`.
- Row 3, theme list: `ui.theme.active`, `ui.theme` records (`base/records/ui_themes.ron`, `based_on`, `shows_focus`, `styles_loading`), mods' own sheets.
- Row 2, theme `quiet`: `base/ui/themes/quiet/theme.css`.
- Row 4: the HUD layout's engine, the player's file, the setting, and parts a mod adds (`sf_ui/src/hud_layout.rs`, `sf_ui_bevy/src/hud_layout.rs`, `sf_ui_screens/src/hud_shown.rs`, `base/framework/records/hud_parts.ron`), and the edit mode by keys, pad and mouse (pause menu, HUD layout; check HL-1).

- `AUDIT.md`, `RESEARCH.md`: read from code and sources before row 1; `[S]` = seen only as a search result.
- `DESIGN-HUD.md`, `DESIGN-SIZES.md`: what to build next, slice by slice.

- Character creation as in the original (`bevyrrowind/docs/specs/chargen-classic.md`, its as-built lines): **pieces 1 to 4 built**, off (`show: tabs`), never run in the game.
  To see them: `show: windows` in `base/records/chargen.ron`, New Game; or `chargen screen windows` in a running game.
  - Left: piece 5 (pictures, voice, tooltips, the review's columns), then slice 2 (the opening by the original's scripts).
  - For the owner: windows as default or not, the suggested name, Back in a question.
  - Repaired (review of 35e3fc6a1): a class of the player's own is kept, the class menu says its name and has a Done then (`chargen_ways.rs` `kept`); Back from a way keeps it (`to_menu`). `apply_identity` tells the talk itself.
  - Not proven: `sf_ui_screens/src/quest_line.rs:271` reads a text's broken lines the way the size check did before ad278ad3b and may cut a line wrongly.

State 2026-12-24 15:20 Bangkok: `main` with batch 11 is merged in. Only repairs until the 25th. Known and left: Stop in the bake's long stages (`places`, `distance`) waits for the parts
already running, since some steps keep a result made without its input (`mw_boot_bevy/src/bake.rs`, the comment at `gate`); a gate per part would need each chain checked for that first.

## How to work here
- A fresh container lacks libraries: `apt-get update && apt-get install -y libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev`.
- A first build takes about 22 minutes on the cloud machine, the game crate's tests 12 more. Start `cargo test --no-run` for the crates of the row in the background first. Environment: `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`; clang and lld are installed.
- `tools/work_gate.mjs` stops an agent at 260k tokens. The first builder spent all of it reading whole documents. Give an agent one deliverable, the line numbers, and tell it to grep.
- Run clippy with `--all-targets` before a push: CI refused two small things here.

- After `cargo test --no-run` run the test programs side by side (from the crate's folder); loop a test 50 times with `xargs -P4` when it waits for files: that found two flaky ones.

## Next, in order
State 2026-12-23 11:15 UTC, main up to batch 6 (c18271e3e) merged in: slices 1 to 3 of row 5 are built; the first start is built, both slices; no session at work.
**First: the first start** (`claude/orders`, `docs/briefs/lanes/menu.md`; READY by 2026-12-24 20:00 Bangkok). Design: `bevyrrowind/docs/specs/setup.md`; sketch `docs/reviews/first-start-2026-12-23.html`.
- **Slice 1 is built** (83f9a8866, aece8ccd4): `sf_ui` `progress.rs`, `setup.rs`, `setup_folders.rs`; `sf_ui_screens` `setup_screen.rs`, `setup_run.rs`, `setup_labels.rs`. No host opens it yet.
  - A host: `sf_ui::setup::setup_steps(&db)`; `SetupRun::start(SetupPlan { steps, places, verbs, choices, rules })`, verbs by `SetupVerbs::default().with(name, check, action)`; `Finished` at once = no screen.
    Else `SfScreensPlugin` + `SetupPlugin` + `SetupDriver::new(run)`, push `setup` with the root `(UiScreenRoot("setup".into()), SetupScreen::default())`, wait for `SetupEvent::Finished { complete }` or `Quit`.
  - The game must bring: a `ui.screen` record `setup`, the `ui.setup_step` records, the words (ids in `stock_words.rs`, English in `setup_labels.rs`) in its `.ftl`, `SetupLabels` in `mw_rpg_bevy`'s `stock_words_tests`,
    `sf_ui::progress::PROGRESS_TUNABLES` in the `CATALOG`, perhaps `.sf-setup*` rules in the sheets.
  - Never run: drive letters on Windows, pasting, a real drop from the system, a real mouse hit.
- **Slice 2, the real steps.** Built: the framework's repairs, the bake's progress and stop, **b** (records, words, verb, remembered folder, accepted failure) and the library half of **c**.
  - Built: `mw_boot_bevy/src/first_start.rs` (`Setup {Look, Again, Skip}` with `parse`, `remember_folder`, `plan`, `Prepared::take`, `restart_args`, `ask_restart`, `restart`), `setup_app.rs` (`add_source`, `add`,
    `SetupEnded`), `base/records/setup_steps.ron`, `ui.screen` `setup`, `setup-*` words, `mw_install::remember` + `Origin::Remembered`, `SetupVerbs::made_from` + `SetupChoices.accepted`. Tests: `first_start_tests.rs`, `setup_app_tests.rs`.
  - **c is wired** (`main.rs` `start`, `setup_window.rs`): `--setup look|again|skip`, hidden; `restart()` after `crash::end()`.
  - Not checked for c: that the window exits while the worker thread still runs (products are written whole); keys, pad and mouse in a real window (the headless test presses Enter only).
  - **d is built**: the row `setup.again` (`base/ui/options.ron`), generic action rows in `sf_ui_screens/src/options.rs`, `mw_exterior_bevy/src/prepare_again.rs`. Main menu's Options only, in a run without a command. A damaged
    product file is not noticed by a bake (`Store::contains` looks for the file only). Not seen running: the real restart of the program.
  - `main` with batches 8 and 9 is merged in (2026-12-24): the bake runs its parts side by side, so the bar has five stages (`places` and `distance` are many parts each), resolved
    as on `claude/together` (`prepare.rs` `side_by_side`, `sf_bake` `Chain::unless`). "Prepare again" passes `full: true`. The screens are lines in `base/records/screens.ron`.
    The shipped-records test reads `bake.rs` for `phase("..")` and `progress.begin("..")` and fails when a phase has no stage.
  - The review of c6206f9f6 found two things, both repaired: a folder without its archives is told, not refused (`expects` in the record, `SetupRun::lacking`), and in character creation Confirm leads to
    a name never asked for (`ChargenTab::must_see`). Not tried on an install with unpacked archives. Its later points, open:
    - "Your mods have changed" also after an update of the game or an edit of its own files: the fingerprint takes every file of every layer (`sf_mods/src/load.rs`), and the game's folders are layers.
    - `bevyrrowind bake` does not clear `SetupChoices.begun`: after a stopped preparation and a whole run of the command, the "stopped" page comes once more. To clear it the command must know that it did the same
      folder and cache.
    - "Start anyway" after a failure before anything was saved hides that the older data is older than the mods, until the content changes again (`start_without`, `accepted`): a choice for the owner, ask at every start or once.
    - A wrong folder in `BEVYRROWIND_MORROWIND` asks at every start: a given folder that is refused comes before the remembered answer (`SetupRun::start`). Command line and environment have one `given` today.
  - Weights in the record are guesses until the laptop times a run: `bevyrrowind bake` prints the seconds of each phase, take them from there.
  - The setup app takes no settings of the player's (text size, theme): the shipped values only.
Then slice 4, not begun. Row 6 (the modders' page) is built.
From the review of 08:06 UTC: what other lanes meet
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
     from the check's output, not diagnosed. The three in everyday words are mended:
     the options row's controls go below a label with less than 160 px beside them (names stood letter under letter on 1280x720 at 100 % too); the HUD editor's buttons
     stand apart by margins (a `column_gap` broke the line by a rounding error); a journal page counts a block's height as drawn, rounded up. Long words left: `sf-journal-block` at 150/150, off the screen.
     Not tried: a real slider drag in the options screen (the wait is tested with a made-up drag).
   - **Slice 4 as designed, not started.** At 150/150 on 1920x1080: Carry's tab words 5 px and facts 101 px, Wear's money 312 px and weight 111 px; Modern main menu in long words from 100/150.
   - Different from the design: the row is a `Float` in percent, not a `Choice` (no words per step, a mod widens it by its `max`).
   - The size goes on every `TextFont`, so developer panels grow too.
2. **Row 6, the modders' page: built** (`docs/wiki/engine/modding-the-interface.md`; `mw_boot_bevy/src/modding_page_tests.rs` loads every example from the page's text; a block
   without a file name or without a test fails). Found by it, not mended: a mod's `ui.setting` rows never reach Options. `mw_rpg_bevy/src/player_options.rs` `registry` reads the base's
   `ui/options.ron` only, and its `Rows` drive only those tunables; a row's `label` that is plain text would show as the id made readable (`sf_ui_screens/src/options.rs` `from_settings`).
   A mod's `ui.screen` records are not read either.
3. Untested in row 3: the step from the loaded profile (`mods::load`) to `UiCssSheets.mods`. Two theme switches within one reload may still leave a value of the first (not seen, by reading `sf_ui_css/src/plugin.rs` `attribute_errors`).
