# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (`docs/briefs/lanes/life.md` row 4, `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, and it never ran over a real Morrowind:**
- **In the game, off:** `cargo run -p bevyrrowind -- --setup page` opens the page once; `ui.setup.start_page = true` in `<user data>/tunables.toml` at every start without a command, "Prepare the world again" too.
  `main.rs` `start_page`, `first_start.rs` (`Setup::Page`, `START_PAGE`, `start_page_on`), `setup_app.rs` (`add_page`, `mod_host`), `setup_window.rs` `show_page`.
  `cargo test -p mw_boot_bevy --lib setup_app`, `cargo test -p bevyrrowind --bin bevyrrowind setup`. Check UI-START-GAME.
- The driver: `sf_ui_screens/src/start_run.rs` (`StartDriver`, `StartRunPlugin`, `StartEnd`) over `SetupRun::start_looking` and `start_mod_host.rs` (`StartModHost`). `cargo test -p sf_ui_screens --lib tests_start_run`.
- `sf_mods::ModList` (`list.rs`): switches, order, who wins a file, needs, refusals, `add_mods`. `cargo test -p sf_mods tests_list`.
- Parts as data: `sf_ui/src/setup_parts.rs`; the wiki's setup part says how. The game's eleven: `setup_steps.ron`, told by `mw_boot_bevy/src/parts.rs`, their sizes by `Store::sizes`.
  `cargo test -p mw_boot_bevy --lib bake::tests` runs a whole bake of an empty game, for points 3 and 4; it has no land, so the static scene fails there.
- The page: `sf_ui_screens/src/start_page.rs` (model, buttons, focus), `start_page_view.rs` (nodes, systems), `start_mods.rs`, `start_labels.rs`; Home, Details, Mods. `StartPage::new(model)` on a
  root with the screen `start`; presses come as `StartPageEvent`. `cargo test -p sf_ui_screens tests_start`. No pad legend yet (`legend.rs`).
- The test scene: `cargo run -p sf_ui_screens --example start_page` (Insert: six states). Check UI-START.

**Next, in this order** (points 1 and 5, the game's parts and the switch, are done):
3. **Leave for later.** Only what lies behind `mw_bake::early::may_start` can wait: far, rocks, map, water (`early::LATER`). `run` in `mw_boot_bevy/src/bake.rs` skips those chains; `ended()`
   panics on an empty cell, so their results become optional. `save_early` already lists the old products; the end must keep them and write neither the finish nor the fingerprint. The parts
   before that point are prepared together. Nothing sets `PartState::Left` yet;
   `StartPageModel::part_by_part` offers the buttons, `StartDriver::answer` ignores them.
4. **Prepare again** for one part: `Store::verify` its products, drop the broken ones, then 3. Today a damaged file is not noticed.
   3 and 4 can destroy data: tests on a made-up store, then one review.
5. The texts `setup-*` by row 3 of the order.

**Known limits:** The switch costs a start about 27 ms (base records read once more; test build, Linux). A mod cannot turn it on. Save loses comments in a profile (`Profile::save`); the page has no "Another folder"; the game reads the content a second time after Play; the size of "Rivers and seas" leaves out the solved waters, which lie beside the store; a content list with another profile name has no products under it, so every part reads "missing"
though most would be found. The sizes are read on the calling thread at each start (0.11 s for 100,000 files on Linux). A folder without `mod.toml` (most old Morrowind mods) is not a mod for `add_mods`. The fingerprint says only that something changed: after a mod is switched every part is "to check".

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)` and `UI-START-GAME | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page before the real game; bevyrrowind --setup page (2026-12-24)`. CHANGELOG: "Start page: Play, the preparation's parts and the mods on one screen (`sf_ui_screens` `StartPage`), in the game with `--setup page` or `ui.setup.start_page`, off as shipped."
