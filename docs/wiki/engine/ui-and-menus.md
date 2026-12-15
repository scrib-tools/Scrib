# UI and menus

## What it does
Game UI is data-driven: screens, slots, themes and settings are mod records, styled by CSS, input-routed through a
screen stack. The framework ships stock screens (dialogue, journal, inventory, trade, options, pause, main menu);
the game supplies models, a Morrowind theme and the front-end flow. A Quake-style dev console and a Features panel (Ctrl+F3) exist beside it.

## How it works
- **Core (Bevy-free)**: `superfargoth/crates/sf_ui/src/lib.rs:1` : record kinds `ui.screen/slot/column/theme/preset/
  setting` (`records`), `UiRegistry` (resolved once per mod set, conflicts reported), `ScreenStack` (layers, Common UI
  model; `input_target` `stack.rs:148`, `pauses_game` `:157`), `ViewModel`/`ListModel`, settings store, keymap, l10n.
- **Bevy glue**: `SfUiPlugin` (`sf_ui_bevy/src/lib.rs:204`): resources `UiRegistryRes`, `ScreenStackRes`,
  `UiSettingsStore`; input router (`router.rs`) gives one `bevy_enhanced_input` context per screen and activates only
  the stack target's, above gameplay priority; named UI actions and rebinding (`actions.rs`, `keybinds.rs`); toasts
  (`notify.rs`); profile sync (`profile.rs`).
- **CSS**: `sf_ui_css` is the only crate linking `bevy_flair`. `UiCssSourcePlugin` (`plugin.rs:36`, before
  `AssetPlugin`) and `UiCssPlugin`; `compose.rs:80` builds one root sheet per (theme, preset, mod set): framework,
  preset, theme, one layer per mod, player sheet. Screen roots get `preset-*`, `theme-*`, `input=kbm|gamepad` classes.
- **Stock screens**: `SfScreensPlugin` (`sf_ui_screens/src/lib.rs:127`): widgets, keyed row reconciliation, dialogue,
  journal, inventory, container, trade, service list, keybinds, save/load, pause, main menu, options, HUD. A screen is
  a `UiScreenRoot` entity plus its component, pushed on the stack; intents leave as events (`PauseMenuEvent`, ...).
- **Morrowind theme**: `mw_boot_bevy/src/ui_theme.rs:121` `add` selects `theme-morrowind`; sheet =
  `ui/morrowind/theme.css` plus tokens read from `Morrowind.ini` (`:88`, `:106`).
- **Phases**: Boot (intro videos, `mw_exterior_bevy/src/intro.rs`, first launch only, marker `intro_seen`), Frontend
  (main menu, no world), Loading, Playing (`phase.rs:67`). Release start (no subcommand) goes Frontend; `view`/`scene`
  skip to Loading.
- **Main menu**: `main_menu.rs`: Continue (newest save), New game, Load, Options, Quit; art buttons when VFS has
  `menu_*.dds`; backdrop = first of video/texture candidates via `sf_ui::resolve_backdrop`, looped `VideoPlayer`.
- **Pause menu**: `pause_menu.rs`: Esc opens (HUD screen is the input target of play); Resume, Save, Load, Options,
  Main menu, Quit; `pause = "WhileOpen"` pauses `Time<Virtual>`. The inventory, container and journal records pause too
  (U-P4, as OpenMW and Skyrim); dialogue, trade and message boxes keep the world running. Options from `ui.setting` records, stored in
  `profiles/<name>.toml` (`Machine` scope: `<user data>/machine.toml`), written on menu exit.
- **Graphics page** (tunables T5d): `mw_exterior_bevy/src/graphics_page.rs`: rows = `ui.setting` records keyed by the
  preset drivers (`sf.graphics_preset`, `sg.*`), Extremely low..Ultra, Custom shown not picked (`OptionRow::stepped`
  skips `sf_ui::CUSTOM_LEVEL`). A pick sets the driver at `User` (applied live next frame by `drive_presets`);
  `sync_rows` shows the drivers' effective levels and a restart badge on rows touching `Restart` tunables. The picks
  (not command-line or console values) are `Machine` settings, read at start as `User` requests (interactive runs).
- **Screen flow** (menus.md §7): a Menu screen `covers` the ones below it on its layer: they are hidden and not
  pickable (`sf_ui_bevy` PostUpdate: `despawn_closed_roots`, `order_screen_roots`, `hide_covered_roots`, before UI
  layout); closed roots despawn there (`UiSeenOpen`, opt-out `UiKeepWhenClosed`); handlers act only on the input target
  (`sf_ui_screens::on_target`). Windows have a fixed frame (`widgets::framed_window`, `OPTIONS_FRAME` 60% x 70%), the
  rows scroll; keybinds uses the same frame. Options footer: Key bindings, Reset page (asks first), Back. Rows honour
  `enabled_if`/`visible_if`/`order`/`format`. Graphics > **Advanced** lists player-scope feature switches
  (`mw_exterior_bevy/src/advanced_page.rs`, [feature-switches](feature-switches.md)).
