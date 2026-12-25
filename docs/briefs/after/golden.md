# The golden look on every screen (lane screens; branch `claude/after-golden`)

**For the owner:** start the game: every screen is in Morrowind's gold, with the frames of your own data, and what you are on is a gold strip with dark words.
Options, Interface has Golden, Quiet and Classic. Look for: are the frames sharp, do words keep clear of them, is the HUD readable on a pale sky?

State 2026-12-25: built and on by default. Spec: `bevyrrowind/docs/specs/ui-golden.md` (researched; one shipped engine and Bevy's source opened, a second shipped game not yet).
- `base/ui/themes/golden/theme.css` (colours, strip, room for the frames), `mw_boot_bevy/src/ui_frames.rs` (frames: 1.5 px a pixel of art, four texels each, long edges cut and
  mirrored; a texture pack of any size gives the same frame, finer; no frames in the data: the thin lines of Quiet stay).
- Green: the theme, frame and start page tests, the clip check of all screens in gold at every text size on 1920x1080 and the smallest window. CI never ran.
- Seen only as pictures of the test tool with drawn stand-ins for the frames (`cargo run -p mw_boot_bevy --example ui_pictures -- <folder> --theme golden --state keys`),
  by an agent, never with Morrowind's art or in the running game.

| Screen | In the game | Scene / state looked at |
|---|---|---|
| Main menu, start page, loading | start of the game | main menu, loading |
| Escape menu, options, key bindings, load | Esc, then its rows | all |
| Bag, worn view, crate, amount box | the bag's key; a crate | all |
| Talk, barter, message box, quick replies | talk to somebody | all |
| Character, level up, rest, journal, map, making | Esc menu rows, their keys | all |
| Creation | a new game | the pages of choices |
| Magic (as the general list), books, lockpicking, travel, training, repair, death, spellmaking, sweet spot | | drawn, clip check green, pictures not opened one by one |
| HUD, HUD layout | in play | prompt, bars, notices; the words over the world are the lightest gold since the pictures |

For the relay on the laptop: 1440p and 4K, real frames: seams along long windows, the thickness on buttons and key caps, one menu texture pack.

Repaired on the way:
- **Visitors at night could not come in the game:** `MwAdapter::register_kinds` did not know `sf.rpg.visitor` and `sf.rpg.loot`, so `records/visitors.ron` was refused when a game loaded.
  Now a test compares every kind of the base with those of a loaded game (`a_loaded_game_knows_every_kind_of_the_base`).
- The bake's step `collision.surface` had no part in `records/setup_steps.ron` (test red in `claude/after`).

Left: the talk window's layout is lane `menu`'s. Night camp needs its research and page (`AFTER-V1.md`, 12:15). A focused row of the character sheet has its thin bar under the strip's edge.

CHANGELOG: "Golden is the look of every screen: Morrowind's colours and frames, sharp at 1440p and 4K, the focus a gold strip; Quiet and Classic are choices". DECISIONS: "2026-12-25,
owner: golden look on everything, the default; quiet stays a choice". ROADMAP: nothing.
