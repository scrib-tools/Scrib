# Clearer words on the screen

Row `ui-words` of `NEXT.md`, lane `answers`, branch `claude/after-ui-words`, 25 December. The list: `docs/briefs/lanes/ui-words.md` on `claude/orders`.

**For the owner:** nothing to switch on. Any menu: Options, the inventory (Equipment, Inventory), the pause menu (Rest or wait), the death screen (Load last save), the first-time setup.

## Built
- 137 of the 138 texts, in the game's and the sample's words files; none had changed since the list was written. `dialogue-standing` is left to lane `menu`, as the row says.
- The Rust defaults (`sf_ui_screens/src/labels.rs`, `setup_labels.rs`, `start_labels.rs`) say the same, except where the file names Morrowind.
- The sample says Controller too, no longer Gamepad. Scene texts and check notes that quoted old words quote the new ones.
- The header of the inventory: its new names are longer, so at large text the empty left side gives its room to the weight.

## Left
- `hud-edit-hidden` is a value beside "Shown" and also a suffix "(hidden)": the HUD editor can read "Shown: hidden". It needs a second key in code.

## Lines to add
- CHANGELOG: "Clearer words in menus, options, setup and the sample: one name per thing."

## Tests (Linux, 25 December, on the merge with `claude/after` of 13:47)
Green: `sf_ui_screens` whole (473), the sample's `making`, `mw_rpg_bevy` alchemy, recharge, item magic, magic window, services, words (97), `mw_exterior_bevy` menus (46), `mw_boot_bevy` setup and `ui_` but one, clippy of these crates.
Red: `golden_windows_on_the_smallest`, the crafting window at 150 % text and interface with long words (`sf-craft-note`, `sf-craft-slot`). This branch does not touch that window; it came with cf5e50ebd (merge of `claude/ui-magic`). For lane `climb`.
Not run: CI, either game's window.

MERGED: `claude/after-ui-words`.
