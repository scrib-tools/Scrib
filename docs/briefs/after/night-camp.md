# After version 1: visitors at night (row `night-camp`, lane screens; branch `claude/after-night-camp`)

**For the owner:** scene `level-night-camp`, switch "Somebody may come" (`rest.visitors.enabled`; off in the game). Pause menu, Rest or wait, rest eight
hours: something wakes you before morning, stands 7 to 12 m away and attacks. Look for: does the rest screen warn you, do you see it in time, is it clear why you woke?

State 2026-12-25: **visitors are built.** Named tests (`sf_rpg` visitors, `sf_player_bevy` stand, `mw_rpg_bevy` visitors_tests, rest_tests) and clippy of the touched crates green; CI never ran on it.
- Engine: record `sf.rpg.visitor` and its draw (`sf_rpg/src/visitors.rs`), where somebody can stand (`sf_player_bevy/src/stand.rs`).
- Game: `mw_rpg_bevy/src/visitors.rs`, `base/records/visitors.ron` (the wild takes the region's own list, 4 of a hundred hours: a guess; the scene's
  own row), `mw_rpg` `levelled_creature`. How it works: `superfargoth/docs/specs/rest.md` "Visitors". One more visitor needs: a file.
- Nobody has seen it: no install and no window here. Not tried: whether the real creature gets its body from this placement (`CharacterSpawner`) and
  is there after a save and a load. If nobody appears in the scene, look for the log line `visitors:` first.

**Researched 2026-12-25** (Morrowind, Daggerfall, Baldur's Gate, from the code of their open rebuilds; no modern game: their pages are blocked here):
`rest.md` "Industry comparison". The chance is close to Morrowind's (28 against 25 of a hundred nights of eight hours).
**Answered by the owner, 25th 18:00** (`rest.md` "Owner"): B; how often depends on the area; a warning on the rest screen; peaceful visitors later.
**Built from it:** `areas` in the visitor's record (every region of Morrowind and Solstheim has its own number; a mod adds one by a patch), the line on the
rest screen (`visitors::unsafe_here`, `rest-note-unsafe`). The numbers are guesses: 8 of a hundred nights in the Ascadian Isles, 64 at Red Mountain.
Corrected after it: a rest that somebody broke off is not autosaved any more, so the last save is not the attack.
Repaired after it: nobody comes through water deeper than `rest.visitors.wade_m` (0.5 m), and a visitor left alone is gone when the place is loaded a day later.
**These two repairs are NOT in `claude/after`**: they were green at 20:16 on the 25th, after the last cut (20:12). They are commit 80ce66b71 on
`claude/after-night-camp`; the branch has `claude/after` of 20:12 merged in without conflicts. First step for whoever goes on: merge the branch.
Tested before that merge: `sf_player_bevy` whole (16), `mw_rpg_bevy` visitors and rest, `mw_exterior_bevy` water_over and pause_menu. After it: clippy of
the three crates clean, tests not run again. CI never ran. Nobody has seen it: try it in `level-night-camp` (as above) beside water.

Ran on the merge of 25th, 14:50: `mw_rpg_bevy` (828), `mw_saves_bevy` (105), `mw_player_bevy`, `sf_camera`, `sf_camera_bevy`, `sf_ui_screens` whole green, clippy of the
whole workspace clean. CI, hakari and deny never ran. Red in `claude/after`, not this lane's: `design-census` (crates `sf_net`, `sf_net_bevy`, `sf_arrivals_bevy` have no full spec),
`tunables-catalog` (`sf_human::settings`: `character.human.enabled` is not in the catalog).

Next:
1. Visitors in peace (owner: later). The record can already say `hostile: false`; what they do and say is missing.
2. An autosave before the sleep, as OpenMW does (`waitdialog.cpp:184`), so that a bad night can be taken back. Today it is asked for after the rest.
3. Lying down first and the choice of hours after it (BG-333; `ask_rest` opens the screen at once).

For `docs/bugs.md`: BG-332 is built, off, awaiting the owner's look (IN-NIGHT). CHANGELOG: "Somebody can come by at night and break off a sleep; who, where
and how likely is a file (off, scene level-night-camp)". ROADMAP: nothing.
