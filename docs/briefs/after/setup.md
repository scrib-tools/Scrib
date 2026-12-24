# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (row 4 of `docs/briefs/lanes/life.md` on `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, no game opens it:**
- `sf_mods::ModList` (`list.rs`): switches, order, who wins a file, needs, refusals, `add_mods`. `cargo test -p sf_mods tests_list`.
- Parts as data: `sf_ui/src/setup_parts.rs`; the wiki's setup part says how.
- The page: `sf_ui_screens/src/start_page.rs` (model, buttons, focus), `start_page_view.rs` (nodes, systems), `start_mods.rs`, `start_labels.rs`; Home, Details, Mods. `StartPage::new(model)` on a
  root with the screen `start`; presses come as `StartPageEvent`. `cargo test -p sf_ui_screens tests_start`. No pad legend yet (`legend.rs`).
- The test scene: `cargo run -p sf_ui_screens --example start_page` (Insert: six states; `cargo test` with the same words). Check UI-START.

**Next, in this order:**
1. **The game's parts** (nothing written yet):
   - `bake.rs` `run`: a guard per chain, `begin_work`, and `end_work` in its `Drop`. Rocks, map and water get one each inside their shared chain, furniture and lamps too inside "actors". The stages `content` and
     `models` go to a part; `places`, `distance`, `finish` to none.
   - `failed`: every line `run` prints as failed or puts in `errors`, not only the first ten, without `ROLES_STEP`; also the map's and the waters' "not baked". A step no part has becomes an issue (`setup/parts.rs`).
   - Sizes: the file's length (as stored, often compressed) needs no reading. `Store::gc` walks `objects/` with `metadata()`; do the same. Time 100,000 files: `SetupRun::start` looks on the calling thread.
   - The test: `Machine` in `first_start_tests.rs` has an empty `Morrowind.esm` that `load_content` reads. Try `run` itself on it, untried: `Progress::works()` has the chains. Clones of a `Baker` share their register, but
     nothing lists it yet. The map and the waters have bakers of their own; `early::LATER` names the map's steps.
   - `can_wait`: far, rocks, map, water. See first whether the game reads the rock libraries (`sf_rockgen` `placed.rs`), else `without` says nothing true.
2. **For row 5 to decide:** "Save and play" with mods that need preparing. The example prepares, then plays.
3. **Leave for later.** Only what lies behind `mw_bake::early::may_start` can wait: far, rocks, map, water (`early::LATER`). `run` in `mw_boot_bevy/src/bake.rs` skips those chains; `ended()`
   panics on an empty cell, so their results become optional. `save_early` already lists the old products; the end must keep them and write neither the finish nor the fingerprint. The parts
   before that point are prepared together. Nothing sets `PartState::Left` yet.
4. **Prepare again** for one part: `Store::verify` its products, drop the broken ones, then 3. Today a damaged file is not noticed.
   3 and 4 can destroy data: tests on a made-up store, then one review.
5. **The switch**, off, and the game: `apps/bevyrrowind/src/main.rs` `start`, `setup_window.rs`, `first_start.rs`. On: the page opens at every start. The host maps `ModRow` to `StartMod`
   (names for ids) and `SetupRun::parts` to the model (clocks in whole seconds, texts translated). `mw`, `morrowind-data`, `morrowind-weather` and `morrowind.esm` are the `fixed` ones of `ModList`.
   "Add mods" can open today's `SetupScreen` with a `SetupFolderPage`. The mods folder is watched, 600 ms to settle. Then the texts `setup-*` by row 3 of the order.

**Known limits:** a folder without `mod.toml` (most old Morrowind mods) is not a mod for `add_mods`. The fingerprint says only that something changed: after a mod is switched every part is "to check".

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)`. CHANGELOG: "Start page: Play, the parts of the preparation and the mods on one screen (`sf_ui_screens` `StartPage`), not opened by the game yet."
