# Lane touch: where it stands (2026-12-24, 07:00 UTC)

- **READY at 3ade2039e** (CI green): batch 9 merged, the map, the journal, books and notes in the hands. On top of it: batch 10 merged (four conflicts) and
  BG-538; READY names it once its run is green, see the pull request.
- **Row 1 (a weapon breaks a crate): done**, green at 32b70ce5b; since then `pass_on` runs after the breaks of the same tick (`BreaksApplied`).
- **Row 2 (the map in the hands): built, headless, behind `map.hand.enabled` (off).** See the as-built rows of `superfargoth/docs/specs/map-in-hand.md`.
  Parts: `sf_ui_bevy::page` (UI on a flat page, pointer), `CameraFrame` in `sf_camera_bevy` (reading camera), `sf_held_page_bevy` (the held page: record
  `sf.interact.page`, `HeldPages::take`), `mw_player_bevy/src/held_page.rs` (the body), `map_ui.rs` `toggle`.
  Repaired after the review of 9dea9112a: carrying something refuses the page, a message box or a tool's panel over it has the mouse, the arrow is the
  player's look (so a swaying sheet no longer redraws the map).
  Not proven: the chain on the real player body (`ready`, `held_host::sample` and `place`, the map together; `tests_held.rs` has a biped asset to start from), a save loaded with the page open. Not built: page overlay on the window (against upscaler blur), mips, glance first,
  hands that ease in and out, an open and close sound.
- **Row 3, the journal in the hands: built, headless, behind `journal.hand.enabled` (off).** `JournalUi::book` (`sf_ui_screens/src/journal/book.rs`), opened by
  `mw_rpg_bevy/src/dialogue/journal_open.rs` `toggle` on the page record `journal` (use `book.hold_open`), screen `journal_page`. As-built notes and what is left out:
  `superfargoth/docs/specs/journal-in-hand.md`; the plan it followed: `JOURNAL-PLAN.md`. Not proven: the look, the grips on the real body, night, cost, the
  text under the shipped themes' font. Known: at 125 % text a long Follow hangs about 15 px out of the foot (`KNOWN`).
  BG-538 repaired: a guard's arrest opens over a page in the hands, which is put away (`dialogue/talk_requests.rs` `talk_on_request`).
- **Books and notes of the world in the hands: built, headless, behind `reading.hand.enabled` (off)**, on top of batch 9 of main. green at 3ade2039e.
  `mw_rpg_bevy/src/reading.rs` `open_text`, `player_hands.rs` (journal and reading share it),
  `RichReader::filling` in `sf_ui_bevy/src/reader.rs`, tests `reading_page_tests.rs`. Not proven: the look, the real body, a real book's pictures on the page, the
  text under the shipped themes on it. Which record a text's page is (`book`, `note`) is code; a page for one special book is not possible yet.
- **All rows of `touch.md` are built.** Left: the owner's looks (IN-MAP-page, IN-JOURNAL-page, IN-READ-page, IN-BREAK), what reviews and CI name. After 20:00 Bangkok no new row.
- `IN-HAND-PLAN.md` S1 to S6 are done; its S3 was not needed.
- One slice per agent: each ended near 200k tokens. Name the wiki page of every crate in a brief, or the hook refuses it.
