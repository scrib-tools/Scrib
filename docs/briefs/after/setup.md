# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (row 4 of `docs/briefs/lanes/life.md` on `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, no game opens it:**
- `sf_mods::ModList` (`list.rs`): switches, order, who wins a file, needs, refusals, `add_mods`. `cargo test -p sf_mods tests_list`.
- Parts as data: `sf_ui/src/setup_parts.rs`; the wiki's setup part says how.
- The page: `sf_ui_screens/src/start_page.rs` (model, buttons, focus), `start_page_view.rs` (nodes, systems), `start_mods.rs`, `start_labels.rs`; Home, Details, Mods. `StartPage::new(model)` on a
  root with the screen `start`; presses come as `StartPageEvent`. `cargo test -p sf_ui_screens tests_start`. No legend list for the pad yet (`legend.rs`), as with the old setup screen.

**Next, in this order:**
1. **The test scene (slice 2c, not begun).** Smallest way found: an example of `sf_ui_screens` (`examples/start_page.rs`, set up as `examples/screens.rs`) with `sf_scenekit_bevy` and `sf_scenekit` as
   dev-dependencies (then `cargo hakari generate --diff`; cargo-hakari is not installed here). Insert `ActiveKit` with a `Kit::parse`d text file beside the example, one `Choice` row bound to an
   action (`KitAppExt::kit_action` gets the index, `kit_value` shows it). States: first time, preparing (progress that moves), a part left for later, a part failed, a mod added, everything
   ready. The demo answers the events itself (switch, move, save, leave). The panel opens with Ctrl+Backspace by default (`scenekit.open_key`); the example sets it to Insert. Made-up parts: `demo/sizes.rs` `start`.
   Its screen record is there too (`MORE_SCREENS`, `sizes::registry()`). Entry in `bevyrrowind/docs/visual-checks/player-ui.md`.
2. **The game's parts:** `parts` in `setup_steps.ron`; in `bake.rs` `begin_work` / `end_work` around each chain and `failed(step, line)` for each product that failed; `SetupVerbs::stocks`
   from `Store::load_manifest` grouped by step.
3. **Leave for later.** Only what lies behind `mw_bake::early::may_start` can wait: far, rocks, map, water (`early::LATER`). `run` in `mw_boot_bevy/src/bake.rs` skips those chains; `ended()`
   panics on an empty cell, so their results become optional. `save_early` already lists the old products; the end must keep them and write neither the finish nor the fingerprint. The parts
   before that point belong together: preparing one runs them all. Nothing sets `PartState::Left` yet.
4. **Prepare again** for one part: `Store::verify` its products, drop the broken ones, then 3. Today a damaged file is not noticed.
   3 and 4 can destroy data: tests on a made-up store first, then one review by a fresh agent.
5. **The switch**, off, and the game: `apps/bevyrrowind/src/main.rs` `start`, `setup_window.rs`, `first_start.rs`. With it on the page opens at every start. The host maps `ModRow` to `StartMod`
   (names for ids) and `SetupRun::parts` to the model (clocks in whole seconds, texts translated). `mw`, `morrowind-data`, `morrowind-weather` and `morrowind.esm` are the `fixed` ones of `ModList`.
   "Add mods" can open today's `SetupScreen` with a `SetupFolderPage`. The mods folder is watched, 600 ms to settle (Hookshot). Then the texts `setup-*` of `bevyrrowind.ftl` rewritten by row 3 of the order.

**Known limits:** a folder without `mod.toml` (most old Morrowind mods) is not a mod for `add_mods`. The fingerprint says only that something changed, so after a mod is switched every part reads "to check".

**Lines for the shared files:** CHANGELOG: "Start page: Play, the parts of the preparation and the mods on one screen (`sf_ui_screens` `StartPage`), not opened by the game yet."
