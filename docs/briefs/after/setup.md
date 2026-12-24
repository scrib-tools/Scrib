# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (`docs/briefs/lanes/life.md` row 4, `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works, nobody has seen it, and it never ran over a real Morrowind:**
- **In the game, off:** `cargo run -p bevyrrowind -- --setup page` opens the page once; `ui.setup.start_page = true` in `<user data>/tunables.toml` at every start without a command, "Prepare the world again" too.
  `first_start.rs`, `setup_app.rs`, `setup_window.rs` `show_page`.
  `cargo test -p mw_boot_bevy --lib setup_app`, `cargo test -p bevyrrowind --bin bevyrrowind setup`. Check UI-START-GAME.
- The driver: `sf_ui_screens/src/start_run.rs` (`StartDriver`, `StartRunPlugin`, `StartEnd`) over `SetupRun::start_looking` and `start_mod_host.rs` (`StartModHost`). `cargo test -p sf_ui_screens --lib tests_start_run`.
- `sf_mods::ModList` (`list.rs`): switches, order, who wins a file, needs, refusals, `add_mods`. `cargo test -p sf_mods tests_list`.
- Parts as data: `sf_ui/src/setup_parts.rs`; the wiki's setup part says how. The game's eleven: `setup_steps.ron`, told by `mw_boot_bevy/src/parts.rs`.
  `cargo test -p mw_boot_bevy --lib bake::tests` runs a whole bake of an empty game; `island` there is one with land, whose bake ends well.
- The page: `sf_ui_screens/src/start_page.rs` (model, buttons, focus), `start_page_view.rs` (nodes, systems), `start_mods.rs`, `start_labels.rs`. `cargo test -p sf_ui_screens tests_start`.
- The test scene: `cargo run -p sf_ui_screens --example start_page` (Insert: six states). Check UI-START.

**Built, tested over made-up games:**
- **Leave for later:** `SetupRun::leave` / `take_back` (`sf_ui/src/setup/parts.rs`). `cargo test -p sf_ui --lib setup_parts`, `-p mw_boot_bevy --lib bake::tests`.
- **Prepare again for one part:** `Store::look_over` (`sf_bake/src/look_over.rs`), `SetupRun::prepare_again`, `bake.rs` `look_over`. `-p sf_bake --lib look_over`, and the two above..
- **The texts** by row 3 of the order: `setup-*` and `start-*` in `bevyrrowind.ftl`, the English beside them in `setup_labels.rs`, `start_labels.rs`.
- **One review of all that touches the store** (before the owner's look, for it can lose data): one fault, repaired: leaving a part after a stop called the world ready though the finished parts were not listed. Also repaired: two bakes that begin one trace log; `mods` said "stale" for a bake with a part left.

**Next** (what the review left, none loses data):
1. `look_over` leaves a file it cannot read for a bad sector in place, as it does a locked one: such a part stays "Failed".
2. A part whose product always fails keeps `PartKept::again`, so every run reads all its files again (`keep_parts`).
3. The setup screen of today obeys a part left on the new page, but does not show it.
4. The page: "Another folder", a pad legend (`legend.rs`), old mods without `mod.toml`.

**Known limits:** The switch costs a start about 27 ms. A mod cannot turn it on. Save loses comments in a profile (`Profile::save`); the game reads the content a second time after Play; the size of "Rivers and seas" leaves out the solved waters, which lie beside the store; a content list with another profile name has no products under it, so every part reads "missing"
though most would be found. Unknown: how long a look over takes in a real store. A folder without `mod.toml` (most old Morrowind mods) is not a mod for `add_mods`. The fingerprint says only that something changed: after a mod is switched every part is "to check".

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)` and `UI-START-GAME | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page before the real game; bevyrrowind --setup page (2026-12-24)`. CHANGELOG: "Start page: Play, the preparation's parts and the mods on one screen (`sf_ui_screens` `StartPage`), in the game with `--setup page` or `ui.setup.start_page`, off as shipped."
