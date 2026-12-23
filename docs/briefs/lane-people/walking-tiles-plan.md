# Nav bake plan: rows 2, 3, 5 of the people lane (read from code at 25a53ccad, nothing run)

Tags: [L] measured, in a ledger / spec / research doc. [C] computed here. [G] guess. [O] stated in the order, source log not in the repo.
Short names: MB=`bevyrrowind/crates/mw_bake/src/nav.rs`, NB=`superfargoth/crates/sf_nav_bake/src/lib.rs`, RB=`superfargoth/crates/sf_nav_recast/src/build.rs`, RL=`superfargoth/crates/sf_nav_recast/src/lib.rs`, RE=`superfargoth/crates/sf_nav_bevy/src/residency.rs`, WN=`bevyrrowind/crates/mw_walkers_bevy/src/nav.rs`, SB=`superfargoth/crates/sf_bake/src/lib.rs`, ST=`superfargoth/crates/sf_bake/src/store.rs`, BB=`bevyrrowind/crates/mw_boot_bevy/src/bake.rs`.

## 0. The order's causes, checked
| Claim | Verdict |
|---|---|
| `large` has no user in the game | **Confirmed.** WN:72 keeps HUMANOID only; every corridor, filter and snap names HUMANOID. |
| `nav.coarse` has no reader | **Confirmed.** Only its step, its types and `sf_nav_bake/src/tests.rs`. The console word `coarse` is a "not built" stub. |
| Row 2 is about 55 s [O] | **Probably more.** `class_products` (NB:273) puts `nav.coarse` into EACH class's timed batch (MB:1055). For the exterior it is ONE task that reads and decodes every tile, one after the other, while the other threads idle (NB:422, its `run`). So part of the humanoid "185 s" is coarse. 57,516 exterior tiles x 1.27 ms per store read [L, cold, in the game] = 73 s worst [C]; freshly written files sit in the OS cache, so 6-20 s is likelier [G]. |
| A tile takes about 23 ms of one thread, not 3.75 | **Direction confirmed, number not proven.** 3.75 ms is wall / tiles on 16 threads (215.8 s / 57,516 [L]). 185 s x 16 / 110,783 tiles = 26.7 ms of thread occupancy [C], which includes hyperthreads, store writes and the coarse tail. Alone on one thread: 4.3-9.3 ms [L, NV0], 4.6 ms on a made-up town [L]. |
| The detail mesh is the suspect | **Plausible from code, not proven.** See 3. NV0 used about 7x fewer ground triangles (112-140k per 3x3 cells [L] against 985k at 0.5 m [C]), so fine relief is new since then. |
| A third of the tiles is seabed | **Not verifiable here.** No count in the repo; print it (slice 5a). |

Free check on the laptop's existing log: the `nav:` line prints wall AND CPU-s per class. `wall x 16 - CPU-s` = time outside the steps (store, trace lock, coarse tail). Ask for it before tuning Recast.

## 1. Row 2: `large` and `nav.coarse`
**`large`: writers** MB:92 (id), `classes()` MB:98, the loop MB:1055. **Readers**: `linked_classes` skips it; WN and `level/nav.rs` hand `classes()` to RecastBackend (harmless with one entry); tests `mw_bake/src/nav/tests.rs` :506, :663 (zip with names), :883; `sf_nav_bake/src/tests.rs` :34, :331, :476, :734 has its OWN made-up `LARGE`: keep it, it proves that several classes work.
**`nav.coarse`: delete** `sf_nav_bake/src/coarse.rs`; NB: `COARSE`, `coarse_subject`, `parse_coarse_subject`, `CoarseStep`, the push in `class_products`, `local()` if unused, the module docs; `sf_nav/src/baked.rs`: `CoarseNodeKind/Node/Edge/Graph` + re-exports `sf_nav/src/lib.rs`:62; the asserts in `sf_nav_bake/src/tests.rs` :483, :599-640, :758-767 and the total at :679; the console stub (`sf_nav_bevy/src/console.rs`:25, :37, test :293). Check by grep whether `BlobTile`'s border edges and `TileSide` keep another reader; `read_tile_blob` stays (door polygons). Docs: nav.md, wiki, bake.md:122. `nav.links` (doors' approach points) was only read by coarse inside the bake: keep it, it is tiny.

**Agents as data.** The spec already names the record kind `sf.nav.agent` (nav.md:87, ai-adapter.md:45); nobody built it. File: **`bevyrrowind/base/records/nav_agents.ron`**, kind `sf.nav.agent`: name, id, radius, height, max_climb, can_swim, cell_size, cell_height, tile_cells, plus the two detail values of row 5. `max_slope_deg` optional: absent = the mover's (BG-407 must hold). Ship `humanoid` only; one more agent = one more record. `classes()` becomes `classes(&RecordDb)`; tests use `mw_mods::base_record_db()` if the crate order allows it (check `mw_bake` -> `mw_mods`), else `mw_bake` reads the file. `bake_nav` loops over `setup.classes`, the name comes from the record (today: Rust list of names, a rule breach). Links go to the classes whose record says so (today `id == HUMANOID`). `HUMANOID` stays as id 0: about 20 readers.
Half-step if time is short: delete the `large` entry from Rust, record file next.

