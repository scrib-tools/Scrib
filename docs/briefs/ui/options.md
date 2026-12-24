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
Not looked up: no source was opened in this session, so nothing here rests on one.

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