- **Dialogue window** (`sf_ui_screens/src/dialogue.rs`): topic names the speaker has nothing on are plain text, as in
  `OpenMW`; a hovered link is lit only while the pointer is on it (`on_dialogue_unhover` -> `pointer_left`; BG-47/48).
- **Item grids** (`inventory.rs` `GridPane::bind`, shared by inventory and container): a cell is bound only once its
  nodes exist (a cell spawned this frame binds next frame), rows spawn at their place; icons show at open (IV-1).
  Use on a weapon/armour/clothing/tool toggles equip (`mw_rpg_bevy/src/item_use.rs`, `MwEquipRules`); the avatar's
  `EquippedHeld` follows the hands; equipped cells get the `equipped` class (theme: `menu_icon_equip.dds`).
- **Console**: `sf_console` (Bevy-free: commands, typed variables with `SetBy` priority, completion) and
  `sf_console_bevy` (`ConsolePlugin` `lib.rs:34`, `ConsoleSubmit`, `ConsoleVarChanged`). Game front end:
  `mw_devtools_bevy/src/console.rs`: backquote opens it in `view`/`scene` only; `render.*` variables, `on/off/flip`
  switches, any other line runs as MWScript.
- **Book text and messages**: `mw_ui` (Bevy-free): BOOK markup to `RichDoc`, MessageBox formatting (ported from OpenMW).

## Bevy features used
`bevy_ui`, `bevy_enhanced_input` (contexts), `bevy_flair` (CSS), `bevy_text`, `DirectionalNavigationPlugin`
(gamepad focus, `sf_ui_bevy/src/lib.rs:211`), `Time<Virtual>` pause.

## Switches and counters
Console variables (`help`, `vars`); settings `sf.intro_videos` (`first_launch`/`always`/`off`); `--off` parts do not
touch UI. `ui_frames` (`mw_boot_bevy/src/ui_frames.rs`) holds the Morrowind frame art.

## Known limits
No Credits screen. Options changes apply only where a consumer reads the store (audio and graphics pages do); the
rest are stored. No console in screenshot or benchmark runs. Visual state of menus is owner-judged (`visual-checks`, MM-1).

## Specs
`superfargoth/docs/specs/ui.md`, `menus.md`, `console.md`, `journal-ui.md`, `ui-text.md`;
`bevyrrowind/docs/specs/ui-adapter.md`.

## Inventory: the Carry view (C1, 2026-12-15)

`InventoryScreen::with_layout(InventoryLayout::Carry).with_data(data, sort)`: a full-screen view (`sf_ui_screens/src/carry.rs`:
`spawn` the layout, `sync_carry` all but the grid). The grid, focus and input are the window layout's (`inventory.rs`), with
quiet cells (`GridPane::spawn_quiet`: icon, count above 1, one marker, no name) and one focus frame moved to the focused cell.
Cells are `ui.inventory.cell_px` of a 1080 px high screen and scale with it (`InventoryGridStyle::quiet`).

- **Data** (`sf_ui_inventory/src/records.rs`): `inv.tab`, `inv.sort`, `inv.category` (rank, verbs, headline stat), `inv.stat` ->
  `InventoryData`. Defaults `base/framework/records/inventory.ron`, Morrowind's rows `bevyrrowind/base/records/inventory.ron`
  (tab labels are GMST ids). A saved file reaches an open screen (`reload_data`).
- **Scroll:** the window follows the focus on keys, pad, a new order or category only (`InventoryGrid::frame`); hover and click go
  through `point_at` and never scroll; a stack that leaves hands focus to the one now at its place (`settle_focus`).
  The wheel glides (`glide_by`, `ui.inventory.scroll_ease_s`); the scrollbar strip drags and jumps (`GridScrollbar`).
- **Item size** is a player option: `bevyrrowind/base/ui/options.ron`, rows whose id is a tunable's name
  (`mw_rpg_bevy/src/player_options.rs`); one more such option is one more row and its words.
- **Key glyphs** follow the keyboard (`KeyQ` reads A on AZERTY): `Keymap::key_names`, filled by `sf_ui_bevy/src/device.rs`
  `read_key_names` (Windows layout, real window only) and `learn_key_names`; use `Keymap::glyph` / `input_glyph`, never `sf_ui::glyph`.
- **Reserved inputs:** `Keymap::reserve("ui", "mouse:Left")` (`sf_ui_bevy/src/actions.rs`): no menu action takes the click; a
  saved binding that has it falls back to its default, a capture waits for another input.
- **Verbs:** A does the category's first verb (none: nothing is offered), RS click / C cycles the sorts. Split, pick up and
  drag are the window layout's only.
- **Game side** (`mw_rpg_bevy/src/inventory_ui.rs`): `CarryCatalog` (number and line of text), `compare_focus` (against the worn
  item), `note_new` (marker from `ItemsTaken`, cleared on focus), `CarryMemory` (last tab and sort, this session). Container and
  trade windows keep the window cells and the same tabs without Equipped.
- `inv.framing`, `framing_request` and the two camera tunables wait for the Wear view (W1): nothing moves the camera now.

Test scene `level-inventory`. Look: `.sf-carry-*` and `--quiet-*` in the theme sheet.
