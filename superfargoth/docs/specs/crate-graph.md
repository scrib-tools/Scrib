# Crate graph: rebuild less after a small edit (ROADMAP 1.14, R1-R3)

Status: spec, 2026-12-13 (owner go for "split the bottom of the graph", `bevyrrowind/docs/research/build-speed-2026-12-13.md`
step 2). Nothing built yet. Rules this applies: `build-perf.md` "Crate graph" 1-5; gates in `build-perf.md` "Gates (dev loop)".

## Goal

A one-line edit in one of our crates should rebuild as few crates as possible, in as short a chain as possible, and each
crate should exist in **one** compiled variant whatever `-p` selection builds it. Done when every slice below has its
static proof (the numbers from `tools/crate-graph.mjs`) and the gate measurements in `docs/ledger/build.md`.

## What is there now (2026-12-13)

Method (to become `tools/crate-graph.mjs`, slice 0): `cargo metadata` resolve graph (normal and build edges, features as the
app build resolves them; `--workspace` resolves identically, checked), 146 crates. **above** = workspace crates that depend on
it transitively (equals `cargo tree -i <crate> -e normal --workspace`: `sf_model` 81). **depth** = longest dependency path from
the crate to the app crate `bevyrrowind`. **commits** = commits touching `<crate>/src` or its `Cargo.toml` since 2026-11-01.
**score** = above x commits.

| crate | above | depth | commits | score |
|---|---:|---:|---:|---:|
| sf_world_bevy | 35 | 11 | 56 | 1960 |
| sf_interaction | 25 | 11 | 71 | 1775 |
| sf_world | 76 | 14 | 22 | 1672 |
| sf_ai | 28 | 11 | 57 | 1596 |
| sf_sky_bevy | 23 | 10 | 66 | 1518 |
| mw_walkers_bevy | 10 | 6 | 151 | 1510 |
| sf_anim | 50 | 13 | 24 | 1200 |
| sf_sky | 34 | 12 | 34 | 1156 |
| sf_scene | 39 | 12 | 27 | 1053 |
| sf_interaction_bevy | 14 | 8 | 74 | 1036 |
| ... sf_tunables | 106 | 15 | 5 | 530 |
| ... sf_bake | 86 | 16 | 6 | 516 |
| ... sf_model (rank 30) | 81 | 15 | 6 | 486 |

**`sf_model` is cold.** Its last source change is 2026-11-16 (a23a7c5f, the pipeline catalog); the six commits since
2026-11-01 came with the texture and warm-up lanes. It has 81 crates above it because the `bake` features of `sf_world`,
`sf_terrain`, `sf_controller`, `sf_physics` and `sf_scene` put it (and `sf_bake`) under those cores. Splitting it by change
frequency gains little while it doesn't change. The 29.4 s of 2026-11-11 is **depth**, not `sf_model`'s own content.

**Depth is the cost.** Gates of 2026-11-11 against today's depth: `sf_model` 29.4 s at 15, `sf_world_bevy` 15.5 s at 11,
`mw_doors_bevy` 12.2 s at 6. With the ~3.5 s base (freshness check 0.8 s, app crate and link 2.7 s, `bevyrrowind/docs/perf.md`
"Dev loop") that is **1.1-1.7 s per level**. The 8 s gate allows ~3 levels at that cost. The long chains run through the top:

```
sf_world > sf_terrain > sf_controller > sf_physics > sf_ragdoll > mw_physics > mw_bake > mw_assets > mw_doors_bevy
  > mw_player_bevy > mw_scripts_bevy > mw_rpg_bevy > mw_crime_bevy > mw_exterior_bevy > bevyrrowind
sf_world_bevy > sf_sky_bevy > sf_precip_bevy > sf_weather_bevy > sf_audio_bevy > mw_doors_bevy > ... (same top)
```

Three things make that depth:

1. **The bake writer sits under the runtime.** `mw_bake` (12.2k lines, all bake steps, 33 workspace deps) is a dependency of
   `mw_assets` (41 source lines use it), `mw_walkers_bevy`, `mw_boot_bevy` (which runs the bake in-process, `src/bake.rs`),
   and others. So every game core the bake reads sits under every runtime plugin. Runtime users only need constants and
   readers (`nav::HUMANOID` 33 uses, `default_cache_root` 20, `profile_name` 19, `anim::AnimLibrary` 16, `nav::areas`,
   `lamps::LampEmitter`, `cook::read_orms`...). The core `bake` features do the same one level down.
