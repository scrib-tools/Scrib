# Interface pass, part `options` (lane `life`): Options and Key bindings

## Faults (from the code)
- Eight pages, three of them about the picture (Display, Graphics, Advanced); field of view stood under Gameplay, vibration under Interface. **Changed.**
- A "Mute" row under each of seven sliders. **Gone.**
- Rows of one page ran on without a heading. **Changed.**
- Advanced showed the developers' help text for seven of nine rows ("no raster, a plain bed"). **Changed.**
- Labels in Title Case beside labels in sentence case; descriptions that repeat the label. **Changed** (labels, descriptions).
- Key bindings had its button at the foot of every page, not in Controls. A row in Controls now; the button at the foot is gone. **Changed.**
- Both screens are framed windows of 60 x 70 %, not full screens. **Changed.**
- Key bindings: actions of the world and of the menus in one ungrouped list; no title. **Changed.**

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
- The line of keys now serves the mouse and the keyboard too. "Back" still stands at the right end of the head of both screens, because the line can be
  switched off (`ui.legend.enabled`): say whether it may go.
- A question's ground lets the words behind shine through (`--mw-panel`, 0.9; clearest in the old look, where `findings.tsv` names it for every
  question over the key bindings), and its padding comes out nearer 8 px than the 24 of `widgets::Question`.
- `kit::row` with an empty value: the label stands letter under letter (seen in the picture of an options row that only acts). `options.rs` gives the label
  a `flex_basis` and `flex_grow: 1`; the same belongs into the kit (`compose` shows the same fault).
- The old look (`morrowind`) has no text sizes for `sf-title` and `sf-small`: title, tabs and headings are all the same size there.

## Done: Options on the kit (step 0 and 1)
Full screen, tabs, groups, one column of controls of one width, acts below the list. Apply from any row by F or pad West (`UiAction::Context1`, no new key).
`OptionsFocus::Keybinds` and `Back` are gone. Pictures: `--screen "options"`: three rows of the demo table, `options` (volumes), `options page` (every kind of
row, one staged, one disabled), `options question`. The real pages with the game's words are not in the pictures: their rows come from `mw_exterior_bevy`, which
the picture program does not link.

## Red in `claude/ui` at 06:10, not of this lane
- `menu`: `ui_theme::sizes_tests::quiet_menus*` (a long main menu title at 150 % text); `content-census --check`: four names in `sf_ui_screens/src/feel.rs`:20-23.
- `gaps`: four `ui_theme::sizes_tests::*_small*`: `sf-chargen-option` is whole, off the list with it.

## Done: Key bindings on the kit
Full screen, groups, one line per action, keyboard and mouse beside the pad; how it works: `docs/wiki/engine/ui-and-menus.md` "Key bindings".
- The groups are data: the record `keybinds` in `option_pages.ron`; a mod patches it, an action no group names follows under its context.
- An empty slot is "·", because "-" is also the name of a key. An input two actions share: "!" after both names and the colour for worse.
- "Reset all" asks first, No in focus, and is dead while nothing is changed. It is for all actions, also those the screen does not show.
- The conflict question starts on Cancel (before: on Swap). What was asked about a key now dims the list and takes the clicks.
- The names of the actions are in sentence case and say what happens ("Dodge (tap) or sprint (hold)").
- Pictures: `--screen "keybinds"`, six rows of the demo table; `keybinds changed` shows other keys, a shared one, hold, reset. The game's words and groups
  are not in them (the picture program does not link `mw_controls_bevy`).
- `options page` at 1280x720: the last row does scroll fully into view (test `every_focused_option_is_whole_on_the_smallest_window`). The first
  heading did not come back on the way up; now it does, in both screens.

### Open
- **Next: a mark that a long list goes on below** (asked by `pictures`): `scroll_mark::spawn` on `sf-options-rows` and `sf-keybinds-rows`. Trap: `KeyedChildren::sync`
  ends in `replace_children` (`keyed.rs`:115), which takes the mark out of the list at every change of page: keep its entity in the parts and give it
  `ChildOf(list)` again after each sync. Test as `a_long_list_of_topics_shows_that_there_is_more` (`tests.rs`), with a change of page in it.
- No key cancels a capture; one waits 5 s (`CAPTURE_TIMEOUT`, `sf_ui/src/rebind.rs`). The words say so. A key for it is a new feature: the owner's.
- The old look has no plates behind the slots and shows "Reset" in every row, also where there is nothing to reset (the quiet sheet makes it transparent).
- "Mouse Middle" is `sf_ui`'s own name of the button, not a string of the game.
- Not seen: the owner's look, the real game, a graphics card.
