2026-12-24 21:40 (Asia/Bangkok), `main` 01880ee3e (unchanged since the last report). **Yes:** the last report's drift is being closed, the game's hosts are moving into the engine as real moves; what is open now is how those moves get home, and that the engine's own test levels still open only in the game.

## Lanes
- items (row hosts): **CHANGE** the order, finding 2: after the pause host (10) the level host (3), then 7 and 1. Slice 1 (7bd9060ff) is the right shape: one glue, both games use it.
- tools (row people-host): GO ON. 1476 lines left `mw_walkers_bevy`, 1469 arrived in `sf_people_bevy` (5a359537c), moved, not rewritten.
- solid (row dev-panel): GO ON. 6909 lines left `mw_devtools_bevy` (07c43c7ff). Finding 1 before the next slice.
- answers (row sample): GO ON; the row is done (20262bbe8). Take the handoff's own next step (`GameKeys`, the options host) on `claude/after-hosts`, not a new list.
- playtest: GO ON, but "what is put down is lowered" is in its third review round (1a0d4fdd2, 6e5ae5d8c, df000917b). After df000917b the rest is a line in the handoff (`COMMON.md` 10).
- together: **CHANGE**. Since the last report nothing of its own but two CI rounds (b2092b311, 0c24bdfd6) over the lanes that `ci/batch15` to `ci/batch17` test too (c123e9e35, edce4a8cb, b222f0406). One of the two: tonight the runs belong to the batches.
- combat (arrows), menu, gaps (cloth), climb (weather), people (trees), touch (particles), life (setup), screens (crafting), review: GO ON. Each of them put the mechanism in the engine and data in the game (Rust lines against `main`, engine / game: crafting 2195 / 77, weather 2024 / 107, setup 2834 / 7, cloth 6379 / 804).
- laptop batches: GO ON. 13 to 16 are green; 243 commits wait for one start in the game (ec5c38816). That start is the shortest way to version 1 now.

## Findings
1. **The moves into the engine have no way home.** Eleven `claude/after-*` branches hold about 26,000 added lines; CI ran on none (`AFTER-V1.md` 2), and after the 25th "perhaps nobody goes on for a while" (`AFTER-V1.md` 3). Three of them are moves of files that version 1 still changes: #31 edits nine files of `mw_devtools_bevy`, among them the moved `perf_panel.rs` (handoff `docs/briefs/after/dev-panel.md` on its branch, "Next" 4). A trial merge today (`git merge-tree` against `night/batch17`): sample 9 conflicts, crafting 8, dev-panel 2, arrows, particles and setup 1 each; crafting against sample 3.
   *Cost:* a move ages faster than a feature: every day `main` goes on, lines land in the old place and are lost or moved by hand; left a week, the three moves are done again. *Step:* for the coordination: the day version 1 is named, the move branches go into `main` first (hosts with sample, people-host, dev-panel), one `ci/` run each, before any feature branch. For the three lanes: merge `origin/main` as soon as batch 17 is in it, and after every slice say in the handoff that the merge is clean.
2. **The engine's test levels open only in the game.** 108 level files lie in `bevyrrowind/base/levels` (106 name no Morrowind model); what turns one into meshes, colliders and doors is `bevyrrowind/crates/mw_exterior_bevy/src/level.rs` (953 lines; `sample.md` "What the engine lacks" 3, on `claude/after-sample`). The sample has three levels of its own, "no floating origin, no streaming" (`sample.md`:35), and depends on no terrain, water, weather, navmesh, sound or particle crate (`sf_sample/Cargo.toml`, same branch). So its new benchmark (ccdb0b7f0) measures none of what leads `update.txt` (`sf_world_bevy::stream::drive_streaming`, 1.28 ms), and water, forest, cloth and fire are proven on made-up content only inside the Morrowind program.
   *Cost:* "could the sample use it tomorrow" stays no for every look feature, and each new one (cloth-lab, level-fire, level-forest today) adds to the side that must move. *Step:* the row below; no new feature.
3. **Built, not seen, grows.** Still 153 checks wait (`bevyrrowind/docs/visual-checks.md`:86, unchanged), and today's branches add scenes: leaf light (27aceefb9), fire (7e870debe), cloth (9c84f5d4c), the weather page, the setup screen. *Cost and step* as in the last report, for the coordination: the first sitting after version 1 takes engine features, oldest first; a lane free now takes `switches` or a host row, which need no look.

Good news, short: a search of all that every branch adds under `superfargoth/crates` found no Morrowind name, unit or format in logic (only made-up model names in tests). CI is not the brake: 19 of the last 20 finished runs are green, none red.

## Rows for `NEXT.md`
### level-host (or: the order inside `hosts`)
From `direction.md`, finding 2. What makes a level file a place (meshes, colliders, doors, dynamic props, the metre grid: `mw_exterior_bevy/src/level.rs` `spawn`) moves into the engine beside `sf_level_bevy`; the game keeps what reads its own records. Proof: the sample opens one of the existing water or forest levels of `bevyrrowind/base/levels`, unchanged, and its benchmark can name it. Moved, not rewritten; the game's level tests stay as they are.
### after-home
For the coordination, finding 1: the order in which the `claude/after-*` branches reach `main` after version 1, written into `AFTER-V1.md`: moves first, then features, each through one `ci/` run; a branch that does not merge clean says so in its handoff.

## The last report (17:50)
1. Hosts in the game: **taken up.** Three rows in `NEXT.md` (01cebc374), all claimed within two hours and built as moves (7bd9060ff, 5a359537c, 07c43c7ff); the sample row is done. Goes on as findings 1 and 2.
2. The optimization pass without a measure: **closed** by the same order (where a lane's pass ends).
3. Breaks repaired twice: **half.** `together` repairs nothing of its own any more; the doubled CI is left (lane line above).
4. Built, not seen: **open**, finding 3.
