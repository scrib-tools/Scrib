# App and dev tools

## What it does
One binary, `bevyrrowind`, over the user's Morrowind install. No subcommand launches the game at the new-game start
under the main menu; subcommands are inspection, bake, viewer, scene and benchmark tools. Dev builds add live A/B keys,
a console and BRP for agents.

## How it works
- **Entry**: `bevyrrowind/apps/bevyrrowind/src/main.rs:1` (clap `Command` at `:52`). `play` (`:907`) is the no-subcommand
  path (`ExteriorOptions::start_in_main_menu`, see ui-and-menus). Inspection: `detect`, `info`, `worldgen-dump` (terrain + REGN export for worldgen, `mw_worldgen`), `record`, `find`, `ls`,
  `uses`, `extract`, `which`, `nif`, `anim`, `nif-sweep`, `weather`, `furniture-census`, `anim-sources`. Build and
  content: `bake` (`mw_boot_bevy/src/bake.rs`: collision, terrain, nav, far field, textures), `mods`
  (profiles, load order). Viewers: `view "<cell>"`, `character`, `scene <name>`. `clip-preview` only with feature `dev`.
- **What the player carries and wears in a level**: `player_items` (the pack) and `player_worn` (on, each at its condition), given once by
  `mw_exterior_bevy/src/level/pack.rs`; `player_held` is only shown in the hands, until the player has something of their own there.
- **A level that starts with a body on the ground**: its scene in `scenes.ron` names no `camera` (`SceneDef::fixed_camera`), the player drops
  under the level's first camera; `player_view: Some(FirstPerson)` in the level file starts them in first person (`sf_level_bevy/src/view.rs`).
- **What the player knows in a level**: `player_known` of the level file (host ids, the first readied), taught once by
  `mw_exterior_bevy/src/level/known.rs`, which also has the kit action `fill_pools` (health and magicka of everyone alive).
  What they carry: `player_items` (the pack), `player_equipped` (equipped by the game's rules) and `player_worn` (on, each at its condition), once, by `mw_exterior_bevy/src/level/pack.rs`.
- **A thing in a character's hands**: `held: Some((use_id: "<use record>", by: Some("<spawn>")))` on a box of the level file (no
  `by`: the player; `collide: false`), put into the hands and back by the kit action `hold` (`mw_exterior_bevy/src/level/held.rs`; level `map-hold`).
