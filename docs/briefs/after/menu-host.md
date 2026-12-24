# Menu host: what any game needs of its menus moves into the engine

Row `menu-host` of `NEXT.md`, lane `answers`. Branch `claude/after-menu-host`, on `claude/after-hosts`, so it goes home after that one.
CI never ran on it. Nobody has seen either game run with it.

## Built (`superfargoth/crates/sf_menu_bevy`)
1. **Loading screen** (`loading.rs`): both games; a mod's images in `assets/loading/` are the sample's pictures.
2. **Pause menu** (`pause.rs`): opens it, lists the `ui.menu_entry` records (`sf_ui`), carries out Quit, Main menu, Options, HUD layout and the
   death screen's Main menu. A game changes the list in `PauseMenuSystems::Offer` (leave out or grey), its own choices go in `::Answer`.
   Lists: `bevyrrowind/base/records/screens.ron`, the sample's `records/ui.ron`. An unknown word: an error in the log, left out.
3. **Leaving** (`leave.rs`): exit save, notices, window button. New in the sample: its close button saves; "Saving..." is said.
   Nothing is saved before a game begins (loading screen, main menu).
4. Found on the way: hosts added after `pause_menu::add` put the shipped `ui.screen` records over a mod's. `ui_screens::add` now goes under them.

**To try it:** `cargo run -p sf_sample -- town`, Esc; close the window, start without a level: Continue is there. In the game Esc and
every entry as before. A mod: `patch(kind: "ui.menu_entry", id: "pause.quit", set: { "order": 5 })`.

**Tests passed (Linux):** `sf_menu_bevy` 4, `sf_ui` 151, `sf_sample` 120 (2 ignored), `mw_exterior_bevy` by name 68, `mw_boot_bevy` `ui_screens`; clippy on
these and `mw_controls_bevy`, `sf_ui_screens`; both censuses. After the last commit also
`sf_ui_screens`, `mw_mods`, `mw_controls_bevy`, `sf_sample` again, and `cargo hakari` (nothing to change). Not run: `cargo deny`, the rest of `mw_exterior_bevy`, `made_up_install`.
No test greys an entry through `Offer` yet.

**Merging:** clean with `origin/main`; 14 conflicts with `origin/ci/batch18` (among them `pause_menu.rs`, where its `Stuck` entry becomes a record, a line in
`PauseChoice::EVERY`, greying in `offer` and an arm in `host_pause_menu`).

## Next
- `claude/after-water-host` comes before the rest of this row (general reviewer, 25th 01:50); its handoff has the plan.
- `main_menu.rs` (its entries can be `ui.menu_entry` with another `menu`), then `quality_presets.rs` with `graphics_page.rs` (29), `host_options` (25).

## Lines to add
- CHANGELOG: "The loading screen's host is the engine's (`sf_menu_bevy`); the sample starts behind it, and a mod brings its own pictures."
- CHANGELOG: "The pause menu's host and leaving with a save are the engine's; its entries are `ui.menu_entry` records a mod adds, moves or removes."
