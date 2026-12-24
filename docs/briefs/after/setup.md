# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (row 4 of `docs/briefs/lanes/life.md` on `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, no game opens it:**
- `sf_mods::ModList` (`list.rs`): switches, order, who wins a file, needs, refusals, `add_mods`. `cargo test -p sf_mods tests_list`.
- Parts as data: `sf_ui/src/setup_parts.rs`; the wiki's setup part says how. The game's eleven: `setup_steps.ron`, told by `mw_boot_bevy/src/parts.rs`, their sizes by `Store::sizes`.
  `cargo test -p mw_boot_bevy --lib bake::tests` runs `bake::run` whole on an empty game: usable for points 3 and 4. It has no land, so the static scene ends there with an error.
- The page: `sf_ui_screens/src/start_page.rs` (model, buttons, focus), `start_page_view.rs` (nodes, systems), `start_mods.rs`, `start_labels.rs`; Home, Details, Mods. `StartPage::new(model)` on a
  root with the screen `start`; presses come as `StartPageEvent`. `cargo test -p sf_ui_screens tests_start`. No pad legend yet (`legend.rs`).
- The test scene: `cargo run -p sf_ui_screens --example start_page` (Insert: six states; `cargo test` with the same words). Check UI-START.

**Next, in this order** (point 1, the game's parts, is done):
2. **For row 5 to decide:** "Save and play" with mods that need preparing. The example prepares, then plays.
3. **Leave for later.** Only what lies behind `mw_bake::early::may_start` can wait: far, rocks, map, water (`early::LATER`). `run` in `mw_boot_bevy/src/bake.rs` skips those chains; `ended()`
   panics on an empty cell, so their results become optional. `save_early` already lists the old products; the end must keep them and write neither the finish nor the fingerprint. The parts
   before that point are prepared together. Nothing sets `PartState::Left` yet.
4. **Prepare again** for one part: `Store::verify` its products, drop the broken ones, then 3. Today a damaged file is not noticed.
   3 and 4 can destroy data: tests on a made-up store, then one review.
5. **The switch**, off, and the game: `apps/bevyrrowind/src/main.rs` `start`, `setup_window.rs`, `first_start.rs`. On: the page opens at every start. The host maps `ModRow` to `StartMod`
   (names for ids) and `SetupRun::parts` to the model (clocks in whole seconds, texts translated). `mw`, `morrowind-data`, `morrowind-weather` and `morrowind.esm` are the `fixed` ones of `ModList`.
   "Add mods" can open today's `SetupScreen` with a `SetupFolderPage`. The mods folder is watched, 600 ms to settle. Then the texts `setup-*` by row 3 of the order.

**Known limits:** the size of "Rivers and seas" leaves out the solved waters, which lie beside the store; a content list with another profile name has no products under it, so every part reads "missing"
though most would be found. The sizes are read on the calling thread at each start (0.11 s for 100,000 files on Linux, Windows not measured). A folder without `mod.toml` (most old Morrowind mods) is not a mod for `add_mods`. The fingerprint says only that something changed: after a mod is switched every part is "to check".

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)`. CHANGELOG: "Start page: Play, the parts of the preparation and the mods on one screen (`sf_ui_screens` `StartPage`), not opened by the game yet."
