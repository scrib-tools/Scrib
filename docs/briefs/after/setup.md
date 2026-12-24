# The setup screen again (branch `claude/after-setup`): state, 24 December 2026

**The owner's answer** (row 4 of `docs/briefs/lanes/life.md` on `claude/orders`): the same as Hookshot, mods included. No second sheet.

**Works (no screen yet, nothing a player can see):** `sf_mods::ModList` (`list.rs`): on and off, order, who wins a file, needs, refusals, new and missing
mods, the folder read again, `add_mods`; `Profile.known`; profiles are written whole. Tested on Linux: `sf_mods` 33, `mw_mods` 24, clippy clean on
`sf_mods`. CI never ran. Try it: `cargo test -p sf_mods tests_list`. The first commit, 8526090a8, compiles but fails clippy; the next one repairs it.

**Read, at 38b90dfe7 of `github.com/ItsNotRexed/hookshot` (public, clones from here), `builder/HookshotBuilder/`:**
- `MainWindow.xaml` 325 to 368, the launcher: small line, big title, version, one status line, then Play (green, large), "Mods + Editor", under them the link
  to the folder. `ReadyPage` 280 to 325. Building: a ring with the percentage, the rows each with a clock, "Show details", Cancel.
- `ToolsPage.xaml` 122 to 185, the mods page: Back, title; "Tick a mod to use it. A mod lower in the list wins a file two mods have. Changes apply when the game starts."; "Add
  mods", "Open mods folder"; the rows; at the foot Reload, Undo changes, Save, Save and play. A bar with Rebuild when a change needs a build. The folder is watched, 600 ms to settle.
- `ShaderStep.cs`: the one step that may be left for later; its row then says "Left to the game's first start".

**Next, in this order (a plan, nothing of it begun):**
1. **Parts as data: done in the framework** (`sf_ui/src/setup_parts.rs`, `setup/parts.rs`; the wiki's setup part says how). Left for the game, with point 2: `parts` in
   `setup_steps.ron`; in `bake.rs` `begin_work` / `end_work` around each chain and `failed(step, line)` for each product that failed; `SetupVerbs::stocks` from `Store::load_manifest`
   grouped by step. `PartState::Left` is there for the page, nothing sets it yet.
2. **Leave for later.** Only what lies behind `mw_bake::early::may_start` can wait: far, rocks, map, water (`early::LATER`). `run` in `mw_boot_bevy/src/bake.rs`
   skips those chains; `ended()` panics on an empty cell, so their results become optional. `save_early` already lists the old products; the end must keep them and write
   neither the finish nor the fingerprint. The parts before that point belong together: preparing one runs them all, and what did not change is found ready.
3. **Prepare again** for one part: `Store::verify` its products, drop the broken ones, then 2. Today a damaged file is not noticed.
   2 and 3 can destroy data: tests on a made-up store first, then one review by a fresh agent.
4. **The screen** in `sf_ui_screens`, a new file beside `setup_screen.rs`, same split (model, events, driver): title and Play, Details with the rows, the mods page. Enter is
   Play. `setup_screen.rs` has the folder list and the drop on the window to reuse for "Add mods". Strings by row 3 of the order.
   Worked out, not written (`start_page.rs`, component `StartPage`): the model is title, version, `play` (the game can start as it is), busy, trouble, `Option` of
   fraction + minutes + stopping, `Vec<PartNow>` with its texts in the player's language, and mod rows by id. The screen itself holds which of Home, Details, Mods is shown and one
   list of lines of buttons (`Vec<Vec<StartAct>>`): up and down change the line, left and right move in it. Buttons are keyed by the mod's or part's id, so the focus follows a moved mod.
   The large button is Play, or Prepare while a part that cannot wait is missing. Times left come from `SetupLabels::left`. "Add mods" can open today's `SetupScreen` with a
   `SetupFolderPage` (list, field, drop). To register: a row in `open.rs` `screens!`, its three systems and two observers in `lib.rs`, a table in `stock_words.rs`, cases in
   `demo/sizes.rs` `MENUS` and in `tests_idle.rs` `ROWS` (that one proves nothing runs at rest). Test scene: `sf_scenekit_bevy` has the Insert panel and its `Choice` rows
   (`kit_action`); as a dev-dependency an example of `sf_ui_screens` could use it, the game's scenes already do. No style sheet names `sf-setup`; roles (`sf-framed`, `sf-box`) carry the theme.
5. **The switch**, off, and the game: `apps/bevyrrowind/src/main.rs` `start`, `setup_window.rs`, `first_start.rs`. With it on the page opens at every start. The host's own
   mods (`mw`, `morrowind-data`, `morrowind-weather`) and `morrowind.esm` are the `fixed` ones of `ModList`.
6. **A test scene** with made-up parts and mods in every state, and the texts `setup-*` of `base/l10n/en/bevyrrowind.ftl` rewritten.

**Known limits:** a folder without `mod.toml` (most old Morrowind mods) is not a mod for `add_mods` and is not copied. The fingerprint says only that something changed,
never which part, so after a mod is switched every part reads "to check" until a run went through.

**Lines for the shared files:** CHANGELOG: "Mods: a list to switch and order mods over a profile (`sf_mods::ModList`), for the new start page; no screen yet."
