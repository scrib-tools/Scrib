# Crate splits: the big game crates and their tests (ROADMAP 1.14)

Design only (2026-12-13), nothing built. Measurement and method: `bevyrrowind/docs/research/build-speed-2026-12-13.md`
"Where test time goes". Split rules: `crate-graph.md` (no `pub use` shims across a new boundary, split by change frequency,
tests move with their module, `git mv`, CATALOG and census updates, hakari `final-excludes` for Bevy-free crates) and
CONTRIBUTING "Integration tests: one binary per crate".

**Cost model.** After an edit, `test -p <crate>` time is the crate's test unit, and it grows with the crate's lines
(test files included): 5.5 s at 2.1k, 25-27 s at 27.7k, 41-52 s at 38.6k. Below: **t ≈ 3.8 + 0.80·k** (low) to
**3.1 + 1.12·k** (high), where k is thousands of lines. Lines are counted per file, tests included; churn is file-commits
since 2026-11-15 (`git log --since=2026-11-15 --format= --name-only`); test commands per week come from `.sessions/build-log.tsv`,
2026-12-06..13, `test` rows whose `args` name `-p <crate>`.

## 1. `mw_walkers_bevy` (38.7k lines, 17.2k in test files; 312 test commands a week, 230 of them alone)

### Module map

The crate's modules are flat files. Most test files are declared in `walkers.rs` (`walkers.rs:2167-2301`) and share helpers
across groups: `drive_tests::{app_with, home, nav_ws, spawn_wanderer}`, `directive_drive_tests::{HZ, spawn, stack}`,
`slot_use_tests::{chairs_app, chair, using}`, `held_real_tests::{baked_humanoid, SKELETON}`, `turn_clips_real_tests::turning_body`.

| Group | Modules (each with its test files) | Lines (tests) | Churn |
|---|---|---:|---:|
| core | `walkers` (2.3k, 70), `physics`(+rocks), `nav`, `performer`, `in_view`, `poses`, `crossing`, `link_cross`, `bodiless`, `logical`, `ambient`, `lamp_round`, `directives`, `directive_drive`, `script_ai`, `schedule_edges`, `send_to`, `door_openers`, `door_pass`, `post`, `reaction`, `reactions`, `relations`, `search`, `concerns`, `sight`, `actor_states`, `hurt`, `light_inputs`, `noise_emitters`, `visibility`, `drive_tests`, `cross_goto_tests`, `combat_walk_tests` | 20.4k (8.2k) | 341 |
| held | `held_host` (1.0k, 17), `lead_in` (0.5k, 12), `footing` | 1.6k (0) | 30 |
| activities | `activity` (1.8k, 18), `doing`, `slot_use` (1.5k, 21), `npc_hold` (1.0k, 18), `errand`, `stand_in`, `standing`, `labels`, `body_lost`, `use_verb`; tests: `activity_*`, `slot_use_*`, `lead_in_tests`, `held_real_tests`, `npc_hold_tests`, `errand_*`, `turn_clips_real_tests`, `joins_measure_tests` | 13.4k (7.1k) | 195 |
| expression | `greeting`, `head_track`, `mannerism` (+ `greeting_tests`, `greeting_sight_tests`, `head_track_tests`) | 2.1k (0.7k) | 33 |
| cross tests | `performer_tests`, `post_tests`, `mannerism_tests`: they use both activities' and expression's helpers | 1.2k | 16 |

The measurement's grouping does not hold as it stood: `reaction`, `search`, `ambient` and `sight` cannot be in expression,
because `walkers.rs:405` requires `Reaction` on every `Walker` and `directive_drive`, `logical` and `errand` use
`Reaction`/`OpRunner`, while `logical` registers `ambient` (`logical -> ambient::add`). They stay in core.

### What crosses a group boundary upward today, and the cut for each

Read from the symbol-level `crate::` uses of each non-test file (scratch script; reproduce with `git grep -n "crate::<mod>::"`).

