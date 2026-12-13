# Build speed: Dec 2026 research and plan (ROADMAP 1.14)

Status: research and plan. Written 2026-12-13 in the frozen `lihogloglo/bevyrrowind` repo (66e410e0) against its
October snapshot, then corrected the same day against Scrib's code, build log and ledger, with the web claims
re-checked against primary sources (verdicts inline). How the build works now: `superfargoth/docs/build-perf.md`;
what was tried and measured: `docs/ledger/build.md`. Earlier research: `build-speed-2026-11-11.md`.
Setup: Rust 1.98.1 (pinned, `rust-toolchain.toml`), Bevy 0.20, Windows 11 + MSVC, the owner's laptop (Ryzen 7
7435HS, 8 cores / 16 threads).

## Goal

The loop that matters is **edit, then see it in the running game**, and for agents, **edit, then the crate's tests
pass**. Clean builds happen once per toolchain or Bevy bump and are not a target. The gates in `build-perf.md`
"Gates (dev loop)" stay the targets (touch the app ≤ 5 s, a hot crate ≤ 8 s, a function body in a hot crate
≤ 10 s); data, shader and tuning edits should rebuild nothing.

## Where the time goes (measured)

`bash bevyrrowind/tools/cargo_turn.sh --stats 7`, 2026-12-06 to 2026-12-13: 2030 commands, 2003 min of cargo run
time, 618 min waiting (537 behind other sessions' tickets).

| command | n | wait min | run min | median s |
|---|---:|---:|---:|---:|
| test (build phase) | 867 | 551 | 953 | 36 |
| test-run (binaries) | 768 | 0 | 432 | 4.5 |
| clippy | 319 | 61 | 254 | 28 |
| build | 70 | 6 | 363 | 217 |

- **Test builds are the bulk**, not the game's dev build. Tests link Bevy statically (no `dynamic_linking`).
- **A dev build of the game** (`build -p bevyrrowind --features dev`) has a median of 217 s, 2-8 min, and
  recompiles 26-60 of our crates (log column `units`). An app-only rebuild took 23 s (2026-12-09; gate 5 s).
  Bevy itself rarely recompiles: the log's `bevy` column counts the app crate too (its pattern matches
  `Compiling bevyrrowind`), so `1` means none.
- **Waiting** is a quarter of the total: one queue for every session (`cargo_turn.sh`).

Three causes, in order:

1. **Deep graph.** A changed crate rebuilds every crate that depends on it, even for a private edit (its crate
   hash changes; the compiler fix is "Relink Don't Rebuild", watch list), and the cost grows with the chain's depth
   (1.1-1.7 s per level, `crate-graph.md`). Touching `sf_model` took 29.4 s on 2026-11-11 against the 8 s gate.
   ROADMAP 1.14's open R1-R3 "core splits" (`sf_vfs`/`sf_ids` `bevy` features, core `bake` features) are part of it.
2. **Content compiled in.** The 2026-12-08 audit (`docs/reviews/data-vs-code-audit-2026-12-08.html` section 3)
   found that base data pulled in with `include_str!` made a one-line edit in `sources.ron` rebuild `mw_graphs` and 19
   crates above it. Base content slices 1-3 (`specs/base-content.md`, built the same day) moved records, dialogue,
   AI, weather, graphs, poses and the clip manifest to `bevyrrowind/base/`, read at run time. Left: slices 4
   (moveset, sparring, action rules: `mw_combat`, `sf_action`) and 5 (levels, kits, scenes: `mw_exterior_bevy`,
   the app). `node tools/content-census.mjs` counts 47 `embed` uses, 26 in `mw_exterior_bevy` (2026-12-13).
3. **Contention.** Several sessions share one build slot.

The frontend (parse, expansion, type check) is serial per crate on stable; codegen is parallel and incremental;
linking uses `rust-lld`.

## Where test time goes (measured 2026-12-13)

