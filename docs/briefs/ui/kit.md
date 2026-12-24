# `kit` (lane `menu`): handoff

**Built:** the rules (`superfargoth/docs/specs/ui-style.md`), the shared parts (`sf_ui_screens/src/kit.rs`, role classes in `widgets.rs`), one sheet per part
(`bevyrrowind/base/ui/themes/quiet/*.css`, `sheets` of a `ui.theme` record), the page "shared parts" in `demo/sizes.rs`; defaults are the theme `quiet` and
the main menu `modern`, whose automatic background never enlarges the small video. A player who picked a look before keeps it.

**New, 2026-12-25 04:30 (Bangkok):**
- **The interface grows with the window** (`sf_ui::window_growth`): 2560x1440 looks like 1920x1080, drawn sharper; a smaller window keeps the sizes. Write px, not `vh`.
- **The line of keys** stands at the lower left of every menu, for mouse and keys too. A click on a hint is its key (`UiActionPress`), so **no screen needs a
  Back button**. "Select" is named on a pad only. A screen's list is in `legend_of` or its `legend()`. It is on by default now (`ui.legend.enabled`).
- **The question** (`widgets::Question`) dims what is behind it and takes the clicks there.
- **`kit::row`**: its words stood letter under letter beside a value (seen in a picture); they take the room there is now.
- **The ground** was too light: Bevy mixes light, not colour values. `--quiet-ground`, `--quiet-raised`, `--quiet-hover` are set for that.
- **The main menu** in `quiet/menu.css`: the edge of the grid, the three text sizes, the accent only for the focus.

**New, 2026-12-25 05:20:**
- **Sounds and the way in for every screen** (`sf_ui_screens/src/feel.rs`; rows `screen.*` of `ui.feel`; `ui-style.md` "Motion and sound"). No screen needs to do
  anything: moving, choosing, going back and a refusal are told by the shared layer, the body of `kit::full_screen` glides in. A screen without the grid puts `ScreenBody`
  on its root. The sounds are the original's one click, quieter for moving and going back. **Nobody has heard them**: the loudness is a guess.
- **The main menu, looked at in every state** (pictures: rest, hover, click, keys, pad, long, 1280x720, text at 75 and 150 %). Repaired: an entry that is off looked like
  the others; the game's name was smaller than the entries and out of line with them. `findings.tsv` is empty.
  Taken from others (opened in this run): OpenMW `mwgui/mainmenu.cpp` and Skyrim (notes of `jjgroenendijk/opensky`): Load and Continue only when there is a save, a question
  before Quit; Skyrim (measured in `jtattersall09403/skyrim-argonia`): the chosen entry is the light one, the others grey. No source on Red Dead Redemption 2, The Witcher 3 or
  Baldur's Gate 3 could be opened: their hosts are blocked here.

## Next, in this order
1. The pull request from `claude/ui` into `main`. **None is open.** The coordination ran CI by hand on `ci/ui1` (run 51673228577): red in `mw_exterior_bevy`, two tests that
   want the old words of the save list. `continue_names_and_pictures_the_newest_save` is repaired here.
   **For `pause` (lane `solid`):** `save_new_load_and_delete_from_the_pause_menu` (`pause_menu.rs`:1418) wants " · " after the date; the row ends with the date now.
   Open the pull request when that is in; it starts one CI run.
2. A row with a small picture at its start; a large picture beside a title (asked by `magic`).
3. The footers of the bag, the worn view and the crate draw their own hints: these cannot be clicked. `LegendKey` on a hint's root does it.
4. The lanes' own workarounds for `kit::row` (`flex_grow: 1`, `flex_basis: 0` in `dialogue.rs`, `rest_screen.rs`, `list_screen.rs`) can go: the kit has it.
5. A shadow or a plate for text over the open world, as a token (asked by `hud`).

The cloud can draw: `apt-get update`, then `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev` (the last four also to compile at
all). The picture command: `docs/briefs/ui/pictures.md`.

## Asked of `menu` by other lanes
See the line in each `docs/briefs/ui/<part>.md`. Done: the line of keys for mouse and keys (`books`, `magic`, `options`, `services`), the question as a shared part (`pause`).

## State
In `claude/ui` as 60d4a2588 (2026-12-25, with save and load, death and the pictures of the other lanes merged in).
Green in the cloud, by name: `sf_ui`, `sf_ui_bevy`, `sf_ui_screens` whole; `mw_boot_bevy` `ui_theme`; the settings test of the line of keys in `mw_rpg_bevy`; the perf panel's
scale in `mw_devtools_bevy`. Clippy: `sf_ui_bevy`, `sf_ui_screens`, `mw_boot_bevy`, `mw_devtools_bevy`. Not run: CI, the game, `cargo hakari` (`mw_devtools_bevy` has `sf_ui_bevy` as a normal
dependency now). The clip tests' lists of the main menu count for the old look only; in the quiet one it fits everywhere. **Nobody has seen any of it in the game.**
After the last changes of `menu.css`, the shared row and the ground no new picture was drawn.
