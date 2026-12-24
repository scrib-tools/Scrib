# Lane touch: where it stands (2026-12-23, 19:00 UTC)

- **After 9dea9112a:** the held page repaired after its review; READY at beb520f5c, CI green. Still open from the review of 2a56ccab7
  (dev builds only; do these before the journal): the player stays frozen when a hit puts the page away under an open panel (the panel restores
  the saved `paused`; ask on closing whether a menu is open, `sf_scenekit_bevy/src/lib.rs` near 428 and `features_panel.rs`); the console over the
  page needs `CoversPages`; a slider dragged past the panel's edge is let go (keep the side while a button is held, `aim`).
- **Row 1 (a weapon breaks a crate): done**, green at 32b70ce5b; since then `pass_on` runs after the breaks of the same tick (`BreaksApplied`).
- **Row 2 (the map in the hands): built, headless, behind `map.hand.enabled` (off).** See the as-built rows of `superfargoth/docs/specs/map-in-hand.md`.
  Parts: `sf_ui_bevy::page` (UI on a flat page, pointer), `CameraFrame` in `sf_camera_bevy` (reading camera), `sf_held_page_bevy` (the held page: record
  `sf.interact.page`, `HeldPages::take`), `mw_player_bevy/src/held_page.rs` (the body), `map_ui.rs` `toggle`.
  Repaired after the review of 9dea9112a: carrying something refuses the page, a message box or a tool's panel over it has the mouse, the arrow is the
  player's look (so a swaying sheet no longer redraws the map).
  Not proven: the chain on the real player body (`ready`, `held_host::sample` and `place`, the map together; `tests_held.rs` has a biped asset to start from), a save loaded with the page open. Not built: page overlay on the window (against upscaler blur), mips, glance first,
  hands that ease in and out, an open and close sound.
- **Row 3 (the journal in the hands): nothing built. Next.** Design: `superfargoth/docs/specs/journal-in-hand.md`. Two slices:
  1. `sf_ui_screens/src/journal.rs`: a layout choice on `JournalUi`, window or book. Book: the root fills the page; pages by percent, not 340 x 460 px; the side
     index lies over the left page while a list is open and the view-model then shows one page (`pages` in `layout_journal`, now from the `controller` preset only);
     ribbons are the three tabs; the follow button at the foot of the quest's page. Look by classes in the theme's css (`theme.css` from line 318, `quiet/theme.css`).
     `layout_journal` lays out again whenever the source `is_changed()`: scripts mark `Rpg` changed every tick, so with time running compare revisions instead
     (IN-HAND-NOTES.md "Ahead for S7"; `labels()` and the followed quest can change too, so the source needs one more method for its version). Test: turn a page, open a quest, follow it, at `UiScale` 1 and 1.5; 100 idle frames draw nothing.
  2. The page's id is not the screen's here: the in-hand screen is a record of its own without `pause` (dialogue.rs, the `[[define]]` of `journal`).
     Record `journal` beside `map` in `bevyrrowind/base/records/object_use.ron` (use: like `map.read`, an open book's size), `journal.hand.enabled` off,
     `dialogue/journal_open.rs` `open` through `HeldPages::take` like `map_ui.rs` `toggle`. The journal screen's record pauses the world: the page needs a second
     screen record without `pause`, and `is_open`/`close` must know both. The pause menu's entry uses the same `open`.
  Then books and notes (`mw_rpg_bevy/src/reading.rs` `open_text`) on the same host.
- `IN-HAND-PLAN.md` S1 to S6 are done; its S3 was not needed.
- One slice per agent: each ended near 200k tokens. Name the wiki page of every crate in a brief, or the hook refuses it.
