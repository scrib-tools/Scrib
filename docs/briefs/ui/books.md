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
- The line of buttons (`legend.rs`) for keyboard and mouse too, not only on a pad: room is kept below the book (7 % of the height).
- Tokens of the grid (edge, title row), to replace the shares in `journal/book.rs` and `reading.rs`.
