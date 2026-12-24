2026-12-24 17:50 (Asia/Bangkok), `main` 01880ee3e. **Yes, with one drift:** the engine is clean of Morrowind and features are built engine-first, but the glue that makes them a game still sits in `bevyrrowind/`, and no row moves it.

## Lanes
- answers: **CHANGE**. End the closed-window pass (eight commits, a9420bdb2 to 3a7ea2e53, a few microseconds each; finding 2). Go on with rows 6 and 7: a script that hears the player's answer is something a player gets.
- items: GO ON. Meters in the engine with text files (41d7ae5fc) is the right shape. Of your pass only `swim::swim` and `breath::breathe` carry time (`fixed.txt`: 0.068 and 0.041 ms).
- solid: GO ON. Dead ends and a jail save are what a player notices. Pass: finding 2.
- tools: GO ON. The nightly check had three repair rounds (96efb03e6, a8a742233, 7b2af437a) and never ran a night: no fourth before it has.
- combat, menu, playtest: GO ON, version 1 depends on them.
- climb, people, touch, gaps, screens, life (after version 1): GO ON. Each order puts the mechanism in the engine first; keep it so.
- together: **CHANGE**, finding 3.
- review: GO ON.
- laptop batches: GO ON. The frame gains that count were made here (`docs/ledger/perf.md`:11, memory blocks: no more full card, 2 to 3 ms).

## Findings
1. **The engine's hosts live in the game.** `superfargoth/docs/specs/sample.md`:216 lists 22 things "found only in the game part, so every new game writes it again": player, bindings, level, items, screens, dialogue, combat host. More was found today: what turns an AI order into a walking, sitting person (`bevyrrowind/crates/mw_walkers_bevy/src/activity.rs`, 1843 lines, not one `mw_` import; `slot_use.rs`, 1545 lines, three); the perf and feature panels and the live A/B (`mw_devtools_bevy/src/live_ab.rs`, `perf_panel.rs`, `features_panel.rs`); pause and main menu, loading screen, presets (`mw_exterior_bevy/src/pause_menu.rs`, `main_menu.rs`, `quality_presets.rs`); swimming and breath (`mw_environment_bevy/src/swim.rs`, `breath.rs`). The largest crate of the repository is `mw_rpg_bevy` (57k lines; `sf_rpg` 17k). The sample depends on no navmesh, water, weather, terrain, sound or console crate (`sf_sample/Cargo.toml`). No lane closes that list: the row `sample` of `NEXT.md` is not taken (no `claude/after-sample`), and it only asks for the list again.
   *Cost:* each new feature lands on the game's hosts (today: "I am stuck" on `mw_player_bevy` `guard_fall`), so the second game gets further away while the engine's crates grow. *Step:* the three rows below, before `haze` and `splashes`.
2. **The lanes' share of the optimization pass cannot be measured.** Ten lanes' first round: "no loss, no gain that counts (all under 0.5 ms)" (`docs/ledger/perf.md`:14). In `fixed.txt` every system below the first ten carries under 0.04 ms; `update.txt` is led by `sf_world_bevy::stream::drive_streaming` (1.28 ms) and `sf_physics_bevy::stream::apply_inserts` (0.6), both the laptop's. Medium misses its target by 0.5 to 1.6 ms (`perf.md`:10, :11).
   *Cost:* five lane orders still begin with "this is not done", so hours go to systems of microseconds. *Step:* a lane's pass ends when its systems named in `fixed.txt` or `update.txt` with 0.04 ms or more are done; then its own rows. The missing millisecond is in streaming.
3. **Cross-lane breaks are repaired twice.** `claude/together` made 292 commits in 48 hours; 166 are not in `main` (`git cherry`), among them repairs of lanes that break each other (ac5ecdb1c, 5748ffcba, e7127fb67). Since batch 5 the batches merge each lane by itself and repair again (8c0f16ecd; BG-539 twice, #30's description).
   *Cost:* one lane's worth of work a day, and two answers to one conflict. *Step:* a batch starts from `claude/together`'s head as batch 4 did (584de9216), or `together` stops and its CI runs go to the lanes.
4. **Built, not seen.** 153 checks wait for the owner (`bevyrrowind/docs/visual-checks.md`:86; the cap is 8, ROADMAP:41). 33 of 62 `*.enabled` switches are off, whole engine features among them: `fx.enabled` (`sf_fx/src/settings.rs`:6), `bigworld.mesh.enabled` (`sf_bigworld/src/tunables.rs`:23), `texture.stream.enabled` (`sf_texture/src/stream.rs`:53). Six lanes now add more looks.
   *Cost:* both arms of each are kept and merged for weeks; the v1 lamp cache still compiles a month after v2 passed (`local-shadows.md`:195). *Step:* no order for the lanes; for the coordination: the next sitting takes engine features (far forest, particles, texture streaming) before screens, and free lanes take rows that need no look, which the three below are.

Good news, short: no `sf_*` crate depends on an `mw_*` crate, and a search of `superfargoth/crates/*/src` found no Morrowind format, record, unit or name in logic; only `plugins/sf_dlss/build-package.sh`:21 calls a script of `bevyrrowind/`.

## Rows for `NEXT.md`
### hosts
The player's host in the engine: spawn, body, input, camera, what the player faces, stopping the game under a screen (`sample.md` "What the engine lacks" 1, 2, 7, 10). One crate in `superfargoth/`; the sample deletes `src/player.rs` and `src/controls.rs` for it, the game's `mw_player_bevy` keeps only what is Morrowind's. One host per slice, both users in the same commit. Then 3, 9, 11, 12 of that list.
### people-host
What makes an AI order a body that walks, does an activity and uses a seat moves from `mw_walkers_bevy` (`activity.rs`, `slot_use.rs`, `directive_drive.rs`) into the engine. Proof: two made-up people with a routine in the sample, no line of theirs in Rust. The game keeps its records and adapters; its tests stay as they are.
### dev-panel
The perf panel, the feature switches' panel and the live A/B (`mw_devtools_bevy`) into the engine, with the console, so that the sample can measure itself: its benchmark scene needs them. The game's catalog becomes a list the game hands in.

## The last report
None: this is the first.
