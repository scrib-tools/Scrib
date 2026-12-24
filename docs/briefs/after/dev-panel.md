# `claude/after-dev-panel`: the developer panels into the engine (lane solid, 2026-12-24)

Row `dev-panel` of `docs/briefs/lanes/NEXT.md`. Not for version 1. CI never ran on this branch.

**Built: slice 1.** `superfargoth/crates/sf_devpanel_bevy` holds the perf panel (F3), the Features panel (Ctrl+F3) with the
cost of a flip and its quick A/B, the console's `ab` / `sweep` and the timed A/B of a benchmark run. Moved from
`mw_devtools_bevy`, not rewritten. A game hands in: `MeasuredCamera` (on its camera), `RunPlace` (scene and upscaler names),
`sf_scenekit_bevy::ControlsPause`, and its own keys or `keys::PanelKeysPlugin`. This game does so in `live_ab::host_panels`.

**How to try it:** start the game: F3, Ctrl+F3 and the console's `ab <tunable> <A>,<B>` do what they did. Nobody has seen it run.

**Changed on purpose:** the engine names its variable for the GPU timers `SF_PANEL_GPU_TIMERS`; in this game it is still
`BEVYRROWIND_PANEL_GPU_TIMERS`. When the timers are off, `ab` points to `help diag.panel.gpu_timers`. The source at the end of a
line in `docs/ledger/perf.md` is `sf_devpanel_bevy console_ab.rs`.

**Tested** on Linux, headless: `sf_devpanel_bevy` (63), `mw_devtools_bevy` (64), the censuses and the wiki check. Clippy on both and on the app. No window, no graphics card.

**Next:**
1. The sample: `sf_console_bevy` (feature `overlay`), `sf_devpanel_bevy` with `PanelKeysPlugin`, `MeasuredCamera` on its camera,
   `RunPlace` with the level's name, `ControlsPause` on what stops its keys under a screen. One file `src/dev.rs`, added by
   `ViewPlugin`. `claude/after-sample` and `claude/after-hosts` change `controls.rs` and `lib.rs`: read them first.
2. The list a game hands in: `mw_devtools_bevy/src/perf/tunables.rs` is general but for `CATALOG`, `levels_markdown` and the
   names in its texts (`catalog_store`, `store_with`, `check_value`, `run_overrides`, `FailOnRefusals`, `uncatalogued`,
   `record_tunables`). Best place: `sf_tunables_bevy`, beside `overrides`.
3. `live_ab.rs` is keys over this game's own switches; only its note line and `scene_ab.rs` are worth moving.
4. `claude/lane-tools` (#31) changes 9 files of `mw_devtools_bevy`, among them `perf_panel.rs` and `features_panel_ui.rs`:
   once it is in `main`, merge `main` here and check that git carried its lines over to the moved files.

**Lines for the shared files.** CHANGELOG: The perf panel, the Features panel and the console's `ab` / `sweep` are the engine's
now: any game on it can use them.
