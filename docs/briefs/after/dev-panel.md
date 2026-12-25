# `claude/after-dev-panel`: the developer panels into the engine (lane solid, 2026-12-24)

Row `dev-panel` of `docs/briefs/lanes/NEXT.md`. Not for version 1. CI never ran on this branch.

**Built: slice 1.** `superfargoth/crates/sf_devpanel_bevy` holds the perf panel (F3), the Features panel (Ctrl+F3) with the
cost of a flip and its quick A/B, the console's `ab` / `sweep` and the timed A/B of a benchmark run. Moved from
`mw_devtools_bevy`, not rewritten. A game hands in: `MeasuredCamera` (on its camera), `RunPlace` (scene and upscaler names),
`sf_scenekit_bevy::ControlsPause`, and its own keys or `keys::PanelKeysPlugin`. This game does so in `live_ab::host_panels`.

**Built: slice 2, what a game hands in is a list.** `sf_tunables_bevy::Catalog` is every tunable of a game without starting it, made from
the lists its crates declare (`--set` checks, a bake's store, the index); `catalog::run_overrides` reads the user's file, `--tunables`
and `--set`. `sf_devpanel_bevy::run_tunables::RunTunables` applies them, ends the run on a refused one and writes them into a
benchmark's report. The game keeps `CATALOG`, its files and commands in `mw_devtools_bevy/src/perf/tunables.rs`.

**Built: slice 3, the sample measures itself.** `claude/after-sample` (20262bbe8) is merged in, it goes home first. `sf_sample/src/dev.rs`
`DevTools`: F3, Ctrl+F3, the console (backquote, F1) with `ab` / `sweep`, `--set` and `--tunables`. An open panel holds the player's keys and
frees the mouse, the game goes on. A benchmark has no panels, and its report says what was not at its default.
**To try it:** `cargo run -p sf_sample -- start`, Ctrl+F3; backquote, `ab sample.camera.distance_m 3,8`, close the console, stand still.

**Built: slice 4, a benchmark compares two values in one run:** `cargo run --release -p sf_sample -- --bench street --ab sample.camera.distance_m=3,8`,
`ab.md` beside the report. `street` is new, the town seen from where the player stands; one with a way (`town`) is refused.

**How to try it:** start the game: F3, Ctrl+F3 and the console's `ab <tunable> <A>,<B>` do what they did. Nobody has seen it run.

**Changed on purpose:** the engine names its variable for the GPU timers `SF_PANEL_GPU_TIMERS`; in this game it is still
`BEVYRROWIND_PANEL_GPU_TIMERS`. When the timers are off, `ab` points to `help diag.panel.gpu_timers`. The source at the end of a
line in `docs/ledger/perf.md` is `sf_devpanel_bevy console_ab.rs`.

**Tested,** Linux, headless, each slice when it was built, not again after the later ones: slices 1 and 2 `sf_tunables_bevy` (24), `mw_devtools_bevy`
(64), `sf_devpanel_bevy` (63), clippy on them and the app; slice 3 all of `sf_sample` `--test it` (114), and the program in a window on a software
renderer: F3, Ctrl+F3 and the console's keys, no error logged; slice 4 `sf_sample` `dev::` and `bench::` (16), its clippy, the censuses, the wiki
check, not in a window. Nobody looked at a picture. `cargo hakari` and `cargo deny` did not run (`sf_sample` gained `sf_console_bevy`,
`sf_devpanel_bevy`, `sf_scenekit_bevy`). `docs/tunables-index.md` was out of date before this branch: regenerate it.

**Next:**
1. Nothing the row asks for is open. What follows is for the merge.
2. Done: the panels ask in `pause.rs`.
3. `live_ab.rs` is keys over this game's own switches; only its note line and `scene_ab.rs` are worth moving.
4. `claude/lane-tools` (#31) changes 9 files of `mw_devtools_bevy`, among them `perf_panel.rs` and `features_panel_ui.rs`:
   once it is in `main`, merge `main` here and check that git carried its lines over to the moved files.

**Lines for the shared files.** CHANGELOG: The perf panel, the Features panel and the console's `ab` / `sweep` are the engine's
now: any game on it can use them. The sample does (SAMPLE-1).

**Merged, 25 December:** `claude/after-hosts` (nine conflicts), `claude/after` and `claude/after-switches` are in, for the way into `claude/after`. An open panel or
console now asks the engine's pause switches (`sf_sample/src/pause.rs`). The panels depend on `sf_ui_bevy` (they grow with the window).
Correction: the commit "Merge claude/after-hosts ..., clippy clean" was wrong, clippy had failed; that commit and 6d9dee76d do not compile. 6a8001e1e does:
clippy on the whole workspace, all of `sf_devpanel_bevy` (63), `sf_sample` (136), `mw_devtools_bevy` (69) green. Not run: hakari, deny, CI, either game.

**Lane solid, version 1 (#17):** 38e6cd9a2 is green, reviewed with 0 to fix, and in batch 18. The five "later" points of that review are not touched.