| Edge | Use | Cut |
|---|---|---|
| `walkers.rs:431-560`, `:1346-1566` (`add_held`, `add_errands`, `add_slot_uses`, activities, `add`, `add_drive`) | registration and ordering of every group | Each crate gets its own `add`; core keeps `add` for core. Orderings against core systems are written by the upper crate (`.after(drive_directives)`) |
| `walkers.rs:962` `drive` reads `mannerism::Mannerisms::replace_idles` | whether gestures stand in for idles | a core marker component (`IdlesReplaced`) that `mannerism` keeps up to date |
| `walkers.rs:1162-1186` `apply_held_intent` reads `WalkerSlotUse::round_intent`, `WalkerActivity::intent` | who owns the body's move intent | a core component (`OwnedIntent`) written by slot use and activity; the core system reads only it |
| `performer.rs:244-275` orders `ask_hands` before `GreetSystems::Decide` and `track_heads` | ordering | expression orders itself `.after(ask_hands)`; the performer's sets stay in core |
| `performer.rs` reads `HeldHost`, `UseAlign`, `WalkerSlotUse` | which host asks for a body part | hosts write their ask into the core `WalkerBody` (the performer's own model: "asks = needs, keeps, strength") |
| `logical -> greeting::PARALYZE` | a stat key | the constant moves to core (`sight`) |
| `post::attend -> head_track::{HeadCandidate, Tracker, seen_player, ...}` | turning back to the post | `attend` (~35 lines) moves to expression; `Spot`, `Placed`, `kept` stay in core |
| `lamp_round`, `door_pass -> slot_use::{npc_tags, priority_of, point_in}` | pure helpers (`slot_use.rs:588-640`) | move to a core `tags` module |
| `head_track -> held_host::UseSpace`; player `grip.rs:43` | a component | `UseSpace` moves to core |
| `mannerism -> standing::{How, play}` | play a clip on the animator | `How`, `play` (~20 lines) move to core |
| `body_lost` ends activity, errand, slot use, held prop, `MannerismRun` | one cleanup over every group | core triggers a `BodyLost` entity event (`on_mover_gone`, `on_held`); each crate observes it and ends its own part |
| `held_host -> npc_hold::PendingPlace`, `-> stand_in::StandIn`; `footing -> npc_hold::{stands_free, swept}` | held below activities | `PendingPlace` and `StandIn` (the components) and the two probes move into held |
| player `npc_fighters.rs:34,168` reads `WalkerSlotUse::beside` | keeps the player off activities | slot use writes the seat neighbour into a core component |

### Proposed crates

| Crate | Holds | Lines | Expected edit-then-test |
|---|---|---:|---:|
| `mw_walkers_bevy` (keeps the name: 749 external `walkers::` paths and 6 dependent manifests unchanged) | core | ~20.5k | 20-26 s |
| `mw_held_bevy` | held host for the player and NPCs | ~1.7k | lib ~2 s, tested through activities |
| `mw_activities_bevy` | activities + the cross tests (expression as a dev-dependency: no cycle, expression does not depend on it) | ~14.6k | 15-20 s |
| `mw_expression_bevy` | expression + `post::attend` | ~2.2k | 5-6 s |

Today 41-52 s (test edit), 38.8 s (body edit, `--lib`).

**Edges.** held, activities and expression depend on core; activities depends on held. Users: `mw_player_bevy` -> core + held;
`mw_rpg_bevy`, `mw_audio_bevy` (`dev`) -> core + expression (`greeting`); `mw_saves_bevy` -> core; `mw_devtools_bevy` and
`mw_exterior_bevy` -> all four. **Plugin registration:** each crate's `add`; `mw_exterior_bevy::exterior` (and `level/live.rs`
until the levels crate takes it) calls them in today's order, core first; the player keeps calling `held_host::add`
(`mw_player_bevy/src/held.rs:30`), now on `mw_held_bevy`.

