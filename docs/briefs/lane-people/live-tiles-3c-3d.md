# 3c design (checked against 6bdea0ec6) and what 3d needs
Built: `sf_nav_bevy/src/rebuild.rs`: `trait LiveTiles` (:99): `exists(key)` asked on the IO pool once per hole; `make(key)` on a builder thread -> `MadeTile{bytes,built}` or `NoTile::{Nowhere,Failed,Never}`; implemented for `TileBuilder`; `make_tile(builder,key)` for wrappers. `NavRingPlugin::live` (residency.rs:234), `collect_built` (:381), `RingStats` waiting/building/built. `TileState::Building` (sf_nav/src/ring.rs). Tunables `ai.nav.rebuild.*`: workers 1, workers_loading 4, busy_ms_per_s 500, max_swaps 4; in the scheduler's burst mode threads don't rest and max_swaps is lifted.
1. sf_nav_bake: body of `Shared::has_tile` (lib.rs:143) becomes public `region_has_tile(&NavRegion, &BuildConfig, x, z)`.
2. mw_bake/src/nav/live.rs: `can_build(&Manifest) -> Result<(), CannotBuild>` looks only for SPACE_STEP and AGENTS_STEP keys, no file read. `space_of(&Manifest, &Store, &WorldspaceId) -> Result<Option<SpaceFacts>, CannotBuild>`: one product, through the private `read`.
3. mw_walkers_bevy/src/nav.rs: `struct GameTiles { products, bake, classes, spaces: Mutex<BTreeMap<WorldspaceId, Option<SpaceFacts>>>, builder: OnceLock<Result<TileBuilder, String>> }` implements LiveTiles. `exists`: space_of, cached, then region_has_tile with REGION/REGION_ORIGIN; a read error answers true so `make` reports the damage once. Do NOT open the builder in `exists`: every interior's ring has holes outside the world, a complete bake would open it. `make`: `builder.get_or_init` opens Store::open(bake.root().join(LIVE_DIR)) and tile_builder; an error becomes NoTile::Never(why): one log line, holes stay as today. Else make_tile. tile_builder uses rayon's global pool.
4. `add`: can_build ok: `live: Some(..)`; else one info line with the reason and `live: None`. "No navmesh" only if `!has_tiles && can_build.is_err()`. The level path (mw_exterior_bevy/src/level/nav.rs) adds no ring: no change.
5. Tests over the made-up bake of mw_bake/src/nav/live_tests.rs: complete bake: builder never opened, interior with holes outside included; no tiles but cells: navmesh on and a tile built; older bake and damaged space product: one line each, holes stay `Unbaked`.
# 3d
Loading screen: wait with a time cap until every key of `ring.ring().layout().tiles_within(&at, metres)` has a `ring.ring().state(k)` that is Some and not Building (`ring` = Res<BakedNavRing>). The faster pace comes only while `Streaming` is in burst, which ends when the cells are in: keep burst on.
Bake: only the start area's `nav.tiles`; keep every mw.nav.cell, mw.nav.space, mw.nav.agents, links, routes, collision.cook, level-0 terrain.tile.
# After 3c and 3d
- 5a: time the stages of one tile (walking-tiles-plan.md section 4), before any change to the detail mesh; then 5b and 5c in one commit (one re-bake). Raise `BAKE_TAG` there: it still says navmesh 0.2.2, 0.2.6 is vendored.
- 4, the river: river-plan.md, slices 0 to 4, shipped together (every edit makes players solve again). 359 s: the biggest single step.
- 6, `items.check`: not looked at yet.
- Deadline 2026-12-24 20:00 Bangkok. If 3c is not green by midday that day, stop row 3 there (harmless with a full bake).
- An agent is stopped at about 210k tokens: one slice each, briefs that name line ranges.

# After 4270a92a7 (3c's wiring and the tile size check are built)
Left of the review of 70dc6f86a, with designs:
- Built 2026-12-23: walks and chases wait for a tile being built (nav.md "Waiting for a build"). `wait-for-tiles-draft.py.txt` is
  superseded: no line walk between tiles, and an activity's time on the way does count.
