# Handoff: `sample` (lane `answers`, branch `claude/after-sample`)

**State, 2026-12-24:** claimed; nothing built yet, no code changed. CI never ran. What follows was read in the code, not run.
Order of the row: options and keys, then the benchmark scene, then the list of what a new game cannot do without `bevyrrowind/`.
Spec: `superfargoth/docs/specs/sample.md` ("Slices" 10b and 12, "What the engine lacks").

## Next: 10b, options and keys
**There already, only to be wired** (crate `sf_sample`):
- `OptionsScreen::new(OptionsModel::from_settings(..))`, `KeybindsScreen::new(Some("gameplay"))`, `PauseChoice::Options`; messages `OptionsEvent`
  (`Set`, `Reset`, `OpenKeybinds`, `Activate`, `Back`). Model to copy: `mw_exterior_bevy/src/pause_menu.rs` `open_options`, `host_options`.
- Keeping them: `sf_ui_bevy` `UiSettingsStore` + `UiProfile { profile, dir }` (`profile.rs` `sync_profile`): written once no menu is open, or on exit.
- Option rows are `ui.setting` records; `sf_ui::register_kinds` is already in `content.rs` `Kinds`.

**Engine piece, first commit:** `mw_rpg_bevy/src/player_options.rs` holds a generic mechanism, "a row whose id is a tunable's name sets that tunable at
`SetBy::User`" (`Rows`, `apply`, `IgnoreKeptOptions`). Move it to the framework (`sf_ui_bevy` depends on `sf_tunables_bevy` already); the game keeps its file,
its `registry()` and its tests. Then a new game's option is a row and its words.

**Traps**
1. `sf_sample/src/controls.rs` `keymap()` registers the actions with NO defaults and loads `controls.toml` as if the player had saved it. So "Reset" would
   unbind every key, and a saved profile would hold all of them. The file's inputs have to become the `ActionDef` defaults, the player's `bindings` come on
   top with `load_from`. A `[ui]` table in a mod's `controls.toml` works today and has to go on working: `register` refuses an action twice.
2. Bindings are spawned once: `controls::bind` (a fresh body only), `list.rs` `bind`, `save.rs` `bind`. After a rebind they are stale. Each needs a
   respawn when `UiKeymap` changes (model: `mw_controls_bevy/src/lib.rs` `rebind_use`).
3. `UiRegistry` always holds the engine's own rows (volume and mute per bus, start videos: `sf_ui/src/settings.rs` `builtins`). The sample has no sound and no videos,
   so these rows would do nothing: they must not show.
4. The main menu is a Menu-layer screen, so changes made there reach the file only once a game starts or on exit.
5. A mod's game (`--mod`) keeps its saves in `mods/<id>/`; its profile belongs there too. Without a save folder (`saving_in`) nothing is written.
6. Tests count entries: `tests/it/menu.rs` `leave_by(3)`, `leave_by(4)`, `entries()`, and "Resume and Quit only" without a folder.

**First rows** (tunables that exist): `sample.camera.mouse_rad`, `sample.camera.stick_radps`, `sample.camera.distance_m`, `save.on_exit`.
They need `ui.screen` records `options` and `keybinds` in `base/assets/records/ui.ron`, words in `sample.ftl`, and `ScreenLabels` in `menu.rs` `words`.

**Tests to write** (`tests/it/options.rs`, app as in `tests/it/main.rs`): a changed row moves its tunable and is there in the next run; a rebound key works at once, the old
one no longer, also after a restart; "Reset" brings back the key of `controls.toml`; a mod's `controls.toml` still replaces keys.

## After that
- Slice 12, the benchmark scene: a big generated level with the numbers of `sf_diag`. No milliseconds claimed without the laptop.
- The list: "What the engine lacks" has 22 points with their places. Add the option rows (moved by 10b) and check the line numbers, many are from 22 December.

## Lines for others
None yet (ROADMAP, CHANGELOG, DECISIONS, `docs/bugs.md`).
