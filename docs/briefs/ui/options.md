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
- Done: "Back" is gone from the head of both screens (the line of keys is the mouse's way back; test `a_click_on_the_line_leaves_options_and_key_bindings`).
- Done: the box of the four questions of these screens is the kit's `sf-question`; the copy in `options.css` is gone. In the old look every `sf-question` is black now: the rows showed through
  the three of the key bindings (`pictures.md`).
- `kit::row` with an empty value: the label stands letter under letter (seen in the picture of an options row that only acts). `options.rs` gives the label
  a `flex_basis` and `flex_grow: 1`; the same belongs into the kit (`compose` shows the same fault).
- The old look (`morrowind`) has no text sizes for `sf-title` and `sf-small`: title, tabs and headings are all the same size there.

## Done: Options on the kit (step 0 and 1)
Full screen, tabs, groups, one column of controls of one width, acts below the list. Apply from any row by F or pad West (`UiAction::Context1`, no new key).
`OptionsFocus::Keybinds` and `Back` are gone. Pictures: `--screen "options"`: three rows of the demo table, `options` (volumes), `options page` (every kind of
row, one staged, one disabled), `options question`. The real pages with the game's words are not in the pictures: their rows come from `mw_exterior_bevy`, which
the picture program does not link.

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
- Long lists show that they go on: the kit's `scroll_mark` does it for every list; the tests `a_long_page_of_options_...` and `a_long_list_of_keys_shows_that_there_is_more`.
- **Done (order of 07:12): a list ends at a whole row.** `kit::list` puts `WholeLines` (`scroll_mark.rs`) on every list of the kit, so the lists of all screens have it. At rest the first
  and the last line in sight are whole: the list gives up the part row's room below (its lower margin) and moves on to the next row above. While the stick is held it glides
  freely. A line of more than half the list (a long text) may still be cut. Test `a_list_at_rest_shows_whole_lines_only`: every screen of the demo, 1920x1080 and 1280x720, text at 100 and 150 %.
  Not covered: lists that do not come from `kit::list` (talk, bag, crate, `compose`, setup, the save's details).
  Checked on 8a8be5faa (cloud): `sf_ui_screens` (its 431 unit tests; the clip tests one lint commit earlier) and clippy. The pictures of all 98 screens, same code: faults only on
  screens that had some before (`compose`, `inventory`, `hud edit`, hover notes); not compared line by line. `ui_theme` not run again. Not seen: the game.
- Left as it is: a heading can stand alone as the last line (Options at 1280x720, "Help").
- **Next:** repairs named here for `life`; else `claude/after-setup`: merge `claude/ui` into it (it holds `main` with batch 18). Read, not done: 9 files, all small.
  - `main.rs`: both blocks. `sf_mods/src/lib.rs`: both (`PersonalMod`, `personal::*`, `is_mod`; both test modules, each under its `#[cfg(test)]`). `sizes.rs`, `sf_ui_screens/src/lib.rs`, the wiki: both.
  - `early.rs`: keep `LATER: [&str; 13] = joined(..)` and take `main`'s doc lines; `mw_bake/src/nav/first_tests.rs` then needs `&crate::early::LATER`.
  - `bake.rs`: `main`'s side (`];`, the walking tiles' chain, `let behind = ..`, `nav.add`) and with it `saw_steps`, `left_out`, `without`, `ended_or_left` of the branch. The chain "walking tiles"
    tells no part that it runs: wrap it in `tell.during` under a work of its own and name that work in the part `paths` of `setup_steps.ron` (`bake_tests.rs` checks both).
  - `mods.rs`: `main`'s `open_as(install, records, selection, mine)`, as `pub(crate)`; `setup_app.rs` calls it with `None`, keeps `values_over`, and drops `main`'s two `add_systems` lines (they are in `add`).
    `my-tunables` goes into `fixed` of `mod_host`, or the page lists it as a mod whose switch does nothing.
  - Then the start page on `kit::full_screen` as `setup_screen.rs` has it (title, small notes, `GAP`), and its line of keys (`legend_of`, `STOCK` in `tests_legend.rs`; Back only away from home).
- Checked on the merge ce4b56a7e (cloud): `sf_ui_screens` unit tests (433), its clippy, the content census, the pictures of both screens in both looks (before the merge): no finding.
  **`mw_boot_bevy` `ui_theme`: 32 pass, 4 fail, none of them ours: the four `sizes_tests` windows tests, all in `compose` (for `climb`; it came with a39abb20f / bedd99a25).**
  `ui_theme_sizes_tests.rs`: `sf-compose-step` at 75 % is whole now and has to leave the list of known faults; new in quiet at 150 %: `sf-compose-row` squeezes "Range" by 19 to 26 px.
  The next full check of `claude/ui` is red until that is repaired.
- Checked on 363db33bf (cloud): clippy of `sf_ui_screens`, `mw_boot_bevy` `ui_theme` (36), pictures without a finding; `mw_exterior_bevy` `prepare_again` (3) one commit
  before. On the merge eb6fc50b0, now in `claude/ui`: `sf_ui_screens` (427) only.
- No key cancels a capture; one waits 5 s (`CAPTURE_TIMEOUT`, `sf_ui/src/rebind.rs`). The words say so. A key for it is a new feature: the owner's.
- The old look has no plates behind the slots and shows "Reset" in every row, also where there is nothing to reset (the quiet sheet makes it transparent).
- "Mouse Middle" is `sf_ui`'s own name of the button, not a string of the game.
- Not seen: the owner's look, the real game, a graphics card.
