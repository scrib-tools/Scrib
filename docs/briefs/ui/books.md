# Books, notes and the journal (`claude/ui-books`, lane touch)

## What was wrong
- Journal: a small window of 1167 px on any screen; a side panel beside the book with tabs, filters and rows in another style; a second look for the same thing as the book in the hands.
- Journal: no way out for the mouse; opening Quests left the diary on the page, no quest chosen; empty lists and an empty diary were blank.
- Journal: filters and the chosen row had a light mark on light paper in `quiet` (not to be seen).
- Books: 360x480 px pages in any window, so a stamp on 2560x1440; the text 20 px whatever the screen.
- Books: no word how long a text is; one page alone still showed Previous and Next; the wheel turned nothing.

## Now
- Both cover the screen (dark ground); the paper is 84 % of its height, letters 2.2 % of it, times the player's text size.
- The side panel is gone: Journal, Quests, Topics are tabs above the book, a list lies on the left page, what one reads on the right. "Back" at the right of the tabs.
- Quests opens the followed quest, else the first. "Nothing written yet.", "Nothing here yet."
- Books show "2 / 7"; a text of one view has only Take and Close; the wheel turns pages. A note is one sheet, turned when it is long.
- Same parts as the book in the hands (`journal.hand.enabled`, `reading.hand.enabled`, still off).

## Sources
The searches named no opened source for books or journals of other games: cdprojektred.com and nexusmods.com are not reachable from here. No claim is made from memory.

## Asked of `menu`
- The line of buttons (`legend.rs`) for keyboard and mouse too, not only on a pad: its 64 px are kept free below the paper.

## State (25th, 04:05 Bangkok)
- The owner's point "the books' side panel goes": done. In `claude/ui`.
- Tests: `sf_ui_screens`, `sf_ui_bevy` whole; `mw_boot_bevy` `ui_`; `mw_rpg_bevy` `reading journal stock_words`. Clippy clean on these four. No line for the journal is left in the
  clip test's lists of known faults. No CI run of its own; nobody has seen it in the game.
- Repaired with it: a book cut before its font was read stayed blank (`text_measure.rs`).
- Try it: J in play; use any book or note. Pictures: `ui_pictures -- /tmp/ui --theme quiet --screen journal` (`pictures.md`).
- Next: (1) a row for a book and a note in the demo table (`demo/sizes.rs`), so that the clip test and the pictures show them; only the journal is there. (2) Pictures of the
  old look (`--theme morrowind`): its art needs the install, its paddings were taken from OpenMW's numbers and are unseen. (3) Titles as large as the kit's: one size is
  measured per page today (`SheetProbe`). (4) A page's `<` and `>` in the game's words. (5) The wheel turns books, not yet the journal.
