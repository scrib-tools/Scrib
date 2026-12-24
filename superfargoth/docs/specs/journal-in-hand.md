# The journal as a book in the hands

Status: **design, 2026-12-23; the book layout and the held page and world books and notes are built (2026-12-24, headless, nobody has looked), off in the game.** Replaces only where the journal is drawn. Same parts as the map: held prop, page image, pointer, reading camera, page light, interruptions. Unless marked "owner", every choice is **(decided by the agents, owner to confirm)**.

## Industry comparison

Source code read on GitHub; the game sites tried were blocked. Nothing opened shows a quest book held in the hands with time running: as with the map, that is our design.

- **Morrowind** (OpenMW's rebuild): two facing pages, opened at the last ones. The quest list is an overlay with active and all; choosing a quest swaps in that quest's own pages. Pad: X quests, Y topics, B back. [journalwindow.cpp](https://raw.githubusercontent.com/OpenMW/openmw/master/apps/openmw/mwgui/journalwindow.cpp)
- **Arx Fatalis** (Arx Libertatis): one book holds stats, spells, map and quests; the quest text opens at its last page. [Book.cpp](https://raw.githubusercontent.com/arx/ArxLibertatis/master/src/gui/book/Book.cpp)
- **Daggerfall** (Daggerfall Unity): clicking an active quest offers to open the travel map at the last place it names. [DaggerfallQuestJournalWindow.cs](https://raw.githubusercontent.com/Interkarma/daggerfall-unity/master/Assets/Scripts/Game/UserInterfaceWindows/DaggerfallQuestJournalWindow.cs)
- **Skyrim** (reverse-engineered header): books and notes share one menu, with an animation graph; it is flagged as pausing the game. [BookMenu.h](https://raw.githubusercontent.com/Ryan-rsm-McKenzie/CommonLibSSE/master/include/RE/B/BookMenu.h)
- **The Dark Mod** (VR fork's source): a shown text immobilises the player; Use closes it. [Player.cpp](https://raw.githubusercontent.com/fholger/thedarkmodvr/master/game/Player.cpp)

Taken: open at the newest page, a quest has its own pages, one host for books and notes, the reader stands still. Not taken: the pause.

## Design

1. **The object.** An open book, one palm under each half, placed by a use record. It opens straight to reading, like the map. No clip: idle plus hand IK.
2. **Pages.** Two facing pages. The diary fills both and opens at the newest entry. Three ribbons on the outer edge: Journal, Quests, Topics. Page numbers at the foot. Nothing floats beside the book.
3. **Finding a quest.** The Quests ribbon turns the left page into the list (active, finished, all; new and followed ones marked as today). The right page shows the chosen quest. Topics work the same way, with the letters above the list. No search field.
4. **Following.** "Follow" / "Stop following" stands at the foot of the page showing the quest, only when it can be followed. It sends today's request; the HUD line and map do the rest.
5. **Turning.** The page corners, or the tab actions. First version: the pages change at once, with a paper sound. A turning leaf comes later, only if the owner misses it; it needs a second page image.
6. **Readable text.** The page has a fixed logical size and the image only changes its resolution, so distance and window size move no line breaks. No limit on small text and no framing of one page (2026-12-24): on a wide screen the height limits the page, so one page alone would be no larger, and the player's text size setting is there. Larger text means more pages, never smaller print. The plain screen stays as the accessibility setting.
7. **Night.** The map's page light and `min_page_luminance`.
8. **Gamepad.** Shoulders turn pages, X switches the list, D-pad moves between rows and buttons, A chooses, the left stick moves the pointer, B closes. All are existing actions except the pointer, which the map brings.
9. **Time runs on**, as the owner decided for the map: a paused world would also freeze the hands and the camera. The plain screen keeps its pause.
10. **Interruptions.** A hit, a fall, water, a jump or drawing a weapon closes the book at once. A step with the movement keys closes it; on the pad the stick belongs to the page, so B comes first. Reopening starts at the newest page; "new" marks clear only on pages left by turning, as now.
11. **Books and notes of the world.** The same host with the existing reader: a book is two pages, a scroll or note one sheet. A book read where it lies is hidden while held and is back in its place on closing; Take, theft and the skill a book teaches are unchanged. Time runs for these too.
12. **Data, not code.** Model, grips, ribbon places, page size, sounds, light and framing are records. The engine knows "a held page surface", not "journal".

## One logic

`JournalScreen`, its paginator, `JournalSource`, `JournalIntent` and `TrackAsked` stay the only ones. `JournalUi` gains a layout choice (window or book) that places the same nodes. With the list open the view-model shows one page per spread, otherwise two (`set_pages_per_spread`). The in-hand screen is a second screen record without `pause`.

As built (`sf_ui_screens/src/journal/book.rs`, tests `tests_journal_book.rs`): `JournalUi::book(screen)` fills what it is drawn on and draws no ground. An open list lies on the left page and the right one keeps what it showed; the Journal ribbon goes back to the newest page. X (Context1) goes Journal, Quests, Topics. The foot has a fixed height, so Follow moves no line. A button that goes out of sight gives its focus to Next. Neither layout is laid out again because its source is marked changed: `DataKey` compares the revisions of quests, journal and topics and `JournalSource::labels_version()`. Left: at text 125 % and more a long wording of Follow takes two lines and hangs 15 px over the foot (`KNOWN`).

The held page as built (`mw_rpg_bevy/src/dialogue/journal_open.rs`, tests `journal_page_tests.rs`): screen `journal_page` (no `pause`) on the page record `journal`, 0.46 x 0.32 m, 920 x 640. Its use is `book.hold_open`, not a class of its own: a class needs a record of the game that is one. J closes whichever is open; the pause menu's entry takes the same path. Weapon drawn, carrying, swimming, falling, no body or the free camera: the window, which pauses. J, Back, a hit, a fall, water, a weapon and another menu on its layer (`Ended::Covered`, the map's too) put it away.

World books and notes as built (point 11; `mw_rpg_bevy/src/reading.rs` `open_text`, tests `reading_page_tests.rs`; behind `reading.hand.enabled`, off): the reader `RichReader::filling` on screen `reading_page` (no `pause`), page records `book` (0.46 x 0.32 m, two pages) and `note` (0.30 x 0.38 m, one sheet). A long note turns like a book instead of scrolling (decided by the agents, owner to confirm). The copy read from is not drawn until the screen is gone, whatever ends it; it stays in the world for scripts, saves and others. Take, theft and teaching are the window's own. A text from the bag is the window: the bag is a menu, which pauses.

Not built: closing on a step (point 10: the controls rest while a menu is open, as with the map), the stick as pointer (point 8), a paper sound (no cue exists), a model of a book: it is a flat sheet. While it is held no conversation can begin, though time runs; a script's greeting waits, a guard's arrest puts the page away and talks (BG-538).

## Tunables (all `Guess`)

`journal.hand.enabled` and `reading.hand.enabled`, both off. The rest are the map's.

## Reuse check

Page surface, pointer, camera, light and interruptions: from the map slices. Pagination: ours, exists. Nothing new from crates.

## For the owner

- The journal becomes an entry of the pause menu, reachable with a gamepad (being merged from another branch). Is a button of its own wanted as well?
- Should world books also stop pausing? A long book in a dangerous place becomes a risk.
