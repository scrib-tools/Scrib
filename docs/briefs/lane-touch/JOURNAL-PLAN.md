# The journal in the hands: the plan (2026-12-24, by reading only; "unchecked" = not confirmed in code)

Decided on it: the small-text limit (`journal.hand.min_text_px`) is left out, since framing one page enlarges nothing on a wide screen (the height limits it) and the
player's text size setting is there: amend the spec's point 6 and its tunables. `Ended::Covered` is built, for the map too. One builder per slice.

## A. Engine: `sf_ui_screens/src/journal.rs`, nodes in a new `journal/book.rs`
- `JournalLayout { Window, Book }` on `JournalUi`; `new()` stays the window, `book(screen)` is new. The window branch's nodes stay as they are.
- New part names: `theme.css` 328-435 gives `.sf-journal`, `.sf-reader-page`, `.sf-journal-index` pixel sizes that override inline nodes.
- Root `sf-journal-open`: 100 % x 100 %, a row, clear (the page's paper shows). Two leaves `sf-journal-leaf`, about 44 % wide: a body that grows, then a foot of
  fixed text height. Left: `JournalPageBody(0)` or the list (filters or letters, then scrolling rows); foot: Prev in the outer corner, page number. Right:
  `JournalPageBody(1)`; foot: Follow, page number, Next in the corner (height always reserved, so Follow moves no line). Ribbons `sf-journal-ribbons`: a column on the
  right edge, about 9 %: Journal / Quests / Topics, class `selected`.
- `list_open` on `JournalUi`: Panel, QuestFilter and Letter set it, `Open(Journal)` clears it. Pages per spread: 1 with the list open, else 2, whatever the preset. With the
  list open visible page 0 is drawn into body 1. Always measure body 1 (body 0 may be `display: none`). A list with nothing chosen: the right page keeps what it showed.
- Context1 in the book cycles Journal, Quests, Topics (a pad gets back to the diary); the legend names the next. The window's is unchanged.
- Dark ink on paper (the `ScreenColors` defaults are light); rules in both `theme.css` files.
- Refresh: no `source.is_changed()`. Compare the revisions of quests, journal, topics and a new `JournalSource::labels_version()` (default 0). `Topics` has no
  revision: add one as `QuestLog` has (`#[serde(skip)]`, `sf_rpg/src/quest.rs`). The window too; its look does not change.
- Tests, `sf_ui_screens/src/tests_journal_book.rs`, on a real `Page` as `tests_map` `on_a_page_...`: `the_book_fills_its_page_and_opens_at_the_newest`,
  `a_list_takes_the_left_page_and_the_quest_the_right`, `turn_open_and_follow_with_the_mouse_at_interface_100_and_150`, `the_book_works_with_keys_and_with_a_pad`,
  `no_text_is_clipped_in_the_book` (`demo::clip::clip_faults`, text 75 to 150 %), `an_idle_book_draws_and_lays_out_nothing_while_its_source_is_marked_changed` (100 frames,
  page camera off), `new_words_an_entry_a_topic_or_a_followed_quest_show_at_once`. In `sf_rpg`: topics in `a_revision_moves_with_the_content_only`.
  Existing: `tests_quests`, `tests_sizes`, `tests_legend`, the journal tests in `tests.rs`, `ui_theme_sizes_tests` (`mw_boot_bevy`).
- Risks: D-pad focus among buttons on a page is new; focus on a row that Context1 hides must move to Next; a long word at 150 % may not fit a ribbon: report it in `KNOWN`.

## B. Game
- `journal.hand.enabled` (off) in `sf_rpg_ui` `TUNABLES` (in the CATALOG, registered by `dialogue::register_tunables`), bound to a resource in `journal_open::add`.
- `dialogue.rs` SCREENS: `journal_page`, layer Menu, no `pause`. `object_use.ron`: use `journal.read` (a copy of `map.read`'s grips), page `journal`: size (0.46, 0.32), logical
  (920, 640), `stick_pointer: false`, all Guess.
- `journal_open.rs`: `toggle` takes `HeldPages`, bodies and cameras as `map_ui.rs` does. J closes whichever is open; the pause menu's `JournalOpen` takes the same path;
  `--open-ui journal` stays flat. `HeldPages` needs `Assets<Image>`, `PageSettings`, `Time<Real>` in every app that adds `journal_open` (unchecked).
- `Rpg::labels_version()`: a counter raised where `words` (`words.rs:118`) and `calendar` (`services.rs:1267`) are replaced.
- `sf_held_page_bevy` `watch`: `Ended::Covered`, another screen on top of the page's own layer (a forced conversation). A message box is Modal and does not count.
- Tests: `another_menu_over_the_page_puts_it_away`; in `journal_open`: `the_shipped_page_of_the_journal_has_its_use`, `every_way_out_ends_screen_and_sheet` (J, Back, hit, fall, water,
  weapon, second menu), `off_busy_or_carrying_opens_the_flat_one_which_pauses`, `the_page_does_not_pause`, `a_quest_is_followed_through_the_pages_pointer` (1.0 and 1.5),
  `the_pause_menus_ask_opens_the_page`; the switch in the catalog. Existing: `map_ui`, `inventory_ui`'s pause test, `the_start_menu_opens_the_journal` (`mw_exterior_bevy`).

Left out: a turning leaf, a paper sound (no cue exists), a stick pointer, search, framing one page.
