# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (row 4 of `docs/briefs/lanes/life.md` on `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, no game opens it:**
- The driver: `sf_ui_screens/src/start_run.rs` (`StartDriver`, `StartRunPlugin`, `StartEnd`) over `SetupRun::start_looking` and `start_mod_host.rs` (`StartModHost`). `cargo test -p sf_ui_screens --lib tests_start_run`.
- `sf_mods::ModList` (`list.rs`): switches, order, who wins a file, needs, refusals, `add_mods`. `cargo test -p sf_mods tests_list`.
- Parts as data: `sf_ui/src/setup_parts.rs`; the wiki's setup part says how. The game's eleven: `setup_steps.ron`, told by `mw_boot_bevy/src/parts.rs`, their sizes by `Store::sizes`.
  `cargo test -p mw_boot_bevy --lib bake::tests` runs `bake::run` whole on an empty game: usable for points 3 and 4. It has no land, so the static scene ends there with an error.
- The page: `sf_ui_screens/src/start_page.rs` (model, buttons, focus), `start_page_view.rs` (nodes, systems), `start_mods.rs`, `start_labels.rs`; Home, Details, Mods. `StartPage::new(model)` on a
  root with the screen `start`; presses come as `StartPageEvent`. `cargo test -p sf_ui_screens tests_start`. No pad legend yet (`legend.rs`).
- The test scene: `cargo run -p sf_ui_screens --example start_page` (Insert: six states; `cargo test` with the same words). Check UI-START.

**Next, in this order** (point 1, the game's parts, is done):
3. **Leave for later.** Only what lies behind `mw_bake::early::may_start` can wait: far, rocks, map, water (`early::LATER`). `run` in `mw_boot_bevy/src/bake.rs` skips those chains; `ended()`
   panics on an empty cell, so their results become optional. `save_early` already lists the old products; the end must keep them and write neither the finish nor the fingerprint. The parts
   before that point are prepared together. Nothing sets `PartState::Left` yet;
   `StartPageModel::part_by_part` offers the buttons, `StartDriver::answer` ignores them.
4. **Prepare again** for one part: `Store::verify` its products, drop the broken ones, then 3. Today a damaged file is not noticed.
   3 and 4 can destroy data: tests on a made-up store, then one review.
5. **The switch: first of all, only the game's half is left.** `Setup::Page` (`--setup page`) in `first_start.rs`; a tunable `ui.setup.start_page`, off, in `mw_boot_bevy`, its list in `CATALOG`. `main.rs` `start`: `Skip`
   first as today; then the page if `Page` or the switch, read from the base records (`presets::mod_values`, `apply_mod_values`) over a store with the player's `tunables.toml` (`store_with(&run_overrides(..))`; a bad file must
   not stop the start). Register the tunable in the game's app too, or a value in `tunables.toml` ends the game (`FailOnRefusals`). `setup_app.rs`: `add_page` beside `add` with `StartRunPlugin` and
   `StartDriver::new(SetupRun::start_looking(plan), ..)`, a record `start` in `base/records/screens.ron`, `StartEnd::Play` to `SetupEnd::Start(folder)`. `StartModHost.read`: `mods::open(&MorrowindInstall::open(folder)?, false)`
   gives `repo` and `profile`; `fixed`: `mw`, `morrowind-data`, `morrowind-weather`, `morrowind.esm`; `show`: explorer, xdg-open. Tests: the app on and off without a window, `skip` never leads to the page, `again` with the
   switch on does. Then the texts `setup-*` by row 3 of the order.

**Known limits:** Save loses comments in a profile (`Profile::save`); the page has no "Another folder"; the game reads the content a second time after Play; the size of "Rivers and seas" leaves out the solved waters, which lie beside the store; a content list with another profile name has no products under it, so every part reads "missing"
though most would be found. The sizes are read on the calling thread at each start (0.11 s for 100,000 files on Linux, Windows not measured). A folder without `mod.toml` (most old Morrowind mods) is not a mod for `add_mods`. The fingerprint says only that something changed: after a mod is switched every part is "to check".

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)`. CHANGELOG: "Start page: Play, the parts of the preparation and the mods on one screen (`sf_ui_screens` `StartPage`), not opened by the game yet."
