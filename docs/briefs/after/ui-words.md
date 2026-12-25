# Clearer words on the screen

Row `ui-words` of `NEXT.md`, lane `answers`, branch `claude/after-ui-words`, 25 December. The list: `docs/briefs/lanes/ui-words.md` on `claude/orders`.

**For the owner:** nothing to switch on. Any menu: Options, the inventory (Equipment, Inventory), the pause menu (Rest or wait), the death screen (Load last save), the first-time setup.

## Built
- 137 of the 138 texts, in the game's and the sample's words files; none had changed since the list was written. `dialogue-standing` is left to lane `menu`, as the row says.
- The Rust defaults (`sf_ui_screens/src/labels.rs`, `setup_labels.rs`, `start_labels.rs`) say the same, except where the file names Morrowind.
- The sample says Controller too, no longer Gamepad. Scene texts and check notes that quoted old words quote the new ones.
- The header of the inventory: its new names are longer, so at large text the empty left side gives its room to the weight.

## Repaired on the way (red in CI on `claude/after` since the arrows came in)
- 20 tests of `mw_rpg_bevy` (item magic, recharge, magic window): the bag's hosts were added after the app was finished, and the shot host is a plugin. Test code only.
- `mw_crime_bevy` `the_shipped_values_start_the_game...`: it refused `ai.nav.link.fighters`, a value of the walkers, which that test does not have.

## Left
- `hud-edit-hidden` is a value beside "Shown" and also a suffix "(hidden)": the HUD editor can read "Shown: hidden". It needs a second key in code.

## Lines to add
- CHANGELOG: "Clearer words in menus, options, setup and the sample: one name per thing."