Method: warm `test` target, nothing else building (Chrome and idle tools open), every command through
`cargo_turn.sh`. An edit is one `std::hint::black_box(1u32);` line inserted as the first statement of a function, timed
with `--timings`, then reverted and timed again (the two numbers below). Link time from lld's own `-time` report
(`cargo rustc -p <crate> --lib --profile test -- -C link-arg=-time -W linker-messages`, a separate unit). Per-test times:
the test exe run directly with `RUSTC_BOOTSTRAP=1 <exe> -Z unstable-options --report-time`, default 16 threads.
**Never set `RUSTC_BOOTSTRAP` or `CARGO_INCREMENTAL` for a cargo command:** either one rebuilt every crate of the
selection (108-162 units, 2-9 min, measured by accident here). Build-log counts are 2026-12-06..13.

**The log double-counts.** The per-crate minutes in the brief add up every multi-crate command once per crate named.
Fair share (a command's time split over its crates): `mw_walkers_bevy` 229 of 396 min, `mw_exterior_bevy` 197 of 353,
`mw_graphs` 46 of 116, `sf_interaction(_bevy)` 45 + 45 of 157 + 167 (only 28 commands name them alone).

### One edit, then `test -p <crate> --no-run` (seconds, wall)

| crate (lines) | body edit, whole | body edit, `--lib` | same-line body edit, `--lib` | edit in a test module |
|---|---:|---:|---:|---:|
| `mw_walkers_bevy` (38.6k) | 44.4 / 45.9 | 38.8 / 38.4 | 21.6 / 21.8 | 49.2 / 55.9 / 44.4 |
| `mw_exterior_bevy` (27.7k) | 45.2 (52.3 with 8 dependents of walkers) | 31.6 / 30.4 | - | 30.3 / 28.6 |
| `mw_graphs` (2.1k) | 23.6 / 22.6 | 19.3 / 18.7 | - | lib 8.0 / 7.9, `tests/it` 6.8 / 7.0 |

Units inside those runs (`--timings`):

- **The test unit is the cost, and it is codegen.** `mw_walkers_bevy` lib-test unit 35-52 s; the plain lib beside it
  36 s = frontend 3.3-4.7 + codegen 32. `mw_exterior_bevy` test unit 25-41 s, plain lib 23-26 (frontend 4.6-4.8).
  Cost grows with crate size: test unit after a test edit 5.5 s (2.1k lines), 25-27 s (27.7k), 41-52 s (38.6k).
- **Incremental helps little on an edit.** `mw_walkers_bevy` test unit: from scratch (`CARGO_INCREMENTAL=0`) 62.2 s;
  one inserted line 35-43 s; nothing changed in the crate (its dependencies relinked) 8.8 s.
- **Shifted lines cost half the edit.** The same edit without a new line (appended to the `{` line): 18.8 s instead
  of 35.5. Every line number below the edit changes, and line tables (`debug = "line-tables-only"`) and panic
  locations carry them, so the functions below it are compiled again. With `-C debuginfo=0` the inserted-line edit
  took 32.1 / 26.0 s (from 35.5): panic locations still carry lines.
- **A whole `test -p` also builds the plain lib** in parallel (needed only by doctests; neither crate has a doc
  example): +7 s for walkers, +14 s for exterior against `--lib`, and every whole run then runs rustdoc over the
  crate (`--doc` with 0 doc tests: 5.1 s and 4.0 s wall).
- **`mw_graphs`: a dev-dependency cycle.** Its dev-dependency `mw_bake` depends on `mw_graphs`, so the lib test waits
  for the `mw_graphs` lib (8-10 s) and `mw_bake` (7-9 s) before compiling (10 s): 21 s where 11 would do. Its other
  dev-dependencies (`mw_actors`, `mw_nif`, `mw_bake`, `sf_controller`, `sf_action`) widen what rebuilds under it: alone
  commands compiled 6.9 units on average. 40 of its 83 commands are multi-crate, which is most of its 116 min.
- **Link is small.** lld: 3.9 s for walkers (exe 109 MB, PDB 252 MB; input reading 1.7, PDB 0.9, GC 0.3, ICF 0.3),
  6.7 s for exterior (exe 224 MB; input 2.5, PDB 2.1, GC 0.6, ICF 0.6): 8-20 % of an edit.

### Running the suites

| crate | tests | wall | sum of test times | slowest | whole-suite runs per week |
|---|---:|---:|---:|---:|---:|
| `mw_walkers_bevy` | 341 (+13 ignored) | 63.3 s | 813 s | 32.6 s | 144 |
| `mw_exterior_bevy` | 240 (+18 ignored) | 179.8 s | 1569 s | 156.9 s | 75 |

Whole-suite runs are 319 of the 358 run-minutes of these two crates in the week (filtered runs 40). Slowest, with
what they do (read from the code):

| s | `mw_exterior_bevy` test | cost |
|---:|---|---|
| 156.9 | `level::street_life::every_state_of_the_street_shows_its_gestures` | one `LiveLevel::open`, then every hour x weather state watched for `WATCH_S` = 60 s of frames |
| 102.7 | `level::turns_tests::the_clips_switched_on_in_the_middle_of_a_half_turn_play_no_quarter` | one level, 2 x 6 cases each waiting a whole turn |
| 101.3 | `level::turns_tests::every_turn_clip_plays_in_the_scene_and_none_with_the_toggle_off` | one level, 4 rounds of 20 s of frames |
| 91.4 | `level::object_use_lab::the_lab_npc_finds_where_to_stand_for_the_cup_from_every_round` | per-round setup on the real content |
| 84.4 | `level::village_tests::the_village_loads_and_its_people_choose` | `LiveLevel::open` (polls up to 10,000 frames with a 2 ms sleep until streaming is idle) |
| 60.2, 40.0 | `swing_contact_tests` (2) | own install load each |
| 51.7 | `npc_slots_reach_tests::real_install_eight_plates_...` | install + bake manifest |
| 43.9 | `shop_locks::real_install_balmora_shops_lock_at_night_...` | own install load |
| 31.8-37.2 | 11 more (`sparring_lab` x3, `pose_lab` x2, `object_use_lab` x3, `water_lab`, `steps_reach`, `sparring_drinks`, `nav_links`) | each `mount_install` + `mw_records::load` (+ NIF parse or a navmesh build into a temp dir); no process-wide cache: 11+ copies load at once |

| s | `mw_walkers_bevy` test | cost |
|---:|---|---|
| 32.6 | `joins_measure_tests::a_mods_patch_changes_how_a_use_and_a_seat_join` | `current_body` (a warm bake, uncached) per call, 2 rounds of `0..260` frames |
| 29.3, 28.3, 27.4, 25.2 | `activity_tests` (windows, interruption, turn clips, every end at every step) | real records per App; 5-30+ fresh Apps per test (9 ends x every step); `humanoid()` is the only cached clip set |
| 27.7, 18.6 | `activity_tests::at_table` (2) | `balmora()` mounts install, VFS, records and bake per call, uncached |
| 23.9, 23.1, 20.4, 15.1, 15.1, 14.6 | `turn_clips_real_tests` (6) | `turning_body` (warm bake) uncached per test; 6-40 Rigs of 90-260 frames |
| 22.6 | `mannerism_tests::a_gesture_ends_with_...` | 5 fresh rooms, `0..30 * HZ` frames each |
| 19.3, 18.1, 17.5, 17.4, 16.6 | `held_real_tests` (5) | `MorrowindInstall::detect` + uncached `baked_humanoid`/`current_humanoid` per test; up to 9 cases, `0..900` frames |
| 17.0 | `post_tests::a_shopkeeper_of_the_install_...` | detect + mount + records + bake per call, 3 x 60 s of frames |

Common pattern: the real install, its records and the warm bake are loaded per test, never once per process;
then 60-900 frames per case, with fresh Apps per case.

### Fixes ranked by expected minutes saved per week

Counts from the week's log x the per-command saving measured above; "est." marks a saving not measured directly.

| # | fix | per command | per week | effort |
|---|---|---|---:|---|
| 1 | Exterior slow tests: one process-wide install + records fixture (`OnceLock`), `street_life` per state as its own test or a shorter watch, `turns` rounds split | suite 180 s -> ~70 s (est.: tail 157 s and 11 parallel install loads) | ~135 (75 runs) | a test slice per lab, no manifest |
| 2 | Split `mw_walkers_bevy` by subsystem: activities (`activity`, `slot_use`, `lead_in`, `held_host`, `npc_hold`, `errand` + tests: 12.5k lines, ~150 file-commits since 2026-11-15), expression (`greeting`, `mannerism`, `reaction`, `head_track`, `ambient`, `sight`, `search`: 5.9k), the walker core (`walkers.rs` 70 commits, `physics`, `logical`, `directive_drive`: ~20k) | an edit in a 13k-line crate ~15 s instead of 36-45 (est. from the size row); its suite runs a third | ~70-140 | high: lane scopes, module coupling unchecked |
| 3 | Split `mw_exterior_bevy`: `level/` (10.7k lines, 7.0k non-test, holds the 5 slowest tests) and the menus (`main_menu`, `pause_menu`, pages, `quality_presets`, `intro`: 4.4k) out of the core (`exterior.rs` 74 commits) | edit 30-45 s -> ~12-15 s (est.); core suite without the level tests | ~60-120 (overlaps 1) | high |
| 4 | Walkers slow tests: cache `current_body`/`turning_body`/`baked_humanoid` and `balmora()` per process | suite 63 s -> ~40 s (est.: 25 tests re-bake) | ~55 (144 runs) | low, test code only |
| 5 | `doctest = false` on crates with no doc example (both; check the rest) | body edit -7 s (walkers) / -14 s (exterior); rustdoc pass -2.5 s per whole run | ~28 | two manifest lines; check cargo then skips the plain lib (`--lib` measured that state) |
| 6 | **Done 2026-12-13 as `[profile.test] debug = 0`** (edit 35 -> 29 s, game build sharing kept); the original idea, `debug = 0` for our crates in `[profile.dev]` | inserted-line edit -3…-10 s | ~25 (walkers + exterior only) | one line, but the game's dev build loses line numbers in backtraces and profilers: owner's call. A test-only profile would build every crate twice |
| 7 | Bevy `dynamic_linking` for tests | link 3.9 / 6.7 s, Bevy's share of it at most ~2-4 s (est.) | ≤ 15-30 | a second Bevy variant for tests and the DLL on every test exe's path; low |
| 8 | `mw_graphs`: move the `mw_bake`-needing tests (`slope_walk` player gaits) to `mw_bake` or a test crate, ending the cycle | body edit 21-23 s -> ~11 s (est.) | ~5-10 | low |
| - | Move in-src tests to `tests/` alone | a test edit compiles only the test crate, but a body edit then compiles the lib and the test crate in series (today one unit) | negative for body edits | do it only inside a split |
| - | Crate-graph slices 2-6 | not measured here (no low-crate edit) | bound: 225 | the week's alone commands that compiled more than 3 units (edits below these crates): walkers 93 min, exterior 113, graphs 19; the spec's `simulate` gives the share |

Side finding: `target/debug/incremental` holds 34 `mw_walkers_bevy-*` folders of 350-630 MB each (one per build
variant seen), most stale; disk only, not time.

Done 2026-12-13: `[lib] doctest = false` set in 143 crates with no runnable doc example (kept in sf_groundcover, sf_groundcover_bevy, sf_tunables); see `docs/ledger/build.md`.

## What we already do (keep)

- `bevy/dynamic_linking` in the app's `dev` feature (`cargo dev`): Bevy is a DLL in dev builds.
- `rust-lld.exe` as the MSVC linker (`.cargo/config.toml`).
- `[profile.dev]`: our crates `opt-level = 1`, dependencies `3`, `debug = "line-tables-only"`, build scripts and
  proc macros optimized; `mw_records_codec` at 0 and `mw_records` at 2 (`mw_records` 99 s -> 19 s, 2026-12-01).
  `debugging`, `profiling`, `profiling-trace`, `dist` profiles.
- `workspace-hack` (`cargo hakari`) and features set once on root `[workspace.dependencies]` (BS1c): Bevy no
  longer rebuilds per `-p` selection (measured 2026-11-11 and 2026-11-26, `docs/ledger/build.md`).
- **sccache** machine-wide since 2026-12-01 (`~/.cargo/config.toml`): 99.8 % hits for crates.io crates and C/C++
  on a wiped target. It does not cache our path crates (they build incrementally; sccache skips incremental
  crates unless `SCCACHE_ALLOW_INCREMENTAL` is set, mozilla/sccache `docs/Rust.md`), so it does nothing for the
  edit loop and is not meant to.
- `cargo_turn.sh`: one queue, two-phase tests (the slot is released before test binaries run), a separate check
  lane and target for clippy/check (the same idea as rust-analyzer's `cargo.targetDir`), cheap process scans,
  and a build log with wait and run time per command (`--stats`).
- One integration-test binary per crate (`tests/it/`) for `mw_bake`, `mw_graphs`, `mw_anim`, `mw_actors`
  (2026-11-26: 44 executables became 4). Left: `mw_delirium` (4 files); 31 top-level test files in all, at
  most 2 per other crate.
- CI on Windows runners with a whole-target cache and three test shards (`docs/ledger/build.md`).
- Asset hot reload in `dev` (`bevy/dev` sets `file_watcher`, `sf_vfs/watch`), the dev console for live switches.
- Not adopted, with reasons in `build-perf.md`: cargo-nextest (suites share one loaded fixture through statics),
  a shared target across worktrees (cargo hashes path crates relative to the root).

## Measuring

The gates were measured 2026-10-12 and 2026-11-11 (`build-perf.md`), and every command since 2026-11-17 is in
`.sessions/build-log.tsv`. Before and after each step below: re-run the gates (quiet machine, warm `dev` target,
a one-line body edit, median of 3) and read `--stats` over a working week. Tools: `--timings`
(`target/cargo-timings/`), `CARGO_LOG=cargo::core::compiler::fingerprint=info` for why a crate rebuilt.
Results go in `docs/ledger/build.md` and the gates table.

## Steps

### 1. Base content as a folder mod: slices 4 and 5 (owner go 2026-12-13)

Cause 2 above. The design, slices and proofs are in `specs/base-content.md`: slice 5 (levels, kits and scenes
listed from their folders) then slice 4 (moveset, sparring and action rules read through the VFS; deferred on
2026-12-08 with combat, started now for build speed). Done when editing a moved file and running
`cargo_turn.sh test -p <crate that reads it> --no-run` prints no "Compiling" line, and the census baseline is
updated to the lower `embed` count.

### 2. Crate graph (owner go 2026-12-13)

Cause 1 above, specified in `superfargoth/docs/specs/crate-graph.md` (2026-12-13, graph analysis, nothing built).
Its findings correct this plan's first draft: `sf_model` is cold (last source change 2026-11-16) and sits under 81
crates only because core `bake` features put it under `sf_world`, `sf_terrain`, `sf_controller`, `sf_physics` and
`sf_scene`; the 29.4 s of 2026-11-11 comes from depth (1.1-1.7 s per level), not from `sf_model`. The costly crates
rank by crates above x changes: `sf_world_bevy`, `sf_interaction`, `sf_world`, `sf_ai`, `sf_sky_bevy`. R1-R3 still
exist and grew: per-selection feature sets build up to 50 crates a second time (`-p mw_walkers_bevy`). Order: a
graph report tool, then features on the root entries (manifests only), `sf_vfs_bevy`, a Bevy bridge for the
Bevy-free cores, the `mw_bake` reader/writer split, then thin-edge cuts. Splitting the bottom alone cannot meet
the 8 s gate for core crates (simulated depth 6-8): the spec proposes separate gates for plugin and core crates
once its first phase is measured.

### 3. Dev Drive and Defender: skipped (owner 2026-12-13)

The owner does not want a drive made for build speed, nor a Defender exclusion test. Gain was unmeasured for Rust
(Microsoft: 14-28 % on a C# repo). `build-perf.md` "Machine setup" still describes both for other machines.

### 4. Embedded shaders hot reload

Shaders registered with `embedded_asset!` / `load_internal_asset!` (84 uses) hot reload only with Bevy's
`embedded_watcher` feature (Bevy `embedded_asset!` docs); `bevy/dev` does not include it and no manifest enables
it. Add it to the app's `dev` feature, then check a shader edit reloads. One manifest line.

### 5. Hot patching spike (experimental, low odds on our setup)

Bevy has hot patching since 0.17 (Dioxus `subsecond`, `dx serve --hot-patch --features bevy/hotpatching`;
`hotpatching` still exists on Bevy main). Confirmed limits: only the binary crate is patched, and a system whose
parameters change is not reloaded (Bevy 0.17 release notes). Our app crate is 7k lines of wiring and CLI
(systems live in `mw_*_bevy` crates), so little of the loop would be patchable. On Windows, bevy-parkour2 reports
that hot patching needs `dx`'s default `lld-link`: with MSVC `link.exe` patches arrive but old code runs, and
`rust-lld.exe` (ours) makes the `dx` build fail. Bevy's own CLI has no hot patching (TheBevyFlock/bevy_cli
README). Spike only if steps 1-2 leave the app crate as the loop: half a day, success = a system body edit seen
in the running game within 2 s on Windows.

### 6. Nightly toolchain for the game's dev build only (later)

- **Cranelift** (`rustup component add rustc-codegen-cranelift-preview --toolchain nightly`, x86_64 Windows
  supported): panic unwinding is not supported on Windows, `-Cpanic=abort` is the default, and `std::arch` is
  partial (rustc_codegen_cranelift README). That rules it out for tests (`should_panic`, caught panics); at most
  the game's own dev exe, with dependencies on LLVM.
- **Parallel frontend:** compiler-team MCP #1005 (accepted 2026-07-08) plans ~3 months of nightly default at 2
  threads; the "default since 2026-11-14" date comes from second-hand reports only. No stable date.
- **Next-gen trait solver:** on by default on nightly (Rust blog, 2026-08-21); no stable version announced
  (the "1.100/1.101" target is unverified).
- **`hint-mostly-unused`:** helps clean release builds of mostly-unused dependencies, not the edit loop (Rust
  blog call for testing, 2025-07-15). Low priority.
- Adopt only if the gates get at least 30 % faster and a week of use shows no lost panics or miscompiles; it
  needs its own target folder.

## Stopping point (owner 2026-12-13)

Done this session: base content read at run time (0 embeds), root-entry features (crate-graph slice 1), `doctest = false`
in 143 crates, `[profile.test] debug = 0`, `mw_testkit` (S1, S2), the check-first rule, a crate size gate in CI.
Parked to save usage, in order of minutes saved per week: the walkers split S3b-d (~100, after S3a), the exterior split
S4a/b (~45), the next big crates (`mw_bake`, `sf_interaction(_bevy)`, `sf_sky_bevy`, `mw_player_bevy`), crate-graph
slices 2-6, an early end for "eventually" watch tests. Specs: `superfargoth/docs/specs/crate-splits.md`, `crate-graph.md`.
Mod support (base content V1-V11, `specs/base-content.md`) is designed and approved, not build speed.

## Watch list (not usable yet)

| what | why it matters to us | status (checked 2026-12-13) |
|---|---|---|
| Relink Don't Rebuild | A private edit in a low crate would not rebuild its dependents | 2026 Rust goal, accepted; nightly implementation PR #156940 awaiting review, work unfunded; stabilization prep tasks dated 2027 |
| Parallel frontend on stable | Faster frontend on big crates without nightly | MCP #1005, no stable date |
| Next-gen trait solver on stable | Faster on some trait-heavy code | nightly default, no stable version announced |
| `rust-lld` default on Windows MSVC | Nothing (we opt in) | rust-lang/rust#71520 open |
| Wild linker | Fastest Rust linker | Linux only; Windows on its roadmap; latest release 0.11.0 |
| Cargo `-Zfine-grain-locking` (cargo#16155) | Removes the target-dir lock between check and build | unstable on 1.98.1; our check lane stands in |

Re-check at each Rust or Bevy upgrade.

## Rejected

- **WSL2 for Linux linkers (mold/wild):** the game targets Windows with DLSS; the GPU, window and input paths
  would differ from what the owner plays.
- **Turning off `dynamic_linking`:** every dev link would include Bevy.
- **Another engine or language for build speed** (owner question, 2026-12-13): build time is fixable here; the
  frame target, DLSS and ray tracing are not reachable in a browser engine.
- **Splitting the app crate:** the October snapshot's 17.8k-line app crate is 7,006 lines today (`main.rs` 1,790,
  `perf/cli.rs` 1,312); exterior, walkers and dialogue already live in plugin crates.

## Sources

- Bevy 0.17 (hot patching): https://bevy.org/news/bevy-0-17/ ; features on main:
  https://raw.githubusercontent.com/bevyengine/bevy/main/docs/cargo_features.md ; `embedded_watcher`:
  https://raw.githubusercontent.com/bevyengine/bevy/main/crates/bevy_asset/src/io/embedded/mod.rs
- Hot patching on Windows: https://github.com/Pierre-ZACHARY/bevy-parkour2 ;
  https://github.com/TheBevyFlock/bevy_hotpatching_experiments ; https://github.com/TheBevyFlock/bevy_cli
- Parallel frontend: https://github.com/rust-lang/compiler-team/issues/1005 ;
  https://www.phoronix.com/news/Rust-Nightly-Parallel-Frontend (not readable in the check, 403)
- Next-gen solver: https://blog.rust-lang.org/2026/08/21/enabling-next-solver-on-nightly/
- Relink Don't Rebuild: https://goals.rust-lang.org/2026/relink-dont-rebuild.html
- Cranelift: https://github.com/rust-lang/rustc_codegen_cranelift/blob/master/Readme.md
- `hint-mostly-unused`: https://blog.rust-lang.org/inside-rust/2025/07/15/call-for-testing-hint-mostly-unused
- `rust-lld`: https://blog.rust-lang.org/2025/09/18/Rust-1.90.0/ ; https://github.com/rust-lang/rust/issues/71520
- Wild: https://github.com/davidlattimore/wild
- Dev Drive: https://learn.microsoft.com/en-us/windows/dev-drive/ ;
  https://learn.microsoft.com/en-us/microsoft-365/security/defender-endpoint/microsoft-defender-endpoint-antivirus-performance-mode ;
  https://devblogs.microsoft.com/engineering-at-microsoft/dev-drive-and-copy-on-write-for-developer-performance/
- sccache and incremental: https://github.com/mozilla/sccache/blob/main/docs/Rust.md
- rust-analyzer `cargo.targetDir`: https://rust-analyzer.github.io/book/configuration.html
