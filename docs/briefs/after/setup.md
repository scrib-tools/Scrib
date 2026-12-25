# The setup screen again (branch `claude/after-setup`): state, 25 December 2026

**For the owner, to try:** `cargo run -p bevyrrowind -- --setup page` (switch `ui.setup.start_page`, off). Look for: is Play the first thing you see; is it clear in Details what is ready, what is missing and why; can you add, switch and order a mod without being told how.
Without a game: `cargo run -p sf_ui_screens --example start_page`, Insert has six states.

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

**On the shared parts since 25 December** (`superfargoth/docs/specs/ui-style.md`): title in the head, `start.css` in the theme, the line of keys in place of Back (also in the game's small app, `setup_app.rs` `under`),
the bar with its number beside it, rows without frames, red and green by class. Pictures in ten states, no finding: `cargo run -p mw_boot_bevy --example ui_pictures -- <folder> --theme quiet --screen start`.

**Next**
1. The owner's look. Until then the page stays off.
2. A file on a bad sector stays in place, its part "Failed" (`look_over`); a part that always fails reads all its files at every run (`PartKept::again`); today's setup screen does not show a part left on the new page.

**Known limits:** Save loses comments in a profile; the game reads the content twice; a content list with another profile name reads "missing" in every part; after a mod is switched every part is "to check". Mods without `mod.toml`: packed files (zip, 7z, rar) are not opened; numbered packages ("00 Core") come in as one mod a folder; their archives are read whole for each bake's check; a folder that grows from one plugin to several needs Save once.

**Merge:** in `claude/after` since 25 December . CI never ran on it. "Walking tiles" is a work of the part `paths`; `my-tunables` is no row of the mods page.
Checked: workspace clippy and the censuses on the merge; whole unit tests of `sf_ui_screens` (469), `mw_boot_bevy` (78), `sf_ui`, `sf_bake`, `sf_mods`, `mw_devtools_bevy`, `sf_sample` one merge earlier, the named ones again after it with `mw_mods` whole (30). Not run: the binary's own tests (`cargo test -p bevyrrowind --bin bevyrrowind setup`), hakari, deny.

**Lines for the shared files:** `visual-checks.md`: `UI-START | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page: six states on the panel; example start_page (2026-12-24)` and `UI-START-GAME | awaiting owner | [player-ui](visual-checks/player-ui.md) | Start page before the real game; bevyrrowind --setup page (2026-12-24)`. CHANGELOG: "Start page: Play, the preparation's parts and the mods on one screen (`sf_ui_screens` `StartPage`), in the game with `--setup page` or `ui.setup.start_page`, off as shipped."
