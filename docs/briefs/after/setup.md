# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (`docs/briefs/lanes/life.md` row 4, `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, and it never ran over a real Morrowind:**
- **In the game, off:** `cargo run -p bevyrrowind -- --setup page` opens the page once; `ui.setup.start_page = true` in `<user data>/tunables.toml` at every start without a command, "Prepare the world again" too.
  `cargo test -p mw_boot_bevy --lib setup_app`, `cargo test -p bevyrrowind --bin bevyrrowind setup`. Check UI-START-GAME.
- The driver: `sf_ui_screens/src/start_run.rs` (`StartDriver`, `StartRunPlugin`, `StartEnd`) over `SetupRun::start_looking` and `start_mod_host.rs` (`StartModHost`). `cargo test -p sf_ui_screens --lib tests_start_run`.
- `sf_mods::ModList` (`list.rs`): switches, order, who wins a file, needs, refusals, `add_mods`. `cargo test -p sf_mods tests_list`.
- Parts as data: `sf_ui/src/setup_parts.rs`; the wiki's setup part says how. The game's eleven: `setup_steps.ron`, told by `mw_boot_bevy/src/parts.rs`.
- The page: `sf_ui_screens/src/start_page.rs` (model, buttons, focus), `start_page_view.rs` (nodes, systems), `start_mods.rs`, `start_labels.rs`. `cargo test -p sf_ui_screens tests_start`.
- The test scene: `cargo run -p sf_ui_screens --example start_page` (Insert: six states). Check UI-START.

**Built, tested over made-up games:**
- **Leave for later:** `SetupRun::leave` / `take_back` (`sf_ui/src/setup/parts.rs`). `cargo test -p sf_ui --lib setup_parts`, `-p mw_boot_bevy --lib bake::tests`.
- **Prepare again for one part:** `Store::look_over` (`sf_bake/src/look_over.rs`), `SetupRun::prepare_again`, `bake.rs` `look_over`. `-p sf_bake --lib look_over`, and the two above.
- The texts by row 3: `setup-*`, `start-*` in `bevyrrowind.ftl`, the English in `setup_labels.rs`, `start_labels.rs`.
- One review of all that touches the store: its faults are repaired.
- **Mods without `mod.toml`**, as nearly every old Morrowind mod is: added, listed, switched, ordered, loaded. The hook is `ContentAdapter::folder_mods` (`sf_mods`), Morrowind's side `mw_mods/src/folder.rs`; rules and reasons in `specs/mods.md`.
  One plugin comes in on; of several each comes in off, their shared files on. `cargo test -p sf_mods -p mw_mods`. No real mod was tried.

**Next, in this order**
1. **Another game folder** from the page. Planned, nothing written: `StartPageModel` gets the folders (step, label, path, what it lacks), Details shows a row for each over the parts (`StartRow::Folder`, the nodes of a mod's row do), with the button "Another folder". `SetupRun::change_folder` (`sf_ui/src/setup.rs`) must answer in `Finished` too; the folder page and Back exist (`StartDriver::folder_model`).
2. **The pad legend** for the start page and the folder page: `legend_of` (`legend.rs`) and `STOCK` in `tests_legend.rs`; Back only away from home. Room for the bar under the mods page's last buttons. `setup_app.rs` `under` must bind `ui.legend.enabled` (today only `mw_rpg_bevy/src/feel.rs` does).
3. A file on a bad sector stays in place, its part "Failed" (`look_over`); a part that always fails reads all its files at every run (`PartKept::again`); today's setup screen does not show a part left on the new page.

**Known limits:** Save loses comments in a profile; the game reads the content twice; a content list with another profile name reads "missing" in every part; after a mod is switched every part is "to check". Mods without `mod.toml`: packed files (zip, 7z, rar) are not opened; numbered packages ("00 Core") come in as one mod a folder; their archives are read whole for each bake's check; a folder that grows from one plugin to several needs Save once.

**Merge:** clean with main 01880ee3e. With `origin/ci/batch18` 6 conflicts: `apps/bevyrrowind/src/main.rs`, `mw_bake/src/early.rs`, `mw_boot_bevy/src/{bake,mods,setup_app}.rs`, `sf_mods/src/lib.rs`. CI never ran on this branch.

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)` and `UI-START-GAME | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page before the real game; bevyrrowind --setup page (2026-12-24)`. CHANGELOG: "Start page: Play, the preparation's parts and the mods on one screen (`sf_ui_screens` `StartPage`), in the game with `--setup page` or `ui.setup.start_page`, off as shipped."
