# Interface pass, part `options` (lane `life`): Options and Key bindings

## Faults (from the code; the pictures were never made here, see "Open")
- Eight pages, three of them about the picture (Display, Graphics, Advanced); field of view stood under Gameplay, vibration under Interface. **Changed.**
- A "Mute" row under each of seven sliders. **Gone.**
- Rows of one page ran on without a heading. **Changed.**
- Advanced showed the developers' help text for seven of nine rows ("no raster, a plain bed"). **Changed.**
- Labels in Title Case beside labels in sentence case; descriptions that repeat the label. **Changed** (labels, descriptions).
- Key bindings had its button at the foot of every page, not in Controls. A row in Controls now; **the button at the foot is still there too.**
- Both screens are framed windows of 60 x 70 %, not full screens. Open.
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
- **`claude/ui-pause`: `base/records/play_options.ron` holds `ui.setting` records, a kind the mod loader does not register** (`mw_mods/src/lib.rs`
  registers only `ui.option_page`), and nothing takes settings from that database into the options. The two rows ("I am stuck", "Arrange the HUD")
  belong in `base/ui/options.ron`, beside `setup.again`. Their ids are already in my page file, under Gameplay, Help and Interface, HUD.
- A mod cannot add an options row for the same reason. Not mine; not touched.

## Asked of `menu`
- The line of keys for the mouse (your point 2). Until then "Back" goes to the right of the tabs, as in the books (step 1 below, not built).

## Next, in this order
0. **By keys, Apply is now up to 25 steps below the window's rows**, since those stand on the long Graphics page. After a staged change the way to Apply must
   be one press (an own action in the line of keys, or the foot reached from the staged row).
1. `spawn_options` on `kit::full_screen`: tabs (`kit::tabs`) into the head, "Back" at their right end, `body` = list left and the pane right, the foot
   only Reset page, Apply, Revert. Take `OptionsPart::Keybinds`, `OptionsFocus::Keybinds` and `OptionsParts::keybinds` out (users: `tests.rs`,
   `tests_options_{pane,footer}.rs`, `tests_legend.rs`, `tests_roles.rs`). Theme tests name `sf-options-back sf-framed` (`mw_boot_bevy/src/ui_theme_quiet_tests.rs`).
2. `keybinds.rs` the same way: title, group headings, one column for keyboard and mouse and one for the pad.
3. Pictures of both screens: `git show origin/claude/ui-pictures:bevyrrowind/crates/mw_boot_bevy/examples/ui_pictures.rs` (an uncommitted local copy lies in
   that place, the Mesa driver is installed; the first build of it takes over half an hour).
4. Two or three other games, with sources.
