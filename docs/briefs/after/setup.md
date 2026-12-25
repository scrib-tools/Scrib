# The setup screen again (branch `claude/after-setup`): state, 25 December 2026

**The owner's answer** (`docs/briefs/lanes/life.md` row 4, `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, and it never ran over a real Morrowind:**
- **In the game, off:** `cargo run -p bevyrrowind -- --setup page` opens the page once; `ui.setup.start_page = true` in `<user data>/tunables.toml` at every start without a command, "Prepare the world again" too.
  `cargo test -p mw_boot_bevy --lib setup_app`, `cargo test -p bevyrrowind --bin bevyrrowind setup`. Check UI-START-GAME.
- The driver `sf_ui_screens/src/start_run.rs`, the mods `start_mod_host.rs` over `sf_mods::ModList`; the page `start_page.rs`, `start_page_view.rs`, `start_mods.rs`, `start_labels.rs`. `cargo test -p sf_ui_screens --lib tests_start`.
- Parts as data: `sf_ui/src/setup_parts.rs`, the game's `setup_steps.ron` and `mw_boot_bevy/src/parts.rs`; the wiki's setup part says how.
- The test scene: `cargo run -p sf_ui_screens --example start_page` (Insert: six states). Check UI-START.

**Built, tested over made-up games:**
- **Leave for later:** `SetupRun::leave` / `take_back` (`sf_ui/src/setup/parts.rs`). `cargo test -p sf_ui --lib setup_parts`, `-p mw_boot_bevy --lib bake::tests`.
- **Prepare again for one part:** `Store::look_over` (`sf_bake/src/look_over.rs`), `SetupRun::prepare_again`, `bake.rs` `look_over`. `-p sf_bake --lib look_over`, and the two above.
- The texts by row 3: `setup-*`, `start-*` in `bevyrrowind.ftl`, the English in `setup_labels.rs`, `start_labels.rs`.
- One review of all that touches the store: its faults are repaired.
- **Mods without `mod.toml`**, as nearly every old Morrowind mod is: added, listed, switched, ordered, loaded. The hook is `ContentAdapter::folder_mods` (`sf_mods`), Morrowind's side `mw_mods/src/folder.rs`; rules and reasons in `specs/mods.md`.
  One plugin comes in on; of several each comes in off, their shared files on. `cargo test -p sf_mods -p mw_mods`. Those tests, `tests_start`, `setup_app` and clippy of what it touches pass. No real mod was tried.
- **Another game folder** from Details at any time: the wiki's setup part. An optional folder that was skipped has no row, so it cannot be taken there. `cargo test -p sf_ui --lib setup`, `-p sf_mods --lib list`, `-p sf_ui_screens --lib tests_start`.

**Next, in this order**
1. **The start page on the kit** (`docs/specs/ui-style.md` in `superfargoth`; `setup_screen.rs` `spawn_setup_screen` is the pattern). Read, not begun:
   - `start_page_view.rs` `spawn_start_page`: `kit::full_screen(root, "sf-start", ..)` with an opaque ground, its title for ours, version, sizes, clocks and causes as `kit::small_text`, `text_px(GAP[..])` for every px gap, rows without a frame (`role::BOX` goes), the percentage as a title.
   - The rows' list with `WholeLines` (`scroll_mark.rs`); it was not checked how that behaves on the home page, whose list does not grow (`flex_grow` 0).
   - `StartAct::Back` leaves the page: the line of keys has it. Then `navigate` must scroll also where nothing has the focus, and `tests_start.rs` names Back in six places.
   - `legend_of` (`legend.rs`) and `STOCK` (`tests_legend.rs`): Select, and Back only away from home. `setup_app.rs` `under` must bind `ui.legend.enabled` to `LegendShown` (today only `mw_rpg_bevy/src/feel.rs` does), or neither setup screen has a line of keys in the game.
   - Then the pictures: `cargo run -p mw_boot_bevy --example ui_pictures -- <folder> --theme quiet --screen start`.
2. A file on a bad sector stays in place, its part "Failed" (`look_over`); a part that always fails reads all its files at every run (`PartKept::again`); today's setup screen does not show a part left on the new page.

**Known limits:** Save loses comments in a profile; the game reads the content twice; a content list with another profile name reads "missing" in every part; after a mod is switched every part is "to check". Mods without `mod.toml`: packed files (zip, 7z, rar) are not opened; numbered packages ("00 Core") come in as one mod a folder; their archives are read whole for each bake's check; a folder that grows from one plugin to several needs Save once.

**Merge:** `claude/ui` d7e23ed51 (with `main`, batch 18) is in since 25 December. CI never ran on this branch. New with it: "walking tiles" is a work of the part `paths` (`bake.rs`, `setup_steps.ron`); `my-tunables` is no row of the mods page.
Checked on d0d2a5492 (cloud): all unit tests of `sf_ui_screens` (456), `mw_boot_bevy` (77), `sf_mods` (43), `mw_mods` (28), `mw_bake` `nav::first` (6); clippy of these and of the binary `bevyrrowind`. Not run: the binary's own tests, `sf_ui`, `sf_bake`, the pictures.

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)` and `UI-START-GAME | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page before the real game; bevyrrowind --setup page (2026-12-24)`. CHANGELOG: "Start page: Play, the preparation's parts and the mods on one screen (`sf_ui_screens` `StartPage`), in the game with `--setup page` or `ui.setup.start_page`, off as shipped."
