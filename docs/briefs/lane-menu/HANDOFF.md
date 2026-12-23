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
State 2026-12-23 11:15 UTC, main up to batch 6 (c18271e3e) merged in: slices 1 to 3 of row 5 are built; slice 1 of the first start is built, slice 2 lacks its wiring in `main.rs` and the Options row (below); no session at work.
**First: the first start** (`claude/orders`, `docs/briefs/lanes/menu.md`; READY by 2026-12-24 20:00 Bangkok). Design: `bevyrrowind/docs/specs/setup.md`; sketch `docs/reviews/first-start-2026-12-23.html`.
- **Slice 1 is built** (83f9a8866, aece8ccd4): `sf_ui` `progress.rs`, `setup.rs`, `setup_folders.rs`; `sf_ui_screens` `setup_screen.rs`, `setup_run.rs`, `setup_labels.rs`. No host opens it yet.
  - A host: `sf_ui::setup::setup_steps(&db)`; `SetupRun::start(SetupPlan { steps, places, verbs, choices, rules })`, verbs by `SetupVerbs::default().with(name, check, action)`; `Finished` at once = no screen.
    Else `SfScreensPlugin` + `SetupPlugin` + `SetupDriver::new(run)`, push `setup` with the root `(UiScreenRoot("setup".into()), SetupScreen::default())`, wait for `SetupEvent::Finished { complete }` or `Quit`.
  - The game must bring: a `ui.screen` record `setup`, the `ui.setup_step` records, the words (ids in `stock_words.rs`, English in `setup_labels.rs`) in its `.ftl`, `SetupLabels` in `mw_rpg_bevy`'s `stock_words_tests`,
    `sf_ui::progress::PROGRESS_TUNABLES` in the `CATALOG`, perhaps `.sf-setup*` rules in the sheets.
  - Never run: drive letters on Windows, pasting, a real drop from the system, a real mouse hit.
- **Slice 2, the real steps.** Built: the framework's repairs, the bake's progress and stop, **b** (records, words, verb, remembered folder, accepted failure) and the library half of **c**.
  **No start opens the screen yet: `main.rs` is unchanged.** Left: c's wiring, d.
  - Built: `mw_boot_bevy/src/first_start.rs` (`Setup {Look, Again, Skip}` with `parse`, `remember_folder`, `plan`, `Prepared::take`, `restart_args`, `ask_restart`, `restart`), `setup_app.rs` (`add_source`, `add`,
    `SetupEnded`), `base/records/setup_steps.ron`, `ui.screen` `setup`, `setup-*` words, `mw_install::remember` + `Origin::Remembered`, `SetupVerbs::made_from` + `SetupChoices.accepted`. Tests: `first_start_tests.rs`, `setup_app_tests.rs`.
  - **c, left, all in `apps/bevyrrowind`:**
    1. `Cli`: a hidden `--setup`, `value_parser = first_start::Setup::parse`, default `Look`; not `global`. With a command it means nothing.
    2. First line of `run`, before `playtest`: `first_start::remember_folder(cli.user_data.as_deref())`. Nothing calls it yet, so no command finds the remembered folder.
    3. The arm without a command. `Skip`: `detect_install` and `play` as today. Else `plan(cli.morrowind, setup == Again, tunables)`, tunables as in `Command::Bake` (`store_with(&run_overrides(..)?)`), and `SetupRun::start`.
       `Finished { complete: true }` at once: open the install at `run.folders().get(FOLDER_STEP)`, name it to the crash report (`detect_install` does that) and `play` with `prepared.take(folder)`;
       `play_options` calls `load` today, give it the content instead.
       Anything else: a new `setup_window.rs`, about 40 lines: `setup_app::add_source`, `DefaultPlugins` with a window (`PerfFlags::window`, `exterior.rs` 433) and the log layer, `setup_app::add(&mut app, run, mw_controls_bevy::strings())`
       (the app does not depend on that crate yet), `Camera2d`, `app.run()`. Then `ended.get()`: `Start(folder)` = `first_start::ask_restart(Setup::Skip, folder)`; `Quit` or none = end.
    4. `main`: `first_start::restart()` **after** `crash::end()`, or the new process takes the old one's mark for a crash.
    5. Tests: `--setup` parses, is hidden, and the commands parse as before.
  - Not checked for c: that the window exits while the worker thread still runs (products are written whole); keys, pad and mouse in a real window (the headless test presses Enter only).
  - **d. Options, "Prepare again", not begun.** `SettingKind::Action` rows are skipped (`options.rs:471`). The row's event calls `ask_restart(Setup::Again, None)` and exits. Simplest: offered only from the main menu's Options, where nothing is
    unsaved. `restart_args` keeps a command such as `view`: offer it only in a run without one. The words `setup-again-*` are there.
  - When `night/batch8-more` comes in: `bake::run` gets `full` and `ground` beside `progress`, and an early return "nothing to do"; "Prepare again" must pass `full: true`. `load_content` returns a struct.
    The shipped-records test reads `bake.rs` for `phase("..")` and `progress.begin("..")` and fails when a phase has no stage.
  - Weights in the record are guesses until the laptop times a run: `bevyrrowind bake` prints the seconds of each phase, take them from there.
  - The setup app takes no settings of the player's (text size, theme): the shipped values only.
Then the everyday faults of slice 3, slice 4, row 6.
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
     from the check's output, not diagnosed. Everyday words, to mend first: the options row's arrow (`sf-options-more`, 39 to 53 px) and the HUD editor's buttons (36 to 49 px) on 1280x720, a journal block (2 px) at 150/150.
     Not tried: a real slider drag in the options screen (the wait is tested with a made-up drag).
   - **Slice 4 as designed, not started.** At 150/150 on 1920x1080: Carry's tab words 5 px and facts 101 px, Wear's money 312 px and weight 111 px; Modern main menu in long words from 100/150.
   - Different from the design: the row is a `Float` in percent, not a `Choice` (no words per step, a mod widens it by its `max`).
   - The size goes on every `TextFont`, so developer panels grow too.
2. **Row 6**, the modders' page. Tests with made-up mods to copy: `mw_mods` `menu_background`, `mw_boot_bevy/src/ui_theme_mod_tests.rs`.
3. Untested in row 3: the step from the loaded profile (`mods::load`) to `UiCssSheets.mods`. Two theme switches within one reload may still leave a value of the first (not seen, by reading `sf_ui_css/src/plugin.rs` `attribute_errors`).
