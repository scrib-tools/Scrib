# Night audit 02:15, 2026-12-23

Tenth step-back, read-only, on a765dd127 to 8ab9549e4.

**Verdict.** A good window for a player: six finished lanes are on main and three of them were tried in the game. For the
frame rate, nothing, for the fifth audit in a row. The fault that made the last bench invalid was fixed at 00:00; the bench
was never run again, and the plan written after that put it behind every merge.

## 1. Progress or drift

- **Real, for a player:** spell sellers, the Display page, worn enchantments (off), repair, records made in play (a9e4e7256);
  following a quest, long-life fixes, uses as data (69bf44ab1). A freeze at the edge of death found by playing and fixed
  (06d0b0eb2). The cause of the stairs nobody follows you on is measured (8fbf10580).
- **Frame rate: nothing.** Last number 23:26. P10 has been on, unmeasured, since 18:41.
- **Drift:** an hour on the sword's lean (e2555fa8e, 7eb7c8e16) for 12 of 23 landed against 10 of 21. It was built on a
  headless diagnosis (the blade passes above); in the game the misses are 32 to 567 mm *beside* the body (BG-434's own line).
  It stays off, which is right.

## 2. Claims checked

1. **"The measuring fault is fixed": true in the code, not shown by a run.** `select_tiers` now reads only 3D game cameras
   (`sf_anim_bevy/src/lib.rs:567`, `sf_view_bevy/src/lib.rs:21`), so a 2D camera on top no longer wins. No run has read
   `anim/a0` since.
2. **"Buy spells, seen in the game": true.** `target/play/batch-1223-012106`: Marayn Dren, `buoyancy` bought for 19, cast.
   But sellers take gold for spells that do nothing: BG-450.
3. **"45 degree flights, limit 45, bodies 46": true.** `mw_bake/src/nav.rs:102,115` say 45.0, `sf_controller/src/mover.rs:120`
   says 46.0. Taking the bake's limit from the mover is the proper design, not a patch.

Corrected in the report: a "You can" for an untried feature, a stale sword paragraph, the fix's hour.

## 3. Design rules

- No game name entered `superfargoth/` code (6,126 added lines grepped). The new switches are off.
- **"Off until validated" is about to be broken twice.** The climb lane (3e4fa946a) changes how every body leaves an edge,
  72 lines in `sf_controller/src/mover.rs`, no switch. The menu lane (5fafa51a1) replaces the main menu, no way back.
- CI: main has no finished run since f972c4323 (01:00). Both batches are on main without a verdict; eight runs queue.

## The 23:50 audit, audited

It ordered "per-system times of `post_update` from the csv": the csv has stage totals only (695 columns read). It named
the sword's lean as the next feature without asking where the swings miss.

## 4. Next

Frame time, cheapest first:

1. **The bench, before any merge.** The profiling exe of main, `target/night/c27f.sh`, ten minutes, the owner asleep.
   It closes six open rows.
2. Sky light at a quarter size: -0.65 ms, High under its floor. The owner's eyes.
3. **The walk's main thread is the largest known overrun: 2 ms.** `PostUpdate` 5.6 ms against its line of 3.5
   (`frame-budget.md:109`). The trace of 06:16 names it: Bevy's visibility loops, one per view, 18 to 32 calls a frame,
   3.3 ms of worker time (BG-451). That is ROADMAP 1.22 F8, culling per view: a design row, not a night patch.
4. Transmissive is view-bound: 1.84 ms standing over the river, 0.18 on the walk.

Features: batch 3 with the stairs fix in one build and one bake; then the two fights, once each, on the corrected scripts.

Stop: swing and damage work until misses are split by height and side; merges with no switch on movement or menus.
