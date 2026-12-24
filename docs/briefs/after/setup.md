# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (`docs/briefs/lanes/life.md` row 4, `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, and it never ran over a real Morrowind:**
- **In the game, off:** `cargo run -p bevyrrowind -- --setup page` opens the page once; `ui.setup.start_page = true` in `<user data>/tunables.toml` at every start without a command, "Prepare the world again" too.
  `main.rs` `start_page`, `first_start.rs` (`Setup::Page`, `START_PAGE`, `start_page_on`), `setup_app.rs` (`add_page`, `mod_host`), `setup_window.rs` `show_page`.
  `cargo test -p mw_boot_bevy --lib setup_app`, `cargo test -p bevyrrowind --bin bevyrrowind setup`. Check UI-START-GAME.
- The driver: `sf_ui_screens/src/start_run.rs` (`StartDriver`, `StartRunPlugin`, `StartEnd`) over `SetupRun::start_looking` and `start_mod_host.rs` (`StartModHost`). `cargo test -p sf_ui_screens --lib tests_start_run`.
- `sf_mods::ModList` (`list.rs`): switches, order, who wins a file, needs, refusals, `add_mods`. `cargo test -p sf_mods tests_list`.
- Parts as data: `sf_ui/src/setup_parts.rs`; the wiki's setup part says how. The game's eleven: `setup_steps.ron`, told by `mw_boot_bevy/src/parts.rs`.
  `cargo test -p mw_boot_bevy --lib bake::tests` runs a whole bake of an empty game; `island` there is one with land, whose bake ends well.
- The page: `sf_ui_screens/src/start_page.rs` (model, buttons, focus), `start_page_view.rs` (nodes, systems), `start_mods.rs`, `start_labels.rs`; Home, Details, Mods. `StartPage::new(model)` on a
  root with the screen `start`; presses come as `StartPageEvent`. `cargo test -p sf_ui_screens tests_start`. No pad legend yet (`legend.rs`).
- The test scene: `cargo run -p sf_ui_screens --example start_page` (Insert: six states). Check UI-START.

**Next, in this order**:
3. **Leave for later: built, tested over made-up games, nobody has seen it.** `SetupRun::leave` / `take_back` (`sf_ui/src/setup/parts.rs`); the wiki says how. Try: the example's Details, or `--setup page`. Tests: `-p sf_ui setup_parts`, `-p mw_boot_bevy --lib bake::tests`.
4. **Prepare again for one part: built, tested over made-up games, nobody has seen it.** `Store::look_over` (`sf_bake/src/look_over.rs`), `SetupRun::prepare_again` (`sf_ui/src/setup/parts.rs`), `bake.rs` `look_over`.
   Try: the example's Details, or `--setup page`. Tests: `-p sf_bake --lib look_over`, `-p sf_ui --lib setup_parts`, `-p mw_boot_bevy --lib bake::tests` (whole bakes of a made-up island: stamped, left, taken back, one file damaged and made anew).
   Open: how long the look takes over a real store; it looks only at the part's own products, not at those it was made from; the solved waters check themselves. A part that is left shows "Take back" alone.
   **Next: one review of 3 and 4 together** (both can lose data), then 5.
5. The texts `setup-*` by row 3 of the order.

**Known limits:** The switch costs a start about 27 ms. A mod cannot turn it on. Save loses comments in a profile (`Profile::save`); the page has no "Another folder"; the game reads the content a second time after Play; the size of "Rivers and seas" leaves out the solved waters, which lie beside the store; a content list with another profile name has no products under it, so every part reads "missing"
though most would be found. A folder without `mod.toml` (most old Morrowind mods) is not a mod for `add_mods`. The fingerprint says only that something changed: after a mod is switched every part is "to check".

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)` and `UI-START-GAME | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page before the real game; bevyrrowind --setup page (2026-12-24)`. CHANGELOG: "Start page: Play, the preparation's parts and the mods on one screen (`sf_ui_screens` `StartPage`), in the game with `--setup page` or `ui.setup.start_page`, off as shipped."