- **Scenes**: `scenes.ron` (`bevyrrowind/base/scenes.ron`, the game base folder; read from `--file`, else the folder, nothing compiled in;
  `apps/bevyrrowind/src/scenes.rs:1`). A scene is a saved `view` command line plus what to look for; `scene --list`
  lists them. **Look comparisons** (CONTRIBUTING: one scene, live toggle): a scene's `ab: (set: "<tunable>", a: (value, label),
  b: (value, label))` starts on arm A, Tab switches arms at the console layer, one line at the bottom names the live arm
  (and says `compiling shaders` while a switch compiles pipelines), each switch logs `[A/B] arm ...`, and the F1 key help
  starts hidden (`mw_devtools_bevy/src/scene_ab.rs`; `mw_game_core/src/scenes.rs` `SceneAb`). The load refuses an `ab` whose
  tunable is unknown, restart-only or whose values don't parse (`scenes.rs` `parse`). Example: `impostor-depth-ab`. Visual-check entries live in `bevyrrowind/docs/visual-checks.md` and `visual-checks/<system>.md`.
- **`--off` parts**: comma list or env `BEVYRROWIND_OFF`; enum `Part` in `mw_game_core/src/perf.rs:11` (terrain, near,
  far, sky, envmap, shadows, lights, particles, nif, farfield, ssao, bloom, gi, clouds, actors, walkers,
  physics, fog, froxels, ...). Decided at startup; `apply_off` (`mw_devtools_bevy/src/perf.rs:259`) drops spawners.
  Cheap ones also flip live (below). Presets: Low to Ultra.
- **Perf suite** (`apps/bevyrrowind/src/perf/cli.rs`): `perf list | args | sweep | suite | trace | spikes | nsys`.
  `SCENARIOS` (`:25`: `balmora`, `balmora_walk`, `balmora_night`, ...) run with `--repeat N`; results under
  `<out>/<tag>/`; `--bench` runs take `--bench-out`, `--bench-baseline`, `--bench-seconds`, `--resolution WxH`. Run the profiling build
  from the repo root. A scenario's `budgets` name one gate file per graphics preset (`sf_diag` `Scenario::load`, `gates_at`;
  `benchmarks/budget.<level>.json`). Frame sections: see frame-and-views. Counters come from `sf_diag_bevy`.
- **Sample benchmark** (no game data): `sf_sample --bench <name>` flies `benchmarks/<name>.ron`'s way through its level, writes `sf_diag`'s
  report and exits (`superfargoth/crates/sf_sample/src/bench.rs`); `--mod <folder>` measures a mod's; `--ab <name>=<A>,<B>` compares two values in one run, not on a
  benchmark with a way. Spec: sample.md "Benchmark".
- **Nightly check:** `bevyrrowind/tools/nightly_bench.mjs` benches the built profiling exe against the last good night and logs a confirmed
  loss over 0.5 ms (`frame-budget.md` section 6). Nothing starts it by itself yet.
- **Work without a cause:** `sf_diag_bevy::still::Still` watches the systems of the main and fixed schedules (not `RunFixedMainLoop`, state transitions or the render world) in a headless app and counts those
  that ran and changed nothing, and those that mark something every frame. Over the whole game: `mw_exterior_bevy` `still_world`
  (`--features bevy/debug`, ignored: a measurement).
- **Dev tools** (`mw_devtools_bevy`, `lib.rs:1`): `live_ab` (A/B keys and one-line overlay, `view`/`scene` only; F1 help, F3 perf panel below;
  help), `console` (backquote; game commands, other lines run as MWScript), `remote` (BRP, feature `remote` inside
  `dev`, never release), `pipeline_watch` (logs pipelines still compiling; a draw with a pending pipeline is skipped),
  `ready`, `perf`.
- **Names from files**: `sf.console.alias` records give commands other names (`bevyrrowind/base/records/console_aliases.ron`:
  `coe`, `twf`, `tfow`, `tgm`, `tai` (`ai.run`: nobody thinks); any mod adds one line; an on/off tunable needs only `runs: "toggle <name>"`), live on save in dev builds (`mw_exterior_bevy/src/console_names.rs`). `set x to y` works;
  a name that is no variable goes to MWScript whole.
- **Click-select** (console open, left click below the panel and off any panel with `overlay::BlocksPick`: the F3, features and scene panels): asks the pickers registered with `add_console_picker`
  (`sf_console_bevy/src/pick.rs`) and the readable meshes, selects the nearest and logs `selected ...`, `nothing to select: <record>`
  or `nothing there` (`sf_console_bevy/src/overlay/select.rs` `apply_pick`). The game's picker: `mw_player_bevy/src/console_pick.rs`
  (actors by capsule, things by collision body, reach `console.pick.reach_m`); `ai.use` / `ai.sendto` take the selected actor
  unless `ai.select` chose one. Plain statics have no entity. Tested headless, not yet seen in the running game.
- **BRP**: loopback, port `BEVYRROWIND_BRP_PORT` (default `15712`, `remote.rs:40`; shown in the window title). Agent tools
  `bevyrrowind/status` (scene, hour, switches, camera, settled flag) and `bevyrrowind/set`, plus `bevy_brp_extras`
  (keys, mouse, frame diagnostics). Sub-agents never launch the game (CONTRIBUTING).
- **Scripts** (`bevyrrowind/tools/`): `cargo_turn.sh` runs cargo through a first-come queue (`.sessions/build-queue/`),
  BelowNormal, waiting while any rustc or other cargo runs (`bash bevyrrowind/tools/cargo_turn.sh build -p bevyrrowind --features
  dev`; `--queue` shows it). `owner_launch.sh scene|view ...` waits until the machine is free (no build, no game
  window, owner not in a fullscreen app or call), copies the dev build to `%TEMP%\bw-owner-*`, starts it fullscreen
  and muted (adds the `view`/`scene` flag `--mute`: master bus silent that run, saved volumes untouched; the script's
  `--sound` opts out, owner 2026-11-12); `OWNER_LAUNCH_NO_WAIT=1` checks once. Others: `run_dev.ps1`, `perf_nsys.ps1` (Nsight to `perf nsys`), `ab_shots.ps1`,
  `pacing.awk`. Repo `tools/`: `doccheck.sh`, `decisions-index.mjs`, `bevy_variants.sh` (how many Bevy builds a set of
  cargo selections needs, from `cargo tree`; CONTRIBUTING "Building").

## Texture viewer (`tex`, Unreal's `vis`)
- **Console** (dev runs, backquote): `tex list` (name, size, format, description); `tex show <name> [r|g|b|a|rgb]
  [min max]` draws it in the bottom-right corner (45% of the window height): one channel as grey or `rgb`, values
  remapped from `[min, max]` (default `0 1`; `max < min` inverts) so the grey level is the remapped value; nearest
  texels; NaN/inf magenta. A unique part of a name is enough (`tex show trail g -0.3 0`). `tex hide`. Alias `vis`.
- **Registered**: `surface.shelter`, `surface.canopy` (depth maps, 1024² Depth32Float; try `r 0 1` / `r 1 0`),
  `surface.cells` (128² RGBA8: R wet, G puddle, B snow, A ash), `surface.exposure` (current pack, 1024² RGBA16F: R/G
  solid/leaf caster height m, B lag, A exposure), `surface.trail` (current ring, 1024² RGBA16F: R depression m <= 0,
  G lip m), `precip.occlusion` (512² Depth32Float).
- **Numbers instead of a picture** (`surface probe [x z] [half_m]`, 2026-11-17): reads the four shelter depth maps back from
  the GPU once and logs them (`surface probe:` lines, also in the console) as text grids of one world window (default ±16 m
  round the camera; near maps 0.5 m cells, far maps 1 m): `.` no caster, `#` outside the map, `-`/`0`-`9` the caster's top
  relative to the camera in 2 m steps, with each map's centre and caster-texel total. The same world window probed after
  two redraws must print the same grid; a grid that moves with the centre means a capture was not drawn
  (`sf_surface/src/probe.rs`, `sf_surface_bevy/src/probe.rs`). Over BRP: `bevyrrowind/console {"line": "surface probe"}`.
