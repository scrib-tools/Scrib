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

**How to try it:** start the game: F3, Ctrl+F3 and the console's `ab <tunable> <A>,<B>` do what they did. Nobody has seen it run.

**Changed on purpose:** the engine names its variable for the GPU timers `SF_PANEL_GPU_TIMERS`; in this game it is still
`BEVYRROWIND_PANEL_GPU_TIMERS`. When the timers are off, `ab` points to `help diag.panel.gpu_timers`. The source at the end of a
line in `docs/ledger/perf.md` is `sf_devpanel_bevy console_ab.rs`.

**Tested** on Linux, headless: `sf_tunables_bevy` (24), `mw_devtools_bevy` (64), `sf_devpanel_bevy` (63), the
censuses and the wiki check. Clippy on all three and on the app. `bevyrrowind tunables --md` writes the same file before and after slice 2. The
refusal's exit and the benchmark's report were moved without a test of their own. No window, no graphics card. `docs/tunables-index.md`
in the repo was out of date before this branch: regenerate it.

**Next:**
1. The sample: `sf_console_bevy` (feature `overlay`), `sf_devpanel_bevy` with `PanelKeysPlugin`, `MeasuredCamera` on its camera,
   `RunPlace` with the level's name, `ControlsPause` on what stops its keys under a screen. One file `src/dev.rs`, added by
   `ViewPlugin`. `claude/after-sample` and `claude/after-hosts` change `controls.rs` and `lib.rs`: read them first.
2. The sample hands in its list too: `RunTunables` with a `Catalog` of its crates, `--set` on its command line.
3. `live_ab.rs` is keys over this game's own switches; only its note line and `scene_ab.rs` are worth moving.
4. `claude/lane-tools` (#31) changes 9 files of `mw_devtools_bevy`, among them `perf_panel.rs` and `features_panel_ui.rs`:
   once it is in `main`, merge `main` here and check that git carried its lines over to the moved files.

**Lines for the shared files.** CHANGELOG: The perf panel, the Features panel and the console's `ab` / `sweep` are the engine's
now: any game on it can use them.

Merges clean with `main` 01880ee3e (`git merge-tree`, 2026-12-24 22:36).