**Existing baked files.** Subject and key of humanoid tiles do not change, so they stay hits, PROVIDED `BuildConfig`'s postcard bytes stay the same (they are the key's `class` parameter, NB:169). New fields (row 5) re-bake every tile: so land 2 and 5c together. Old `large`/coarse objects are no longer in the new manifest; only `Store::gc` removes them. Nothing refuses an old store.
**bake.rs hook: none.** `NavSetup::new(&vfs, tunables)` BB:78 needs the record db only if the kind is read there; `bake_nav` already gets `&db`, so resolve the classes inside it.

## 2. Row 3: tiles built during play
**Inputs of a tile offline** (MB `tile_input`):
| Input | From | At run time |
|---|---|---|
| Statics, items, doors with place and bounds | `mw.nav.cell` product (MB:65) | in store + manifest: yes, if every cell is baked. Cells are baked only when a tile reads them, so they must become ROOTS of the bake (8,049 were built [L], pure list copies) |
| Collision triangles | `collision.cook` | yes |
| Ground | level-0 `terrain.tile` | yes (256 m tiles; first decode is the costly read, worker only) |
| Water, extent, swim height | `NavSpace.water/min/max`, `swim_height_scale`: only in plan-time memory | **missing**. New tiny product `mw.nav.space` per worldspace |
| Doors as volumes | from the cell's door list | yes |
Do NOT call `nav_world()` in the game: it builds the whole world source and all bounds (827 ms [L]) and needs a Baker's manifest.

**What exists.** Same step, off a store of its own, at level load: `mw_exterior_bevy/src/level/nav.rs` `build_with` (blocking). `RecastBackend::build_tile` takes `&self`; a second backend for the worker is what the level code does. `TileState::Unbaked` marks a hole (RE `read_tile`:364). No queue, no NavDirty, no `ai.nav.rebuild.*` tunable, no swap exists. `has_tiles` WN:39 switches navigation OFF for a store without tiles: must become "tiles or cells".

**Seam.** 1) `sf_bake`: `Baker::pin(products, store)`: fills the session's slots (SB `struct Slot`:330) with finished digests and reads those objects from the given store. Then `cx.product_digest` answers without the producing steps, and the real `nav.tiles` step runs unchanged. Pin only the three input steps. 2) `mw_bake::nav`: `MwNavSource` over a `trait/enum` of plan-time world or baked `mw.nav.space`; a function `live_nav(store, manifest, classes) -> NavBake`. 3) `sf_nav_bake`: `TileBuilder { baker, bake }.tile(&TileKey) -> BakedTile`, Bevy-free. 4) `sf_nav_bevy/src/rebuild.rs`: queue and worker; `BakedNavRing` gets an optional builder.
**Do not build inside the ring's read task**: it would hold the 8 read slots (`ai.nav.ring.reads_in_flight`) and starve ready tiles. A hole inside the extent settles as new `TileState::Building`, the scheduler is done with it, and the builder adds the tile later itself. `Building` must not count as covered in `NavCoverage for NavRing` (`sf_nav/src/service.rs`:123), so paths end `Partial` there.
**Queue.** One entry per TileKey; nearest gameplay anchor first (`RingLayout::distance`), chosen when a worker becomes free, so it follows the player; dropped when the ring drops the tile; a running tile finishes and is stored.
**Threads.** An own small rayon pool: `Baker::product` uses `rayon::in_place_scope` and `par_iter` (SB `schedule`), which take the pool they run in, so entering through `pool.install` keeps it off the game's pools. A tile can't be sliced: the millisecond budget is a duty share on the worker, main thread only does `add_tile` (0.043 ms [L]).
| Tunable | Default | Why |
|---|---|---|
| `ai.nav.rebuild.workers` | 1 (1-8) | spec |
| `ai.nav.rebuild.workers_loading` | 4 [G] | behind a loading screen |
| `ai.nav.rebuild.busy_ms_per_s` | 500 ms per worker [G] | the spec's budgets assume 3.75 ms |
| `ai.nav.rebuild.max_swaps` | 4 per tick | spec |
| `ai.nav.rebuild.cache_mib` | 1024 | spec's 256 is smaller than the exterior (304.5 MiB [L]): it would build for ever |
| `ai.nav.bake.start_m` | 256 | tiles prepared around each start place |
Load [C, at 23 ms]: ring at Seyda Neen 609 tiles [L] = 14 s on one worker, 3.5 s on four; the 45 or so within 64 m = 1 s. Running at 5 m/s: about 7 new tiles/s = 160 ms of worker per second. Interiors: median 18 ms, p99 280 ms, max 0.8 s [L].