2. **Thin edges.** 92 edges are carried by a single source line, several on the long chains: `mw_exterior_bevy -> mw_crime_bevy`
   (`mw_crime_bevy::add`, plugin registration), `mw_scripts_bevy -> mw_player_bevy` (one `use` of `Focus`, `UsePresses`),
   `mw_controls_bevy -> mw_boot_bevy` (`mods::bindings_profile()`), `mw_doors_bevy -> sf_audio_bevy` (`ListenerOutdoors`),
   `sf_audio_bevy -> sf_weather_bevy`, `sf_ui_screens -> mw_boot_bevy`. Seven edges have no use in `src` at all
   (`mw_boot_bevy -> mw_graphs`, `mw_delirium_bevy -> sf_world`, `mw_graphs -> mw_nif`, and four app edges that may only
   forward features).
3. **Plugin crates depend on plugin crates.** 43 edges between `mw_*_bevy` crates (712 use lines), and `_bevy` chains in the
   framework (`sf_world_bevy > sf_nav_bevy > sf_ai_bevy > sf_crime_bevy > mw_walkers_bevy > mw_player_bevy >
   mw_interaction_bevy > mw_exterior_bevy`).

**R1-R3 still exist and grew** (the 2026-11-12 count was "up to 22 crates under `-p mw_boot_bevy`"). A member's own manifest
turns a feature on, so a `-p` selection that doesn't reach that member builds a second variant of the crate and of everything
above it. Variants per selection, against the app build (`cargo tree -e normal,build,dev -f "{p}|{f}"`):

| selection (runs in the build log since 2026-11-15) | our crates in it | built a second time | features that differ |
|---|---:|---:|---|
| `-p mw_walkers_bevy` (1656) | 87 | 50 | `sf_vfs/bevy`; `sf_rockgen/bake,collision` |
| `-p mw_bake` (664) | 53 | 38 | `sf_ids`, `sf_calendar`, `sf_rpg` `bevy`; `sf_character/smooth`; `sf_controller/terrain`; `sf_vfs/bevy` |
| `-p mw_graphs` (542) | 50 | 35 | same as `mw_bake` |
| `-p mw_boot_bevy` | 69 | 33 | same, without `sf_vfs` |
| `-p sf_ai_bevy` (465) | 33 | 21 | the above plus `sf_world`, `sf_scene`, `sf_anim_graph` `bake`; `sf_anim/gltf,bvh`; `debug` of `sf_controller_bevy`, `sf_nav_bevy` |
| `-p sf_interaction_bevy` (625) | 19 | 12 | `sf_ids`, `sf_rpg` `bevy`; `sf_world/bake`; `sf_anim`; `sf_vfs/bevy` |
| `-p mw_player_bevy`, `mw_rpg_bevy`, `mw_devtools_bevy` | 104-127 | 0 | - |

Each variant rebuilds on its own after a low edit: an agent that runs `test -p mw_walkers_bevy` and then the dev build pays
for 50 crates twice. The ledger saw this on 2026-11-26 (`docs/ledger/build.md`, the line on `-p` selections) and sent "set those
features on the root entries" to a manifest slice that was never done.

## Reuse check

- **Bevy:** nothing to adopt; the graph is ours. Bevy's own crates follow the same layering (below).
- **Tools:** `cargo tree -i/-e features`, `cargo metadata`, `--timings` and `CARGO_LOG=cargo::core::compiler::fingerprint=info`
  cover measuring. No maintained crate computes depth x churn or per-selection variants; slice 0 is a ~200-line Node script
  over `cargo metadata` and `git log` (no compile), next to `tools/tunables-census.mjs`.
- **cargo-hakari** already unifies third-party features. Its docs scope it to dependencies like `syn` "always built with the
  same feature set" and never mention members' own features (https://docs.rs/cargo-hakari/latest/cargo_hakari/about/index.html):
  R1-R3 need the design fix below.
