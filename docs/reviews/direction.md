2026-12-25 13:35 (Asia/Bangkok), `main` 238dcb31e (batch 18, green; unchanged since 03:50). **Yes, with one fault that decides tonight:** the engine is where the work goes (`claude/after` 1006351c7 against `main`: +104,765 lines under `superfargoth/`, 25 new `sf_*` crates, 28 branches in; no `sf_*` manifest names an `mw_*` crate, no added engine line names the game beyond cited sources). But the common branch has had no green check since 10:53, and `main` only takes it green.

## Lanes
- **every lane that pushes to `claude/after`: CHANGE**, finding 1: a red test in a file of yours comes before your next merge and your next row.
- combat: **CHANGE**, repair first: 20 tests of `mw_rpg_bevy` panic at `shot_items.rs`:39 (the shot host, c3ddb5bd1). The classic rule set (c75c24b2d) is the owner's order of 11:55 (`combat.md`:3-4), its seam is the engine's: go on after.
- life: **CHANGE**, repair first: `mw_boot_bevy` `bake_tests.rs`:41 and `mw_mods` `tests_folder.rs`:27 (9c5febfb5, 553fce501). Then the human, GO ON.
- climb: **CHANGE**, repair first: `sf_weather/tests/map_gpu_twin.rs` fails without a graphics card (2 of 2); skip there as the other drawn tests do, not `#[ignore]` for good.
- menu (`world-life`): **CHANGE**. No spec exists (`superfargoth/docs/specs/` has no wildlife file; `sf_wildlife` since 11:01), and the handoff's next step is "animals in generated worlds". `COMMON.md` 12 d: research, page, spec first.
- people (`sea`), touch (`wading`): **CHANGE**. No spec, and neither handoff says "researched" or "not yet" (`AFTER-V1.md`, checked 12:15). Do that step before the next slice on them.
- items (`world-reacts`): **CHANGE**. `world-reactions.md` is of 22 December with no link in it; the owner's research pass is still not written down anywhere. Run it or say "not yet" in `world-reacts.md`.
- screens (`night-camp`): GO ON; its next step is the research and the page, rightly (`rest.md` has none of the three sections yet).
- life, people, world, gaps (the human), playtest (`sun-glare`), solid (`env-clouds`), screens (`talk`, golden), tools (`design-gate`, `old-branches`), answers, together: GO ON.

## Findings
1. **`claude/after` is red and nobody holds the repair.** Checks of it since 10:53: `ci/after4` red (policy, camera census), `ci/after5`, `7`, `8` cancelled before they ended, `ci/after6` red in all three test parts, `ci/after9` (4e3540b2a) red in clippy (`mw_rpg_bevy` lib test, `magic_window_tests.rs`:63). The last green is `ci/after3` (cb6ad2d88); 645 commits came after it. What `ci/after6` named at 12:13: `mw_rpg_bevy` 20 failed (all at `shot_items.rs`:39), `mw_crime_bevy` `tests_witness.rs`:682, `mw_boot_bevy`, `mw_mods`, `sf_weather` `map_gpu_twin`. No commit has touched one of those files since. The reason is in `moves.md` itself: every line there says "clippy and named tests green ... CI never ran", each lane tests what it touched, and the sum is nobody's.
   *Cost:* the steps into `main` of 13:00 and 17:00 cannot happen, so "everything merged tonight" ends as one merge of 1,500 commits whose check takes 40 minutes and has failed five times running; the owner's afternoon build is cut from a branch with failing tests. *Step:* (a) the lanes above repair their file now, one small push each; (b) the coordination lets one run end before it starts the next (three were cut off), and writes each red result into `AFTER-V1.md` with the lane's name within minutes; (c) from the first green run on, a lane that merges runs the whole tests of the game crate it changed, not only its named ones, until 18:30.
2. **The procedure: 8 followed it, 5 did not** (features worked on since 12:15, by the dates in git). Followed: the human's core, rig, measures and creator (specs with all three sections and 4 to 7 opened links, in or before the first code commit, 12:45 to 13:08; the creator has its page), `sun-glare` (page and spec), `env-clouds`, `talk`, golden. Not: `world-life`, `sea`, `wading`, `world-reacts`, `night-camp` (the lanes' lines). All five are in `claude/after`, off, which the order allowed; what it did not allow is the next slice on top. `design-gate` is the lasting cure and is not in yet (due 15:00): it comes before any other row of lane `tools`.
3. **Still open and larger, both rightly waiting:** `sf_ui_screens` is 52,378 lines in 107 files (48,615 at 09:25; its plan still says 19.0k, `crate-splits.md`:187). The look every screen now has by default, golden, lives in the game: `bevyrrowind/base/ui/themes/golden/`, based on `quiet`, based on `morrowind` (`bevyrrowind/base/records/ui_themes.ron`:12, 31). The rows `engine-look` and `screens-split` stand in `NEXT.md` (154, 158): first rows of whoever goes on after tonight.

160 checks wait for the owner (`bevyrrowind/docs/visual-checks.md`, 154 at 09:25); the owner tests today, so no line for it.

Good news: the one branch worked. 28 branches are in `claude/after`, the moves among them (`sf_people_bevy`, `sf_shots_bevy`, `sf_water_host_bevy`, `sf_world_host_bevy`, `sf_menu_bevy`, `sf_player_bevy`), each feature off in the game with its scene; the sample walks in a generated world.

## Rows for `NEXT.md`
### after-green
First of all rows, for the coordination to hand out by name. From `direction.md`, 25th 13:35, finding 1. `claude/after` gets green and stays so until it is in `main`. Take the newest finished run of `ci/after*`, repair what it names in files no lane has claimed in the last 30 minutes (start: `mw_crime_bevy` `tests_witness.rs`:682, the clippy line of `magic_window_tests.rs`), push small, and write into `docs/briefs/after/moves.md` one line per red test: file, lane, repaired at which hash. No test is skipped or switched off to get there. Done when one run of the whole branch is green and the first step into `main` is made.

## The last report (09:25)
1. One branch for the moves: **done, and at 10:00 instead of 16:00** (`AFTER-V1.md` top; `moves.md`). What it left is finding 1 here.
2. The screens crate: **taken as the row `screens-split`** (`NEXT.md`:158), waits; larger since.
3. The look lives in the game: `engine-look` waits (`NEXT.md`:154); golden made it larger.
