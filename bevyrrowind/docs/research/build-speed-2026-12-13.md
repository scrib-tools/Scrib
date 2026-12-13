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

### 3. Dev Drive and Defender (owner, ~1 hour)

`build-perf.md` "Machine setup" already recommends both; neither is done (C: and D: are NTFS, 2026-12-13;
Defender exclusions unread, need admin). The build folder is `C:\cargo-target\scrib` (junctions from the repo),
so the Dev Drive must hold that folder and the cargo/rustup homes, not only the repos. Performance mode needs
real-time protection on and a trusted Dev Drive; Microsoft says it protects better than folder exclusions
(learn.microsoft.com, Dev Drive and performance mode pages). Gain: a search excerpt of Microsoft's 2023 blog gives 14 % (28 % with
copy-on-write) on a C# repo (the post itself was not read); the "up to 30 %" figure was not found on the pages read, and no independent Rust
benchmark was found. Measure it with the gates.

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
