# Lane touch: where it stands (2026-12-24, 01:15 UTC)

- **READY at 7b5f5758b** (CI green): batch 7 merged, the three leftovers of the held page in dev builds repaired. **The journal's run is that of the commit
  which brings this text**: green, then name that hash READY; red, repair first.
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
  Found by reading, the guards' lane's: an arrest talk that cannot open while a page is held is dismissed (`mw_crime_bevy/src/arrest.rs` `arrest_talks`).
- **Next, nothing built: books and notes found in the world** on the same host (design point 11 of `journal-in-hand.md`; `mw_rpg_bevy/src/reading.rs` `open_text`, `RichReader` in
  `sf_ui_bevy/src/reader.rs`). A book is two pages, a note one sheet; one read where it lies is hidden while held and back in its place on closing; Take, theft and the
  skill a book teaches stay as they are. A switch of its own, off. Start it only if it can be READY by 2026-12-24 20:00 Bangkok (`COMMON.md`), else leave it as written here.
- `IN-HAND-PLAN.md` S1 to S6 are done; its S3 was not needed.
- One slice per agent: each ended near 200k tokens. Name the wiki page of every crate in a brief, or the hook refuses it.