- **Registering a target** (framework, any system): `sf_diag_bevy` feature `texview`, `DebugTextures`
  (`sf_diag_bevy/src/texview.rs:96`). An `Image` asset: `DebugTexture::image(name, description, handle, &image)`
  (`:58`; e.g. `sf_precip_bevy/src/occlusion.rs:228`, `sf_surface_bevy/src/exposure.rs:206`). A render-world
  texture: `app.register_debug_texture(DebugTexture::render(name, description, size, format, |render_world| view))`
  (`:70`, `:148`; e.g. `exposure.rs:183`, `trail.rs:250`); the closure runs only while that name is shown.
- **Viewer**: `sf_texview_bevy` (`lib.rs:49`, added by `mw_devtools_bevy/src/console.rs:91`). On a change
  (`apply_view`, `lib.rs:324`) it makes an `Rgba8Unorm` target `Image` (source size, long side <= 1024) in an
  `ImageNode`; the render world resolves the source (`render.rs:142`) and one fullscreen pass `texview.wesl`
  (`textureLoad`: float, depth and uint/sint variants, no copy) runs in the root `RenderGraph` after `camera_driver`
  (`render.rs:137`); the UI shows it one frame later. Hidden: no target, node or pass. Not viewable: depth+stencil
  formats, multisampled, array layers/mips past the view's first. Bevy's own `RenderDebugOverlayPlugin`
  (bevy_dev_tools) only shows the camera's prepass buffers full-screen.

