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
State 2026-12-23 11:15 UTC, main up to batch 6 (c18271e3e) merged in: slices 1 to 3 of row 5 are built; slice 1 of the first start is built, slice 2 is half built (below); no session at work.
**First: the first start** (`claude/orders`, `docs/briefs/lanes/menu.md`; READY by 2026-12-24 20:00 Bangkok). Design: `bevyrrowind/docs/specs/setup.md`; sketch `docs/reviews/first-start-2026-12-23.html`.
- **Slice 1 is built** (83f9a8866, aece8ccd4): `sf_ui` `progress.rs`, `setup.rs`, `setup_folders.rs`; `sf_ui_screens` `setup_screen.rs`, `setup_run.rs`, `setup_labels.rs`. No host opens it yet.
  - A host: `sf_ui::setup::setup_steps(&db)`; `SetupRun::start(SetupPlan { steps, places, verbs, choices, rules })`, verbs by `SetupVerbs::default().with(name, check, action)`; `Finished` at once = no screen.
    Else `SfScreensPlugin` + `SetupPlugin` + `SetupDriver::new(run)`, push `setup` with the root `(UiScreenRoot("setup".into()), SetupScreen::default())`, wait for `SetupEvent::Finished { complete }` or `Quit`.
  - The game must bring: a `ui.screen` record `setup`, the `ui.setup_step` records, the words (ids in `stock_words.rs`, English in `setup_labels.rs`) in its `.ftl`, `SetupLabels` in `mw_rpg_bevy`'s `stock_words_tests`,
    `sf_ui::progress::PROGRESS_TUNABLES` in the `CATALOG`, perhaps `.sf-setup*` rules in the sheets.
  - Never run: drive letters on Windows, pasting, a real drop from the system, a real mouse hit.
- **Slice 2, the real steps**: the framework's seven repairs of the review and the bake's progress and stop are built (2026-12-23). Left: b, c, d.
  - Built for it: `SetupPlan { faults, again }`, `SetupPlace::given`, `SetupKind::Folder { every: [(path, beside, missing)] }`, `SetupWhy::Again`, new words `setup-again-title`, `setup-again-note`,
    `setup-wrong-records`. `mw_boot_bevy::bake::run(.., &Progress)` leaves with `prepare::Stopped` (`downcast_ref` it into `SetupError::Stopped`). Its phases, in order: content, models, ground, nav,
    objects, far, actors, items, scripts, light, textures, scene, demand, warmup, rocks, map, water, finish. These are the `stages` ids of the record.
  - **b. The record and the verb** (planned as `mw_boot_bevy/src/first_start.rs`; that crate has sf_ui, sf_ui_screens, mw_mods, mw_install and needs no new dependency for it):
    - Records in a new `bevyrrowind/base/records/setup_steps.ron`: `Folder(holds: ["Morrowind.esm", "Data Files/Morrowind.esm"], every: ...)`. A player may give the install or its Data Files, so each archive
      needs a line beside each of the two content file paths (`(path: "Data Files/Morrowind.bsa", beside: "Data Files/Morrowind.esm")`, and so on for Tribunal and Bloodmoon).
      `ui.screen` record `setup` in `base/ui/screens.ron`. All words of `sf_ui_screens/src/stock_words.rs` `setup-*` in `base/l10n/en/bevyrrowind.ftl`.
      `PROGRESS_TUNABLES` in the `CATALOG` (`mw_devtools_bevy/src/perf/tunables.rs`), `SetupLabels` in `mw_rpg_bevy`'s `stock_words_tests`.
    - Read the two base folders only (`mw_mods::base_folders`), errors into `SetupPlan::faults`; `mw_mods::base_record_db` gives the looks (check what it does with a file that does not read).
    - The check: no `Store::profile_fingerprint(profile_name(install))` and no products in the manifest = Missing, without loading any content. Else `mods::load_content` (the game loads it anyway: keep the result
      in a shared slot for `play_options`, and drop it when the work starts), same fingerprint = Done, another = `Changed { usable: true }`. After the work take the fingerprint from `mods::profile_identity()`,
      so the check does not load a second time.
    - The remembered folder: `mw_install::candidates` gets it from the caller, after the environment, before the registry (a new `Origin::Remembered`); it stands in `<user data>/setup.ron` (`SetupChoices.folders`).
  - **c. The start** (`apps/bevyrrowind/src/main.rs` `run`, the arm without a command): `SetupRun::start`; `Finished` at once = `play` with the content already loaded. Else a small app of its own. Its UI parts as in
    `mw_boot_bevy/src/ui_theme_sizes_tests.rs` `app` (sources, `EnhancedInputPlugin, TunablesPlugin, SfUiPlugin, UiTextPlugin, SfScreensPlugin`, registry, `ui_theme::add`) plus `SetupPlugin`, a `Camera2d`,
    `UiLocalizer`, over `DefaultPlugins` (window and log as in `mw_exterior_bevy/src/exterior.rs` 433).
    At the end the exe starts itself again (one process can hold one winit loop) with a hidden flag, e.g. `--setup skip`: it goes straight to the game, or "start without" would ask for ever.
    A player who took another folder than `--morrowind` or the environment gave: the new process must get theirs.
  - **d. Options, "Prepare again"**: starts the exe again with `--setup again` (`SetupPlan::again`), which the next start drops. `SettingKind::Action` rows are skipped by the options screen (`options.rs:471`).
  - When `night/batch8-more` comes in: `bake::run` gets `full` and `ground` beside `progress`, and an early return "nothing to do"; "Prepare again" must pass `full: true`. `load_content` returns a struct.
  - Weights in the record are guesses until the laptop times a run: `bevyrrowind bake` now prints the seconds of each phase, take them from there.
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