**Depth** (`node tools/crate-graph.mjs simulate`, plan with the four crates plus §2's): `mw_walkers_bevy` depth 6 -> 8, above
10 -> 15; `mw_held_bevy` 7; `mw_activities_bevy` 4 (above 5: exterior, devtools, levels, app); `mw_expression_bevy` 5;
`sf_ai_bevy` 8 -> 10, `sf_interaction_bevy` 8 -> 10, `sf_world_bevy` 11 -> 12. Without held (activities under the player)
activities sits at depth 6 with 10 crates above, so a hot activities edit would rebuild the player, scripts, rpg and crime as
well. Depth grows but the code on the critical path does not: an edit below walkers compiles the same lines in four units
instead of one (plus ~1-2 s of fixed cost each), and activities and expression build in parallel. Core's longest path runs
`mw_walkers_bevy -(24)-> mw_player_bevy -(1)-> mw_scripts_bevy -(5)-> mw_rpg_bevy -(32)-> mw_crime_bevy -(1)-> mw_exterior_bevy`:
two one-line edges that `crate-graph.md` D4 cuts.

**Test helpers across crates.** A `#[cfg(test)]` helper is invisible to another crate. Core's harness (`drive_tests`,
`directive_drive_tests` spawn/stack, `search_tests` raise/planar, `cross_goto_tests::graph`, ~700 lines) becomes
`#[doc(hidden)] pub mod testkit` in core, always compiled. A `testkit` feature would give the upper crates' test selections a
second core variant (R1-R3), and a separate testkit crate as core's own dev-dependency would rebuild in series like `mw_graphs`'
cycle. Activities' helpers (`slot_use_tests`, `lead_in_tests`, `held_real_tests` spawners) stay in activities, beside the cross
tests that use them. Real install data comes from `mw_testkit` (§3).

## 2. `mw_exterior_bevy` (27.8k lines, 8.6k in test files; 174 test commands a week, 120 alone)

| Group | Modules | Lines (test files) | Churn |
|---|---|---:|---:|
| levels | `level.rs` (0.7k, 37), `level/**` (labs, `live.rs`, `actors`, `kit`, reach tests), `exposure_tests` | 11.7k (3.9k) | 218 |
| frontend | `main_menu`, `pause_menu`, `advanced_page`, `graphics_page`, `intro`, `phase`, `loading_screen` | 3.7k (0.5k + in-file) | 16 (cold) |
| AI world | `ai_ambient`, `ai_concerns`, `ai_places`, `ai_schedules`, `shop_locks`, `nav_links` | 2.7k (1.6k) | 45 |
| core | `exterior.rs` (2.2k, 74), `quality_presets` (1.0k, 25), `groundcover(_statics)`, `worldgen(_roads)`, `rock_materials`, `trails`, `anim_hot`, `catalog_warm`, `teardown`, the rest, root reach tests | 9.8k (2.7k) | 194 |

