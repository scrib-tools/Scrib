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

## State (25th, 08:35 Bangkok): in `claude/ui` at f69a13dce, no row of this part is open
- That hash: `sf_ui_bevy`, `sf_ui_css`, `sf_ui_screens` in full and their clippy, green. Not run: CI, the game itself.
- Green on the merge of that hour: books, journal, line of keys, scroll mark, first-person scene, clip test. Not run: CI, the whole suites, the game itself.
- The next run of this lane: `claude/after-particles`. First merge `origin/main` (batch 18): one conflict, `mw_assets/src/lib.rs`, keep both `mod` lines (trial
  merge 25th 08:00). Against `claude/ui` seven files: `sf_fx/src/settings.rs`, `sf_fx_bevy/src/{lib,app_tests}.rs`, that one, three docs. From 16:00 only the way home (`AFTER-V1.md` 3).
- The owner's point "the books' side panel goes": done, in `claude/ui`.
- The demo table has `book`, `note`, `note long`, `journal quests`, `journal topics`: pictures and clip test show them. The clip test no longer counts the unseen start of
  the next page that the reader draws below a page (`ReaderTail`).
- Tests: see the commit. No CI run of its own; nobody has seen it in the game.
- Try it: J in play; use any book or note. Pictures: `ui_pictures -- /tmp/ui --theme quiet --screen book` (`note`, `journal`).
- A long quest name could lose its last line at one exact width (measured at the exact width, drawn at the rounded one): its rows are not rounded now, as the notices.
- The list of quests and topics shows that it goes on: the kit's mark, on every long list by itself. On paper the mark is ink: it was light on light.
- At 150 % text the line of keys covered the foot of the book: its room grows with the text now.
- BG-569: `level-first-person` opens as the player on the ground, in first person (Tab switches). Its scene names no camera any more; the view is a new word
  of the level file, `player_view` (`sf_level_bevy/src/view.rs`), for any game and any level. `level-screen-edges` and `level-sneak-eye` still open as a flying
  view (F11), and could do the same with the same two lines.
- Found in the pictures and mended: every page that ended inside a paragraph showed the next page's first line and one word more at its foot (it is drawn there unseen
  to shape the last line, and the theme's ink made it seen). Now `ReaderTailSystems` takes the ink away again, for any theme. At 150 % it also lay under the number.
- The arrows of the first and last page are dim, as they do nothing; the quest filter in use (Active, Finished, All) is underlined.
- Next: (1) Pictures of the old look (`--theme morrowind`): its art needs the install, its paddings were taken from OpenMW's numbers and are unseen.
  (2) Titles as large as the kit's: one size is measured per page today (`SheetProbe`), so a book's own title is drawn as large as its text.
