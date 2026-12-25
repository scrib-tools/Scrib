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

**New, 2026-12-25 06:45:**
- **Every scrolling list shows that it goes on** (`scroll_mark.rs`): a thin mark at its right edge, on every `ScrollArea` of a screen by itself, books excepted. No lane has to do
  anything; a `scroll_mark::spawn` of one's own is gone. The same measure keeps the wheel from going past the last row.
- **The first start stands on the grid** (`setup_screen.rs`): title, one column, buttons under it.
- **One look for a key's name**, a thin box, also in the bag and the crate (`kit.css` `.sf-carry-key`). `--text-number` (72 px) is the one large number of an item (asked by `items`).
- **The pull request is open: #42**, `claude/ui` into `main`. It stood in conflict with `main` (two docs), and a pull request in conflict starts no CI run.
  `main` is merged in here.

- **The modern main menu:** a long line about the last save ran under its picture on windows up to 1600 px wide; it wraps before it now. The price, **new on the clip test's list**
  (`ui_theme_sizes_tests.rs` `check`): with text at 150 % and six entries of forty letters that all have a second line, the top runs off the screen. The game has one such line.

**New, 2026-12-25 08:15:**
- **The main menu is whole without a picture**: the game's name, large (`--text-name` 88 px), from the content's Fluent file (`main-menu-title` in `base/l10n`; a mod's file
  changes it), in the modern look only; the classic one has it in its picture. A sharp picture or video of a mod still stands behind it.
- **The hard edge in its ground is gone**: the scrim's fade was one straight line that began at 69vh; it goes out in steps now (`--menu-scrim-1` to `-3`). Measured in the
  picture: no two neighbouring pixels of an empty row differ by more than 1 of 255.
- **One box for every question** (`role::QUESTION`, `.sf-question` in `kit.css`: 24 px, 28rem, solid; asked by `pause` and `options`). The rules for it in `pause.css` and
  `options.css` can go; `options.css` has another black (0, 0, 0).

**New, 2026-12-25 09:35:**
- **The first start's page stands still at whole lines** (`setup_screen.rs`, `WholeLines`): the folder list ended in half a row on 1280x720 and at 150 % text.
- **The old look shows the chosen row and the open page** (`.sf-row.selected`, `.sf-tab.selected` in `morrowind/theme.css`); the focus keeps its own colour on them.
- **A tooltip is solid** (`--quiet-solid`, also the question's ground).
- **Every button of the quiet look says that it has no mark at rest** (`.sf-button` in `quiet/theme.css`), as bevy_flair asks: its warnings "Cannot set property ... to None" are
  gone (setup screens: 11 before, 0 after). `gaps` had seen a bar stay on rows the focus had left; **not reproduced in a test here**, also not with a focus of one frame.
- `main menu classic`, long: the cut version line is meant (OpenMW's box of 280x50, on the clip test's list).

## Next, in this order
1. #42's full check of a04fe9170 (run 51703002842) is **green, all five jobs**. The next one: one push without the mark when `claude/ui` is quiet. No READY before the coordination says so (about 13:30).
   `claude/ui` moves every few minutes: merge and push at once, test after.
2. A row with a small picture at its start (`list_screen.rs` `picture_row` is one: move it into the kit); a large picture beside a title (asked by `magic`).
3. The footers of the bag, the worn view and the crate draw their own hints: these cannot be clicked. `LegendKey` on a hint's root does it.
   In the crate Esc still stands far from Enter: the five hints are spread over the width (`items`).
4. The lanes' own workarounds for `kit::row` (`flex_grow: 1`, `flex_basis: 0` in `dialogue.rs`, `rest_screen.rs`, `list_screen.rs`) can go: the kit has it.
5. A shadow or a plate for text over the open world, as a token (asked by `hud`).
6. Seen in the pictures: Load has a Back button beside the line of keys (`solid`), Options one at the upper right (`life`).

The cloud can draw: `apt-get update`, then `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev libxkbcommon-dev` (the last four also to compile at
all). The picture command: `docs/briefs/ui/pictures.md`.

## Asked of `menu` by other lanes
See the line in each `docs/briefs/ui/<part>.md`. Done: the line of keys for mouse and keys (`books`, `magic`, `options`, `services`), the question as a shared part (`pause`).

## State
In `claude/ui` since 2026-12-25, 09:55 (Bangkok), with a full check of #42 started on that push. Green in the cloud: `sf_ui_screens` whole (433), `mw_boot_bevy` `ui_theme` (37),
`mw_exterior_bevy` `menu` (66), clippy on the three, the censuses. The check of #42 to read: the run of 787caf65b (51712929485).
The clip test's list has one new line: a game's name of forty letters goes over the top on 1280x720, or in larger text; a short name is whole at every size.
Not run here: `cargo hakari`, the game. **Nobody has seen or heard any of it in the game.** Never merge while a build runs: one lint run mixed two trees and reported errors that were none.