- **Compiler:** "Relink, don't rebuild" (https://goals.rust-lang.org/2025h2/relink-dont-rebuild.html) would stop a private edit
  from rebuilding dependents; it is a proposed goal with a nightly experiment, not usable now (watch list in the 12-13 plan).

## Industry comparison

- **matklad, "Fast Rust Builds"** (https://matklad.github.io/2021/09/04/fast-rust-builds.html): "the shape of this graph affects
  the compilation time a lot"; target shape "a common vocabulary crate, a number of independent features, and a leaf crate to
  tie everything together"; "The most important property of a crate is which crates it doesn't (transitively) depend on";
  "In the wide graph, changing `B` doesn't entail recompiling `C` and `D`". Serialization stays "in the leaf crates".
- **rust-analyzer** (`docs/book/src/contributing/architecture.md`, master): strict layers (`syntax` "completely independent from
  the rest", `base-db` "knows nothing about cargo", `ide` on `hir`); only the top crate knows LSP and JSON. Same idea as keeping
  the bake writer and Bevy glue out of the cores.
- **Bevy** (`crates/bevy_math/Cargo.toml`, main): engine-free maths without `bevy_ecs`; integrations (`bevy_reflect`, `serialize`)
  are optional features. That works for a library whose users unify features once. In our workspace narrow `-p` selections
  don't unify, and the Cargo book says features unify over "all features enabled on that dependency" in the build being made
  (https://doc.rust-lang.org/cargo/reference/features.html, "Feature unification"). So we keep features for non-Bevy extras
  and set them once, and make Bevy integration a crate.
- **Unreal Engine modules** (https://dev.epicgames.com/documentation/en-us/unreal-engine/unreal-engine-modules): `Runtime` and
  `Editor` module types keep editor-only code out of the game; "Private dependencies are preferred wherever possible, as they
  can reduce your project's compile times". Our bake is UE's cook/editor side: it belongs in writer crates above the runtime.
- **Veloren** (own ECS; `common/systems/Cargo.toml`, master): types in `common`, systems in a crate above it that takes
  `common-state` only as a dev-dependency.
- **Orphan rule:** a Bevy trait on a type from a Bevy-free crate needs a local wrapper: the newtype pattern, with `Deref` to
  keep the inner methods (Rust book, "Implementing External Traits with the Newtype Pattern",
  https://doc.rust-lang.org/book/ch20-02-advanced-traits.html).

## Design

**D1. Measure the graph.** `tools/crate-graph.mjs` (no compile): `rank` (the table above), `chain <crate>` (longest path with
use lines per edge), `edges --max-uses N`, `variants -p <crate>...` (the variants table above), `simulate` (a manifest change
before it is made). Every slice quotes its before/after.

**D2. One variant per crate.**
- A feature that pulls no Bevy (`bake`, `collision`, `smooth`, `terrain`, `gltf`, `bvh`) or belongs to a Bevy crate (`debug`,
  `physics`) is set **once on the root `[workspace.dependencies]` entry**, as CONTRIBUTING already says for framework Bevy
  crates; member lines drop their own `features = [...]`. The crate under test keeps its own defaults (one self-variant, nothing
  above it).
- **A Bevy integration of a Bevy-free core is a crate, never a feature.** A feature would put `bevy_ecs` into Bevy-free
  selections without `workspace-hack`, so a second Bevy variant would be built. So:
  - `sf_vfs` `bevy` (one module, `src/bevy.rs`) becomes **`sf_vfs_bevy`** (users `mw_assets`, `mw_boot_bevy`, `mw_viewers_bevy`;
    expected 17 above, depth 8). `sf_vfs` (92 above) loses `bevy_asset`, `futures-lite` and `async-channel`.
  - `sf_ids` (`GameClock`), `sf_calendar` (`CalendarView`) and `sf_rpg` (18 messages and resources: `BarkCue`,
    `DialogueTick`, `TalkRequest`...) derive Bevy traits behind `bevy`. They become plain types, and one small Bevy crate
    **`sf_ecs_bridge`** holds generic newtypes `Shared<T>` (`Resource`) and `Msg<T>` (`Message`), each with `Deref`/`DerefMut`.
    Call sites change from `Res<GameClock>` to `Res<Shared<GameClock>>`. Users: 11 crates, expected 26 above. One generic
    pair instead of 20 hand-written wrappers; the cores stay in hakari's `final-excludes`.
- Proof: `variants` prints 0 for the six selections in the table (only the crate itself may differ).

**D3. The bake writer goes to the top (R3 and its game twin).**
- Each core `bake` feature becomes a `<core>_bake` crate holding today's `bake` module: `sf_world_bake`, `sf_terrain_bake`,
  `sf_scene_bake`, `sf_lod_bake`, `sf_physics_bake`, `sf_controller_bake`. The core loses `sf_bake`, `sf_model`, `sf_texture`
  and `rayon`. Runtime crates that read products (`sf_world_bevy` uses `sf_world::bake::BakedIndex`, `DIR_STEP`,
  `index_model_info`) depend on the `_bake` crate.
- `mw_bake` splits in two. **`mw_baked`** (Bevy-free) holds what the runtime reads: product keys and constants, `nav`
  classes and areas, the cache root, `profile_name`, readers (`AnimLibrary`, `LampEmitter`, `read_orms`, `read_depths`,
  texture decode, sources). **`mw_bake`** keeps every step and is used only by the app (the `bake` command) and a new top
  plugin **`mw_bake_bevy`** that takes `mw_boot_bevy/src/bake.rs` and the re-bake half of `hot_reload.rs`. The app wires it.
- Simulated with the thin-edge cuts of D4: `mw_bake` above 18 -> 1, depth 8 -> 1; `mw_graphs` depth 9 -> 5; `sf_model` above
  81 -> 50; `sf_bake` 86 -> 73.

**D4. Cut thin edges.** A one-line edge is removed in one of three ways, chosen per edge after reading it: plugin
registration moves to the app (build-perf rule 4: `mw_crime_bevy::add`); a shared type moves down to the lowest crate both
sides already use (`mw_game_core` for the game, the owning core for the framework); or a function call becomes a hook
resource set by the upper crate. Edges with no use are deleted (or become dev-dependencies). Order: edges on the chains of the
ranking's top crates first (`chain` lists them).

**D5. Flat plugin layer (phase B, after measuring A).** A `_bevy` plugin crate depends on cores and on a few base plugins
(`sf_world_bevy`, `sf_diag_bevy`, `sf_tunables_bevy`, `mw_game_core`, `mw_assets`, `mw_boot_bevy`), not on sibling plugins. Shared
components and messages go into the core or into the base crate; plugins meet in the app or in `mw_exterior_bevy`.
Simulated upper bound with D3 and D4: `sf_world_bevy` depth 11 -> 5, `sf_ai` 11 -> 6, `sf_sky_bevy` 10 -> 4, `sf_anim_graph`
12 -> 4, `sf_world` 14 -> 8, `sf_model` 15 -> 7.

**D6. `sf_model` split (deferred while cold).** If `rank` shows it hot again (more than 4 commits in 30 days), split by side:
- **`sf_model`** keeps the model and the cooked format: `Model`, `Node`, `MeshData`, `Material`, `AlphaMode`, `Aabb`,
  `Vertex`, `ModelImporter`, `ImportError`, `ModelInfo`, `Cooked*`, `FormatError`, `DecodedSubmesh`, skin and morph types,
  `LodScreen`/`LodRange`/`lod_ranges`, and step keys.
- **`sf_model_cook`** takes `cook*`, `CookSettings`, `LodPolicy`, `tangent` (mikktspace), meshopt LODs, the step impls,
  `catalog`, `uv_density` and `gltf_import`.
- Runtime readers (`sf_world_bevy`: `catalog` 1, `mw_assets`: `MeshCookStep` 1, `sf_character_bevy`: `cook_rig` 1) are
  checked one by one with `git grep "sf_model::" -- <crate>/src ':!*test*'`. The cook side should end up under the `_bake`
  crates and `mw_bake` only.

**D7. What the gate can reach.** At 1.1-1.7 s per level, a crate needs depth of about 3 or less to meet 8 s. After D5 most
plugin crates are at depth 2-5. Cores stay at 6-8, so their edits stay at ~11-15 s until the compiler stops rebuilding
dependents on private edits. Proposal for `build-perf.md` once phase A is measured: keep ≤ 8 s for "touch a plugin crate",
and add "touch a core ≤ 12 s" with the per-level cost noted. Gates are budgets: they are decided from the measurement, and the
change goes in `DECISIONS.md`.

## Slices

Each slice is one commit, compiles through `cargo_turn.sh`, and switches every dependent in the same commit. No `pub use` shims
across the new boundary: a shim keeps the old edge and the gain is zero. Proofs are `tools/crate-graph.mjs` output (exact) and,
where named, the gate measured with the `build-perf.md` "Gates" method (quiet machine, warm `dev` target, one-line body edit,
median of 3), logged in `docs/ledger/build.md`.

| # | Slice | Proof | Main risk |
|---|---|---|---|
| 0 | `tools/crate-graph.mjs` (`rank`, `chain`, `edges`, `variants`, `simulate`) **[built 2026-12-13]** | reprints this spec's tables | none (no compile) |
| 1 | Root-entry features (D2 first bullet) and the zero-use edges. Manifests only **[built 2026-12-13]** | `variants`: no non-Bevy feature differs in the 6 selections; `hakari generate --diff`, `deny`, `bevy_variants.sh` clean; `--stats` units of `test -p mw_bake --no-run` after a dev build | Bevy-free selections now compile the bake deps of `sf_world` etc. (one shared variant, once) |
| 2 | `sf_vfs_bevy` | `variants -p mw_walkers_bevy`: 0 differ; `sf_vfs` has no Bevy in `cargo tree -p sf_vfs` | docs naming the feature: `build-perf.md` rule 2 example, `mods.md` |
| 3 | `sf_ecs_bridge` + `sf_ids`/`sf_calendar`/`sf_rpg` lose `bevy` | `variants` 0 for all six selections; hakari `final-excludes` comment updated | call-site churn in 11 crates; `clock.md` C2 text |
| 4 | `mw_baked` / `mw_bake` / `mw_bake_bevy` (D3) | `rank`: `mw_bake` above 1; gate: touch `mw_bake` ≤ 5 s (app-adjacent) and touch `mw_graphs` before/after | in-process bake and hot re-bake must still run in `cargo dev` (headless test: the plugin is registered by the app) |
| 5a-f | One `<core>_bake` crate per slice, `sf_world_bake` first, then terrain, scene, lod, physics, controller | `rank`: `sf_model`/`sf_bake` above falls; gate: touch `sf_world` before/after | `cfg(feature = "bake")` tests move with the module; `test_groups.mjs` shards list the new crates |
| 6.. | Thin-edge cuts, up to 5 edges per slice, chain order | `chain` of `sf_world_bevy`, `sf_interaction`, `sf_ai`: depth falls; gate: touch `sf_world_bevy` | a moved type crosses a lane's scope (see Risks) |
| B.. | D5 flat plugin layer, one edge group per slice, after A is measured | depth table; gates: touch `sf_world_bevy`, `mw_doors_bevy`, `sf_interaction` | bigger moves of shared components; needs owner-free lanes |
| C | D6 `sf_model` split, only if hot again | `rank` | none until then |

New Bevy-free crates (`mw_baked`, `mw_bake`, the `_bake` crates, `sf_model_cook`) go in `final-excludes.workspace-members` of
`.config/hakari.toml` **before** `cargo hakari generate && cargo hakari manage-deps`. Bevy crates (`sf_vfs_bevy`, `sf_ecs_bridge`,
`mw_bake_bevy`) are not excluded. Every manifest slice runs `cargo deny check`, `cargo hakari generate --diff` and
`bash tools/bevy_variants.sh`, and goes through `ci_push.sh` before main (CONTRIBUTING "Building": manifests are a risky slice).

## Risks

- **Parallel lanes own these crates** (`sf_world_bevy`, `mw_walkers_bevy`, `mw_bake`, `sf_interaction` are lane hot spots).
  A slice registers its scope in `.sessions/`, waits for a free lane on the crates it touches, and lands fast. A file is moved
  with `git mv`, so blame and others' hunks stay readable.
- **Feature unification:** root-entry features also reach Bevy-free test selections. That is wanted (one variant), but a feature
  that pulls Bevy must never go there (D2).
- **Tunables and content:** moving a module moves its `params` and `embed` uses. The `CATALOG` in
  `mw_devtools_bevy/src/perf/tunables.rs` and both census baselines are updated in the same slice
  (`tools/tunables-census.mjs --check`, `tools/content-census.mjs --check`).
- **Visibility:** `pub(crate)` items used across a new boundary become `pub` in a module named for its readers, not a
  `prelude`.
- **Generic newtypes** (`Shared<T>`) are a scaffold-free, permanent pattern, but readers must learn it: one paragraph in the wiki
  page `engine/app-and-dev-tools.md`.
- **More crates, more link units:** each new crate costs a rustc start and metadata. The per-level cost is what we cut; the
  `--stats` units and gate numbers decide, and a slice that measures worse is reverted (ledger line either way).

## Not doing

- **Merging crates** to cut link units (`perf.md` 2026-10-26 option): it lengthens each level and fights rule 5.
- **Splitting `sf_model` now** (D6 says when).
- **A CI depth check** like the censuses: after phase B, if depth creeps back (`rank` in CI is cheap).
- **Compiler-side fixes** (relink-don't-rebuild, parallel front end, Cranelift) and hot patching: steps 5-6 of the 12-13 plan.
- **Dynamic linking of our own crates** in `dev`: not studied here.