- Built 2026-12-23 too: another tile size gives no navmesh; far mesh changes ask again (`ai.nav.corridor.far_retry_s`).
- Not started, designs checked against the code (`R` = `sf_nav_bevy/src/rebuild.rs`, tests beside it have a `Shop` for all of it):
  1. `ai.nav.rebuild.enabled`: `Builds::follow(&settings, loading)` every frame before `start_reads` (takes over `set_speed`, whose
     call today comes after the first request). While off `read_tile` still asks `exists`; `request` puts the tile in a `put_off` map
     and answers false (`Unbaked`). Turned off: `wanted` moves to `put_off`, `waiting` is cleared, all settle `Unbaked`. On: all of
     `put_off` is requested and settles `Building`. `start_reads` must call `Builds::forget` for dropped `Unbaked` tiles too, and
     `collect_built` returns early when idle: switch before that, and report it as a change so paths ask again.
  2. Opening errors: `CannotBuild` gets a passing I/O kind apart from `Damaged` (`read` in `live.rs`: `NotFound`, `InvalidData` and
     decode errors are damage). `spaces` leaves damaged worldspaces out. `GameTiles::space` warns once per damaged one, remembers `None`;
     `make` asks it first, so its tiles are `Nowhere`. A new `NoTile::Later(why)`: the pool rests every thread for
     `ai.nav.rebuild.retry_s`, asks again, and after `ai.nav.rebuild.retries` in a row takes it as `Never`; faults of jobs begun
     before the last fault count once. The frame puts the tile back only if it is still wanted. `builder` keeps only an opened
     builder or a lasting refusal. `can_build` at the start has the same weakness, on the main thread, where nobody may rest.
  3. `Pool::run`: rest after `NoTile::Failed` too, a panic included.
  4. Broken object: `TileBuilder::tile` compares `Digest::of(bytes)` too; on a bad read a small `Store` method drops the file and
     its index entry (`put` looks on the disk, so both), `Baker::forget`, `product_inline` once more.
  5. `ai.nav.rebuild.cache_mib` (1024, from 0): told to the host through a `LiveTiles::limit_cache` with an empty default, before the
     first `make`; `GameTiles::open` removes the whole `nav-live` folder when over it (`Store::gc` would leave the trace log).
  6. Full disk: `TilesStep` can keep the bytes it made for the `TileBuilder` alone, no change in `sf_bake`: small. A read-only disk
     without a `nav-live` folder still fails in `Store::open`.
- 3d: `start-area-plan.md`. Row 6: `items-check-plan.md`; batch 7's `sf_bake/src/decoded.rs` may already be its slice 1.

# Review of f2326446b (2026-12-23 18:05 UTC), what is left
- Points 1, 2 and 3 are built: an executor's walk waits (`NavMoveState::Waiting`), a request taken back in flight compares the last
  answer anew (`NavCorridor::take_back`), a tile that came in during the search is told as `Building` (`NavRing::settled_after`).
- Point 4, not started: `baked_agents` (`mw_bake/src/nav/live.rs`) returns at the first agent whose tile size differs. Leave out that
  agent alone (its class from the layout, the backend and `GameTiles::classes`), with the warning; no navmesh only when none is left.
- Point 5: an older bake does not record its size, so only a warning is possible.
- Then the builder's items 1 to 6 above. A simpler item 2 for the pool: a fault goes back to the frame as "again" with its rank, and
  the frame queues it only while the ring still wants the tile; the pool keeps `resting_until` and a count of faults in a row.
- Machine: a cold build of these test programs takes well over 10 minutes on 4 cores. Start it first, in the background.

# Review of d07a680d9 (2026-12-24 00:03 UTC): both points built
- The game's own copy of `nav_move_state` is gone; its walks use `sf_ai_bevy::nav_move_state`. `Waiting` only while the body stands at
  the end (`NavCorridor::stands_for_tiles`). Tests: `directive_drive_tests.rs` `a_go_to_and_a_wander_stand_at_...`, `exec_tests.rs`.
- Next, unchanged: point 4 of the review of f2326446b, items 1 to 6 above, 3d, row 5 (5a first), row 6.
- For 3d: `claude/lane-climb` rewrites `mw_boot_bevy/src/bake.rs` and moves the decode cache of `mw_bake/src/nav.rs` to
  `sf_bake/src/decoded.rs` (row 6's slice 1). Stay inside `bake_nav_of`; look at its branch first.
- Machine, cold: check of the four crates 5 min, their test programs 19 min. Build the tests of several crates in ONE
  `cargo test -p a -p b --lib --no-run` and run the printed programs from each crate's folder with `CARGO_MANIFEST_DIR` set: a
  command with a single `-p` resolves other features and compiles Bevy's dependents again.

# State 2026-12-24 12:45 (Bangkok), after rows 3d and 5
- Built: 3d (`256a1d262`, `ai.nav.bake.start_first`, off), the cover that waits (`d6573542c`), builder items 1 to 4 and point 4 (`d6573542c`,
  `fb09b856a`, `af59b6b98`), the two small walk repairs (`eefafc278`), row 5 (`3895daaf9`, `86e10ca3f`: every tile is prepared once more).
- Not started: three tests in `mw_walkers_bevy`, model `a_go_to_and_a_wander_stand_at_a_tile_being_built_and_walk_on`:
  (a) blocked halfway to an activity counts as stuck; (b) the claim on a seat outlasts 10 s at a tile being built; (c) two people with
  one goal at the same edge, the second behind the first (`at_end` in `sf_nav_bevy/src/corridor.rs`): repair only if it fails.
- Not started: builder items 5 (`ai.nav.rebuild.cache_mib`) and 6 (full disk). Row 6, `items-check-plan.md`: slices 0 to 2.
- An agent's brief must name a wiki page for each system whose crates it names, else the hook refuses it (row 6: `physics.md`,
  `content-pipeline.md`, `nav-and-ai.md`).