**Cache.** `<bake store>/nav-live`, a `Store` of its own as `level-nav` is. Not the main store: its `traces.log` is held in memory whole and rewritten by a bake that may run meanwhile (ST `TraceLog::load`). Atomic write (tmp + rename, Windows retries), torn log tail cut off, both exist (ST `write_atomic`). Keys and versions come free from the trace: step version, class, areas, `BAKE_TAG` and the digest of every read; no key of our own (replaces nav.md's blake3 recipe). Order of lookup: manifest, live store, build. Cap: `gc` keeps only what a manifest lists, so the first version clears the folder at start when it is over the cap.
**Same bytes**: one step, same parameters, same input digests, `libm` floats, no thread count in it. Test compares digests. `BAKE_TAG` (RL:63) still says navmesh 0.2.2 while 0.2.6 is vendored: raise it with row 5.
**Neighbours**: Detour's `add_tile` links border polygons both ways whichever tile comes later, and each tile was built with its own border strip. Nothing to do; test both orders. A failed path re-arms on a mesh change (NV8), so set `meshes.set_changed()` as the ring does.
**People without a tile today**: they stand. No fallback walk exists (`PathWalkScaffold` is gone); `nearest` is None, a path is Partial or fails, a bodiless actor's `snap` is None (`logical.rs`:371). So near tiles must come first, and the arrival area behind the loading screen (time cap, never a hang).
**Stop and go on**: every finished tile is stored at once; quitting loses at most the running tiles; do not join the pool on exit.
**What the bake keeps**: all `mw.nav.cell`, `mw.nav.space`, links, routes; tiles only near the start places (new record or `places.ron`; content, not Rust), or all with `--set ai.nav.bake.all=true`. All inside `bake_nav`. **bake.rs hook: none**; `water::register` uses `nav.world` and the cells, both stay. Tell climb: nav needs `collision.cook` and level-0 `terrain.tile` finished BEFORE play, for the whole world, or a tile waits for them.

## 3. Row 5: one tile
Library: `navmesh-rs` 0.2.6, vendored, pure Rust Recast, serial inside a tile. 138 x 138 cells of 0.15 m [C].
| Stage | Where | Allocates | Remark |
|---|---|---|---|
| Gather | MB `push_mesh`:725, `push_terrain` | vertices of the WHOLE model, a remap table, input vectors | transforms every vertex of a big model again for each tile it touches: skip by bounds per triangle block or cache placed models. 0.2-0.9 ms [L, NV4d] |
| Copy | RB | flat vertex and index arrays again | small |
| Rasterise, 3 filters | `heightfield.rs` | column heads + span pool growing from empty | about 3,500 ground triangles [C] |
| Compact, erode, distance | `compact.rs`, `area.rs`, `region.rs` | cells, spans, areas, 2 distance buffers | linear |
| Watershed regions | `region.rs` `build_regions` | region arrays, 8+ stacks | second suspect: rescans the grid per level |
| Contours, polygons | `contour.rs`, `mesh.rs` | many small vectors | |
| **Detail mesh** | `detail.rs` `build_poly_detail`:933 | reused inside a tile | **per added point: all samples x all triangles, then a whole new Delaunay** (`delaunay_hull`:728), up to 127 points per polygon. A 10 x 10 m rough polygon with 100 added points: about 1.2 million distance tests, order of 10 ms [C/G]; flat ground: none |
| Detour bytes, read back, door list | RB, NB `run` | blob, decoded copy | `read_tile_blob` runs even with no door: skip when `doors` is empty |
| Encode, hash, LZ4, file, trace | ST `put` | | not in CPU-s; one new file per tile; trace append under one lock |
**Buffers**: `Workspace` holds limits and counters, not a buffer pool (its `vec` allocates), so reuse needs a patch in the vendored crate. Not worth it before the timings show it. Links: early return while off (`links.rs`:290).
**Detail settings**: RB:31 6 cells = 0.9 m, RB:32 1 cell = 0.1 m. **Readers of the detail mesh**: Detour height in `find_nearest_poly` / `closest_point_on_poly` (`nearest`, goals, corridor ends), `poly_height` in the surface move (`sf_nav_recast/src/corridor.rs`:65), debug lines. **Feet do not**: the mover stands on physics. What shows is the height of a bodiless actor snapped before it gets its body. Proposal: 0.2 m error first, 1.8 m samples second, as fields of the agent record; not above `max_climb` / 2 = 0.2 m [G]. `sf_nav_recast/src/tests.rs`:1004-1070 pins the line height over ground: adjust its bound, with the reason.
**Seabed**: the ground stays under a flat swim plane 1.71 m below the surface [C: 0.5 x 1.8 x 1.9] (MB `tile_input`, "Water"). Ground from the plane down to 1.8 m below it is removed by the headroom filter, so deeper seabed is walkable but cut off from every shore. Nobody walks there: ground walkers use WALK and WATER polygons from the shore; water creatures move without navmesh (`logical.rs`:48 swimmer scaffold; NV13 not built). Rule: leave out a ground triangle when all three corners lie below `swim - class.height - 0.5 m`; objects stay. Data used: `NavSpace.water` only; not the solved rivers (they run after nav and only in rivers). Keep the "water only over something" test on the state BEFORE leaving out, else the sea loses its swim polygons. A deep tile is then one flat sheet: 2 triangles, no detail points; it still costs the grid stages. Skipping the build whole for "only the water quad" would need a made blob: later. Raise `nav.tiles`' version (NB `TilesStep::version`) or `BAKE_TAG`, not `RULES_VERSION` (that is the cells').

