# The look of every screen: "quiet"

Decided by the owner on 2026-12-15 and again on 2026-12-25, after Red Dead Redemption 2. The rules here are the shared parts of
`sf_ui_screens/src/kit.rs` and `widgets.rs` and the tokens of the theme `quiet`. A screen takes the parts and the tokens and sets **no
colour, size, gap or font of its own**. Something missing: one line for lane `menu` in `docs/briefs/ui/<part>.md`; build it in
your screen until it comes.

A game may draw the same parts in other colours by a theme based on `quiet`; the shipped game does (`bevyrrowind/docs/specs/ui-golden.md`), so a colour is always a token.

A screen fills the window, or it is an object in the world (a book, a map in the hands). No small window floats over the game. The one exception is a
question with yes and no.

## The grid of a full screen

`kit::full_screen(commands, root, "sf-pause", title, colors)` gives `head`, `title` and `body`.

| Part | Place | Rule |
|---|---|---|
| Ground | whole window | near black, the game barely seen (`--quiet-ground`) |
| Edge | 6 % of the width at both sides, 6 % of the height at the top | nothing stands in it |
| Head | one line at the top | the title at the left; tabs, money or a load beside it |
| Body | the rest | one to three columns (`kit::list`); a list at the left, what is chosen at the right. Too long: the column scrolls, never the screen, and a thin mark at its right edge says that it goes on (`scroll_mark.rs`, on every `ScrollArea` by itself). At rest a `kit::list` begins and ends at a whole line; only a line of more than half the list may be cut |
| Keys | 64 px at the bottom, kept free | the line of keys (`legend.rs`) draws itself there, for mouse, keys and pad; a click on a hint is its key, so no Back button is needed. A screen says its list in `legend_of`, and draws no line of its own |

Gaps, `kit::GAP`: 4 inside a part, 8 between parts, 24 between groups, 48 between columns. No other number.
Lengths of anything that holds text are `text_px`, so they grow with the player's text size.

**The window's size.** The sizes here are for 1920x1080. On a larger window everything is drawn larger by the same share (`sf_ui::window_growth`),
on a smaller one it keeps its size. Write px, not `vh`, for anything that holds text.

## Text: three sizes

| Size | Token | Part | For |
|---|---|---|---|
| Title | `--text-title` 36 px | `kit::title_text` | the screen's name, the name of the thing it is about |
| Body | `--text-body` 20 px | `label`, rows, buttons | everything one reads |
| Small | `--text-small` 17 px | `kit::small_text` | a group's heading, a note, a count, a hint |

The one large number of a thing (an item's damage) has its own, `--text-number` 72 px: one on a screen, never words.
The game's name in the main menu has `--text-name` 88 px, and nothing else has: the menu is whole with it when no picture is sharp enough to stand behind it.

One font, the theme's. Running text is at most 640 px wide (`kit::reading_width`). Words wrap; a name is never cut unless the whole name
stands nearby.

## Colours: what each one means

| Token | Only for |
|---|---|
| `--mw-normal` | text |
| `--mw-header` | titles |
| `--quiet-muted` | side notes, values, tabs that are not open |
| `--quiet-accent` | the focus, and nothing else |
| `--quiet-better`, `--quiet-worse` | a change for the better or the worse, always with a sign or an arrow too |
| `--mw-owned` | what taking would steal |
| `--mw-dead` | what cannot be picked now |
| `--quiet-line` | thin lines around a box, a button, a tooltip |

## Parts and their states

| Part | Made by | Look |
|---|---|---|
| Row | `kit::row` | 40 px high, words left, one value right. No line between rows, no frame |
| Group | `kit::group` | small heading, 24 px above it |
| Tab | `kit::tabs`, `kit::tab` | words only; the open one is light and underlined |
| Button | `spawn_framed_button` | thin line around it; only for an act (Take all, Confirm). Going back is a key, not a button in the middle |
| Item cell | role `sf-cell`; the bag's grid (`GridPane::spawn_quiet`) | a plate, the icon, a count, one mark at most; the name stands in the tooltip or beside the grid |
| Tooltip | `kit::tip`, `kit::tip_place` | right of the thing, left where there is no room; never over the thing, never off the screen; at most 360 px wide |
| Key | `carry::spawn_key` | the key's name in a thin box, never a filled plate |
| Bar | `spawn_bar` | a thin track with its number beside it |
| Question | `widgets::Question` | in the middle, what is behind it is dim and takes no click; the harmless answer has the focus |

**States.** Hover: a light plate (`--quiet-hover`). Focus: the accent colour and a bar at the left edge. Chosen (`selected`): light text on a plate, or an underline
for a tab. Off (`disabled`, with `set_disabled`): dead text, no hover. A state is a colour or a gradient: **none changes a size, a
border width or a place.** Focus and chosen can both be seen at once.

## Pictures

The game's own art (item icons, class and birth sign pictures, pages, the title) is shown large and sharp. A small picture is never enlarged: no
frames from pictures, no small video behind a menu.

## Motion and sound

Nothing moves on hover or focus. **No screen has sounds or a way in of its own**: `sf_ui_screens/src/feel.rs` tells what happened, and a
`ui.feel` row says what it plays.

| Row | When |
|---|---|
| `screen.open` | a screen on `kit::full_screen` came: its body glides up `ui.screen.open_px` in `ui.screen.open_s` (0.2 s at most); ground and title stand still |
| `screen.move` | the focus went to another part |
| `screen.choose` | something was pressed; what follows from it (the focus moves, the screen closes) is not told again |
| `screen.back` | the screen closed by a key |
| `screen.refuse` | something that is off was pressed |

`screen.open.<screen id>` changes one screen. With "Reduce motion" nothing moves. A screen goes at once: the next key must never wait for it.
A screen without the kit's grid puts `ScreenBody` on its root. The bag keeps its rows (`inventory.*`).

## Files

The theme `quiet` is several sheets (`sheets` of the `ui.theme` record), applied in order: `theme.css` (tokens, what the old sheet needs
taken off), `kit.css` (the shared parts), then one per part: `menu`, `pause`, `options`, `start`, `loot`, `talk`, `services`, `books`, `creation`, `person`,
`magic`, `hud`, all in `bevyrrowind/base/ui/themes/quiet/`. A lane edits only its own. A rule there names the screen (`.sf-pause .sf-row`) and uses tokens.

The old look (theme `morrowind`) stays a choice in Options: its colours, pictures and frames on the same grid. It is not kept up beyond readable text.

## Where to see it

The page "shared parts" of the demo table (`sf_ui_screens/src/demo/sizes.rs`, `kit_page`) shows every part in every state. The clip test runs it at
all text sizes under both sheets.
