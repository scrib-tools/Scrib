# Interface pass, part `options` (lane `life`): Options and Key bindings

## Faults (from the code; the pictures were never made here, see "Open")
- Eight pages, three of them about the picture (Display, Graphics, Advanced); field of view stood under Gameplay, vibration under Interface. **Changed.**
- A "Mute" row under each of seven sliders. **Gone.**
- Rows of one page ran on without a heading. **Changed.**
- Advanced showed the developers' help text for seven of nine rows ("no raster, a plain bed"). **Changed.**
- Labels in Title Case beside labels in sentence case; descriptions that repeat the label. **Changed** (labels, descriptions).
- Key bindings had its button at the foot of every page, not in Controls. A row in Controls now; the button at the foot is gone. **Changed.**
- Both screens are framed windows of 60 x 70 %, not full screens. Options **changed**, key bindings open.
- Key bindings: actions of the world and of the menus in one ungrouped list; no title. Open.

## Other games
Read in their source on GitHub on 2026-12-25 (article pages did not open here). Only open games, so no Witcher 3 or Baldur's Gate 3.
- [Luanti `components.lua`](https://github.com/luanti-org/luanti/blob/master/builtin/common/settings/components.lua) (`make.key`): several keys per action, an empty field to add one, a remove button per key, a conflict told at the row. We take: the empty slot is there to be pressed, the row itself marks a conflict.
- [OpenMW `settingswindow.cpp`](https://github.com/OpenMW/openmw/blob/master/apps/openmw/mwgui/settingswindow.cpp) (`updateControlsBox`, `onResetDefaultBindings`): name left, input right, keyboard OR pad by a switch; "Reset" asks first. We take: one line per action; both devices stay side by side.
- [Veloren `controls.rs`](https://github.com/veloren/veloren/blob/master/voxygen/src/hud/settings_window/controls.rs): conflicts and empty slots by colour, "press a key" in the cell. We take: a mark for the empty slot. Not taken: colour alone.
- [Daggerfall Unity `DaggerfallControlsWindow.cs`](https://github.com/Interkarma/daggerfall-unity/blob/master/Assets/Scripts/Game/UserInterfaceWindows/DaggerfallControlsWindow.cs): primary and secondary keys on two pages, defaults only after yes. Not taken: the second page.

## The pages now
One file says what stands where: `bevyrrowind/base/records/option_pages.ron` (move a row = move its line; headings `set-group-<id>`). It works for
rows made in Rust and by mods too (`OptionPageDef::groups`, `UiRegistry::option_place`).
Graphics (overall, screen, quality in detail, extras), Sound, Controls (key bindings, looking around, controller), Gameplay (fighting, saving, help),
Interface (reading, HUD, edges of the picture, menus).
- Hidden (page `graphics_advanced`, `hidden: true`): `shadow.terrain_far.enabled` (part of Shadows, a developer's comparison) and
  `water.translucent_fog.enabled` (a repair nobody switches off). Their kept values still count. A new player switch lands there until a line names it.
- Mute: `SettingDef::replaced_by`. A file that says "muted" gives that volume 0 at load, and the mute is not saved again. The volume it had before is lost.

## For the lead
- A mod cannot add an options row: `mw_mods/src/lib.rs` registers `ui.option_page` but not `ui.setting`. Not mine; not touched.

## Asked of `menu`
- The line of keys for the mouse and the keyboard (your point 2). Until then "Back" stands at the right end of the head and Apply's key on its own button.
- `kit::row` with an empty value: the label stands letter under letter (seen in the picture of an options row that only acts). `options.rs` gives the label
  a `flex_basis` and `flex_grow: 1`; the same belongs into the kit (`compose` shows the same fault).
- The old look (`morrowind`) has no text sizes for `sf-title` and `sf-small`: title, tabs and headings are all the same size there.

## Done: Options on the kit (step 0 and 1)
Full screen, tabs, groups, one column of controls of one width, acts below the list. Apply from any row by F or pad West (`UiAction::Context1`, no new key).
`OptionsFocus::Keybinds` and `Back` are gone. Pictures: `--screen "options"`: three rows of the demo table, `options` (volumes), `options page` (every kind of
row, one staged, one disabled), `options question`. The real pages with the game's words are not in the pictures: their rows come from `mw_exterior_bevy`, which
the picture program does not link.

## Next, in this order
1. `keybinds.rs` the same way: title, group headings (from the actions' records), one column for keyboard and mouse and one for the pad. Then `OPTIONS_FRAME`
   (`options.rs`) goes, and in `docs/wiki/engine/ui-and-menus.md` its two mentions. Look at `spawn_options`, `spawn_acts` and `spawn_questions` first.
2. Two or three other games, with sources.

## For `pause` (lane `solid`), seen while merging, not touched
- `claude/ui` is red on `pause_menu::tests::save_new_load_and_delete_from_the_pause_menu` (`mw_exterior_bevy/src/pause_menu.rs`:1418): it still wants the
  subtitle to go on with " · " after the date, the new save list gives the date alone.

## Key bindings: plan (nothing built yet)
**A written, never compiled patch: `/tmp/claude-0/-home-user-Scrib/d8311ea5-2943-5eee-a91a-c744df928044/scratchpad/keybinds.patch`** (this cloud machine only; `git apply --check` is clean on
f33ca31ae). It does everything below. Start: apply, `cargo check -p sf_ui_screens --tests`, mend, look at the pictures. Without it, build by this:
- **Groups are data:** a record `ui.option_page` with the id `keybinds` in `bevyrrowind/base/records/option_pages.ron`; its rows are `<context>.<action>`. No new kind of record:
  `UiRegistry::option_page` (`sf_ui/src/registry.rs`) gives it, mods can patch it already, and a page without settings never becomes a tab. Headings `set-group-bind-<id>` in the
  `.ftl`: Moving, Looking, Using things, Fighting and magic, Windows and saves, Quick answers, List of actions, In menus. `ui.open_menu` and `ui.open_map` stand with the windows.
  An action no group names follows under its context. `ActionDef` (`sf_ui/src/keymap.rs`) has no group field and needs none.
- **Columns:** no fixed widths. Every row and the line of heads take the same shares (`flex_grow`, basis 0): name 5, slot 3 each, hold/toggle 2, reset 2; the slots of one device lie in a
  box of their own, so a head over two slots ends where they end. The heads stand outside the `kit::list`, so they stay.
- **Cells:** `KeyedChildren` takes headings and rows (`enum Line`, as in `options.rs`). Empty slot: "·", because "-" is also the name of a key. Reset is always there and keeps the focus, but its
  word is transparent until something is changed (class `off`). A conflict: a "!" after the name and the colour for worse.
- **Below:** Reset all, then a small line with what F and Enter do, only while the line of keys (pad only, `legend.rs`) is not shown; then the refusal, in the player's words (new label `needed`).
- **Capture:** no key cancels it, Escape is bindable; it runs out after 5 s (`CAPTURE_TIMEOUT`, `sf_ui/src/rebind.rs`). So the words say it: "Press a key or button for { $action }, or wait to keep the old one."
- **Question:** the focus starts on Cancel (today on Swap); the test `keybinds_capture_conflict_and_grid_focus` follows.

### Traps
- The cells get one more parent: `tests_options_pane.rs` goes from cell to row to list by `ChildOf`. `tests_roles.rs` wants WINDOW and BOX. `tests_legend.rs` reads the words of Clear and Select.
- A rule for `.modified .sf-keybinds-slot` weighs more than `:focus-visible`: give the focus rule the row's class too.
- A new word needs a field in `labels.rs`, a row in `stock_words.rs` and a line in the `.ftl`.
- `mw_controls_bevy/src/lib.rs`, `every_action_has_a_label`, names "Move Forward" and "Activate". `mw_boot_bevy/src/ui_theme_quiet_tests.rs:75` names `sf-keybinds-rows sf-box`.
- `grouped` needs a test (a record's order, an action nobody named), and one test that every action the game ships stands in a group.
- `sync_keybinds` runs only when something moved (`open.rs`), new cells can be asked for one frame later.

### Open
The build; pictures in both themes (does the font have "·"?); the wiki's line on `OPTIONS_FRAME`; whether the last row of `options page` scrolls fully into view at 1280x720.
For the lead: "Reset all" acts at once, OpenMW and Daggerfall Unity ask first.