## 4. Slices
**Row 2** (sure; do first)
- 2a delete `nav.coarse`. Tests: the town bake's tile digests unchanged; `products()` = links + tiles.
- 2b `nav_agents.ron`, humanoid only. Tests: the shipped record gives today's humanoid config byte for byte; a second agent under a made-up name in a mod file gets tiles; slope follows the mover. Player sees nothing.

**Row 5** (5a before any change)
- 5a stage timer in RB behind an argument or `#[cfg(test)]` hook, and the measurement: `sf_nav_recast/src/tests.rs`, `#[ignore = "measurement: ..."]`, 8 x 8 tiles of made-up ground at 0.5 m with relief from 3 noise octaves, 40 hollow houses with stairs, a quarter under water, a flat quarter; one thread; prints ms per stage per ground kind, points and triangles of detail, bytes. 64 tiles x under 60 ms x 3 repeats = about 12 s [C]. Test profile: vendored crate at opt-level 3, ours at 1.
- 5b seabed + no blob read without doors. Tests: a sloping shore keeps the same path from land into the water; nothing walkable below the limit; open sea with ground keeps swim polygons; a wreck's deck under water stays.
- 5c detail 0.2 m / sampling, from the record. Tests: worst height error against the ground within the setting; paths over the made-up town still complete. Player sees at most a person appearing up to 0.2 m high or low for a moment.
- 5d only if 5a says so: placed-model cache in gather, or the vendored regions/detail loops (same bytes required).

**Row 3**
- 3a `Baker::pin` + `mw.nav.space` + cells as roots + `TileBuilder`. Test: every tile of the made-up world of `mw_bake/src/nav/tests.rs` built live = offline digest, and a second run is all hits; a changed cell = built again.
- 3b queue, worker, `TileState::Building`, tunables. Tests: a walk into an area without tiles gets a complete path; nearest first; both arrival orders link; app dropped in the middle, new app builds only the rest; main thread never waits; an override of `workers` / `max_swaps` changes the behaviour.
- 3c game wiring (`mw_walkers_bevy::nav::add`, `has_tiles`), `nav.stats` counts building and built. Safe alone: with a full bake nothing is ever built.
- 3d the bake prepares only the start area; loading screen waits for the near ring with a time cap. This slice brings the seconds. Needs 3a-c.
- 3e later: cap by use, filling the rest in the background, `NavDirty` (NV10b).
Player sees: after 3d, on a first visit far from the start, people stand for up to some seconds before they walk; second visit normal.

**Risks**: 3d with a fast walker or a slow CPU shows standing people; door links and routes must stay whole-world; a store baked by an older build lacks `mw.nav.space` (then: no live building, one log line, as today); mods' new cells need a bake first; CPU share against the frame target is unmeasured (needs the laptop).

## 5. Worth and deadline (2026-12-24 20:00 Bangkok)
| Part | First start saves | Certainty | Deadline |
|---|---|---|---|
| 2a + 2b | `large` 69 s [L 18 Nov] or about 55 s [O], plus coarse's serial tail 6-73 s [C/G] | high | safe |
| 3a-3d | nearly all of humanoid's 185 s [O]: about 610 tiles + a few interiors remain, 1-2 s on 16 threads [C] | high once wired | **most seconds; the one that could miss**, by 3b/3d |
| 5b + 5c | part of 185 s, 20-50 % [G]; nothing extra at first start once 3d is in, but shortens every wait during play | unknown until 5a | 5a-5c likely, 5d no |
Order: 2a, 2b, 5a, 3a, 3b, 3c, 3d, then 5b + 5c in one commit (one re-bake). If 3b is not green by midday on the 24th: stop row 3 at 3c (harmless, off by nature), land 5b + 5c, and report the full bake as still needed.