Couplings read from the code:
- `exterior.rs` calls levels in 5 places: `:154` (`ExteriorOptions.level: Option<LevelSetup>`), `:450` `water_worldspace`,
  `:452` `ai_lab::LabParts::of`, `:454` `level::add`, `:800` `water_worldspaces`, `:819` `ai_lab::wire`. **Cut:** `ExteriorOptions.level`
  becomes `Option<Box<dyn ExteriorLevel>>`, a trait in core with `wet()` (the pool's worldspace) and `add(app, store)`, which
  returns the late wiring run after the doors (the AI lab's). `water_worldspaces` is pure data and moves to core. The app
  (`apps/bevyrrowind/src/level.rs`, already the only user of `mw_exterior_bevy::level` outside the crate) builds it from
  `mw_levels_bevy`. This is `crate-graph.md` D4's "registration moves to the app".
- `rock_materials.rs:43,82 -> level::texture_lab::{texture_path, swatch_source}`: both move to `rock_materials`.
- Frontend uses nothing of core except `phase`, which moves with it. One composition test (`pause_menu.rs:~510-560`: New
  game, then the world, then teardown; uses `exterior::test_world_setup`) moves to core. With that, the frontend sits
  **below** core and needs no hook: it is cold, so placing it low costs nothing.
- AI world modules use walkers and the records, never `exterior`; they can sit below core with no cut. They are optional
  (S8): small, and their gain is mostly the real-install tests (`shop_locks` 43.9 s) leaving core's suite.
- Also checked: `loading_screen` goes with the frontend; `anim_hot`, `catalog_warm` and `teardown` are small and core-coupled
  (leave). `groundcover` (1.5k, 9) and `worldgen` + roads + rocks (1.6k, 12) would need `worldgen -> exterior::SpawnersSetup` cut:
  leave until they are hot.

| Crate | Lines | Expected edit-then-test |
|---|---:|---:|
| `mw_levels_bevy` (above core; the app depends on it) | ~11.7k | 13-16 s |
| `mw_exterior_bevy` (core, with AI world until S8) | ~12.5k (9.8k after S8) | 14-17 s (12-14) |
| `mw_frontend_bevy` (below core) | ~3.7k | 7 s |

Today 25-30 s (test edit), 31 s (body edit, `--lib`). Simulated: `mw_exterior_bevy` depth 1 -> 2 (the app reaches it through
levels), so every crate below gains one level. The same holds as for walkers: levels' code was already on that path inside
exterior.

## 3. One test fixture per process

**Today every test loads its own copy.** Install, VFS, records and bake are loaded per call:
- walkers: `held_real_tests.rs:40-51` (`baked_humanoid`: detect, store, manifest, `AnimLibrary::load`), `:315-350`
  (`current_body`: detect, mount with `mw_graphs::builtin_source`, then an **in-memory animation bake** per call),
  `turn_clips_real_tests.rs:46` (`turning_body` -> `current_body`), `seat_at_table_tests.rs:42-49` and
  `spot_reach_tests.rs:72` (`balmora`: detect, mount, records, a navmesh build), `slot_use_real_tests.rs:64-69`,
  `post_tests.rs:507-509`. Only `activity_tests.rs:498` and `errand_reach_tests.rs:56` already cache (`OnceLock`).
- exterior: `level/live.rs:69-88` (`LiveLevel::open`: detect, store and manifest, `content()` = `mw_boot_bevy::mods::open(..).load`),
  then up to 10,000 frames with a 2 ms sleep until streaming is idle (`:155-161`); and 20 more loaders: `ai_places_tests.rs:52`,
  `ai_schedules_tests.rs:40`, `breakables_reach_tests.rs:25,91`, `lamp_shadows_reach_tests.rs:23,141`, `level/ai_lab_tests.rs:21`,
  `ai_lab_reach_tests.rs:301`, `ai_lab_react_tests.rs:96`, `creature_lab_reach_tests.rs:26`, `grip_lab_tests.rs:33,158`,
  `life_actions_reach_tests.rs:106`, `life_joins_measure_tests.rs:51`, `object_use_lab_tests.rs:166,308`,
  `pose_lab_tests.rs:127,158,472`, `sparring_drinks.rs:98`, plus `nav_links_tests`, `npc_slots_reach_tests`, `shop_locks_tests`,
  `sit_repro_tests`, `swim_reach_tests`.

**Design: `mw_testkit`, a dev-only crate** (a Bevy crate, not in hakari's `final-excludes`; dev-dependency of walkers, held,
activities, expression, exterior and levels). It holds immutable data in `LazyLock` statics, each `Option` (no install: the
test prints SKIPPED and returns, as today):
- `install()`, `bake()` -> `(Store, Manifest)`;
- `vanilla()` (install VFS + records), `with_graphs()` (the same mounted with `mw_graphs::builtin_source()`), `game()`
  (`content()`'s mods load). Each holds `Arc<Vfs>` and `Arc<RecordDb>`, which `walkers::add`, `actors::add` and
  `mw_interaction_bevy::add` already take;
- `body(skeleton)`: the warm-baked `AnimAsset` behind a `Mutex<BTreeMap<String, Option<Arc<AnimAsset>>>>`, one bake per
  skeleton. `baked_humanoid`, `current_body` and `turning_body` become thin calls to it.

**What is not shared:** the `App` and its `World` (mutable, not `Sync`, one per test), streaming results, spawned NPCs, and
navmeshes built into a temp directory. `RecordDb` is not `Clone` (`sf_records/src/lib.rs:89`), so a test that mutates the
records (`ai_places_tests.rs:57` `let mut db`) keeps a private load; anything that patches the bake's inputs
(`joins_measure_tests`, a mod's patch) keeps its own uncached bake.

**Splitting the slow tests** (wall-bound by one test each):
- `street_life_tests.rs:82` (156.9 s: 3 hours x 3 weathers x a 60 s watch, then gestures off and on): one test per state
  (9, `#[test]`s generated by a small macro over `HOURS` x `WEATHERS`, each pressing its way to its state) plus one for the
  gestures toggle. Each pays one `LiveLevel::open` (shared data, own streaming) and one watch. Optional, and a test-semantics
  change for the owner to accept: end a watch once the state's positive gestures are seen, with at least 20 s kept for the
  "none of" assertions.
- `turns_tests.rs:41` (101 s, 4 rounds of 20 s): three tests (clips on, off, on again), each with its warm-up round.
  `turns_tests.rs:70` (102.7 s): one test per NPC (`half`, `wide`).
- `object_use_lab_tests` (91.4 s, per-round setup): the rounds as separate tests over `vanilla()`.

**Expected suites:** exterior 180 s -> ~70 s (estimate: the longest test is then one `open` plus one watch, ~30-40 s, and 11+
parallel install loads become one), before the crate split; afterwards the levels suite holds most of it. Walkers 63 s ->
~40 s (estimate: 25 tests stop baking or loading). Both are measured in the slices, not assumed.

## 4. The next big crates (in order, for later)

Score = thousands of lines x test commands a week x commits since 2026-11-15 / 100. Lines include in-file tests.

| Crate | Lines (test files) | Test cmds/week (alone) | Commits / file-commits | Score | Proposed split |
|---|---:|---:|---:|---:|---|
| `mw_bake` | 26.5k (11.3k) | 96 (84) | 54 / 151 | 1376 | `crate-graph.md` D3: `mw_baked` (readers) / `mw_bake` (steps) / `mw_bake_bevy`; then `nav` (2.7k, 8) and `anim` (1.3k, 9) bake steps as their own crates |
| `sf_interaction` | 16.4k | 75 (15) | 71 / 245 | 872 | `life` + `activity` records and rules (life 2.2k + tests, 23) apart from object use, claims, fire; `params` (29) is the hot shared file: map it first |
| `sf_interaction_bevy` | 15.4k | 69 (13) | 75 / 228 | 798 | seat (`seat`, `seat_clips`, `tests_seat`: 2.6k, 31) apart; `lib.rs` (1.2k, 60 commits) is registration: split it per plugin first |
| `sf_sky_bevy` | 15.7k (5.1k) | 38 (16) | 55 / 161 | 328 | local lights and shadows (`lamp_cache*`, `local_shadows`, `shadow_budget`: 6.4k, 61) apart from sky and quality; the `local-shadows` lane owns it |
| `mw_player_bevy` | 10.6k | 50 (13) | 59 / 162 | 312 | combat and sparring (`combat`, `tests_combat`, `tests_sparring`: 2.8k, 41) apart; after §1 |
| `sf_ai` | 24.5k | 19 (2) | 51 / 218 | 237 | leave for now (65 modules, mostly cold; `schedule` 10); revisit with `htn` + `exec` (2.1k) as a planner crate |
| `sf_world_bevy` | 15.7k (4.6k) | 43 (29) | 34 / 117 | 229 | warm-up (`precache`, `reveal`, `catalog_warm`, `resident_warm`: 4.4k, 39) apart from streaming; `crate-graph.md` D5 first |
| `sf_anim_graph` | 17.2k (4.8k) | 53 (18) | 25 / 103 | 227 | creature and style templates (`creature`, `style`: 2.2k, 4) are cold, so move them down or out; the instance runtime stays |
| `sf_anim` | 20.4k (4.1k) | 42 (25) | 19 / 67 | 162 | leave (cold); if needed `cook` + `retarget` (2.6k) as a bake-side crate (D3 pattern) |
| `sf_worldgen` | 47.5k (0.5k) | 4 (2) | 54 / 263 | 103 | leave for test time (4 cmds); for dev builds, landforms (stratovolcano, landform(s), cliffs, valley: 10k, 14) apart from scatter (3k, 30) |
| `sf_ai_bevy` | 15.3k (6.0k) | 11 (3) | 57 / 195 | 96 | leave; `logical` (1.7k, 20) is the hot part |
| `mw_rpg_bevy` | 17.7k (1.1k) | 2 (1) | 49 / 132 | 17 | `dialogue` (12.7k, 97) as `mw_dialogue_bevy`: few tests, but every edit rebuilds 5k more and the dependents |
| `sf_rpg` | 14.7k | 2 (2) | 22 / 130 | 6 | leave (`rules` 3.1k, 45 is hot; tests rare) |
| `sf_ui_screens` | 19.0k | 0 | 12 / 35 | 0 | leave |

Each row gets its own module map (as in §1) before its slice: the one-line proposals check sizes and churn, not coupling.

## 5. Slices

One commit each, through `cargo_turn.sh`, every dependent switched in the same commit, tests moved with `git mv`. **Proof for
every slice:** (a) edit-then-test seconds before and after with the build-speed method (warm target, quiet machine, a
`black_box` line inserted, `--timings`, the edit reverted and timed again); (b) every moved test passes **by name** (the
`--list` before and after is diffed, and nothing is lost); (c) `build -p bevyrrowind` succeeds (on CI for a manifest slice:
`ci_push.sh`); (d) manifest slices also pass `cargo deny check`, `cargo hakari generate --diff`, `bash tools/bevy_variants.sh`,
`node tools/crate-graph.mjs variants -p <new crates>` (no new differing crate) and `simulate`'s depths above. Minutes are per week.

| # | Slice | Saves (est.) | Notes |
|---|---|---:|---|
| S1 | `mw_testkit` + exterior's loaders on it + `street_life`, `turns` and `object_use_lab` split | ~135 | proof: `--report-time` suite wall and slowest test before/after. **Built 2026-12-13:** suite 179.0 s -> 158-167 s (3 runs), slowest test 153 s -> 146-155 s (the split tests are each 10 s alone but the suite is CPU-bound by its 20 `LiveLevel` tests: 11 street tests together 65 s). The ~70 s estimate needs less work per watch (the optional early end above), not only more tests; loader-bound tests dropped 24-45 s -> under 1 s. |
| S2 | walkers' loaders on `mw_testkit` (`body`, `balmora`, `vanilla`) | ~55 | test code only; before S3 so that less code moves. **Built 2026-12-13:** `mw_testkit::body(skeleton)` (one warm bake per skeleton, per process) and `last_humanoid()`; `balmora`, `post`, `slot_use_real` on `bake()`/`vanilla()`/`with_graphs()`. Suite 57.0 s -> 35.5 / 36.1 s (341 passed, 13 ignored both); the ~14 s per-test bakes of `turn_clips_real` / `held_real` tests now 0.3-3.8 s. |
| S3a | walkers decoupling **inside the crate**: the cuts in §1's table and per-group `add` and `testkit`; no manifest | 0 | proof: no `crate::` use from a lower group into a higher one (a grep script in the commit message); suite unchanged by name |
| S3b | `mw_expression_bevy` | ~10 | smallest: proves the pattern |
| S3c | `mw_held_bevy` (player switched) | ~5 | `mw_player_bevy` no longer depends on activities |
| S3d | `mw_activities_bevy` (+ cross tests) | ~85 | the hot one |
| S4a | `mw_levels_bevy` + `ExteriorLevel` hook in `exterior.rs` + the app's `level.rs` | ~35 | proof also: `scenes.rs` tests (every scene's level loads) |
| S4b | `mw_frontend_bevy` (+ `phase`, the composition test moved to core) | ~10 | cold: also frees core's suite of menu tests |
| S5 | AI world crate (optional) | ~5 | only if the owner wants it now |
| S6.. | §4's rows, in score order | - | each with its own module map first |

Each crate slice also updates the CATALOG (`mw_devtools_bevy/src/perf/tunables.rs:76-121`), the census baselines, the
whole-crate refusals naming the two crates (`cargo_turn.sh`, `work_gate.mjs` + test), `bevy_variants.sh`, `.config/hakari.toml`
(new crates are Bevy crates: not excluded), `docs/SYSTEMS.md` and the wiki pages citing moved paths.

## Sessions that own these crates

2026-12-13: only `build-speed-2` (this work) is under 24 h old. Stale (over 24 h) but scoped here: `action-scale`,
`interaction-anim`, `pose-live`, `pose-slots`, `reach-place`, `post-review-2026-12-08` (walkers activities, post),
`clouds-cloudscape`, `delirium-v2`, `hit-detect` (labs), `groundcover`, `exposure`. Branches: `wt/reach-place`, `wt/pivots`, `wt/object-use-5/7` are
already in main (0 commits ahead, checked 2026-12-13); `wt/pose-live` holds one WIP commit, never compiled (stopped by
the owner 2026-12-07), which the moves will make harder to apply. The `ambient.rs` change seen while writing this was a
timed one-line edit of the measuring agent, reverted.

## Risks

- **S3a tried 2026-12-13, reverted, parked** (owner: "if we have time"). Part 1 dd8e98d3 made the spec's cuts plus
  one more (`standing` read the mannerism pace: a core `OwnPace`); upward uses 42 -> 15 (`walkers_groups.mjs` in 56f7ce71).
  Bug found: `BodyLost` fired from inside the `Remove<Mover>`/`Add<Held>` observers is queued
  (`DeferredWorld::trigger`, bevy_ecs 0.20.1 `world/deferred_world.rs:796-798`), so on a despawn the cleanup ran after
  the entity was gone. Redo: no `BodyLost`; `body_lost` keeps its own two observers, `mannerism` adds its own two.
  Order: Bevy's `conflicting_systems` gave 163 unordered conflicting pairs before, 164 after (new: `cross_bodies` vs
  `own_intents`), and 32 already-ambiguous pairs swapped; pin them after per-group registration, against the parent.
  Owner look before S3d: scene `level-village`, camera `green`, Alt+7 evening, `kill` a seated drinker; do people
  still sit, drink and move on; are the killed sitter's chair and cup let go, nobody stuck; do gestures still play?
- **S3a is the real work.** About 12 cuts, two of them behaviour-shaped (`BodyLost` observers in place of one cleanup system,
  the performer's asks written by hosts). Their order inside a frame must stay the same: the suite by name, plus one owner
  look at a busy street scene before S3d merges.
- **Depth rises by one or two on paper.** Serial seconds should not, but a low-crate edit before and after (`touch sf_ai_bevy`,
  `cargo build -p bevyrrowind`) checks it. If it rises by more than ~2 s, merge held back into core.
- **Moved files lose `git log` continuity** unless `git mv` is used alone in a commit (history follows with `--follow`).
- **Fixture sharing hides order effects:** a test that mutated shared data would leak into others. The data is behind `Arc`
  with no interior mutability; review that no `get_mut`/`Arc::make_mut` is used on it.
- **The estimates are model numbers** (the size curve and churn shares), not measurements; each slice measures its own.
- **Open branches** (see above) conflict with every move.
