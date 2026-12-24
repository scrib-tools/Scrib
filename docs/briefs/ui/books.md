# Books, notes and the journal (`claude/ui-books`, lane touch)

## What was wrong
- Journal: a small window of 1167 px on any screen; a side panel beside the book with tabs, filters and rows in another style; a second look for the same thing as the book in the hands.
- Journal: no way out for the mouse; opening Quests left the diary on the page, no quest chosen; empty lists and an empty diary were blank.
- Journal: filters and the chosen row had a light mark on light paper in `quiet` (not to be seen).
- Books: 360x480 px pages in any window, so a stamp on 2560x1440; the text 20 px whatever the screen.
- Books: no word how long a text is; one page alone still showed Previous and Next; the wheel turned nothing.

## Now
- Both cover the screen (dark ground); the paper is 84 % of its height, letters 2.2 % of it, times the player's text size.
- The side panel is gone: Journal, Quests, Topics are tabs above the book, a list lies on the left page, what one reads on the right. The way out, Take and Close stand in the line of keys only (a click on them works), no longer on the paper too.
- Quests opens the followed quest, else the first. "Nothing written yet.", "Nothing here yet."
- Books show "2 / 7"; a text of one view has only Take and Close; the wheel turns pages, in the journal too (over a list it scrolls the list). A note is one sheet, turned when it is long.
- The paper screen is in the engine (`sf_ui_screens/src/reading.rs`, `spawn_reading`); the game only hands in the text.
- Same parts as the book in the hands (`journal.hand.enabled`, `reading.hand.enabled`, still off).

## Sources
The searches named no opened source for books or journals of other games: cdprojektred.com and nexusmods.com are not reachable from here. No claim is made from memory.

Second try, 25th 05:15: gamerguides.com and en.uesp.net are closed to this session as well.

## State (25th, 05:50 Bangkok)
- The owner's point "the books' side panel goes": done, in `claude/ui`.
- The demo table has `book`, `note`, `note long`, `journal quests`, `journal topics`: pictures and clip test show them. The clip test no longer counts the unseen start of
  the next page that the reader draws below a page (`ReaderTail`).
- Tests: see the commit. No CI run of its own; nobody has seen it in the game.
- Try it: J in play; use any book or note. Pictures: `ui_pictures -- /tmp/ui --theme quiet --screen book` (`note`, `journal`).
- Open, old look only: a long quest name can lose its last line at one exact width, because Bevy measures a text at its fractional width and draws it at the rounded one.
  The clip test hit it (`journal quests`, 150 %); the old sheet's book is 0.1vh wider inside now, which moves that width and does not mend the cause.
- Red in `mw_boot_bevy` `ui_theme::sizes_tests` on the merged `claude/ui` (e06abc0f1), not from here: `gaps`: two `creation window lists` lines in the lists of known faults are
  mended and must go (`ui_theme_sizes_tests.rs`:42, :59). `menu`: the modern main menu's long title spills at 150 % text in `quiet`.
- Seen in the pictures, still open: the last topic of a long list is cut in half at the lower edge.
- Next: (1) that half line: `scroll_mark::spawn` on the journal's list, as the talk has it (mind `KeyedChildren`, which orders the list's children). (2) Pictures of the old look (`--theme morrowind`): its art needs the install, its paddings were taken from OpenMW's numbers and are unseen.
  (3) Titles as large as the kit's: one size is measured per page today (`SheetProbe`), so a book's own title is drawn as large as its text.