## Perf panel (F3, OpenMW's F3 / UE `stat unitgraph` + `stat unit`)
`sf_devpanel_bevy/src/perf_panel.rs` (pure halves `perf_panel_model.rs` numbers + text, `perf_panel_graph.rs` history,
columns, pixels; `bevy_ui` tree `perf_panel_ui.rs`), in every interactive run incl. release (the game adds it in `live_ab::add`;
what it hands the engine's panels, camera, scene name, controls pause, is `live_ab::host_panels`).
F3 cycles off / compact / full (top right); console/BRP `flip perfpanel`. Numbers are means over `diag.panel.window_s`
(1 s), rewritten every `diag.panel.refresh_s` (0.25 s); the graph is per frame, redrawn every `diag.panel.graph_refresh_s`.
- **Compact**: frame line (mean ms/fps, median, p99, max: `Time<Real>` delta), "bound by" in its colour, the frame-time
  graph (last `diag.panel.graph_frames` = 600 frames; a column = the worst frame it covers, so no hitch is lost; coloured by
  that frame's own bound; main/render/GPU lines; dashed `diag.panel.target_ms` 8.3/16.7 ms lines (aim, floor); scale top
  `diag.panel.graph_top_ms` 25 ms, spikes above it clipped with a mark), legend + span, main/render/GPU bars (fill =
  busy / frame, the bound one full colour). Per-frame numbers: `main/busy/ms`, `render/busy/ms` (one frame behind), the GPU
  sum of the latest top-level `render/<pass>/elapsed_gpu` (a few frames behind), so lines can sit a column apart. Console
  `ab` / `sweep` (FB-1) measure a live tunable from this feed: [feature-switches](feature-switches.md).
- **Full** adds: top `diag.panel.top_passes` GPU passes and top 3 `stage/main/*` as bars (share of the frame), views
  (`views/*`: camera, cascades, lamp faces, culled, items, batch sets), point+spot lights total/shadowed, `encode/*`
  (encoders, command buffers, submits + ms, poll; CW-5b), entities, sparklines of submit ms and views drawn, the preset
  (`sf.graphics_preset`, `custom (high; shadows custom, post low)`), every tunable set above the preset. Streaming n/a.
- **bound by**: the busiest of GPU/render/main if at least `diag.panel.bound_ratio` (0.85) of the frame, else "none".
  GPU "n/a" unless `diag.panel.gpu_timers` (env `BEVYRROWIND_PANEL_GPU_TIMERS=1`, startup only) or the GI's timer.
- **Look**: sizes authored at 1080p; `diag.panel.scale` 0 = auto (physical height / 1080, at least `diag.panel.min_scale`
  0.9), divides out the OS scale factor, follows Bevy's `UiScale`; `diag.panel.graph_px`, `diag.panel.alpha`,
  `diag.panel.colour.*` (sRGB). A change of any of these, or of the mode, rebuilds the tree.
- **Cost**: hidden, nothing exists or runs (run conditions), no frame is recorded, the gauges are off
  (`sf_diag_bevy::set_gauges_live`) and `DiagCounters` leaves the main world. Shown: the gauges as in a benchmark, one
  sample per frame, a CPU-filled `Image` (~400x110 texels at 1080p; Bevy 0.20 `GpuImage::prepare_asset` reuses the texture
  and does one `write_texture` while the size stays) at the graph rate, ~30 (compact) / ~80 (full) nodes mutated at the
  refresh rate, nothing spawned per frame. Not measured.
- Reuse check (2026-11-16): Bevy 0.20 `bevy_dev_tools` `FpsOverlayPlugin` + `frame_time_graph` (a `UiMaterial` shader over
  a storage buffer of frame times, one colour ramp by fps; behind Bevy's `dev` feature, not in release) and
  `DiagnosticsOverlay` (`DiagnosticsStore` only); `iyes_perf_ui` 0.5 is on Bevy 0.16. We take its idea (a UI node fed per
  frame) but draw on the CPU: no shader to keep, per-frame bound colours and thread lines, pixel-exact tests. Industry:
  UE `stat unitgraph` (frame/game/draw/GPU lines + budget line), `stat gpu`, RTSS / PresentMon / FrameView frame-time
  graphs, OpenMW F3 bars.

## Crash report
`main` (`bevyrrowind/apps/bevyrrowind/src/main.rs` `install_crash_report`) installs `sf_diag::crash`
(`superfargoth/crates/sf_diag/src/crash.rs`) before anything runs: a panic on any thread writes
`<user data>/crashes/crash-<run>.txt`, scrubbed of folders and names (`crash/scrub.rs`). A start without subcommand also holds a
marker and streams its log there; after a run that never ended cleanly the next such start says once, over the main menu, where
the report is (`mw_exterior_bevy/src/crash_report.rs`, text `crash-report-found`). A native crash leaves only its last log lines.
`sf_diag_bevy/src/crash.rs` holds the log layer, the GPU line and `diag.crash.enabled | keep | log_lines | max_panics`. Leave the
process with `crash::exit`, never `std::process::exit`, or the next start calls it a crash; a first Ctrl+C in the terminal is a clean end (`ended`). Try it: dev build, console
`crash.test`, start again. What each kind of death leaves, and the decisions: the spec's "Crash report".

## Bevy features used
`bevy_remote` (BRP, via `bevy_brp_mcp`/`bevy_brp_extras`), `bevy_diagnostic`, gizmos, `PipelineCache::waiting_pipelines`
(`pipeline_watch.rs`).

## Switches and counters
Feature switches (every feature's live on/off, `toggle`, `features`, Ctrl+F3 panel): [feature-switches](feature-switches.md).
`--off <parts>`, `--bench`, `--resolution`, `--hitch-ms`/`BEVYRROWIND_HITCH_MS`, `BEVYRROWIND_BRP_PORT`.
Live A/B and console variables as above.

**Tunables** (spec `superfargoth/docs/specs/tunables.md`; index: not in git, `bevyrrowind tunables --md`
writes a current one, `--json` for tools): `view`/`scene` (so benches) take `--set name=value` (repeatable) and
`--tunables <file.toml>` at the command-line layer (`PerfFlags`, `mw_devtools_bevy/src/perf/tunables.rs`; the engine's `sf_devpanel_bevy/src/run_tunables.rs` over a game's `sf_tunables_bevy/src/catalog.rs`), applied in
`Plugin::finish` once every plugin registered; a refused name or value logs and exits 2 before the first frame.
Interactive runs (no `--bench`/`--screenshot`, `main.rs` `is_interactive`) also read `<user data>/tunables.toml`
(logged); benches only the files they are passed. To find and keep values, edit the generated folder
`<user data>/mods/my-tunables/tunables/my/`, one file per system: a dev run refreshes it at start and prints its path,
`bevyrrowind tunables --my` does so without a window. It loads last, in interactive runs and in `bake` (which only reads it: `my_tunables_use`), outside the bake fingerprint
and what a save records (`mw_boot_bevy/src/mods.rs` `MyTunables`, `sf_mods/src/personal.rs`). A baked value (`Lifetime::Bake`) is help text there; a line for one is not applied, with a warning. A def's `env_alias` (deprecated env switch) sets the same layer at
registration. Console: `vars` (value, unit, kind/range, layer), `help <name>` (source, lifetime, env alias, layers),
`tunables diff`. Perf: `--set` in `perf suite` and `--arm`, `perf sweep --var set:<name>`; every run report gets a
"Tunables" section (report meta `tunables`). A crate's `TUNABLES` list goes in `perf/tunables.rs` `CATALOG` (a run
warns about a declared tunable missing from it; CI fails: `tools/tunables-catalog.mjs --check` names it and the line to add; also a list written twice, or a name in both catalogs). `mw_exterior_bevy` lies above that crate: its tunables go in its own `quality_presets::CATALOG`
(in the folder, not in the index). Layers, weak to strong: default, content (a game setting, a class record), mod, preset, config,
command line, code, console. A mod's value for a tunable that a later plugin registers waits in the store and is there in the
next line (`sf_tunables/src/presets.rs` `apply_mod_values`); one still not in effect after start-up is a warning.

**Graphics presets, live** (tunables T5b; `mw_exterior_bevy/src/quality_presets.rs`, `sf_tunables/src/presets.rs`):
levels `extremely_low`, `low`, `medium`, `high`, `ultra` of `sf.graphics_preset`, which sets the groups `sg.view_distance`,
`sg.shadows`, `sg.lighting`, `sg.post`, `sg.textures`, `sg.effects`, `sg.water`, `sg.sky` (values: the builtin mod's
`bevyrrowind/base/records/graphics_presets.ron`, table in the index `tunables --md` writes). Start level
`--quality <level>` (`extremely-low` too; `BEVYRROWIND_QUALITY`; beats the menu's saved levels). Switch while running:
**Esc > Options > Graphics** (overall + one row per group, live behind the menu, saved per machine in
`<user data>/machine.toml`, T5d; overlay note says what changed); console `preset` (list), `preset ultra`, `preset shadows low`, or
`set sf.graphics_preset ultra` / `set sg.shadows low`; BRP `sf.tunables/set`; `--set sf.graphics_preset=ultra` at start.
A level writes the `Preset` layer, so console/`--set`/`--off` values stay above it and the driver reads `custom`; `reset
<name>` goes back. A tunable set by a mod after the preset's (the person's folder is last) stays in effect at every level
and the driver keeps its name. Not live: `texture.max_size_px`, `far.handoff_scale`, `render.gi.probes` (`Restart`: stored, the
note says "applies on restart"). F3 shows the level.

Shaders in a dev build: the framework's WGSL files are embedded (`embedded_asset!` / `load_shader_library!`) and the app's
`dev` feature turns on `bevy/embedded_watcher`, so saving a `.wgsl` file should reload it without a rebuild (added
2026-12-13, not yet tried in a live game: the first shader session confirms it here). `run_dev.ps1` points
the watcher (`BEVY_ASSET_ROOT`) at `superfargoth/crates`: by default it is the exe's folder, which made the start slow (BG-391).

## Tests over the real install: `mw_testkit`
A test that needs the Morrowind install, its bake or its records asks `mw_testkit` (dev-dependency, `bevyrrowind/crates/mw_testkit`),
never loads its own: `bake()` (store + manifest), `vanilla()` / `with_graphs()` / `game()` (an `Arc<Vfs>` and `Arc<RecordDb>`; `game()` is
the mods' load that `LiveLevel::open` uses), `install()`. Each is loaded once per test process (`LazyLock`) and is `None`, printed, without
an install or a bake: the test returns. `RecordDb` is not `Clone`: a test that registers kinds or applies record files takes
`fresh_records()` (a private load over the shared files). The `App`/`World`, streaming and spawned NPCs stay per test.

## A playthrough by the test player: `playtest`

`bevyrrowind playtest <name> [--window [--stay]]` (`bevyrrowind/apps/bevyrrowind/src/playtest.rs`) plays `base/playtests/<name>.ron` from the main menu: headless on
fixed ticks, a red run once more with the same seed, exit code 1 if it is not green; `--window`: once, in the real window. Its saves lie in
`target/playtest/user/<name>`, emptied at each run; a failed step's page is `target/playtest/<name>-<seed>.txt`. The runner is
`sf_playtest_bevy::Play` (`superfargoth/crates/sf_playtest_bevy/src/play.rs`), the game's verbs (`talk`, `buy`, `rest`, `go_in`) and what it tells the walker (doors, navmesh)
`bevyrrowind/crates/mw_playtest_bevy/src/lib.rs`. A file travels by `Jump` (default: next to its goal in one step, by a door's
travel, `bevyrrowind/crates/mw_playtest_bevy/src/jump.rs`) or says `travel: Walk`. A window closed before the last
step is a red run; `--stay` leaves it open after the end. Files and verbs: `superfargoth/docs/specs/playtest.md`. Every run writes what its frames cost per step: `target/playtest/<name>-<seed>-frames.md` (`superfargoth/crates/sf_playtest/src/frames.rs`).

## A level changed from the console
With `LevelEditPlugin` (`superfargoth/crates/sf_level_edit_bevy/src/lib.rs`; the sample has it, the Morrowind game not yet) a click with the console open selects an object
of the standing level; `level.move x y z`, `level.turn`, `level.scale`, `level.copy`, `level.delete`, `level.undo` build only that object again, with its body, and
`level.save <name>` writes the whole as a new level file. Refused: objects with an interaction def and held ones. A navmesh is not built again.

## Known limits
Live A/B, console and BRP exist only in interactive `view`/`scene` runs, not screenshot or bench runs. Agents judge no
visuals; `--screenshot` is for the owner. Re-run `bevyrrowind bake` after animation slot changes.

## Specs
`bevyrrowind/docs/specs/app-split.md`, `bevyrrowind/docs/perf.md`, `superfargoth/docs/specs/diag.md`, `docs/SYSTEMS.md`.
